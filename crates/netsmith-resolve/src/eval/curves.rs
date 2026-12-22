//! Curves (11 4.4; design 2.7): `linear` and `steps` read at a range, each point's y its own
//! atom; past the ends not given; and the breakpoints a split of the x atom starts at.
//!
//! This file belongs to P1 (wave B). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ir::CurveKind;

use crate::model::{Bounds, Val};

/// The curve of `kind` over `points` (each x and y) read at `x`: `Val::Num` where every value
/// of `x` is inside it, `Val::Partial` where some is past an end, `Val::Absent` where all are.
#[allow(dead_code)] // P1 fills it, and the evaluator calls it
pub(crate) fn read(_kind: CurveKind, _points: &[(Bounds, Bounds)], _x: &Bounds) -> Val {
    Val::Num(Bounds::UNKNOWN)
}

/// The x values a split of a read at `x` starts at: the curve's points inside `x`.
#[allow(dead_code)] // P1 fills it, and P3 calls it
pub(crate) fn breakpoints(_points: &[(Bounds, Bounds)], _x: &Bounds) -> Vec<f64> {
    Vec::new()
}
