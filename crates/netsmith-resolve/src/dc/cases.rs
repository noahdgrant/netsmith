//! Cases (14 4.1; design 3.8): each case's narrowings over a copy of the box, its sources
//! off, its regulators regulating, tracking or off, the reverse paths, the operating point
//! again, and the nets no source that is on reaches.
//!
//! This file belongs to P6 (wave C). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use super::netlist::Netlist;
use crate::Cx;
use crate::model::{AtomBox, CaseResult, Graph};

/// Each case's operating point over the picks' box `atoms`, in the order of `Board::cases`.
pub(crate) fn solve(
    _cx: &mut Cx<'_>,
    _board: &Board,
    _graph: &Graph,
    _netlist: &Netlist,
    _atoms: &AtomBox,
) -> Vec<CaseResult> {
    Vec::new()
}
