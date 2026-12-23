//! The power stage of each switching regulator of a board as netsmith has it (issue #1585):
//! [`netsmith_fab::power_stage`] of the board file `fab` writes, with the board's regulators
//! ([`netsmith_pcb::Board::regulators`], from [`netsmith_core::switching_regulators`]) and the
//! keepout of the board's process.
//! `board nets --power-stage` prints it; `board drc` and `fab` note its foreign copper
//! through `netsmith_fab::check`.

use netsmith_core::Process;
use netsmith_fab::power_stage::{DEFAULT_SWITCH_NODE_KEEPOUT, PowerStage};
use netsmith_geom::Artwork;
use netsmith_pcb::stage::Routed;

use crate::staged::AsStage;

/// How near foreign copper may come to a switch node on a board of `process`, in mm: its
/// `.switch_node_keepout`, or 1 mm when it states none.
pub fn keepout(process: &Process) -> f64 {
    process
        .switch_node_keepout
        .unwrap_or(DEFAULT_SWITCH_NODE_KEEPOUT)
}

/// The power stages of `board`'s switching regulators on its copper as it stands.
pub fn of_board(board: &dyn AsStage<Routed>) -> Result<Vec<PowerStage>, String> {
    let board = board.as_stage();
    let board: &Routed = &board;
    let regulators = &board.regulators();
    if regulators.is_empty() {
        return Ok(Vec::new());
    }
    let art = Artwork::parse(&board.kicad_pcb()).map_err(|e| e.to_string())?;
    Ok(netsmith_fab::power_stage::of(
        &art,
        regulators,
        keepout(&board.process),
    ))
}
