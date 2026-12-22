//! Lines on pins (07b 4.1–4.3; design 4.3): each used offer's lines matched to the physical
//! pins they may go on (Hopcroft–Karp), the least complete matching in line order, the lock
//! first; and row S5, a pool too small for its takers, found by König's deficient set
//! (`messages::POOL_SHORT`).
//!
//! This file belongs to P5 (wave C). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::Pins;

/// The pin each line of a used offer goes on.
pub(crate) fn assign(_cx: &mut Cx<'_>, _board: &Board) -> Pins {
    Pins::new()
}
