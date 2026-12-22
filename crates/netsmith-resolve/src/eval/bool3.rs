//! Three-valued truth (11 4.1; design 2.8): a comparison is true when the outer bounds hold it
//! for every value, false when for none, and either otherwise; `and`, `or` and `not` over
//! three values; and where a guard may be true.
//!
//! A comparison reads the outer bounds alone, so it is sound: `true` is never given where some
//! value fails, nor `false` where some value holds. Two values that share atoms (`.x <= .x`)
//! are compared as if they did not, which only widens towards either; P3 splits.

use netsmith_semantics::ir::BinOp;

use crate::model::{Bounds, Truth};

/// `a op b` for a comparison `op` (`==`, `!=`, `<=`, `>=`, `<`, `>`, and `in`, whether every
/// value of `a` is in the range `b`). Any other operator is either.
pub fn compare(op: BinOp, a: &Bounds, b: &Bounds) -> Truth {
    let (a, b) = (a.outer, b.outer);
    if a.lo.is_nan() || a.hi.is_nan() || b.lo.is_nan() || b.hi.is_nan() {
        return Truth::Either;
    }
    let decide = |all: bool, none: bool| {
        if all {
            Truth::True
        } else if none {
            Truth::False
        } else {
            Truth::Either
        }
    };
    let disjoint = a.hi < b.lo || b.hi < a.lo;
    match op {
        BinOp::Le => decide(a.hi <= b.lo, a.lo > b.hi),
        BinOp::Lt => decide(a.hi < b.lo, a.lo >= b.hi),
        BinOp::Ge => decide(a.lo >= b.hi, a.hi < b.lo),
        BinOp::Gt => decide(a.lo > b.hi, a.hi <= b.lo),
        BinOp::Eq => decide(a.is_point() && b.is_point() && a.lo == b.lo, disjoint),
        BinOp::Ne => not(compare(BinOp::Eq, &bounds(a), &bounds(b))),
        BinOp::In => decide(b.encloses(a), disjoint),
        _ => Truth::Either,
    }
}

fn bounds(outer: crate::model::Iv) -> Bounds {
    Bounds { outer, inner: None }
}

/// `a and b`, `a or b` (11 4.1.2). Any other operator is either.
pub fn logic(op: BinOp, a: Truth, b: Truth) -> Truth {
    match op {
        // `False < Either < True`: `and` is the least, `or` the greatest.
        BinOp::And => a.min(b),
        BinOp::Or => a.max(b),
        _ => Truth::Either,
    }
}

/// `not a`.
pub fn not(a: Truth) -> Truth {
    match a {
        Truth::True => Truth::False,
        Truth::False => Truth::True,
        Truth::Either => Truth::Either,
    }
}

/// Whether a relation guarded by `guard` is judged (11 4.1.4): where the guard may be true,
/// for `true` and for either.
pub fn may_hold(guard: Truth) -> bool {
    guard != Truth::False
}
