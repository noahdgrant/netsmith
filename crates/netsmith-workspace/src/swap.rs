//! The editor's swap (issue #800): a part's nearby rows, and the change that chooses one. A
//! board the language's road built is swapped by `swap_reset.rs`: there the rows near a part's
//! pick are offered, and the one chosen is held in the pick lock.

use netsmith_editor::ApiError;
use netsmith_editor::api::{Swap, SwapApply, Swapped};

use super::Workspace;

impl Workspace {
    pub(super) fn swap_of(&self, board: &str, refdes: &str) -> Result<Swap, ApiError> {
        let data = self.fresh().snapshot.board_handle(board)?;
        let trace = data.built.trace.reset().ok_or_else(old_board)?;
        let policy = self.target().policy().map_err(ApiError::internal)?;
        self.reset_swap_of(&data, trace, &policy, refdes)
    }

    pub(super) fn swap_apply(&self, edit: &SwapApply) -> Result<Swapped, ApiError> {
        let _one_at_a_time = self.editing.lock().unwrap_or_else(|e| e.into_inner());
        let (data, stale) = {
            let state = self.fresh();
            let stale = state
                .snapshot
                .boards
                .iter()
                .find(|(b, _)| b.built.label() == edit.board)
                .is_some_and(|(_, stale)| *stale);
            (state.snapshot.board_handle(&edit.board)?, stale)
        };
        if stale {
            return Err(refused(
                "the source does not build, so the board shown is the last good one: fix the problems first",
            ));
        }
        let trace = data.built.trace.reset().ok_or_else(old_board)?;
        let policy = self.target().policy().map_err(ApiError::internal)?;
        self.reset_swap_apply(&data, trace, &policy, edit)
    }
}

fn refused(message: impl Into<String>) -> ApiError {
    ApiError::unprocessable(message, "swap_refused", &[])
}

/// A board of the old road, which the workspace no longer builds.
fn old_board() -> ApiError {
    refused("the board was not built by the language's road, so it has no rows to swap")
}
