//! The system view: the boards of a system and the joins of their ports, or the members of
//! one board and the nets they share, read from the traces of what the language's road built
//! ([`super::reset_system`]).

use netsmith_editor::{ApiError, api::SystemView};

use super::analysis::Snapshot;
use super::reset_system;

/// More members than this on one net is a supply or a ground, not a connection.
pub(crate) const MOST_ON_A_NET: usize = 4;

pub fn view(snapshot: &Snapshot, name: &str) -> Result<SystemView, ApiError> {
    // A system is the boards of it, which share its resolve.
    let members = snapshot.reset_system(name);
    if !members.is_empty() {
        return Ok(reset_system::system_view(name, &members));
    }
    let data = snapshot.board(name)?;
    match data.built.trace.reset() {
        Some(trace) => Ok(reset_system::board_view(name, trace)),
        None => Err(ApiError::internal(format!(
            "`{name}` was not built by the language's road"
        ))),
    }
}
