//! The quantity graph (04 4.1–4.5; 07 4.2.7; design 2.1): aliases make slots one quantity,
//! each quantity takes one definition, and the other definitions, narrowings and defaults
//! become requirements and agreements; then every expression is a node over atoms.
//!
//! This file belongs to P0, then P2 (wave B), as do its files. The stubs are its entry
//! points, with their final signatures.

pub(crate) mod alias;
pub(crate) mod causal;
pub(crate) mod nodes;

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::{Graph, Pins};

/// The quantity graph of `board`, with its lines on `pins`.
pub(crate) fn build(cx: &mut Cx<'_>, board: &Board, pins: &Pins) -> Graph {
    let aliases = alias::union(cx.program(), board);
    let causal = causal::define(cx, board, &aliases);
    nodes::build(cx.program(), board, pins, &aliases, &causal)
}
