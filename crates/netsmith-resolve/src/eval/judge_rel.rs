//! Relations and requirements judged over a box (04 4.2–4.3; 11 4.1.4, 4.3.1; design 2.9):
//! one holds when its outer bounds meet it, fails when its inner bounds already break it, and
//! between the two fails on a widening; a guarded one is judged where its guard may be true.
//! Its messages are rows S1 and S2 (`messages::WORKS_OUT`, `messages::BOUND`).
//!
//! This file belongs to P3 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::Cx;
use crate::model::{AtomBox, Constraint, DcOracle, Graph, NodeId, Verdict};

/// The verdict of `constraint` over `sub`.
#[allow(dead_code)] // P3 fills it, and the search (P8) calls it
pub(crate) fn judge(
    _cx: &mut Cx<'_>,
    _graph: &Graph,
    _constraint: &Constraint,
    _sub: &AtomBox,
    _dc: &mut dyn DcOracle,
) -> Verdict {
    Verdict::NotEvaluated(Vec::new())
}

/// Whether a check's condition `cond` is true over `sub` (09 4.1): shared by the search,
/// for error checks (09 4.3.1), and the judge.
#[allow(dead_code)] // P3 fills it, and the search (P8) and the judge (P9) call it
pub(crate) fn check_truth(
    _cx: &mut Cx<'_>,
    _graph: &Graph,
    _cond: NodeId,
    _sub: &AtomBox,
    _dc: &mut dyn DcOracle,
) -> Verdict {
    Verdict::NotEvaluated(Vec::new())
}
