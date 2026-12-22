//! Relations (page 04): lowering, the two sides' agreement in type, and the left side's
//! shape (one member for `&=`, `?=`, `==`).
//!
//! - A narrowing, a default and an equation have one member on the left (04 2); its type is
//!   what the right side must be ([`agree`]). A curve member takes a curve or a value of its
//!   `Y` (11 4.4.1); an enum member a variant or a set of its own variants (page 03).
//! - A bound has an expression on each side, of one quantity; variants have no order.
//! - A literal index on the left of a relation is allowed (`.u.serial[0].tx.pin &= .u.pa9`;
//!   the owner, 2026-12-22, reversing open question 9), except into a group of parts, whose
//!   members are one part (02 rule 5). A computed index on the left is refused. On the right
//!   an index is a read (`.output_cap[0].esr_here`).
//! - An optional member read into an optional target is the target's to judge, not this
//!   file's (open question 6); whether an optional member is read bare is `optional.rs`'s.

use netsmith_syntax::ast::{self, ExprKind, PathSegment};

use crate::body::Lower;
use crate::consts;
use crate::diag::Diagnostic;
use crate::display;
use crate::enums;
use crate::expr::{self, same_q, snippet, unify, words};
use crate::ir::{DefKind, Program, RelOp, Relation, Step, Stmt, TExpr, TExprKind, Ty, Value};
use crate::source::At;
use crate::units;

/// `.resistance &= 5mA`: a value of the wrong dimension for its member.
pub const MEMBER_TYPE: &str = "01-member-type";
/// `.temp_max &= 10K`: a difference stored as a temperature, or the other way.
pub const TEMPERATURE_KIND: &str = "01-temperature-kind";
/// `.voltage ?= 2mA`: a default of the wrong type.
pub const DEFAULT_TYPE: &str = "04-default-type";
/// `.decoupling[3].package &= "0603"`: an index on the left into a group of parts (02 rule
/// 5).
pub const GROUP_MEMBER: &str = "02-group-member";
/// `.serial[.n].tx.pin &= .pa9`: a computed index on the left of a relation (owner,
/// 2026-12-22; no table row: awaiting the owner's wording).
pub const INDEX_COMPUTED: &str = "02-index-computed";

// The rules below have no table row: their messages await the owner's review.

/// `.a * .b &= 5V`: a narrowing, default or equation whose left side is not one member.
pub const LEFT_MEMBER: &str = "04-left-member";
/// `.r == .s` of two parts: a relation on what is not a value.
pub const NOT_A_VALUE: &str = "04-not-a-value";
/// `.on <= true`: a bound on what is not a quantity.
pub const BOUND_VALUE: &str = "04-bound-value";

/// `&=`, `==`, `<=`, `>=`, `?=`: a `Stmt::Relation`.
pub(crate) fn lower_relation(lw: &mut Lower<'_>, stmt: &ast::Relation, out: &mut Vec<Stmt>) {
    let at = lw.at(stmt.span);
    let one_member = matches!(stmt.op, RelOp::Narrow | RelOp::Default | RelOp::Equate);
    // A literal index on the left is allowed (owner, 2026-12-22); a computed one is refused.
    if let ExprKind::Path(p) = &stmt.left.kind
        && let Some(i) = p.segments.iter().position(
            |s| matches!(s, PathSegment::Index(e) if !matches!(consts::eval(e), Ok(Some(_)) | Err(_))),
        )
    {
        let group = prefix(p, i);
        lw.cx.report(Diagnostic::error(
            INDEX_COMPUTED,
            lw.at(stmt.left.span),
            format!(
                "an index on the left of a relation is a number written out, as in `{group}[0]`; this one is worked out"
            ),
        ));
        expr::lower_expr(lw, &stmt.right);
        return;
    }
    if one_member && !matches!(stmt.left.kind, ExprKind::Path(_)) {
        let message = match stmt.op {
            RelOp::Equate => {
                "the left of `==` is one member, the one the equation works out; to bound an expression, write <= or >="
            }
            _ => {
                "the left of a narrowing or a default is one member; to bound an expression, write <= or >="
            }
        };
        lw.cx.report(Diagnostic::error(
            LEFT_MEMBER,
            lw.at(stmt.left.span),
            message,
        ));
        expr::lower_expr(lw, &stmt.right);
        return;
    }
    let left = expr::lower_expr(lw, &stmt.left);
    // A group's members are one part (02 rule 5): an index on the left reaches into a group
    // of lines, pins or interfaces, never of parts.
    if let (ExprKind::Path(p), TExprKind::Place(place)) = (&stmt.left.kind, &left.kind)
        && let Some(i) = part_group_index(&lw.cx.program, &place.steps)
    {
        let segment = p
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, PathSegment::Index(_)))
            .nth(i)
            .map_or(0, |(k, _)| k);
        let group = prefix(p, segment);
        lw.cx.report(Diagnostic::error(
            GROUP_MEMBER,
            lw.at(stmt.left.span),
            format!(
                "the members of `{group}` are one part; declare a member of its own for one that differs"
            ),
        ));
        expr::lower_expr(lw, &stmt.right);
        return;
    }
    let right = expr::lower_expr_for(lw, &stmt.right, Some(&left.ty));
    if one_member {
        let written = snippet(lw, left.at);
        let target = left.ty.clone();
        agree(lw, &written, &target, &right, stmt.op);
    } else {
        bound(lw, &left, &right, at);
    }
    let text = snippet(lw, at);
    out.push(Stmt::Relation(Relation {
        left,
        op: stmt.op,
        right,
        at,
        text,
    }));
}

/// Which index of `steps` (counting indexes only) steps into a group of parts, modules or
/// generics, if one does.
fn part_group_index(program: &Program, steps: &[Step]) -> Option<usize> {
    let mut group: Option<&Ty> = None;
    let mut n = 0;
    for s in steps {
        match s {
            Step::Member(d, m) => group = Some(&program.member(*d, *m).ty),
            Step::Index(_) => {
                let parts = match group {
                    Some(Ty::Group { elem, .. }) => match &**elem {
                        Ty::Inst { def, .. } => matches!(
                            program.def(*def).kind,
                            DefKind::Part | DefKind::Module | DefKind::Generic
                        ),
                        Ty::Param(_) => true,
                        _ => false,
                    },
                    _ => false,
                };
                if parts {
                    return Some(n);
                }
                n += 1;
                group = None;
            }
            Step::Field(..) => group = None,
        }
    }
    None
}

/// The path up to (not including) segment `i`: `.decoupling`.
fn prefix(p: &ast::Path, i: usize) -> String {
    let mut s = String::new();
    for (j, seg) in p.segments[..i].iter().enumerate() {
        if let PathSegment::Member(id) = seg {
            if j > 0 || p.dotted {
                s.push('.');
            }
            s.push_str(&id.name);
        } else {
            s.push_str("[_]");
        }
    }
    s
}

/// Whether `value` may be stated of a member of type `target`, written `written`, with `op`
/// (`&=`, `?=` or `==`); reports why not. For relations, and for a variant's fields.
pub(crate) fn agree(
    lw: &mut Lower<'_>,
    written: &str,
    target: &Ty,
    value: &TExpr,
    op: RelOp,
) -> bool {
    let at = value.at;
    let general = if op == RelOp::Default {
        DEFAULT_TYPE
    } else {
        MEMBER_TYPE
    };
    match (target, &value.ty) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::Quantity(q), Ty::Quantity(v)) => {
            if same_q(*q, *v) {
                return true;
            }
            let (rule, holds, is) = if units::compare(*q, *v).is_err() && q.dim == v.dim {
                (
                    if op == RelOp::Default {
                        DEFAULT_TYPE
                    } else {
                        TEMPERATURE_KIND
                    },
                    display::ty_words(*q),
                    display::ty_words(*v),
                )
            } else {
                (general, display::unit_words(*q), display::unit_words(*v))
            };
            report(
                lw,
                rule,
                at,
                format!("{written} holds {holds}, but this value is {is}"),
            );
            false
        }
        (Ty::Curve { y, x }, Ty::Curve { y: vy, x: vx }) => {
            if unify(y, vy).is_some() && same_q(*x, *vx) {
                return true;
            }
            mismatch(lw, general, written, target, &value.ty, at)
        }
        // A curve member takes a value of its `Y`, the same at every `X` (11 4.4.1).
        (Ty::Curve { y, .. }, _) => {
            let y = (**y).clone();
            agree(lw, written, &y, value, op)
        }
        (Ty::Enum(e), Ty::Enum(f) | Ty::EnumSet(f)) | (Ty::EnumSet(e), Ty::EnumSet(f))
            if e == f =>
        {
            true
        }
        (Ty::EnumSet(e), Ty::Enum(f)) if e == f => {
            let (set, v) = (lw.cx.program.enum_(*e).name.clone(), snippet(lw, value.at));
            let names = match &value.kind {
                TExprKind::Const(Value::Variant(_, var)) => {
                    lw.cx.program.enum_(*e).variants[var.index()].name.clone()
                }
                _ => "...".to_string(),
            };
            report(
                lw,
                enums::SET_VALUE,
                at,
                format!(
                    "`{written}` holds a set of {set} variants, and `{v}` is one variant; write the set, `{set}::{{{names}}}`"
                ),
            );
            false
        }
        (Ty::Enum(_) | Ty::EnumSet(_), Ty::Enum(f) | Ty::EnumSet(f)) => {
            let (holds, v, of) = (
                words(lw, target),
                snippet(lw, value.at),
                lw.cx.program.enum_(*f).name.clone(),
            );
            let of = display::with_article(&of);
            report(
                lw,
                enums::WRONG_ENUM,
                at,
                format!("`{written}` holds {holds}, but `{v}` is {of}"),
            );
            false
        }
        (Ty::Enum(e), other) => {
            let text = match &value.kind {
                TExprKind::Const(Value::Text(t)) if *other == Ty::Text => t.clone(),
                _ => String::new(),
            };
            let program = &lw.cx.program;
            let name = program.enum_(*e).name.clone();
            let holds = words(lw, target);
            let message = match enums::suggest(program, *e, &text) {
                Some(v) => format!("`{written}` holds {holds}; write `{name}::{v}`"),
                None => format!("`{written}` holds {holds}, which has no variants"),
            };
            report(lw, enums::ENUM_VALUE, at, message);
            false
        }
        (Ty::Bool, Ty::Bool) | (Ty::Text, Ty::Text) => true,
        // A line's `.pin` takes a pin, or a set of pins; `offers::run` checks which (10 4.4).
        (Ty::PartPin(_), Ty::Pin | Ty::PartPin(_)) => true,
        (Ty::PartPin(_), Ty::Set(e)) if matches!(**e, Ty::Pin | Ty::PartPin(_)) => true,
        (Ty::Quantity(_) | Ty::Bool | Ty::Text | Ty::EnumSet(_), _) => {
            mismatch(lw, general, written, target, &value.ty, at)
        }
        _ => {
            let holds = words(lw, target);
            report(
                lw,
                NOT_A_VALUE,
                at,
                format!("{written} is {holds}, not a value; a relation states values"),
            );
            false
        }
    }
}

fn mismatch(
    lw: &mut Lower<'_>,
    rule: &'static str,
    written: &str,
    target: &Ty,
    got: &Ty,
    at: At,
) -> bool {
    let (holds, is) = (words(lw, target), words(lw, got));
    report(
        lw,
        rule,
        at,
        format!("{written} holds {holds}, but this value is {is}"),
    );
    false
}

/// Whether `a <= b` (or `>=`) is a bound of one quantity.
fn bound(lw: &mut Lower<'_>, a: &TExpr, b: &TExpr, at: At) -> bool {
    match (&a.ty, &b.ty) {
        (Ty::Error, _) | (_, Ty::Error) => true,
        (Ty::Quantity(x), Ty::Quantity(y)) => match units::compare(*x, *y) {
            Ok(()) => true,
            Err(r) => {
                report(lw, r.rule, at, r.message);
                false
            }
        },
        (Ty::Enum(_) | Ty::EnumSet(_), _) | (_, Ty::Enum(_) | Ty::EnumSet(_)) => {
            report(
                lw,
                enums::VARIANT_ORDER,
                at,
                "variants have no order; compare them with == or in",
            );
            false
        }
        _ => {
            let side = if matches!(a.ty, Ty::Quantity(_)) {
                b
            } else {
                a
            };
            let (written, w) = (snippet(lw, side.at), words(lw, &side.ty));
            report(
                lw,
                BOUND_VALUE,
                side.at,
                format!("a bound compares quantities, and `{written}` is {w}"),
            );
            false
        }
    }
}

fn report(lw: &mut Lower<'_>, rule: &'static str, at: At, message: impl Into<String>) {
    lw.cx.report(Diagnostic::error(rule, at, message));
}
