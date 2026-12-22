//! The DAG (design 2.1): every relation, check and value of the board as nodes over atoms,
//! with each slot replaced by its quantity's defining node and equal nodes shared.
//!
//! This file belongs to P2 (wave B). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;
use netsmith_semantics::Program;

use super::alias::Aliases;
use super::causal::Causal;
use crate::model::{Graph, Pins};

/// The graph of `board`, its quantities, atoms, nodes and constraints.
pub(crate) fn build(
    _program: &Program,
    _board: &Board,
    _pins: &Pins,
    _aliases: &Aliases,
    _causal: &Causal,
) -> Graph {
    Graph::default()
}
