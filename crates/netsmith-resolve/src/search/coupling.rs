//! Coupling (design 4.4.4): two orders are coupled when one constraint reads atoms of both, a
//! DC island counting as one constraint; union-find gives the groups, each searched alone in
//! the order of its first instance path.
//!
//! This file belongs to P8 (wave D). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use super::domains::Domains;
use crate::dc::netlist::Netlist;
use crate::model::Graph;

/// The coupled groups of orders and counts.
#[derive(Debug, Clone, Default)]
pub(crate) struct Groups {}

/// The groups of `board`'s orders and counts.
pub(crate) fn groups(
    _board: &Board,
    _graph: &Graph,
    _domains: &Domains,
    _netlist: &Netlist,
) -> Groups {
    Groups::default()
}
