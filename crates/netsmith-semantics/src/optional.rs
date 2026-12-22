//! A pass over the program: `optional` (page 04, 4.5): `optional` on a pin or a part, a
//! member read bare, `given` and `else` on a member that is not optional.
//!
//! - **Where `optional` goes.** On a value; and on a pin (or a group of pins) of a generic or
//!   an interface, which a provider or an end may lack (04 4.5.2).
//! - **A bare read.** Every relation that reads an `optional` member says what happens when
//!   it is not given: inside `if given(.x) { ... }` (or the `else` arm of `if not
//!   given(.x)`), on the left of `.x else b`, or in a check. The same holds inside an
//!   expression: `if given(.x) then .x else ...`, and an aggregate's filter. Only members
//!   declared `optional` count; a question's answer that may be not given is read bare
//!   (open question 7). A narrowing, a default or an equation whose target is `optional`
//!   may read an `optional` value bare: the target is then not given (open question 6).
//! - **`given` and `else`.** `given(.x)`, and `.x else b` with a member on the left, need an
//!   `.x` that may be not given: one declared `optional` (or reached through one), or a
//!   question's answer.

use crate::check::Cx;
use crate::conditions::{children, place_children};
use crate::diag::Diagnostic;
use crate::ids::{BinderId, DefId, EnumId, MemberId};
use crate::ir::{
    BinOp, Def, DefKind, Origin, Place, Program, RelOp, Step, Stmt, TExpr, TExprKind,
    TemplatePiece, Ty,
};
use crate::source::At;

/// `.en: Pin optional` in a part or a module.
pub const NOT_A_VALUE: &str = "04-optional-not-value";
/// `.dcr <= .max_dcr` with `.max_dcr` optional.
pub const READ_BARE: &str = "04-optional-read-bare";
/// `given(.dcr)` with `.dcr` not optional.
pub const NOT_OPTIONAL: &str = "04-not-optional";

/// Checks every read of an optional member.
pub(crate) fn run(cx: &mut Cx) {
    let mut found: Vec<Found> = Vec::new();
    for def in &cx.program.defs {
        if def.module.is_none() {
            continue;
        }
        placement(def, &mut found);
        let mut walk = Walk {
            program: &cx.program,
            def,
            found: &mut found,
        };
        walk.stmts(&def.body, &[]);
        if let Some(s) = &def.support {
            walk.stmts(s, &[]);
        }
        for case in &def.cases {
            walk.stmts(&case.body, &[]);
        }
    }
    for f in found {
        let d = match f {
            Found::NotValue(at) => Diagnostic::error(
                NOT_A_VALUE,
                at,
                "only a value may be optional; a pin that may float says so in its pin table",
            ),
            Found::Bare(at, cut, total) => {
                let x = path_text(cx.sources.snippet(at), cut, total);
                Diagnostic::error(
                    READ_BARE,
                    at,
                    format!(
                        "this reads {x}, which is optional: say what happens when it is not given (`if given({x}) {{ ... }}`, `{x} else ...`, or a check)"
                    ),
                )
            }
            Found::NotOptional(at) => {
                let x = cx.sources.snippet(at).trim().to_string();
                Diagnostic::error(
                    NOT_OPTIONAL,
                    at,
                    format!(
                        "{x} is not optional, so it is always given once stated; declare it `optional` if a datasheet may leave it out"
                    ),
                )
            }
        };
        cx.report(d);
    }
}

enum Found {
    /// `optional` on what is not a value, at the member's name.
    NotValue(At),
    /// A bare read of the place at `At`, whose optional member is its member or field step
    /// `cut` (counted from 0) of `total`.
    Bare(At, usize, usize),
    NotOptional(At),
}

/// `optional` on a pin or a part (04 4.5.2): only a value, or a pin of a generic or an
/// interface.
fn placement(def: &Def, found: &mut Vec<Found>) {
    let pins_may = matches!(def.kind, DefKind::Generic | DefKind::Interface);
    for m in &def.members {
        let (Origin::Declared(at) | Origin::Offer(at)) = m.origin else {
            continue;
        };
        if !m.optional || is_value(&m.ty) || (pins_may && is_pin(&m.ty)) {
            continue;
        }
        found.push(Found::NotValue(at));
    }
}

fn is_value(ty: &Ty) -> bool {
    match ty {
        Ty::Quantity(_)
        | Ty::Bool
        | Ty::Text
        | Ty::Enum(_)
        | Ty::EnumSet(_)
        | Ty::Curve { .. }
        | Ty::Error => true,
        Ty::Set(e) | Ty::Optional(e) | Ty::Group { elem: e, .. } => is_value(e),
        Ty::Pin | Ty::PartPin(_) | Ty::Inst { .. } | Ty::Param(_) => false,
    }
}

fn is_pin(ty: &Ty) -> bool {
    match ty {
        Ty::Pin | Ty::PartPin(_) => true,
        Ty::Group { elem, .. } | Ty::Optional(elem) => is_pin(elem),
        _ => false,
    }
}

/// A place as a guard compares it: where it starts and its member steps (an index is any
/// index: a group's members are one part).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Block,
    Outer(u8),
    Binder(BinderId),
    Member(DefId, MemberId),
    Field(EnumId, usize),
    Index,
}

/// The key of `p` up to and including its `n` first steps; `None` for a place that starts
/// at a value.
fn key(p: &Place, n: usize) -> Option<Vec<Key>> {
    let mut out = vec![match &p.base {
        crate::ir::Base::Block => Key::Block,
        crate::ir::Base::Outer(k) => Key::Outer(*k),
        crate::ir::Base::Binder(b) => Key::Binder(*b),
        crate::ir::Base::Value(_) => return None,
    }];
    for s in p.steps.iter().take(n) {
        out.push(match s {
            Step::Member(d, m) => Key::Member(*d, *m),
            Step::Field(e, i) => Key::Field(*e, *i),
            Step::Index(_) => Key::Index,
        });
    }
    Some(out)
}

/// The places `cond` says are given when it is `positive` (`true`) or `false`.
fn guards(cond: &TExpr, positive: bool, out: &mut Vec<Vec<Key>>) {
    match &cond.kind {
        TExprKind::Given(p) if positive => out.extend(key(p, p.steps.len())),
        TExprKind::Not(e) => guards(e, !positive, out),
        TExprKind::Bin(BinOp::And, a, b) if positive => {
            guards(a, true, out);
            guards(b, true, out);
        }
        TExprKind::Bin(BinOp::Or, a, b) if !positive => {
            guards(a, false, out);
            guards(b, false, out);
        }
        _ => {}
    }
}

fn with(outer: &[Vec<Key>], cond: &TExpr, positive: bool) -> Vec<Vec<Key>> {
    let mut g = outer.to_vec();
    guards(cond, positive, &mut g);
    g
}

/// Whether the place's value may be not given: a member declared `optional` on its way, a
/// question's answer, or a place that did not type.
fn may_be_absent(program: &Program, p: &Place) -> bool {
    matches!(p.base, crate::ir::Base::Value(_))
        || p.ty == Ty::Error
        || p.steps.iter().all(|s| !matches!(s, Step::Member(..)))
        || p.steps.iter().any(|s| match s {
            Step::Member(d, m) => program.member(*d, *m).optional,
            _ => false,
        })
}

struct Walk<'a> {
    program: &'a Program,
    def: &'a Def,
    found: &'a mut Vec<Found>,
}

impl Walk<'_> {
    fn stmts(&mut self, stmts: &[Stmt], g: &[Vec<Key>]) {
        for s in stmts {
            match s {
                Stmt::Decl { block, .. } => self.stmts(block, g),
                Stmt::Relation(r) => {
                    let target_optional = matches!(
                        r.op,
                        RelOp::Narrow | RelOp::Default | RelOp::Equate
                    ) && matches!(&r.left.kind, TExprKind::Place(p) if p.steps.iter().any(|s| matches!(s, Step::Member(d, m) if self.program.member(*d, *m).optional)));
                    let mut seen = Vec::new();
                    if !matches!(r.op, RelOp::Narrow | RelOp::Default | RelOp::Equate) {
                        self.reads(&r.left, g, &mut seen);
                    }
                    if !target_optional {
                        self.reads(&r.right, g, &mut seen);
                    }
                    self.givens(&r.left);
                    self.givens(&r.right);
                }
                Stmt::Check(i) => {
                    if let Some(c) = self.def.checks.get(*i) {
                        self.givens(&c.cond);
                        for p in &c.message.pieces {
                            if let TemplatePiece::Expr(e) = p {
                                self.givens(e);
                            }
                        }
                    }
                }
                Stmt::If {
                    cond,
                    then,
                    otherwise,
                    ..
                } => {
                    self.givens(cond);
                    self.stmts(then, &with(g, cond, true));
                    self.stmts(otherwise, &with(g, cond, false));
                }
                Stmt::Match {
                    scrutinee, arms, ..
                } => {
                    self.givens(scrutinee);
                    for (_, b) in arms {
                        self.stmts(b, g);
                    }
                }
                Stmt::For { set, body, .. } => {
                    self.givens(set);
                    self.stmts(body, g);
                }
                Stmt::Join(_) | Stmt::Chain(_) | Stmt::Accept(_) | Stmt::Unused(_) => {}
            }
        }
    }

    /// The bare reads of optional members in a relation's side.
    fn reads(&mut self, e: &TExpr, g: &[Vec<Key>], seen: &mut Vec<Vec<Key>>) {
        match &e.kind {
            TExprKind::Place(p) => {
                self.place(p, g, seen);
                let mut inner = Vec::new();
                place_children(p, &mut inner);
                for c in inner {
                    self.reads(c, g, seen);
                }
            }
            TExprKind::Given(_) => {}
            TExprKind::Else(_, b) => self.reads(b, g, seen),
            TExprKind::If(c, a, b) => {
                self.reads(c, g, seen);
                self.reads(a, &with(g, c, true), seen);
                self.reads(b, &with(g, c, false), seen);
            }
            TExprKind::Aggregate {
                set, filter, body, ..
            } => {
                self.reads(set, g, seen);
                match filter {
                    Some(f) => {
                        self.reads(f, g, seen);
                        self.reads(body, &with(g, f, true), seen);
                    }
                    None => self.reads(body, g, seen),
                }
            }
            _ => {
                for c in children(e) {
                    self.reads(c, g, seen);
                }
            }
        }
    }

    fn place(&mut self, p: &Place, g: &[Vec<Key>], seen: &mut Vec<Vec<Key>>) {
        let total = p
            .steps
            .iter()
            .filter(|s| !matches!(s, Step::Index(_)))
            .count();
        let mut named = 0;
        for (i, s) in p.steps.iter().enumerate() {
            match s {
                Step::Member(d, m) => {
                    if self.program.member(*d, *m).optional {
                        let k = key(p, i + 1);
                        let guarded = k.as_ref().is_some_and(|k| g.contains(k));
                        if !guarded && k.as_ref().is_none_or(|k| !seen.contains(k)) {
                            seen.extend(k);
                            self.found.push(Found::Bare(p.at, named, total));
                        }
                        return;
                    }
                    named += 1;
                }
                Step::Field(..) => named += 1,
                Step::Index(_) => {}
            }
        }
    }

    /// `given(.x)` and `.x else b` where `.x` is never not given, anywhere in `e`.
    fn givens(&mut self, e: &TExpr) {
        match &e.kind {
            TExprKind::Given(p) => {
                if !may_be_absent(self.program, p) {
                    self.found.push(Found::NotOptional(p.at));
                }
            }
            TExprKind::Else(a, _) => {
                if let TExprKind::Place(p) = &a.kind
                    && !may_be_absent(self.program, p)
                {
                    self.found.push(Found::NotOptional(p.at));
                }
            }
            _ => {}
        }
        for c in children(e) {
            self.givens(c);
        }
    }
}

/// The text of a path through its member or field step `cut` (counted from 0) of `total`:
/// `.a.b[0].c` cut at 1 is `.a.b[0]`. The whole path when it cannot be cut.
fn path_text(snippet: &str, cut: usize, total: usize) -> String {
    let text = snippet.trim();
    let mut depth = 0i32;
    let mut dots = Vec::new();
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '.' if depth == 0 => dots.push(i),
            _ => {}
        }
    }
    // A bare first name (an outer block's member) has no dot of its own.
    let bare = total.saturating_sub(dots.len());
    match (cut + 1).checked_sub(bare).and_then(|n| dots.get(n)) {
        Some(&end) => text[..end].to_string(),
        None => text.to_string(),
    }
}
