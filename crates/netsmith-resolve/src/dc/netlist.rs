//! The netlist (07 4.2; 05 4.2.3; 12 4.2; design 3.1–3.4): the board's nets as nodes, an
//! element per `IDc` scaled by its multiplicity, a system's links as zero-ohm branches, the
//! current balance and the pin currents it defines, the held pairs, the driven pins as
//! discrete atoms, and the islands cut at the held pairs.
//!
//! This file belongs to P4 (wave B). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::{Graph, Pins};

/// The DC network of a board: nodes, elements, held pairs, driven pins and islands.
#[derive(Debug, Clone, Default)]
pub(crate) struct Netlist {}

/// The netlist of `board`, with its lines on `pins`; its operands are `graph`'s quantities.
pub(crate) fn build(_cx: &mut Cx<'_>, _board: &Board, _graph: &Graph, _pins: &Pins) -> Netlist {
    Netlist::default()
}
