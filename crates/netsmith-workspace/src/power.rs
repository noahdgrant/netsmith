//! The power tree of a board or system of the editor's snapshot (ADR 0007, ADR 0014), read from
//! the resolve of what the language's road built (`netsmith_pipeline::power::reset`), which the
//! build also asks for the issues that stop it.

use netsmith_editor::{ApiError, api::PowerTree};
use netsmith_pipeline::power::reset;

use super::analysis::Snapshot;

/// The power tree of a board by its name, or of a system by its name, which shows every
/// board in it and the joins between them.
pub fn tree(snapshot: &Snapshot, name: &str) -> Result<PowerTree, ApiError> {
    // A system is the boards of it, which share its resolve.
    let members = snapshot.reset_system(name);
    if !members.is_empty() {
        let mut tree = reset::system_tree(&members);
        tree.title = name.to_string();
        return Ok(tree);
    }
    let data = snapshot.board(name)?;
    let trace = data.built.trace.reset().ok_or_else(|| {
        ApiError::internal(format!("`{name}` was not built by the language's road"))
    })?;
    let mut tree = reset::board_tree(trace);
    tree.title = name.to_string();
    Ok(tree)
}
