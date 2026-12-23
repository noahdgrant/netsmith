//! What a public reader of a stage takes until its callers hold that stage (step c4 of
//! `docs/research/staged-board-design.md`).
//!
//! A function of this crate reads the least stage it needs, [`Designed`], [`Placed`] or
//! [`Routed`]. The callers in the command line, the workspace and the tools still hold a whole
//! [`Board`] until their own steps (c5, c6), and the tests of this crate do too. So a public
//! reader those callers reach takes `&dyn AsStage<S>`: a caller that holds the stage, or a later
//! one, lends it, and a caller that holds a [`Board`] (or a [`Placed`] where a [`Routed`] is
//! read) gives a copy read as the stage. The copies are the delegates of the plan, the `&Board`
//! functions of the old signatures: step f deletes the impls that copy, and the callers that
//! still need one then fail to compile. Inside this crate a caller lends what it holds, but for
//! [`crate::pcb_picture::put_copper_from`], which is given a whole board to put copper on.

use std::borrow::Cow;

use netsmith_pcb::Board;
use netsmith_pcb::stage::{Designed, Placed, Routed};

/// A board that can be read as the stage `S`.
pub trait AsStage<S: Clone> {
    /// This board as `S`: lent when it is `S` or a later stage, a copy when it is not.
    fn as_stage(&self) -> Cow<'_, S>;
}

impl AsStage<Designed> for Designed {
    fn as_stage(&self) -> Cow<'_, Designed> {
        Cow::Borrowed(self)
    }
}

impl AsStage<Designed> for Placed {
    fn as_stage(&self) -> Cow<'_, Designed> {
        Cow::Borrowed(self.designed())
    }
}

impl AsStage<Designed> for Routed {
    fn as_stage(&self) -> Cow<'_, Designed> {
        Cow::Borrowed(self.designed())
    }
}

/// A delegate: the board as designed, copied. A `Designed` is made only inside its `Placed`
/// until the stages own their fields, so it is copied out of one.
impl AsStage<Designed> for Board {
    fn as_stage(&self) -> Cow<'_, Designed> {
        Cow::Owned(Placed::from_board(self.clone()).designed().clone())
    }
}

impl AsStage<Placed> for Placed {
    fn as_stage(&self) -> Cow<'_, Placed> {
        Cow::Borrowed(self)
    }
}

impl AsStage<Placed> for Routed {
    fn as_stage(&self) -> Cow<'_, Placed> {
        Cow::Borrowed(self.placed())
    }
}

/// A delegate: the board as placed, copied.
impl AsStage<Placed> for Board {
    fn as_stage(&self) -> Cow<'_, Placed> {
        Cow::Owned(Placed::from_board(self.clone()))
    }
}

impl AsStage<Routed> for Routed {
    fn as_stage(&self) -> Cow<'_, Routed> {
        Cow::Borrowed(self)
    }
}

/// A delegate: a placed board read with the copper it holds, copied.
impl AsStage<Routed> for Placed {
    fn as_stage(&self) -> Cow<'_, Routed> {
        Cow::Owned(Routed::unrouted(self.clone()))
    }
}

/// A delegate: the board read with the copper it holds, copied.
impl AsStage<Routed> for Board {
    fn as_stage(&self) -> Cow<'_, Routed> {
        Cow::Owned(Routed::unrouted(Placed::from_board(self.clone())))
    }
}

impl<S: Clone, T: AsStage<S> + ?Sized> AsStage<S> for &T {
    fn as_stage(&self) -> Cow<'_, S> {
        (**self).as_stage()
    }
}

impl<S: Clone, T: AsStage<S> + ?Sized> AsStage<S> for &mut T {
    fn as_stage(&self) -> Cow<'_, S> {
        (**self).as_stage()
    }
}

/// A board a caller holds as maybe a copy of its own (`routes route --corner` styles one).
impl<S: Clone, T: AsStage<S> + Clone> AsStage<S> for Cow<'_, T> {
    fn as_stage(&self) -> Cow<'_, S> {
        (**self).as_stage()
    }
}

/// `board`, owned, as routed with the copper it holds: for the boards this crate builds whole.
pub(crate) fn routed(board: Board) -> Routed {
    Routed::unrouted(Placed::from_board(board))
}
