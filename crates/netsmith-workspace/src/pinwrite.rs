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

/// What [`Workspace::apply_pins`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinsApplied {
    /// The pin file, as the project names it (`src/main.pins.toml`).
    pub file: String,
    /// The requests moved, one line each (`x: p00 to p01`). Empty when the file already had
    /// every pin of the proposal, and nothing was written.
    pub moved: Vec<String>,
}

impl Workspace {
    /// Lock, unlock or move one request's entry in the pin file beside the source of `board`:
    /// refused, since no board has a pin map ([`Self::no_pin_map`]).
    pub(super) fn write_pin(&self, board: &str) -> Result<PinWritten, ApiError> {
        Err(self.no_pin_map(board))
    }

    /// Take the pins of a proposal (`pins.proposed.toml`) for `board`: refused, since no board
    /// has a pin map ([`Self::no_pin_map`]). Vestigial: its one caller, the command line's
    /// `pins` commands, goes with it in switch PR 2, step 3a.
    pub fn apply_pins(&self, board: &str, _proposal: &str) -> Result<PinsApplied, ApiError> {
        Err(self.no_pin_map(board))
    }

    /// Why a pin edit of `board` is refused: there is no such board, or there is and its source
    /// has no pin map, which only the old road's check made.
    fn no_pin_map(&self, board: &str) -> ApiError {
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
