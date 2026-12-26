//! The pin file (ADR 0101), which the editor wrote one entry at a time on the old road: a
//! padlock click locked or unlocked a request's pin, and a move put a request on another pin.
//! The old road's check made the pin map those edits were judged against. The language's road
//! keeps the pins in the lock (page 13) and makes no pin map, so every such edit is refused, as
//! it was on that road: the board is looked up, and then the missing pin map is the reason.

use netsmith_editor::ApiError;
use netsmith_editor::api::PinWritten;

use super::Workspace;

/// A choice the pin file's rules do not allow. `422`: the request is well formed, the project
/// is what refuses it.
fn refused(message: impl Into<String>) -> ApiError {
    ApiError::unprocessable(message, "pin_refused", &[])
}

impl Workspace {
    /// Lock, unlock or move one request's entry in the pin file beside the source of `board`:
    /// refused, since no board has a pin map ([`Self::no_pin_map`]).
    pub(super) fn write_pin(&self, board: &str) -> Result<PinWritten, ApiError> {
        Err(self.no_pin_map(board))
    }

    /// Why a pin edit of `board`, or the proposal of `board fab --pins` taken for it, is refused:
    /// there is no such board, or there is and its source has no pin map, which only the check
    /// of 0.12 made.
    pub fn no_pin_map(&self, board: &str) -> ApiError {
        let _one_at_a_time = self.editing.lock().unwrap_or_else(|e| e.into_inner());
        let state = self.fresh();
        match state
            .snapshot
            .boards
            .iter()
            .find(|(b, _)| b.built.label() == board)
        {
            Some((data, _)) => refused(format!("the check made no pin map for `{}`", data.file)),
            None => ApiError::not_found(format!("there is no board `{board}`")),
        }
    }
}
