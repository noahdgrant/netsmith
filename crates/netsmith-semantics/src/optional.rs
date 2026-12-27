//! A pass over the program: `optional` (page 04, 4.5): `optional` on a pin or a part, a
//! member read bare, `given` and `else` on a member that is not optional.
//!
//! - **Where `optional` goes.** On a value; on a pin (or a group of pins) of a generic or an
//!   interface, which a provider or an end may lack; and on a generic's part member, which a
//!   provider may not fill (04 4.5.2, 06 4.3.1).
//! - **A bare read.** Every relation that reads an `optional` member says what happens when
//!   it is not given: inside `if given(.x) { ... }` (or the `else` arm of `if not
//!   given(.x)`), on the left of `.x else b`, or in a check. The same holds inside an
//!   expression: `if given(.x) then .x else ...`, the right of `given(.x) and ...`, and an
//!   aggregate's filter. A statement `if`'s or `match`'s condition reads as the relations
//!   it decides do. Only members declared `optional` count; a question's answer that may be
//!   not given is read bare (open question 7). A narrowing, a default or an equation whose target is `optional`
//!   may read an `optional` value bare: the target is then not given (open question 6).
//! - **`given` and `else`.** `given(.x)`, and `.x else b` with a member on the left, need an
//!   `.x` that may be not given: one declared `optional` (or reached through one), or a
//!   question's answer.

use crate::check::Cx;
use crate::conditions::{children, place_children};
use crate::diag::Diagnostic;
use crate::display;
use crate::ids::{BinderId, DefId, EnumId, MemberId};
use crate::ir::walk::{self, Visitor};
use crate::ir::{
    Arm, BinOp, CheckDecl, Def, DefKind, Origin, Place, Program, RelOp, Step, Stmt, TExpr,
    TExprKind, TemplatePiece, Ty,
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
    for (i, def) in cx.program.defs.iter().enumerate() {
        if def.module.is_none() {
            continue;
        }
        placement(&cx.program, DefId::new(i), def, &mut found);
        let mut walk = Walk {
            program: &cx.program,
            def: DefId::new(i),
            prefix: Vec::new(),
            guards: vec![Vec::new()],
            found: &mut found,
        };
        walk::def(def, &mut walk);
    }
    for f in found {
        let d = match f {
            Found::NotValue(at, false) => Diagnostic::error(
                NOT_A_VALUE,
                at,
                "only a value may be optional; a pin that may float says so in its pin table",
            ),
            Found::NotValue(at, true) => Diagnostic::error(
                NOT_A_VALUE,
                at,
                "only a value, or a generic's part member, may be optional",
            ),
            Found::Bare(at, cut, total) => {
                let x = display::cut_path(cx.sources.snippet(at), cut, total);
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
    /// `optional` on what is not a value, at the member's name, and whether it is a part
    /// (or a module) rather than a pin.
    NotValue(At, bool),
    /// A bare read of the place at `At`, whose optional member is its member or field step
    /// `cut` (counted from 0) of `total`.
    Bare(At, usize, usize),
    NotOptional(At),
}

/// `optional` on a pin or a part (04 4.5.2): only a value, a pin of a generic or an
/// interface, or a generic's part member (06 4.3.1).
fn placement(program: &Program, id: DefId, def: &Def, found: &mut Vec<Found>) {
    let pins_may = matches!(def.kind, DefKind::Generic | DefKind::Interface);
    for m in &def.members {
        let (Origin::Declared(at) | Origin::Offer(at)) = m.origin else {
            continue;
        };
        if !m.optional
            || m.ty.holds_values()
            || (pins_may && m.ty.holds_pins())
            || crate::kinds::is_part_member(program, id, m)
        {
            continue;
        }
        found.push(Found::NotValue(at, !m.ty.holds_pins()));
    }
}

/// A place as a guard compares it: the member and field steps from the definition's block
/// (or from a binder), so a guard written outside a declaration covers a read inside its
/// block. An index is any index: a group's members are one part.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Binder(BinderId),
    Member(DefId, MemberId),
    Field(EnumId, usize),
    Index,
}

/// The key of `p` up to and including its `n` first steps, written inside the declarations
/// `prefix` (outermost first); `None` for a place that starts at a value, or outside the
/// definition.
fn key(prefix: &[Key], p: &Place, n: usize) -> Option<Vec<Key>> {
    let mut out = match &p.base {
        crate::ir::Base::Block => prefix.to_vec(),
        crate::ir::Base::Outer(k) => prefix[..prefix.len().checked_sub(*k as usize)?].to_vec(),
        crate::ir::Base::Binder(b) => vec![Key::Binder(*b)],
        crate::ir::Base::Value(_) => return None,
    };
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
fn guards(prefix: &[Key], cond: &TExpr, positive: bool, out: &mut Vec<Vec<Key>>) {
    match &cond.kind {
        TExprKind::Given(p) if positive => out.extend(key(prefix, p, p.steps.len())),
        TExprKind::Not(e) => guards(prefix, e, !positive, out),
        TExprKind::Bin(BinOp::And, a, b) if positive => {
            guards(prefix, a, true, out);
            guards(prefix, b, true, out);
        }
        TExprKind::Bin(BinOp::Or, a, b) if !positive => {
            guards(prefix, a, false, out);
            guards(prefix, b, false, out);
        }
        _ => {}
    }
}

fn with(prefix: &[Key], outer: &[Vec<Key>], cond: &TExpr, positive: bool) -> Vec<Vec<Key>> {
    let mut g = outer.to_vec();
    guards(prefix, cond, positive, &mut g);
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
    def: DefId,
    /// The declarations around the statement walked, outermost first.
    prefix: Vec<Key>,
    /// The places given around each arm walked; the last is the current arm's.
    guards: Vec<Vec<Vec<Key>>>,
    found: &'a mut Vec<Found>,
}

impl<'a> Visitor<'a> for Walk<'_> {
    fn stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Relation(r) => {
                let g = self.guards.last().cloned().unwrap_or_default();
                let target_optional = matches!(
                    r.op,
                    RelOp::Narrow | RelOp::Default | RelOp::Equate
                ) && matches!(&r.left.kind, TExprKind::Place(p) if p.steps.iter().any(|s| matches!(s, Step::Member(d, m) if self.program.member(*d, *m).optional)));
                let mut seen = Vec::new();
                if !matches!(r.op, RelOp::Narrow | RelOp::Default | RelOp::Equate) {
                    self.reads(&r.left, &g, &mut seen);
                }
                if !target_optional {
                    self.reads(&r.right, &g, &mut seen);
                }
                self.givens(&r.left);
                self.givens(&r.right);
            }
            // A condition decides which relations hold, so it reads as they do (04 4.5.2).
            Stmt::If { cond, .. } => {
                let g = self.guards.last().cloned().unwrap_or_default();
                self.reads(cond, &g, &mut Vec::new());
                self.givens(cond);
            }
            Stmt::Match { scrutinee, .. } => {
                let g = self.guards.last().cloned().unwrap_or_default();
                self.reads(scrutinee, &g, &mut Vec::new());
                self.givens(scrutinee);
            }
            Stmt::For { set, .. } => self.givens(set),
            _ => {}
        }
    }

    fn check(&mut self, _: usize, c: &'a CheckDecl) {
        self.givens(&c.cond);
        for p in &c.message.pieces {
            if let TemplatePiece::Expr(e) = p {
                self.givens(e);
            }
        }
    }

    fn enter_arm(&mut self, arm: Arm, branch: &'a Stmt) {
        let outer = self.guards.last().cloned().unwrap_or_default();
        let g = match branch {
            Stmt::If { cond, .. } => with(&self.prefix, &outer, cond, arm.arm == 0),
            _ => outer,
        };
        self.guards.push(g);
    }

    fn leave_arm(&mut self, _: Arm) {
        self.guards.pop();
    }

    fn enter_decl(&mut self, member: MemberId) {
        self.prefix.push(Key::Member(self.def, member));
    }

    fn leave_decl(&mut self, _: MemberId) {
        self.prefix.pop();
    }
}

impl Walk<'_> {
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
            // `given(.x) and .x > 1V`: the right is read only when the left is true, and
            // after `or` only when it is false.
            TExprKind::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
                self.reads(a, g, seen);
                self.reads(b, &with(&self.prefix, g, a, *op == BinOp::And), seen);
            }
            TExprKind::If(c, a, b) => {
                self.reads(c, g, seen);
                self.reads(a, &with(&self.prefix, g, c, true), seen);
                self.reads(b, &with(&self.prefix, g, c, false), seen);
            }
            TExprKind::Aggregate {
                set, filter, body, ..
            } => {
                self.reads(set, g, seen);
                match filter {
                    Some(f) => {
                        self.reads(f, g, seen);
                        self.reads(body, &with(&self.prefix, g, f, true), seen);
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
                        let k = key(&self.prefix, p, i + 1);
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
