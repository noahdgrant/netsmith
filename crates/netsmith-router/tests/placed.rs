//! A placed board written to JSON and read back is the same board, and routes to the same
//! copper (`netsmith board fab --save-placed` and `netsmith dev route`).

use netsmith_pcb::stage::Routed;
use netsmith_router::route;

use crate::seeded::Seeded;
use crate::common;

/// `board` written and read back. The board's JSON holds no design (`dev route`'s file holds
/// it beside the board), so the design is given back as that file gives it.
fn round_trip(board: &Routed) -> Routed {
    let text = serde_json::to_string(board).unwrap();
    let mut read = serde_json::from_str::<netsmith_pcb::stage::Routed>(&text)
        .unwrap_or_else(|e| panic!("{}: {e}", board.placed.designed.name));
    read.placed.designed.design = board.placed.designed.design.clone();
    read.seeded()
}

#[test]
fn a_placed_board_read_back_is_equal_and_routes_to_the_same_copper() {
    let mut boards: Vec<Routed> = ["led", "status_indicator", "linear_regulator"]
        .iter()
        .map(|name| common::example_board(name, &common::fixtures()).seeded())
        .collect();
    boards.extend(crate::seeded::all(common::hard_boards(2)));
    // A footprint the generator made carries its package's shape (for the 3D view).
    let mut generated = common::hard_boards(1).remove(0).seeded();
    for part in &mut generated.placed.designed.parts {
        part.footprint =
            netsmith_pcb::generated_footprint("Resistor_SMD:R_0402_1005Metric").unwrap();
    }
    boards.push(generated);
    assert!(
        boards
            .iter()
            .flat_map(|b| &b.placed.designed.parts)
            .any(|p| p.footprint.package.is_some()),
        "one board has a generated footprint"
    );
    for board in boards {
        let mut read = round_trip(&board);
        assert_eq!(read, board, "{}", board.placed.designed.name);
        let mut original = board.clone();
        let left = route(&mut original);
        assert_eq!(route(&mut read).lines, left.lines, "{}", board.placed.designed.name);
        assert!(!original.tracks.is_empty(), "{}", board.placed.designed.name);
        assert_eq!(read.tracks, original.tracks, "{}", board.placed.designed.name);
        assert_eq!(read.vias, original.vias, "{}", board.placed.designed.name);
        assert_eq!(read.kicad_pcb(), original.kicad_pcb(), "{}", board.placed.designed.name);
        // A routed board reads back too.
        assert_eq!(round_trip(&original), original, "{}", board.placed.designed.name);
    }
}

#[test]
fn a_four_layer_board_with_planes_reads_back_equal() {
    let mut board = common::hard_boards(1).remove(0).seeded();
    board.placed.designed.process = common::four_layer_process();
    board.placed.designed.rules = netsmith_pcb::Rules::for_process(&board.placed.designed.process).unwrap();
    board.placed.designed.planes = vec![
        netsmith_pcb::Plane {
            layer: netsmith_pcb::LayerId::Inner(1),
            net: "N0".into(),
        },
        netsmith_pcb::Plane {
            layer: netsmith_pcb::LayerId::Inner(2),
            net: "N1".into(),
        },
    ];
    assert_eq!(round_trip(&board), board);
}
