//! A node's value over a box (01 4.1–4.4; 11 4.1–4.4; 10 4.2; design 2.2–2.3): its outer
//! bound by interval arithmetic and its inner bound from the box's vertices, through the
//! operators, `min`, `max`, `nominal`, `abs`, `sqrt`, `ln` and `exp`, `else` and `given`,
//! curves, aggregates, `if` and `match`, and the DC analysis by its [`DcOracle`].
//!
//! This file belongs to P1 (wave B). The stub is its entry point, with its final signature.

use crate::Work;
use crate::model::{AtomBox, DcOracle, Graph, NodeId, Val};

/// The value of `node` over `sub`, with no splitting (exactness is P3's `eval/exact.rs`).
#[allow(dead_code)] // P1 fills it, and P3 calls it
pub(crate) fn eval(
    _graph: &Graph,
    _node: NodeId,
    _sub: &AtomBox,
    _dc: &mut dyn DcOracle,
    _work: &mut Work,
) -> Val {
    Val::NotEvaluated(Vec::new())
}
