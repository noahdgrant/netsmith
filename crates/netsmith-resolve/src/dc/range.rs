//! DC over ranges (design 3.6): with its states fixed, a node voltage or branch current is
//! monotone in each resistance or source, so its range over a box is the hull over the box's
//! vertices; an implicit state is kept unless every vertex rules it out, and the hull over
//! the kept states is sound. A budget of vertices per island, counted, never timed.
//!
//! This file belongs to P6 (wave C). The stubs are its entry points, with their final
//! signatures. [`Ranges`] is the evaluator's [`DcOracle`].

use netsmith_elaborate::model::Board;

use super::netlist::Netlist;
use crate::Cx;
use crate::model::{AtomBox, AtomPoint, Bounds, DcOracle, DcQ, DcResult, Graph};

/// The DC analysis over ranges of one board, in the base state.
pub(crate) struct Ranges<'a> {
    #[allow(dead_code)] // P6 reads it
    netlist: &'a Netlist,
}

impl<'a> Ranges<'a> {
    pub fn new(_board: &'a Board, _graph: &'a Graph, netlist: &'a Netlist) -> Ranges<'a> {
        Ranges { netlist }
    }
}

impl DcOracle for Ranges<'_> {
    fn bounds(&mut self, _q: DcQ, _sub: &AtomBox) -> Bounds {
        Bounds::UNKNOWN
    }

    fn at(&mut self, _q: DcQ, _point: &AtomPoint) -> f64 {
        f64::NAN
    }
}

/// The base state's operating point over the picks' box `atoms`: every voltage the board
/// reads and every physical pin's current.
pub(crate) fn operating_point(
    _cx: &mut Cx<'_>,
    _ranges: &mut Ranges<'_>,
    _atoms: &AtomBox,
) -> DcResult {
    DcResult::default()
}
