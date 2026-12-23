//! The board at each stage it passes: [`Designed`], [`Placed`] and [`Routed`]
//! (`docs/research/staged-board-design.md`). Each stage holds the one before it, reached with
//! [`Placed::designed`] and [`Routed::placed`], and the stages are what one stage hands the next:
//! the placer gives a [`Placed`], the router routes a [`Routed`] that starts as a
//! [`Routed::seed`], and fab writes a [`Routed`].
//!
//! For now each stage is a wrapper around one [`Board`], which holds every field of every stage
//! (step b of the plan). Each dereferences to that board, so code that reads a [`Board`] reads a
//! stage unchanged until it is moved to the least stage it needs (step c). A stage does not
//! dereference to the stage before it: a function that asks for a `&Placed` is not given a
//! `&Routed` without [`Routed::placed`].
//!
//! The names are the plan's, in this module because the crate's root already has a
//! [`Placed`](crate::Placed), a placed part, which becomes a part and its pose when the stages own their
//! fields.

use std::ops::{Deref, DerefMut};

use crate::board::Board;

/// A board as the design stage gives it: its parts, nets, process and edge, before any part is
/// placed. Made only with its [`Placed`] for now ([`Unplaced::into_board`]), so its board also
/// holds the poses the placer gave; a reader of a `Designed` reads no pose.
///
/// [`Unplaced::into_board`]: crate::Unplaced::into_board
#[derive(Debug, Clone, PartialEq)]
pub struct Designed {
    board: Board,
}

/// A board whose parts are placed: what the placer gives, with no copper of the router's.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    designed: Designed,
}

/// A board as routed: a [`Placed`] with copper. It may hold no copper, or only the routes
/// file's: the router starts from a [`Routed::seed`] and fills the rest, and the design rules
/// check of a board that is only placed reads a [`Routed::unrouted`].
#[derive(Debug, Clone, PartialEq)]
pub struct Routed {
    placed: Placed,
}

impl Designed {
    /// The board this stage wraps.
    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn board_mut(&mut self) -> &mut Board {
        &mut self.board
    }

    pub fn into_board(self) -> Board {
        self.board
    }
}

impl Placed {
    /// The board of `designed`, its parts where they are: what the placer gives.
    pub fn new(designed: Designed) -> Placed {
        Placed { designed }
    }

    /// A board that was placed before it was read: `dev route`'s saved board, a board imported
    /// from KiCad, a test's board. For the edges that read a whole [`Board`] until the stages
    /// own their fields.
    pub fn from_board(board: Board) -> Placed {
        Placed::new(Designed { board })
    }

    pub fn designed(&self) -> &Designed {
        &self.designed
    }

    /// The board this stage wraps.
    pub fn board(&self) -> &Board {
        &self.designed.board
    }

    pub fn board_mut(&mut self) -> &mut Board {
        &mut self.designed.board
    }

    pub fn into_board(self) -> Board {
        self.designed.board
    }
}

impl Routed {
    /// What the router starts from: `placed`, on which the caller lays the routes file's copper
    /// (`apply_routes`) before the router fills the rest.
    pub fn seed(placed: Placed) -> Routed {
        Routed { placed }
    }

    /// `placed` with no copper but what it holds already: what the design rules check and the
    /// findings of a board that is placed and not routed read.
    pub fn unrouted(placed: Placed) -> Routed {
        Routed { placed }
    }

    pub fn placed(&self) -> &Placed {
        &self.placed
    }

    /// The board this stage wraps.
    pub fn board(&self) -> &Board {
        self.placed.board()
    }

    pub fn board_mut(&mut self) -> &mut Board {
        self.placed.board_mut()
    }

    pub fn into_board(self) -> Board {
        self.placed.into_board()
    }
}

macro_rules! to_board {
    ($($stage:ty),*) => {$(
        impl Deref for $stage {
            type Target = Board;

            fn deref(&self) -> &Board {
                self.board()
            }
        }

        impl DerefMut for $stage {
            fn deref_mut(&mut self) -> &mut Board {
                self.board_mut()
            }
        }
    )*};
}

to_board!(Designed, Placed, Routed);
