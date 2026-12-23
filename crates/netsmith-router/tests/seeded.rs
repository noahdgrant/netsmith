//! A test's board read as the router reads it, a [`Routed`] (step c3 of
//! `docs/research/staged-board-design.md`): the boards the placer's tests build (`common`) and
//! the boards placed here, so that a test calls the stage's own methods (`kicad_pcb`,
//! `ratsnest`) on what it routed.

use netsmith_pcb::Board;
use netsmith_pcb::stage::{Placed, Routed};

/// A board, placed, as the router starts from it ([`Routed::seed`]).
pub trait Seeded {
    fn seeded(self) -> Routed;
}

impl Seeded for Board {
    fn seeded(self) -> Routed {
        Routed::seed(Placed::from_board(self))
    }
}

impl Seeded for Placed {
    fn seeded(self) -> Routed {
        Routed::seed(self)
    }
}

impl Seeded for Routed {
    fn seeded(self) -> Routed {
        self
    }
}

/// Each of `boards` as the router starts from it.
pub fn all<B: Seeded>(boards: Vec<B>) -> Vec<Routed> {
    boards.into_iter().map(Seeded::seeded).collect()
}
