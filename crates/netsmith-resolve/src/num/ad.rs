//! Forward-mode differentiation in interval arithmetic (design 2.4): a value over a box with
//! an interval that holds its derivative in each atom it reads, so the evaluator can see in
//! which atoms it is monotone.
//!
//! This file belongs to P1 (wave B). The stub is its entry point, with its final signature.

use crate::Work;
use crate::model::{AtomBox, AtomId, DcOracle, Graph, Iv, NodeId};

/// An interval value and an interval gradient: for each atom it reads, by id, an interval
/// that holds the derivative over the box.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Dual {
    pub value: Iv,
    pub grad: Vec<(AtomId, Iv)>,
}

/// The value of `node` over `sub` and its derivatives. A DC node's derivatives are not known:
/// each is [`Iv::ENTIRE`] (design 2.4).
#[allow(dead_code)] // P1 fills it, and P3 calls it
pub(crate) fn gradient(
    _graph: &Graph,
    _node: NodeId,
    _sub: &AtomBox,
    _dc: &mut dyn DcOracle,
    _work: &mut Work,
) -> Dual {
    Dual {
        value: Iv::ENTIRE,
        grad: Vec::new(),
    }
}
