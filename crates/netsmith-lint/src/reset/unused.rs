//! [`Rule::UnusedDefinition`]: what the project declares and never uses (page 06, "Lint").
//!
//! - **A definition, an enum or a function that no board or system of the files reaches.** A
//!   definition reaches what its members' types, its type parameters' bounds and what it
//!   provides name (from the checked program), and every name its text writes, resolved as
//!   the file resolves it: its own module, or the module an import names. A generic that is
//!   reached reaches every provider of it (13 4.4.1), which no file imports. Judged only when
//!   the whole project is linted, and only in a project with a board: a project of modules
//!   only is a library of them.
//! - **A member with pins that nothing joins:** a member of a module, a board or a system that
//!   has pins (`.vin: Rail`, `.en: Pin`, `.r: Resistor`) and that no join, chain, `unused` or
//!   offer of the program names. A member whose type is a module or a board that joins its own
//!   pins is used by that. A member with no pin (`.env: Environment`) is not judged.
//! - **A value member that nothing states or reads** (`.gain: Ratio`): no path of the program
//!   names it.
//!
//! Members are judged only in the definitions a board of the files reaches, and never one a
//! generic declares for its providers, nor one of a part's `support` section.

use std::collections::{HashMap, HashSet, VecDeque};

use netsmith_semantics::At;
use netsmith_semantics::ids::{DefId, EnumId, FnId, MemberId, ModuleId};
use netsmith_semantics::ir::{DefKind, Origin, Program, Stmt, Ty};
use netsmith_semantics::source::ModulePath;
use netsmith_syntax::ast::ItemKind;

use super::places::Refs;
use super::{Context, written_names};
use crate::{Lint, Rule};

/// A thing that can be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Def(DefId),
    Enum(EnumId),
    Fn(FnId),
}

pub(crate) fn lint(cx: &Context) -> Vec<Lint> {
    let program = &cx.checked.program;
    let linted: HashSet<ModuleId> = cx
        .files
        .iter()
        .filter_map(|f| module_of(program, f.path))
        .collect();
    let in_files = |module: Option<ModuleId>| module.is_some_and(|m| linted.contains(&m));
    let roots: Vec<Node> = program
        .defs
        .iter()
        .enumerate()
        .filter(|(_, d)| matches!(d.kind, DefKind::Board | DefKind::System) && in_files(d.module))
        .map(|(i, _)| Node::Def(DefId::new(i)))
        .collect();
    if roots.is_empty() {
        return Vec::new();
    }
    let reached = reach(cx, roots);

    let mut out = Vec::new();
    if cx.project.whole {
        for (i, d) in program.defs.iter().enumerate() {
            if in_files(d.module) && !reached.contains(&Node::Def(DefId::new(i))) {
                out.push(never_used(cx, kind_word(d.kind), &d.name, d.at));
            }
        }
        for (i, e) in program.enums.iter().enumerate() {
            if in_files(e.module) && !reached.contains(&Node::Enum(EnumId::new(i))) {
                out.push(never_used(cx, "enum", &e.name, e.at));
            }
        }
        for (i, f) in program.fns.iter().enumerate() {
            if in_files(Some(f.module)) && !reached.contains(&Node::Fn(FnId::new(i))) {
                out.push(never_used(cx, "function", &f.name, f.at));
            }
        }
    }
    out.extend(members(cx, &reached, &in_files));
    out
}

fn never_used(cx: &Context, kind: &str, name: &str, at: At) -> Lint {
    cx.lint(
        Rule::UnusedDefinition,
        at,
        format!("the {kind} `{name}` is never used: no board of the project reaches it; use it, or delete it"),
    )
}

/// The word for a kind of definition in a message.
fn kind_word(kind: DefKind) -> &'static str {
    match kind {
        DefKind::Part => "part",
        DefKind::Interface => "interface",
        DefKind::Generic => "generic",
        DefKind::Module => "module",
        DefKind::Board => "board",
        DefKind::System => "system",
    }
}

fn module_of(program: &Program, path: &ModulePath) -> Option<ModuleId> {
    program
        .modules
        .iter()
        .position(|m| &m.path == path)
        .map(ModuleId::new)
}

/// What a module holds named `name`.
fn named(program: &Program, module: ModuleId, name: &str) -> Vec<Node> {
    let m = program.module(module);
    let defs = m.defs.iter().filter(|&&d| program.def(d).name == name);
    let enums = m.enums.iter().filter(|&&e| program.enum_(e).name == name);
    let fns = m.fns.iter().filter(|&&f| program.function(f).name == name);
    defs.map(|&d| Node::Def(d))
        .chain(enums.map(|&e| Node::Enum(e)))
        .chain(fns.map(|&f| Node::Fn(f)))
        .collect()
}

/// Everything the roots reach.
fn reach(cx: &Context, roots: Vec<Node>) -> HashSet<Node> {
    let program = &cx.checked.program;
    // What each item of a linted file writes, resolved.
    let mut edges: HashMap<Node, Vec<Node>> = HashMap::new();
    for file in &cx.files {
        let Some(own) = module_of(program, file.path) else {
            continue;
        };
        let mut imported: HashMap<&str, ModuleId> = HashMap::new();
        let mut items = Vec::new();
        for item in &file.ast.items {
            let name = match &item.kind {
                ItemKind::Import(i) => {
                    let path = ModulePath(i.module.iter().map(|n| n.name.clone()).collect());
                    if let Some(m) = module_of(program, &path) {
                        for n in &i.names {
                            imported.insert(n.name.as_str(), m);
                        }
                    }
                    continue;
                }
                ItemKind::Definition(d) => &d.name.name,
                ItemKind::Enum(e) => &e.name.name,
                ItemKind::Fn(f) => &f.name.name,
                ItemKind::Error => continue,
            };
            if let Some(&node) = named(program, own, name).first() {
                items.push((item.span, node));
            }
        }
        for (name, span) in written_names(file) {
            let Some(&(_, from)) = items
                .iter()
                .find(|(s, _)| s.start <= span.start && span.start < s.end)
            else {
                continue;
            };
            let module = imported.get(name.as_str()).copied().unwrap_or(own);
            edges
                .entry(from)
                .or_default()
                .extend(named(program, module, &name));
        }
    }
    let mut reached = HashSet::new();
    let mut queue: VecDeque<Node> = roots.into();
    while let Some(node) = queue.pop_front() {
        if !reached.insert(node) {
            continue;
        }
        queue.extend(edges.get(&node).into_iter().flatten().copied());
        if let Node::Def(id) = node {
            let d = program.def(id);
            for m in &d.members {
                ty_nodes(&m.ty, &mut queue);
            }
            queue.extend(d.params.iter().filter_map(|p| p.bound).map(Node::Def));
            queue.extend(d.provides.iter().copied().map(Node::Def));
            if d.kind == DefKind::Generic {
                queue.extend(program.providers.of(id).iter().copied().map(Node::Def));
            }
        }
    }
    reached
}

/// The definitions and enums a type names.
fn ty_nodes(ty: &Ty, out: &mut VecDeque<Node>) {
    match ty {
        Ty::Enum(e) | Ty::EnumSet(e) => out.push_back(Node::Enum(*e)),
        Ty::PartPin(d) => out.push_back(Node::Def(*d)),
        Ty::Inst { def, args } => {
            out.push_back(Node::Def(*def));
            args.iter().for_each(|a| ty_nodes(a, out));
        }
        Ty::Group { elem, .. } | Ty::Set(elem) | Ty::Optional(elem) => ty_nodes(elem, out),
        Ty::Curve { y, .. } => ty_nodes(y, out),
        _ => {}
    }
}

fn members(
    cx: &Context,
    reached: &HashSet<Node>,
    in_files: &dyn Fn(Option<ModuleId>) -> bool,
) -> Vec<Lint> {
    let program = &cx.checked.program;
    let refs = Refs::of(program);
    // The members that stand for a generic's: a provider's contract, not its choice.
    let inherited: HashSet<(DefId, MemberId)> = program
        .defs
        .iter()
        .enumerate()
        .flat_map(|(i, d)| d.inherited.values().map(move |&m| (DefId::new(i), m)))
        .collect();
    let mut pins = Pins::default();
    let mut out = Vec::new();
    for (i, d) in program.defs.iter().enumerate() {
        let id = DefId::new(i);
        if !matches!(d.kind, DefKind::Module | DefKind::Board | DefKind::System)
            || !in_files(d.module)
            || !reached.contains(&Node::Def(id))
        {
            continue;
        }
        for (j, m) in d.members.iter().enumerate() {
            let mid = MemberId::new(j);
            let Origin::Declared(at) = m.origin else {
                continue;
            };
            if m.support || inherited.contains(&(id, mid)) {
                continue;
            }
            if m.ty.holds_values() {
                if !refs.read.contains(&(id, mid)) {
                    out.push(cx.lint(
                        Rule::UnusedDefinition,
                        at,
                        format!("`.{}` is declared and never used: no statement states or reads it; state it, read it, or delete it", m.name),
                    ));
                }
            } else if pins.of_ty(program, &m.ty)
                && !refs.joined.contains(&(id, mid))
                && !joins_itself(program, &m.ty)
            {
                out.push(cx.lint(
                    Rule::UnusedDefinition,
                    at,
                    format!(
                        "`.{}` is declared and never joined: no join, chain or `unused` names it; join it, or delete it",
                        m.name
                    ),
                ));
            }
        }
    }
    out
}

/// Whether a type is a module, a board or a system that joins something itself: its pins
/// are on its own nets, as an instance it is used.
fn joins_itself(program: &Program, ty: &Ty) -> bool {
    fn any_join(list: &[Stmt]) -> bool {
        list.iter().any(|s| match s {
            Stmt::Join(_) | Stmt::Chain(_) => true,
            Stmt::Decl { block, .. } => any_join(block),
            Stmt::If {
                then, otherwise, ..
            } => any_join(then) || any_join(otherwise),
            Stmt::Match { arms, .. } => arms.iter().any(|(_, b)| any_join(b)),
            Stmt::For { body, .. } => any_join(body),
            _ => false,
        })
    }
    match ty {
        Ty::Inst { def, .. } => {
            let d = program.def(*def);
            matches!(d.kind, DefKind::Module | DefKind::Board | DefKind::System)
                && any_join(&d.body)
        }
        Ty::Group { elem, .. } | Ty::Optional(elem) => joins_itself(program, elem),
        _ => false,
    }
}

/// Which definitions have pins, at any depth.
#[derive(Default)]
struct Pins {
    known: HashMap<DefId, bool>,
}

impl Pins {
    fn of_ty(&mut self, program: &Program, ty: &Ty) -> bool {
        match ty {
            Ty::Pin | Ty::PartPin(_) => true,
            Ty::Inst { def, .. } => self.of_def(program, *def),
            Ty::Group { elem, .. } | Ty::Optional(elem) => self.of_ty(program, elem),
            _ => false,
        }
    }

    fn of_def(&mut self, program: &Program, id: DefId) -> bool {
        if let Some(&known) = self.known.get(&id) {
            return known;
        }
        // A definition that holds itself has its error already; say no while it is walked.
        self.known.insert(id, false);
        let d = program.def(id);
        let mut has = false;
        for m in &d.members {
            let ty = match &m.ty {
                Ty::Param(p) => match d.params.get(p.index()).and_then(|p| p.bound) {
                    Some(bound) => Ty::Inst {
                        def: bound,
                        args: Vec::new(),
                    },
                    None => continue,
                },
                t => t.clone(),
            };
            if self.of_ty(program, &ty) {
                has = true;
                break;
            }
        }
        self.known.insert(id, has);
        has
    }
}
