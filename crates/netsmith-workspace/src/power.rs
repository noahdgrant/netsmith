//! The power tree of a board or system of the editor's snapshot (ADR 0007, ADR 0014). The tree is
//! read from the solved model by `netsmith_pipeline::power`, which the build also asks for the
//! issues that stop it; a board the reset road built, from its resolve (`power::reset`).

use netsmith_check::InstId;
use netsmith_editor::{ApiError, api::PowerTree};
use netsmith_pipeline::Trace;
use netsmith_pipeline::power::{board_tree, reset, system_tree};

use super::analysis::Snapshot;

/// The power tree of a board by its name, or of a system by its name, which shows every
/// board in it and the joins between them.
pub fn tree(snapshot: &Snapshot, name: &str) -> Result<PowerTree, ApiError> {
    if let Some(system) = snapshot.system(name) {
        let solved = &system.solved;
        let mut tree = system_tree(&solved.model, &solved.sources, &solved_scopes(solved));
        tree.title = name.to_string();
        return Ok(tree);
    }
    // A system the reset road built is the boards of it, which share its resolve.
    let members: Vec<(String, &netsmith_pipeline::ResetTrace)> = snapshot
        .boards
        .iter()
        .filter(|(b, _)| b.built.system.as_deref() == Some(name))
        .filter_map(|(b, _)| match &b.built.trace {
            Trace::Reset(trace) => Some((b.built.board.clone(), trace)),
            Trace::Old(_) => None,
        })
        .collect();
    if !members.is_empty() {
        let mut tree = reset::system_tree(&members);
        tree.title = name.to_string();
        return Ok(tree);
    }
    let data = snapshot.board(name)?;
    let mut tree = match &data.built.trace {
        Trace::Old(trace) => board_tree(&trace.model, &trace.sources),
        Trace::Reset(trace) => reset::board_tree(trace),
    };
    tree.title = name.to_string();
    Ok(tree)
}

/// The scope of each board of a solved system: its instance and its name in the system.
pub(crate) fn solved_scopes(
    solved: &netsmith_pipeline::SolvedSystem,
) -> Vec<(InstId, Option<String>)> {
    solved
        .boards
        .iter()
        .map(|(member, _, inst)| (*inst, Some(member.clone())))
        .collect()
}
