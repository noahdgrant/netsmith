//! Three-valued truth (11 4.1; design 2.8): a comparison is true when the outer bounds hold it
//! for every value, false when for none, and either otherwise; `and`, `or` and `not` over
//! three values; and where a guard may be true.
//!
//! This file belongs to P1 (wave B). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ir::BinOp;

use crate::model::{Bounds, Truth};

/// `a op b` for a comparison `op` (`==`, `!=`, `<=`, `>=`, `<`, `>`).
#[allow(dead_code)] // P1 fills it, and the evaluator calls it
pub(crate) fn compare(_op: BinOp, _a: &Bounds, _b: &Bounds) -> Truth {
    Truth::Either
}

/// `a and b`, `a or b` (11 4.1.2).
#[allow(dead_code)] // P1 fills it, and the evaluator calls it
pub(crate) fn logic(_op: BinOp, _a: Truth, _b: Truth) -> Truth {
    Truth::Either
}

/// `not a`.
#[allow(dead_code)] // P1 fills it, and the evaluator calls it
pub(crate) fn not(_a: Truth) -> Truth {
    Truth::Either
}
