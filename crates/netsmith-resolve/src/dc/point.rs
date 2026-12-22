//! A point solve (design 3.5): modified nodal analysis of one island at one point of its
//! atoms, with partial pivoting in a fixed order, GMIN only on a singular matrix, and the
//! implicit states (diodes, switches) tried in a fixed mixed-radix order. Every operation is
//! `+ - * /` and comparison, with no fused multiply-add, so it gives the same bits on every
//! target.
//!
//! This file belongs to P4 (wave B). The stub is its entry point, with its final signature.

use super::netlist::Netlist;
use crate::Work;
use crate::model::{AtomPoint, IslandId};

/// An island's operating point: its node voltages, branch currents and states.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Solution {}

/// The operating point of `island` at `point`; `None` when no state of it is consistent.
/// Counts a point solve in `Work::dc_solves`.
#[allow(dead_code)] // P4 fills it, and P6 calls it
pub(crate) fn solve(
    _netlist: &Netlist,
    _island: IslandId,
    _point: &AtomPoint,
    _work: &mut Work,
) -> Option<Solution> {
    None
}
