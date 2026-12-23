//! The placer's functions with the `&Board` signatures they had before the staged board
//! (step c2 of `docs/research/staged-board-design.md`), for the callers in other crates that
//! still hold a [`Board`]. Each reads its board as a [`Placed`] and calls the function of the
//! same name in [`crate::stage`], which takes the stage; `module_paths`, one line, reads the
//! board's parts itself. A caller that holds a stage already
//! calls these unchanged, through the stage's dereference to its board.
//!
//! A board is borrowed here, and a [`Placed`] holds its board by value, so a delegate works on
//! a clone and writes the clone back: the same board comes back as the stage's function leaves
//! it. Step f deletes this file and exports [`crate::stage`]'s functions under these names.

use std::collections::BTreeSet;

use netsmith_pcb::Board;
use netsmith_pcb::stage::Placed;

use crate::{RegenerateError, Regenerated, RoutingCounts};

/// `f` on `board` read as placed, with the board as `f` leaves it written back.
fn on_placed<T>(board: &mut Board, f: impl FnOnce(&mut Placed) -> T) -> T {
    let mut placed = Placed::from_board(board.clone());
    let out = f(&mut placed);
    *board = placed.into_board();
    out
}

/// [`crate::stage::routing_counts`] of a board.
pub fn routing_counts(board: &Board) -> RoutingCounts {
    crate::stage::routing_counts(&Placed::from_board(board.clone()))
}

/// [`crate::stage::module_paths`] of a board.
pub fn module_paths(board: &Board) -> Vec<String> {
    netsmith_pcb::module_paths_of(board.parts.iter().map(|p| p.path.as_str()))
}

/// [`crate::stage::regenerate`] on a board.
pub fn regenerate(
    board: &mut Board,
    module: &str,
    held: &BTreeSet<String>,
    seed: u64,
    margin: f64,
) -> Result<Regenerated, RegenerateError> {
    on_placed(board, |placed| {
        crate::stage::regenerate(placed, module, held, seed, margin)
    })
}

/// [`crate::stage::settle_labels`] on a board.
pub fn settle_labels(board: &mut Board, own: impl Fn(&netsmith_pcb::Placed) -> bool) {
    on_placed(board, |placed| crate::stage::settle_labels(placed, own));
}
