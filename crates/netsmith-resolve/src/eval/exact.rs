//! Exactness (01 4.1; design 2.4–2.5, 2.10): a value's two bounds closed by monotonicity
//! (interval derivatives keep one sign: the atom is taken at its ends) and then by splitting
//! (bisect the atom read more than once whose derivative changes sign, discrete atoms
//! first), under a budget counted in work units; past it the outer bound stands, and the gap
//! is a widening.
//!
//! This file belongs to P3 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::Cx;
use crate::model::{AtomBox, Bounds, DcOracle, Graph, NodeId};

/// The bounds of `node` over `sub`, as exact as `budget` work units allow.
#[allow(dead_code)] // P3 fills it, and the search (P8) and the judge (P9) call it
pub(crate) fn bounds(
    _cx: &mut Cx<'_>,
    _graph: &Graph,
    _node: NodeId,
    _sub: &AtomBox,
    _dc: &mut dyn DcOracle,
    _budget: u64,
) -> Bounds {
    Bounds::UNKNOWN
}

/// Every slot's bounds over the picks' box `atoms`, by `SlotId` (`Resolved::values`).
pub(crate) fn slot_bounds(
    _cx: &mut Cx<'_>,
    _graph: &Graph,
    _atoms: &AtomBox,
    _dc: &mut dyn DcOracle,
) -> Vec<Bounds> {
    Vec::new()
}
