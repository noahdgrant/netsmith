//! The power tree of a board or system of the editor's snapshot (ADR 0007, ADR 0014), read from
//! the resolve of what was built (`netsmith_pipeline::power::tree`), which the
//! build also asks for the issues that stop it.

use netsmith_editor::{ApiError, api::PowerTree};
use netsmith_pipeline::power::tree as power_tree;

use super::analysis::Snapshot;

/// The power tree of a board by its name, or of a system by its name, which shows every
/// board in it and the joins between them.
pub fn tree(snapshot: &Snapshot, name: &str) -> Result<PowerTree, ApiError> {
    // A system is the boards of it, which share its resolve.
    let members = snapshot.system_traces(name);
    if !members.is_empty() {
        let mut tree = power_tree::system_tree(&members);
        tree.title = name.to_string();
        return Ok(tree);
    }
    let data = snapshot.board(name)?;
    let mut tree = power_tree::board_tree(&data.built.trace);
    tree.title = name.to_string();
    Ok(tree)
}
