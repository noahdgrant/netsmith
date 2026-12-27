//! What each kind of definition may hold (page 06, 4.1–4.3 and 4.6–4.7), and the support
//! section.
//!
//! - A board is used only in a system (4.6.3).
//! - A part holds no parts and no modules outside its `support` section (4.1.2); an
//!   interface holds none at all (4.2.1). A generic of values only (no pins anywhere in it,
//!   06 4.2.3) is no circuit, and either may hold one.
//! - A generic holds pins, values, interfaces and relations (4.3.1), and part members: a
//!   member of a generic that parts provide, when its own providers are parts, which each of
//!   them fills in its support section (`provides.rs`). It holds no part, no module and no
//!   member of a generic that modules provide.
//! - A generic has no pin table and no order codes (4.3.1).
//! - Only a part has a `support` section (4.1.2).
//! - A system holds boards (4.7.1), and a board has one process (4.6.1).
//! - An area on a net (`Plane`, `Pour`, P9 4.8) is the board's copper, which no part backs: a
//!   module or a board states one, and a part, an interface, a generic and a system do not
//!   (12 4.2 rule 6).
//!
//! Awaiting the owner's wording (open question 22): an interface or a generic holding a part,
//! a generic with a pin table or order codes, a support section outside a part, a system holding what
//! is not a board, and two processes on one board.

use std::collections::BTreeSet;

use netsmith_syntax::Span;
use netsmith_syntax::ast::{self, Block, ElseBranch, StmtKind};

use crate::body::{self, Lower};
use crate::check::{Asts, Cx};
use crate::diag::{self, Diagnostic};
use crate::display;
use crate::ids::DefId;
use crate::ir::{DefKind, Origin, Program, Stmt, Ty};
use crate::provides;
use crate::source::{At, FileId};

/// A board used in a board or a module.
pub const BOARD_IN_BOARD: &str = "06-board-in-board";
/// A part with a part or a module outside `support`.
pub const PART_HOLDS_PART: &str = "06-part-holds-part";
/// An interface with a part or a module (awaiting the owner's wording).
pub const INTERFACE_HOLDS_PART: &str = "06-interface-holds-part";
/// A generic with a part, a module, a member of a generic that modules provide, or a part
/// member while a module provides it (awaiting the owner's wording).
pub const GENERIC_HOLDS_PART: &str = "06-generic-holds-part";
/// A generic with a pin table or order codes (awaiting the owner's wording).
pub const GENERIC_TABLE: &str = "06-generic-table";
/// A `support` section outside a part (awaiting the owner's wording).
pub const SUPPORT_OUTSIDE_PART: &str = "06-support-outside-part";
/// A system with a member that is not a board (awaiting the owner's wording).
pub const SYSTEM_HOLDS: &str = "06-system-holds";
/// A `support` section inside a block, an `if` or a `match` (awaiting the owner's wording).
pub const SUPPORT_NOT_AT_TOP: &str = "06-support-not-at-top";
/// Two processes on one board (awaiting the owner's wording).
pub const TWO_PROCESSES: &str = "06-two-processes";
/// An area on a net (`Plane`, `Pour`) declared outside a module or a board (12 4.2 rule 6).
pub const AREA_OUTSIDE_CIRCUIT: &str = "12-area-outside-circuit";

/// `support { }` at the top of a definition's body: its statements into `Def::support`. Only
/// a part has one.
pub(crate) fn lower_support(lw: &mut Lower<'_>, stmt: &ast::Support) {
    let Some(def) = lw.def else {
        return;
    };
    let kind = lw.cx.program.def(def).kind;
    if kind != DefKind::Part {
        let at = At::new(lw.file, keyword(lw.cx, lw.file, stmt.span, "support"));
        lw.cx.report(Diagnostic::error(
            SUPPORT_OUTSIDE_PART,
            at,
            format!(
                "only a part has a support section, and this is {}: declare its parts beside its other members",
                display::kind_words(kind)
            ),
        ));
    }
    let mut stmts = Vec::new();
    body::lower_block(lw, &stmt.body, &mut stmts);
    lw.cx.program.defs[def.index()]
        .support
        .get_or_insert_with(Vec::new)
        .extend(stmts);
}

/// `support { }` anywhere but the top of a body: refused, and its statements lowered where
/// they are written, so that they keep their block and their conditions.
pub(crate) fn lower_nested_support(lw: &mut Lower<'_>, stmt: &ast::Support, out: &mut Vec<Stmt>) {
    let at = At::new(lw.file, keyword(lw.cx, lw.file, stmt.span, "support"));
    lw.cx.report(Diagnostic::error(
        SUPPORT_NOT_AT_TOP,
        at,
        "a support section is written at the top of its part's body, outside every block, `if` and `match`: move it there",
    ));
    body::lower_block(lw, &stmt.body, out);
}

/// The definition a member of type `ty` is (through a group): `None` for a value, a pin or a
/// type parameter.
pub(crate) fn head(ty: &Ty) -> Option<DefId> {
    match ty {
        Ty::Inst { def, .. } => Some(*def),
        Ty::Group { elem, .. } | Ty::Optional(elem) => head(elem),
        _ => None,
    }
}

/// Whether a definition has a pin anywhere in it: its own, or one of a member's. A generic
/// with none is a set of values only (06 4.2.3).
pub(crate) fn has_pins(program: &Program, def: DefId) -> bool {
    fn go(program: &Program, def: DefId, seen: &mut BTreeSet<DefId>) -> bool {
        if !seen.insert(def) {
            return false;
        }
        program.def(def).members.iter().any(|m| {
            if m.origin == Origin::BuiltIn {
                return false;
            }
            if m.ty.holds_pins() {
                return true;
            }
            match head(&m.ty) {
                Some(h) => match program.def(h).kind {
                    DefKind::Part | DefKind::Module | DefKind::Board | DefKind::System => true,
                    DefKind::Interface | DefKind::Generic => go(program, h, seen),
                },
                None => false,
            }
        })
    }
    go(program, def, &mut BTreeSet::new())
}

/// Whether a member of the definition `h` is a circuit: a part, a module, or a generic with
/// pins (whose providers are parts or modules).
pub(crate) fn is_circuit(program: &Program, h: DefId) -> bool {
    match program.def(h).kind {
        DefKind::Part | DefKind::Module | DefKind::System => true,
        DefKind::Generic => has_pins(program, h),
        DefKind::Interface | DefKind::Board => false,
    }
}

/// Calls `f` on every statement of `block` and of the `if`, `match` and `support` bodies in
/// it: the statements of the definition's own scope (a declaration's block, a `for` and a
/// `case` are not walked).
pub(crate) fn each_stmt<'a>(block: &'a Block, f: &mut impl FnMut(&'a ast::Stmt)) {
    for s in &block.stmts {
        f(s);
        match &s.kind {
            StmtKind::If(i) => each_if(i, f),
            StmtKind::Match(m) => {
                for arm in &m.arms {
                    each_stmt(&arm.block, f);
                }
            }
            StmtKind::Support(sup) => each_stmt(&sup.body, f),
            _ => {}
        }
    }
}

fn each_if<'a>(i: &'a ast::IfStmt, f: &mut impl FnMut(&'a ast::Stmt)) {
    each_stmt(&i.then_block, f);
    match &i.else_branch {
        Some(ElseBranch::Block(b)) => each_stmt(b, f),
        Some(ElseBranch::If(next)) => each_if(next, f),
        None => {}
    }
}

/// Checks what every definition holds against its kind.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for i in 0..cx.program.defs.len() {
        let def = DefId::new(i);
        let Some(item) = cx.def_item(def) else {
            continue;
        };
        members(cx, def);
        if cx.program.def(def).kind == DefKind::Generic
            && let Some(d) = asts.definition(item)
        {
            let file = asts.file_of(item);
            let name = d.name.name.clone();
            let mut found = Vec::new();
            each_stmt(&d.body, &mut |s| match &s.kind {
                StmtKind::Pins(t) => found.push((t.span, true)),
                StmtKind::Order(o) => found.push((o.span, false)),
                _ => {}
            });
            for (span, pins) in found {
                let message = if pins {
                    format!(
                        "a generic has no pin table: {name} declares its pins as members (`.sw: Pin output`), and each provider's table gives them"
                    )
                } else {
                    format!(
                        "a generic has no order codes: {name} is not bought, and each provider is sold by its own"
                    )
                };
                let word = if pins { "pins" } else { "order" };
                let at = At::new(file, keyword(cx, file, span, word));
                cx.report(Diagnostic::error(GENERIC_TABLE, at, message));
            }
        }
    }
}

/// The span of the keyword `word` at the start of `span`, or `span` when it is not there.
fn keyword(cx: &Cx, file: FileId, span: Span, word: &str) -> Span {
    let text = cx.sources.text(file);
    if text.get(span.start..).is_some_and(|t| t.starts_with(word)) {
        Span::new(span.start, span.start + word.len())
    } else {
        span
    }
}

/// The rules on one definition's own members.
fn members(cx: &mut Cx, def: DefId) {
    let program = &cx.program;
    let d = program.def(def);
    let kind = d.kind;
    let mut found = Vec::new();
    let mut process: Option<(String, At)> = None;
    for m in &d.members {
        let at = match m.origin {
            Origin::Declared(at) | Origin::Offer(at) => at,
            _ => continue,
        };
        let Some(h) = head(&m.ty) else {
            continue;
        };
        let hd = program.def(h);
        let named = hd.name.clone();
        if crate::builtins::area_of(program, h).is_some()
            && !matches!(kind, DefKind::Module | DefKind::Board)
        {
            found.push(Diagnostic::error(
                AREA_OUTSIDE_CIRCUIT,
                at,
                format!(
                    "an area is copper of the board, which no part backs: state `.{}` in a module or a board",
                    m.name
                ),
            ));
            continue;
        }
        if hd.kind == DefKind::Board && kind != DefKind::System {
            found.push(Diagnostic::error(
                BOARD_IN_BOARD,
                at,
                format!("`{named}` is a board: a board is used only in a system"),
            ));
            continue;
        }
        match kind {
            DefKind::Part if !m.support && is_circuit(program, h) => {
                found.push(Diagnostic::error(
                    PART_HOLDS_PART,
                    at,
                    "a part holds no parts; put the datasheet's application circuit in its support section, or make this a module",
                ));
            }
            DefKind::Interface if is_circuit(program, h) => {
                found.push(Diagnostic::error(
                    INTERFACE_HOLDS_PART,
                    at,
                    format!(
                        "an interface holds no parts or modules, and `.{}` is {} ({}); make this a module",
                        m.name,
                        display::with_article(&named),
                        hd.kind.word()
                    ),
                ));
            }
            DefKind::Generic if is_circuit(program, h) => {
                if let Some(d) = generic_part_member(program, def, m, h, at) {
                    found.push(d);
                }
            }
            DefKind::System if hd.kind != DefKind::Board && is_circuit(program, h) => {
                found.push(Diagnostic::error(
                    SYSTEM_HOLDS,
                    at,
                    format!(
                        "a system holds boards, and `.{}` is {} ({}); put it on a board",
                        m.name,
                        display::with_article(&named),
                        hd.kind.word()
                    ),
                ));
            }
            DefKind::Board if !matches!(m.ty, Ty::Group { .. }) && is_process(program, h) => {
                match &process {
                    Some((first, first_at)) => {
                        let line = diag::line_of(&cx.sources, *first_at);
                        found.push(
                            Diagnostic::error(
                                TWO_PROCESSES,
                                at,
                                format!(
                                    "a board has one process, and `.{first}` (line {line}) is one already; `.{}` is another",
                                    m.name
                                ),
                            )
                            .with_related(*first_at, "the first process"),
                        );
                    }
                    None => process = Some((m.name.clone(), at)),
                }
            }
            _ => {}
        }
    }
    for d in found {
        cx.report(d);
    }
}

/// Whether the member `m` of the generic `g` is a part member (06 4.3.1): its type is a
/// generic with pins, which its providers fill in their support sections.
pub fn is_part_member(program: &Program, g: DefId, m: &crate::ir::Member) -> bool {
    program.def(g).kind == DefKind::Generic
        && m.origin != Origin::BuiltIn
        && head(&m.ty)
            .is_some_and(|h| program.def(h).kind == DefKind::Generic && has_pins(program, h))
}

/// The definitions that provide `g` and are not generics, as the provider index will list
/// them (it is built after this pass).
fn providers_of(program: &Program, g: DefId) -> impl Iterator<Item = DefId> + '_ {
    (0..program.defs.len()).map(DefId::new).filter(move |&a| {
        let d = program.def(a);
        d.module.is_some() && d.kind != DefKind::Generic && provides::provides(program, a, g)
    })
}

/// A circuit member `m` of type `h` in the generic `def`: allowed when it is a part member
/// (06 4.3.1), a generic that parts provide held by a generic that parts provide; else the
/// error.
fn generic_part_member(
    program: &Program,
    def: DefId,
    m: &crate::ir::Member,
    h: DefId,
    at: At,
) -> Option<Diagnostic> {
    let hd = program.def(h);
    if hd.kind != DefKind::Generic {
        return Some(Diagnostic::error(
            GENERIC_HOLDS_PART,
            at,
            format!(
                "a generic holds pins, values, interfaces and relations, and `.{}` is {} ({}); each provider holds its own circuit",
                m.name,
                display::with_article(&hd.name),
                hd.kind.word()
            ),
        ));
    }
    if let Some(other) = providers_of(program, h).find(|&p| program.def(p).kind != DefKind::Part) {
        return Some(Diagnostic::error(
            GENERIC_HOLDS_PART,
            at,
            format!(
                "`.{}` is {}, which {} ({}) provides; a generic holds a member of a generic that parts provide, and each provider holds its own circuit",
                m.name,
                display::with_article(&hd.name),
                program.def(other).name,
                display::kind_words(program.def(other).kind)
            ),
        ));
    }
    let gd = program.def(def);
    if let Some(other) = providers_of(program, def).find(|&p| program.def(p).kind != DefKind::Part)
    {
        return Some(Diagnostic::error(
            GENERIC_HOLDS_PART,
            at,
            format!(
                "`.{}` is a part each provider of {} fills in its support section, and {} provides {} as {}; only parts provide a generic with a part member",
                m.name,
                gd.name,
                program.def(other).name,
                gd.name,
                display::kind_words(program.def(other).kind)
            ),
        ));
    }
    None
}

/// Whether a member of the definition `h` is a process: `Process`, or what provides it.
fn is_process(program: &Program, h: DefId) -> bool {
    program
        .builtins
        .process
        .is_some_and(|p| h == p || provides::provides(program, h, p))
}
