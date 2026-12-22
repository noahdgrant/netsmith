//! Aggregates with counted tails (10 4.2; design 2.8): `sum` adds a tail's term `m` times,
//! `count` counts it `m` times, and `min`, `max`, `any` and `all` take it when `m > 0`, where
//! `m` is the tail's count over the box; an absent term is left out, and an empty set gives
//! the empty set's value (10 4.2.5).
//!
//! A term may be in the set over part of the box and out over the rest: a `where` that is
//! either gives `Val::Partial`, and a tail whose count may be `lo` (so `m` may be 0) is in
//! the set only where `m > 0`. Such a term is taken both ways, and the result covers both:
//! `sum` adds `0` or the term, `count` counts `0` or its count, `min` and `max` take the hull
//! with and without it, and a set that may be empty gives a `min` or `max` that may be not
//! given (`Val::Partial`).

use std::collections::BTreeSet;

use netsmith_elaborate::model::SlotId;
use netsmith_semantics::ir::AggKind;

use super::bool3;
use super::expr::truth_of;
use crate::model::{Bounds, Iv, Truth, Val};

/// One element of the set: its value, and whether it is in the set (true, or either).
struct Elem<'a> {
    value: &'a Val,
    /// How many it stands for: one for a term, `m` for a tail.
    count: Iv,
    /// Whether it is in the set: `True`, or `Either` when the box decides it both ways.
    present: Truth,
}

/// The aggregate `kind` of the explicit `terms` and, when the set has a tail, its term with
/// how many it stands for.
pub fn aggregate(kind: AggKind, terms: &[Val], tail: Option<(&Bounds, &Val)>) -> Val {
    let mut waits: BTreeSet<SlotId> = BTreeSet::new();
    let mut waiting = false;
    let mut elems = Vec::new();
    let mut raw: Vec<(&Val, Iv, Truth)> = Vec::new();
    for t in terms {
        raw.extend(elem(t, Iv::point(1.0), Truth::True));
    }
    if let Some((m, t)) = tail {
        let m = m
            .outer
            .intersect(Iv::at_least(0.0))
            .unwrap_or(Iv::point(0.0));
        let present = if m.lo > 0.0 {
            Truth::True
        } else if m.hi <= 0.0 {
            Truth::False
        } else {
            Truth::Either
        };
        if present != Truth::False {
            raw.extend(elem(t, m, present));
        }
    }
    for (value, count, present) in raw {
        if let Val::NotEvaluated(slots) = value {
            waiting = true;
            waits.extend(slots.iter().copied());
            continue;
        }
        elems.push(Elem {
            value,
            count,
            present,
        });
    }
    if waiting {
        return Val::NotEvaluated(waits.into_iter().collect());
    }
    match kind {
        AggKind::Sum => sum(&elems),
        AggKind::Count => count(&elems),
        AggKind::Min => extreme(&elems, true),
        AggKind::Max => extreme(&elems, false),
        AggKind::Any => any_all(&elems, true),
        AggKind::All => any_all(&elems, false),
    }
}

/// A term with how many it stands for and whether it is in the set; `None` when it is not
/// given (left out).
fn elem(value: &Val, count: Iv, present: Truth) -> Option<(&Val, Iv, Truth)> {
    match value {
        Val::Absent => None,
        Val::Partial(v) => Some((v.as_ref(), count, Truth::Either.min(present))),
        v => Some((v, count, present)),
    }
}

fn num(v: &Val) -> Option<Iv> {
    match v {
        Val::Num(b) => Some(b.outer),
        _ => None,
    }
}

fn number(outer: Iv) -> Val {
    Val::Num(Bounds { outer, inner: None })
}

/// `count` copies of `value`, in the set or maybe not: with a count that may be zero, `0` is
/// in the range.
fn copies(value: Iv, count: Iv, present: Truth) -> Iv {
    let count = if present == Truth::True {
        count
    } else {
        count.hull(Iv::point(0.0))
    };
    value * count
}

fn sum(elems: &[Elem<'_>]) -> Val {
    let mut total = Iv::point(0.0);
    for e in elems {
        let Some(v) = num(e.value) else {
            return Val::NotEvaluated(Vec::new());
        };
        total = total + copies(v, e.count, e.present);
    }
    number(total)
}

fn count(elems: &[Elem<'_>]) -> Val {
    let mut total = Iv::point(0.0);
    for e in elems {
        let Some(t) = truth_of(e.value) else {
            return Val::NotEvaluated(Vec::new());
        };
        let each = match t {
            Truth::True => Iv::point(1.0),
            Truth::Either => Iv::new(0.0, 1.0),
            Truth::False => Iv::point(0.0),
        };
        total = total + copies(each, e.count, e.present);
    }
    number(total)
}

/// `min` (`least`) or `max`: the least low end to the least high end (10 4.2.3), with each
/// element that may be out of the set taken both ways.
fn extreme(elems: &[Elem<'_>], least: bool) -> Val {
    let pick = |a: Iv, b: Iv| if least { a.min_of(b) } else { a.max_of(b) };
    let mut sure: Option<Iv> = None;
    let mut maybe: Option<Iv> = None;
    for e in elems {
        let Some(v) = num(e.value) else {
            return Val::NotEvaluated(Vec::new());
        };
        if e.present == Truth::True {
            sure = Some(sure.map_or(v, |s| pick(s, v)));
        } else {
            maybe = Some(maybe.map_or(v, |m| m.hull(v)));
        }
    }
    match (sure, maybe) {
        (None, None) => Val::Absent,
        (Some(s), None) => number(s),
        // With the sure elements, one that may be in the set only moves the far end.
        (Some(s), Some(m)) => number(s.hull(pick(s, m))),
        // A set that may be empty: its extreme is any one element's, or not given.
        (None, Some(m)) => Val::Partial(Box::new(number(m))),
    }
}

/// `any` or `all` (`any` false): each element that may be out of the set counts as `false`
/// for `any` and as `true` for `all`, either way.
fn any_all(elems: &[Elem<'_>], any: bool) -> Val {
    let (op, empty) = if any {
        (netsmith_semantics::ir::BinOp::Or, Truth::False)
    } else {
        (netsmith_semantics::ir::BinOp::And, Truth::True)
    };
    let mut acc = empty;
    for e in elems {
        let Some(t) = truth_of(e.value) else {
            return Val::NotEvaluated(Vec::new());
        };
        let t = if e.present == Truth::True {
            t
        } else if t == empty {
            empty
        } else {
            Truth::Either
        };
        acc = bool3::logic(op, acc, t);
    }
    Val::Truth(acc)
}
