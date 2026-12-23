//! The per-net table of a board as netsmith has it (issue #1223): `netsmith_fab::NetTable` of
//! the board file `fab` writes, with the board's diff pairs and each pair's skew limit, and its
//! groups of nets matched in length (which the file does not hold, issue #1234). `netsmith board nets` prints it and the
//! editor's PCB summary shows it.

use netsmith_fab::NetTable;
use netsmith_geom::Artwork;
use netsmith_pcb::stage::Routed;

use crate::staged::AsStage;

/// The table of `board`'s copper as it stands.
pub fn of_board(board: &dyn AsStage<Routed>) -> Result<NetTable, String> {
    let board = board.as_stage();
    let board: &Routed = &board;
    let art = Artwork::parse(&board.kicad_pcb()).map_err(|e| e.to_string())?;
    Ok(NetTable::of(
        &art,
        &board.diff_pairs_with_skew(),
        &board.intent().length_groups,
    )
    .with_paths(
        &board.intent().track_paths,
        &board
            .intent()
            .track_paths
            .iter()
            .map(|p| board.track_path_loss(p))
            .collect::<Vec<_>>(),
    ))
}
