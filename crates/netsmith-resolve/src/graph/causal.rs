//! Definitions (design 2.1, steps 2 and 3): each quantity takes one definition (an equation,
//! a DC output or a row cell) by a matching that keeps the dependencies acyclic where it can
//! (Tarjan's strongly connected components, then a block-lower-triangular order); the other
//! definitions become agreement checks; narrowings and defaults of a defined quantity become
//! requirements; and a circle with no narrowing is named (04 4.5.3).
//!
//! This file belongs to P2 (wave B). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use super::alias::Aliases;
use crate::Cx;

/// Each quantity's definition, its requirements and agreements, and the circles.
#[derive(Debug, Clone, Default)]
pub(crate) struct Causal {}

/// The definitions of `board`'s quantities. Reports the circles with no narrowing and the
/// equations that share no value.
pub(crate) fn define(_cx: &mut Cx<'_>, _board: &Board, _aliases: &Aliases) -> Causal {
    Causal::default()
}
