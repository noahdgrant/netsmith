//! The power tree (design 3.7): the islands from the sources down, a regulator's input
//! current from its output's load, a switching regulator's fixed point on its own input
//! voltage (at a point, and over the box as an interval), and a collapse when a source cannot
//! give what its load asks.
//!
//! This file belongs to P6 (wave C). The stub is its entry point, with its final signature.

use super::netlist::Netlist;
use crate::model::IslandId;

/// The islands in power-tree order, downstream first.
#[allow(dead_code)] // P6 fills it and calls it
pub(crate) fn order(_netlist: &Netlist) -> Vec<IslandId> {
    Vec::new()
}
