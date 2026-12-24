//! The pass driver: parse every file, then run the passes in order.
//!
//! A pass reads the syntax trees ([`Asts`], which no pass changes) and writes the program and
//! the diagnostics ([`Cx`]). The order:
//!
//! 1. `builtins::install`: the built-in enums and `Pin`.
//! 2. `manifest::run`, `project::run`: the manifest; file names.
//! 3. `items::run`: every definition, enum and function, with its [`AstRef`]; unique names.
//!    The built-ins written in the language (`builtins::PRELUDE`) are a module of their own,
//!    the last, and `builtins::find_prelude` records them.
//! 4. `imports::run`: imports, and every type name in a definition's head (`provides`, with
//!    `Part` for every part from `Options::lang`, and the bounds of its parameters) into its
//!    `Def`.
//! 5. `naming::run`; `lang::run`, which records `Part` and `Mating` in `Program::builtins`.
//! 6. `enums::run`, `members::run` (every definition's member table), `chains::declare_inline`
//!    (the members of groups written in chains), `functions::run`.
//! 7. `body::run`: every body, each statement by its area's `lower_*` function; then
//!    `pins::run`, the rules on a part's tables that need its whole body and every join.
//! 8. `catalog::run`: catalog declarations and CSV headers.
//! 9. The passes over the program: `kinds`, `provides`, `cycles`, `system`, `reach`, `nets`,
//!    `offers`, `optional`, `conditions`, `defaults`, `checks`, `cases`.

use std::collections::BTreeSet;

use netsmith_syntax::Span;
use netsmith_syntax::ast::{
    self, Block, Definition, DefinitionKind, FragmentEntry, Ident, Item, ItemKind,
};

use crate::diag::{self, Diagnostic};
use crate::ids::{DefId, EnumId, FnId};
use crate::ir::Program;
use crate::source::{At, CatalogOrigin, FileId, ModulePath, SourceSet, Sources};
use crate::{
    Checked, Options, body, builtins, cases, catalog, chains, checks, conditions, cycles, defaults,
    enums, functions, imports, items, kinds, lang, manifest, members, naming, nets, offers,
    optional, pins, project, provides, reach, system,
};

/// The module path of a fragment's file.
pub(crate) const FRAGMENT_MODULE: &str = "example";
/// The name of the module a fragment's statements become the body of.
pub(crate) const FRAGMENT_DEF: &str = "Example";

/// A parsed module.
#[derive(Debug)]
pub(crate) struct Parsed {
    pub path: ModulePath,
    pub file: FileId,
    pub ast: ast::File,
}

/// A catalog file.
#[derive(Debug)]
pub(crate) struct CatalogSource {
    pub file: FileId,
    pub family: String,
    pub origin: CatalogOrigin,
}

/// What the passes read and never change: the parsed modules, and the files of the catalogs
/// and the manifest (their text is in `Cx::sources`).
#[derive(Debug)]
pub(crate) struct Asts {
    pub modules: Vec<Parsed>,
    pub catalogs: Vec<CatalogSource>,
    pub manifest: Option<FileId>,
}

/// An item of a parsed module: `Asts::modules[module].ast.items[item]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AstRef {
    pub module: usize,
    pub item: usize,
}

impl Asts {
    pub fn item(&self, r: AstRef) -> &Item {
        &self.modules[r.module].ast.items[r.item]
    }

    /// The definition an [`AstRef`] names, when it is one.
    pub fn definition(&self, r: AstRef) -> Option<&Definition> {
        match &self.item(r).kind {
            ItemKind::Definition(d) => Some(d),
            _ => None,
        }
    }

    pub fn file_of(&self, r: AstRef) -> FileId {
        self.modules[r.module].file
    }
}

/// What the passes build.
#[derive(Debug)]
pub(crate) struct Cx {
    pub options: Options,
    pub sources: Sources,
    pub program: Program,
    pub diags: Vec<Diagnostic>,
    /// The item of each definition, by [`DefId`]; `None` for a built-in. `items::run` fills
    /// it with `program.defs`.
    pub def_items: Vec<Option<AstRef>>,
    /// The item of each enum, by [`EnumId`]; `None` for a built-in.
    pub enum_items: Vec<Option<AstRef>>,
    /// The item of each function, by [`FnId`].
    pub fn_items: Vec<AstRef>,
    pub items: items::Items,
    pub imports: imports::Imports,
    /// The member each declaration declared, by the place of its name (`members.rs`).
    pub members: members::Decls,
    pub manifest: manifest::Manifest,
    /// The parts already reported as in no chain (`10-chain-start`), so each is reported once
    /// however many questions ask about it.
    pub chainless: BTreeSet<DefId>,
}

impl Cx {
    pub fn report(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    /// The item of a definition.
    pub fn def_item(&self, def: DefId) -> Option<AstRef> {
        self.def_items.get(def.index()).copied().flatten()
    }

    pub fn enum_item(&self, e: EnumId) -> Option<AstRef> {
        self.enum_items.get(e.index()).copied().flatten()
    }

    pub fn fn_item(&self, f: FnId) -> Option<AstRef> {
        self.fn_items.get(f.index()).copied()
    }
}

/// Checks `set`, and the fragment `fragment` beside it as the module `example`.
pub(crate) fn run(set: &SourceSet, fragment: Option<&str>, options: &Options) -> Checked {
    let mut sources = Sources::new();
    let mut diags = Vec::new();
    let mut modules = Vec::new();
    for (path, f) in &set.modules {
        let file = sources.add(&f.name, &f.text);
        let (tree, errors) = netsmith_syntax::parse_file(&f.text);
        diags.extend(syntax_errors(file, errors));
        modules.push(Parsed {
            path: path.clone(),
            file,
            ast: tree,
        });
    }
    if let Some(src) = fragment {
        let file = sources.add("<fragment>", src);
        let (tree, errors) = parse_fragment_as_file(src);
        diags.extend(syntax_errors(file, errors));
        modules.push(Parsed {
            path: ModulePath::parse(FRAGMENT_MODULE),
            file,
            ast: tree,
        });
    }
    // The built-ins written in the language: the last module, so a project's ids are as
    // they were before it.
    let file = sources.add(builtins::PRELUDE_FILE, builtins::PRELUDE);
    let (tree, errors) = netsmith_syntax::parse_file(builtins::PRELUDE);
    diags.extend(syntax_errors(file, errors));
    modules.push(Parsed {
        path: builtins::prelude_path(),
        file,
        ast: tree,
    });
    let catalogs = set
        .catalogs
        .iter()
        .map(|c| CatalogSource {
            file: sources.add(&c.name, &c.text),
            family: c.family.clone(),
            origin: c.origin,
        })
        .collect();
    let manifest = set.manifest.as_ref().map(|m| sources.add(&m.name, &m.text));
    let asts = Asts {
        modules,
        catalogs,
        manifest,
    };
    let mut cx = Cx {
        options: options.clone(),
        sources,
        program: Program::default(),
        diags,
        def_items: Vec::new(),
        enum_items: Vec::new(),
        fn_items: Vec::new(),
        items: items::Items::default(),
        imports: imports::Imports::default(),
        members: members::Decls::default(),
        manifest: manifest::Manifest::default(),
        chainless: BTreeSet::new(),
    };
    passes(&asts, &mut cx);
    let mut diagnostics = cx.diags;
    diag::sort(&mut diagnostics);
    Checked {
        program: cx.program,
        diagnostics,
        sources: cx.sources,
    }
}

fn passes(asts: &Asts, cx: &mut Cx) {
    builtins::install(cx);
    manifest::run(asts, cx);
    project::run(asts, cx);
    items::run(asts, cx);
    builtins::find_prelude(cx);
    imports::run(asts, cx);
    naming::run(asts, cx);
    lang::run(cx);
    enums::run(asts, cx);
    members::run(asts, cx);
    chains::declare_inline(asts, cx);
    functions::run(asts, cx);
    body::run(asts, cx);
    pins::run(cx);
    catalog::run(asts, cx);
    kinds::run(asts, cx);
    provides::run(asts, cx);
    cycles::run(cx);
    system::run(cx);
    reach::run(cx);
    nets::run(cx);
    offers::run(cx);
    optional::run(cx);
    conditions::run(cx);
    defaults::run(cx);
    checks::run(cx);
    cases::run(cx);
}

fn syntax_errors(
    file: FileId,
    errors: Vec<netsmith_syntax::Diagnostic>,
) -> impl Iterator<Item = Diagnostic> {
    errors
        .into_iter()
        .map(move |e| Diagnostic::error(diag::SYNTAX, At::new(file, e.span), e.message))
}

/// A fragment as a file: its items, then a `module Example` whose body is its statements, in
/// order (when it has any).
fn parse_fragment_as_file(src: &str) -> (ast::File, Vec<netsmith_syntax::Diagnostic>) {
    let (frag, errors) = netsmith_syntax::parse_fragment(src);
    let mut items = Vec::new();
    let mut stmts = Vec::new();
    for entry in frag.entries {
        match entry {
            FragmentEntry::Item(i) => items.push(i),
            FragmentEntry::Stmt(s) => stmts.push(s),
        }
    }
    if let (Some(first), Some(last)) = (stmts.first(), stmts.last()) {
        let span = first.span.to(last.span);
        let name = Ident {
            name: FRAGMENT_DEF.to_string(),
            span: Span::at(span.start),
            quoted: false,
        };
        items.push(Item {
            doc: None,
            kind: ItemKind::Definition(Definition {
                kind: DefinitionKind::Module,
                kind_span: Span::at(span.start),
                name,
                params: Vec::new(),
                provides: Vec::new(),
                body: Block { stmts, span },
                span,
            }),
            span,
        });
    }
    let file = ast::File {
        doc: frag.doc,
        items,
        comments: frag.comments,
        span: frag.span,
    };
    (file, errors)
}
