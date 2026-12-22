//! Aggregates with counted tails (10 4.2; design 2.8): `sum` adds a tail's term `m` times,
//! `count` counts it `m` times, and `min`, `max`, `any` and `all` take it when `m > 0`, where
//! `m` is the tail's count over the box; an absent term is left out, and an empty set gives
//! the empty set's value (10 4.2.5).
//!
//! This file belongs to P1 (wave B). The stub is its entry point, with its final signature.

use netsmith_semantics::ir::AggKind;

use crate::model::{Bounds, Val};

/// The aggregate `kind` of the explicit `terms` and, when the set has a tail, its term with
/// how many it stands for.
#[allow(dead_code)] // P1 fills it, and the evaluator calls it
pub(crate) fn aggregate(_kind: AggKind, _terms: &[Val], _tail: Option<(&Bounds, &Val)>) -> Val {
    Val::NotEvaluated(Vec::new())
}
