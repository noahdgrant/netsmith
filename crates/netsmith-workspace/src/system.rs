//! The system view: the boards of a system and the joins of their ports, or the members of
//! one board and the nets they share, read from the traces of what was built
//! ([`super::system_view`]).

use netsmith_editor::{ApiError, api::SystemView};

use super::analysis::Snapshot;
use super::system_view;

/// More members than this on one net is a supply or a ground, not a connection.
pub(crate) const MOST_ON_A_NET: usize = 4;

pub fn view(snapshot: &Snapshot, name: &str) -> Result<SystemView, ApiError> {
    // A system is the boards of it, which share its resolve.
    let members = snapshot.system_traces(name);
    if !members.is_empty() {
        return Ok(system_view::system_view(name, &members));
    }
    let data = snapshot.board(name)?;
    Ok(system_view::board_view(name, &data.built.trace))
}
