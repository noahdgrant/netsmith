//! The evaluator (design 2.2–2.9): a node's value over a box of atoms as its two bounds,
//! three-valued truth, curves and aggregates (P1), and exactness by monotonicity and
//! splitting, and the verdict of a relation (P3). This file belongs to P0.

pub(crate) mod agg;
pub(crate) mod bool3;
pub(crate) mod curves;
pub(crate) mod exact;
pub(crate) mod expr;
pub(crate) mod judge_rel;
