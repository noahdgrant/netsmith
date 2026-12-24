//! Imports (page 13, 4.2–4.3) and the names of types.
//!
//! - An import names a module and some of its names; each is imported once, and not one the
//!   file defines (4.2.2). There is no import of a whole module (4.2.1).
//! - A bare type name is one the file defines or imports. Nothing of std is known without an
//!   import (4.3.2); the built-ins are, and are not looked up here.
//! - One root cause gives one message: a name whose import failed is poisoned, and a name
//!   that does not resolve is reported once at each place it is written.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_syntax::ast::{Definition, Ident, ItemKind};

use crate::builtins;
use crate::check::{Asts, Cx};
use crate::diag::{self, Diagnostic};
use crate::ids::{DefId, EnumId, FnId, ModuleId};
use crate::ir::{DefKind, TypeParam};
use crate::items::{self, Visitor};
use crate::source::{At, FileId, ModulePath};
use crate::suggest::did_you_mean;
use crate::units;

pub const UNKNOWN_MODULE: &str = "13-unknown-module";
pub const UNKNOWN_NAME: &str = "13-unknown-name";
pub const IMPORTED_TWICE: &str = "13-imported-twice";
/// A name imported that the file defines (open question 22: awaiting the owner's wording).
pub const IMPORTED_DEFINED: &str = "13-imported-defined";
pub const NOT_IMPORTED: &str = "13-not-imported";
/// An import of a whole module (4.2.1; no table row: awaiting the owner's wording).
pub const WHOLE_MODULE: &str = "13-whole-module";
/// A type name no module defines (no table row: awaiting the owner's wording).
pub const UNKNOWN_TYPE: &str = "13-unknown-type";
/// A name in `provides` or a bound that is an enum or a function (no table row: awaiting the
/// owner's wording).
pub const NOT_A_DEFINITION: &str = "13-not-a-definition";

/// The type names every file knows without an import that are not value types (13 4.3.1):
/// the value types are `units::named_type`'s, and those written in the language
/// `builtins::PRELUDE_NAMES`.
const BUILTIN_TYPES: &[&str] = &["Bool", "Text", "AssemblyMode", "PartKind", "PinKind"];

/// Whether `name` is a built-in type, known without an import.
pub(crate) fn is_builtin_type(name: &str) -> bool {
    BUILTIN_TYPES.contains(&name)
        || builtins::PRELUDE_NAMES.contains(&name)
        || units::named_type(name).is_some()
}

/// Every file's imported names, for the passes after them.
#[derive(Debug, Default)]
pub(crate) struct Imports {
    files: BTreeMap<FileId, BTreeMap<String, Imported>>,
    /// The places a name was reported at, so each is reported once.
    reported: BTreeSet<(FileId, usize)>,
}

/// A name a file imports.
#[derive(Debug, Clone, Copy)]
enum Imported {
    Ok {
        named: Named,
        from: ModuleId,
        at: At,
    },
    /// Its import failed, and said so: a use of it says nothing more.
    Poisoned { at: At },
}

impl Imported {
    fn at(self) -> At {
        match self {
            Imported::Ok { at, .. } | Imported::Poisoned { at } => at,
        }
    }
}

/// What a bare name in a file stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    Def(DefId),
    Enum(EnumId),
    Fn(FnId),
}

/// Resolves every import, and every type name in a definition's head into its `Def`: the
/// names of `provides` (plus `Part` for a part and `Board` for a board, from `Options::lang`)
/// and the bounds of its
/// parameters. Then resolves every other type name written, so a name that is not imported
/// is reported where it is written.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for parsed in &asts.modules {
        imports_of(cx, parsed.file, &parsed.ast);
    }
    let lang = |cx: &Cx, p: Option<&crate::lang::ItemPath>| {
        let p = p?;
        let m = cx.items.module(&p.module)?;
        match cx.items.defined(m, &p.name)? {
            (Named::Def(d), _) => Some(d),
            _ => None,
        }
    };
    let implied = Implied {
        part: lang(cx, cx.options.lang.part.as_ref()),
        board: lang(cx, cx.options.lang.board.as_ref()),
    };
    for (index, def) in cx.def_items.clone().into_iter().enumerate() {
        let Some(r) = def else { continue };
        let Some(d) = asts.definition(r) else {
            continue;
        };
        head(cx, DefId::new(index), asts.file_of(r), d, implied);
    }
    for parsed in &asts.modules {
        for item in &parsed.ast.items {
            let params = match &item.kind {
                ItemKind::Definition(d) => d.params.iter().map(|p| p.name.name.clone()).collect(),
                _ => Vec::new(),
            };
            let mut walk = TypeNames {
                cx,
                file: parsed.file,
                params,
            };
            items::walk_item(&mut walk, item);
        }
    }
}

/// The imports of one file.
fn imports_of(cx: &mut Cx, file: FileId, ast: &netsmith_syntax::ast::File) {
    let here = cx.items.module_of_file(file);
    let mut names: BTreeMap<String, Imported> = BTreeMap::new();
    for item in &ast.items {
        let ItemKind::Import(import) = &item.kind else {
            continue;
        };
        let (Some(first), Some(last)) = (import.module.first(), import.module.last()) else {
            continue;
        };
        let path = ModulePath(import.module.iter().map(|i| i.name.clone()).collect());
        let path_at = At::new(file, first.span.to(last.span));
        let module = cx.items.module(&path);
        // `import src::power`: a whole module, which there is no import of (4.2.1).
        let whole = import.names.iter().find_map(|n| {
            let mut inner = path.clone();
            inner.0.push(n.name.clone());
            let defines = module.is_some_and(|m| cx.items.defined(m, &n.name).is_some());
            (!defines && cx.items.module(&inner).is_some()).then_some((inner, n))
        });
        if let Some((inner, name)) = whole {
            let at = At::new(file, first.span.to(name.span));
            cx.report(Diagnostic::error(
                WHOLE_MODULE,
                at,
                format!(
                    "there is no import of a whole module; name what `{inner}` gives: `import {inner}::{{Name}}`"
                ),
            ));
            for n in &import.names {
                names.entry(n.name.clone()).or_insert(Imported::Poisoned {
                    at: At::new(file, n.span),
                });
            }
            continue;
        }
        if module.is_none() {
            let shown = path.to_string();
            let paths: Vec<String> = cx.items.paths().map(ModulePath::to_string).collect();
            let message = match did_you_mean(&shown, paths.iter().map(String::as_str)) {
                Some(near) => format!("there is no module `{shown}`; did you mean `{near}`?"),
                None => format!("there is no module `{shown}`"),
            };
            cx.report(Diagnostic::error(UNKNOWN_MODULE, path_at, message));
        }
        for name in &import.names {
            let at = At::new(file, name.span);
            if let Some(here) = here
                && let Some((_, defined)) = cx.items.defined(here, &name.name)
            {
                let line = diag::line_of(&cx.sources, defined);
                cx.report(
                    Diagnostic::error(
                        IMPORTED_DEFINED,
                        at,
                        format!(
                            "`{}` is defined in this file (line {line}); it needs no import",
                            name.name
                        ),
                    )
                    .with_related(defined, "defined here"),
                );
                continue;
            }
            if let Some(first) = names.get(&name.name) {
                let first_at = first.at();
                let from = match *first {
                    Imported::Ok { from, .. } => cx.program.module(from).path.to_string(),
                    Imported::Poisoned { .. } => import_path_at(ast, first_at),
                };
                let line = diag::line_of(&cx.sources, first_at);
                cx.report(
                    Diagnostic::error(
                        IMPORTED_TWICE,
                        at,
                        format!(
                            "`{}` is already imported from `{from}` (line {line})",
                            name.name
                        ),
                    )
                    .with_related(first_at, "the first import"),
                );
                continue;
            }
            let entry = match module {
                None => Imported::Poisoned { at },
                Some(m) => match cx.items.defined(m, &name.name) {
                    Some((named, _)) => Imported::Ok { named, from: m, at },
                    None => {
                        let near = did_you_mean(&name.name, cx.items.names(m))
                            .map(|n| format!("; did you mean `{n}`?"))
                            .unwrap_or_default();
                        cx.report(Diagnostic::error(
                            UNKNOWN_NAME,
                            at,
                            format!("`{path}` has no `{}`{near}", name.name),
                        ));
                        Imported::Poisoned { at }
                    }
                },
            };
            names.insert(name.name.clone(), entry);
        }
    }
    cx.imports.files.insert(file, names);
}

/// The module of the import whose name is at `at`, as written.
fn import_path_at(ast: &netsmith_syntax::ast::File, at: At) -> String {
    for item in &ast.items {
        if let ItemKind::Import(i) = &item.kind
            && i.names.iter().any(|n| n.span == at.span)
        {
            return i
                .module
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>()
                .join("::");
        }
    }
    String::new()
}

/// The std generics a definition provides without saying so: `Part` for a part (06 4.1.3),
/// `Board` for a board (06 4.6.5).
#[derive(Debug, Clone, Copy)]
struct Implied {
    part: Option<DefId>,
    board: Option<DefId>,
}

/// A definition's head: its parameters' bounds and what it provides.
fn head(cx: &mut Cx, id: DefId, file: FileId, d: &Definition, implied: Implied) {
    let mut params = Vec::new();
    for p in &d.params {
        let bound = definition(cx, file, &p.bound, "a bound");
        params.push(TypeParam {
            name: p.name.name.clone(),
            bound,
            at: At::new(file, p.name.span),
        });
    }
    let mut provides = Vec::new();
    for name in &d.provides {
        if let Some(g) = definition(cx, file, name, "what a definition provides") {
            provides.push(g);
        }
    }
    let given = match d.kind {
        DefKind::Part => implied.part,
        DefKind::Board => implied.board,
        _ => None,
    };
    if let Some(g) = given
        && g != id
        && !provides.contains(&g)
    {
        provides.push(g);
    }
    let def = &mut cx.program.defs[id.index()];
    def.params = params;
    def.provides = provides;
}

/// A name that must be a definition: a bound, or a name in `provides`.
fn definition(cx: &mut Cx, file: FileId, name: &Ident, what: &str) -> Option<DefId> {
    // The built-in generic (06 4.6.2), known without an import.
    if name.name == "Process"
        && let Some(process) = cx.program.builtins.process
    {
        return Some(process);
    }
    match resolve_name(cx, file, name)? {
        Named::Def(d) => Some(d),
        Named::Enum(_) => {
            report_once(
                cx,
                Diagnostic::error(
                    NOT_A_DEFINITION,
                    At::new(file, name.span),
                    format!("`{}` is an enum; {what} is a generic", name.name),
                ),
            );
            None
        }
        Named::Fn(_) => {
            report_once(
                cx,
                Diagnostic::error(
                    NOT_A_DEFINITION,
                    At::new(file, name.span),
                    format!("`{}` is a function; {what} is a generic", name.name),
                ),
            );
            None
        }
    }
}

fn report_once(cx: &mut Cx, d: Diagnostic) {
    if cx.imports.reported.insert((d.at.file, d.at.span.start)) {
        cx.report(d);
    }
}

/// What `name` stands for in `file`: a name it defines or imports. `None` (with its error
/// reported, once) when it is neither; a built-in is not looked up here.
pub(crate) fn resolve_name(cx: &mut Cx, file: FileId, name: &Ident) -> Option<Named> {
    let module = cx.items.module_of_file(file)?;
    if let Some((named, _)) = cx.items.defined(module, &name.name) {
        return Some(named);
    }
    match cx.imports.files.get(&file).and_then(|f| f.get(&name.name)) {
        Some(Imported::Ok { named, .. }) => return Some(*named),
        Some(Imported::Poisoned { .. }) => return None,
        None => {}
    }
    // A built-in written in the language (P9), known without an import.
    if let Some(named) = builtins::prelude_named(cx, &name.name) {
        return Some(named);
    }
    let at = At::new(file, name.span);
    let homes: Vec<String> = cx
        .items
        .defining(&name.name)
        .map(|(p, _)| format!("`{p}`"))
        .collect();
    let message = if homes.is_empty() {
        let visible = visible_names(cx, module, file);
        let near = did_you_mean(&name.name, visible.iter().map(String::as_str))
            .map(|n| format!("; did you mean `{n}`?"))
            .unwrap_or_default();
        Diagnostic::error(
            UNKNOWN_TYPE,
            at,
            format!("there is no type `{}`{near}", name.name),
        )
    } else {
        Diagnostic::error(
            NOT_IMPORTED,
            at,
            format!(
                "`{}` is not imported; it is in {}",
                name.name,
                homes.join(" and ")
            ),
        )
    };
    report_once(cx, message);
    None
}

/// The names a file can write: those it defines and imports, and the built-in types.
fn visible_names(cx: &Cx, module: ModuleId, file: FileId) -> Vec<String> {
    let mut names: Vec<String> = cx.items.names(module).map(str::to_string).collect();
    if let Some(f) = cx.imports.files.get(&file) {
        names.extend(f.keys().cloned());
    }
    names.extend(BUILTIN_TYPES.iter().map(|s| s.to_string()));
    names.extend(units::NAMED_TYPES.iter().map(|(n, _)| n.to_string()));
    names
}

/// The walk that resolves every type name written in an item.
struct TypeNames<'a> {
    cx: &'a mut Cx,
    file: FileId,
    /// The type parameters of the definition walked.
    params: Vec<String>,
}

impl Visitor for TypeNames<'_> {
    fn type_name(&mut self, name: &Ident) {
        if name.name.is_empty() || self.params.contains(&name.name) || is_builtin_type(&name.name) {
            return;
        }
        // A name no module defines waits for `types.rs`, which knows every value type
        // (`units::named_type`): until then such a name may be a value type.
        if self.cx.items.defining(&name.name).next().is_none() {
            return;
        }
        resolve_name(self.cx, self.file, name);
    }
}
