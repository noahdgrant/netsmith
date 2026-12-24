//! A pour's fill joins its net's pads from the start (issue #1770): on a two-layer board poured
//! with ground on both faces, the router routes no ground track the fills make needless, and it
//! starts from the connections `routes show` lists (`Ratsnest::of`).

use netsmith_pcb::stage::Routed;
use netsmith_core::{Design, Net, Part, PinRef};
use netsmith_pcb::{BoardPour, LayerId, Pt, Ratsnest, Rect};
use netsmith_router::{RouteOptions, route_with};

use crate::seeded::Seeded;
use crate::common;

/// Three two-pin headers (through hole) and two 0402 resistors (on the front) in a row, each with
/// a pad on GND, and two signals between them, with GND poured on both faces.
fn board() -> Routed {
    let part = |refdes: &str, kind: &str, package: Option<&str>| Part {
        provides: Vec::new(),
        declared_kind: netsmith_testkit::std_kind(kind)
            .and_then(netsmith_core::PartKind::from_word),
        refdes: refdes.into(),
        kind: kind.into(),
        value: if kind == "Resistor" { "1k" } else { "Conn_01x02" }.into(),
        package: package.map(str::to_string),
        path: String::new(),
        pins: Vec::new(),
    };
    let net = |name: &str, pads: &[(&str, &str)]| Net {
        name: name.into(),
        pins: pads
            .iter()
            .map(|(r, p)| PinRef {
                refdes: (*r).into(),
                pin: (*p).into(),
            })
            .collect(),
    };
    let places = [
        ("J1", 6.0, 8.0),
        ("J2", 12.0, 8.0),
        ("J3", 18.0, 8.0),
        ("R1", 9.0, 14.0),
        ("R2", 15.0, 14.0),
    ];
    let design = Design {
        modules: Vec::new(),
        name: "PourJoins".into(),
        process: Some(common::process_with(&[])),
        features: Default::default(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        parts: vec![
            part("J1", "Header1x2", None),
            part("J2", "Header1x2", None),
            part("J3", "Header1x2", None),
            part("R1", "Resistor", Some("0402")),
            part("R2", "Resistor", Some("0402")),
        ],
        nets: vec![
            net(
                "GND",
                &[
                    ("J1", "2"),
                    ("J2", "2"),
                    ("J3", "2"),
                    ("R1", "1"),
                    ("R2", "1"),
                ],
            ),
            net("S1", &[("J1", "1"), ("R1", "2")]),
            net("S2", &[("J3", "1"), ("R2", "2")]),
        ],
    };
    let mut board = netsmith_placer::board_from_design(
        &design,
        &netsmith_kicad::Mapping::standard(),
        &common::fixtures(),
    )
    .unwrap();
    for (part, placed) in board.poses_mut() {
        let (_, x, y) = places.iter().find(|(r, ..)| *r == part.refdes).unwrap();
        placed.set_at_mm(Pt::new(*x, *y));
        placed.set_rotation(0.0);
        placed.reference_side = netsmith_pcb::ReferenceSide::default();
    }
    board.designed.outline = Rect::new(Pt::new(2.0, 3.0), Pt::new(22.0, 18.0));
    for layer in [LayerId::Top, LayerId::Bottom] {
        board.designed.pours.push(BoardPour {
            layer,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
    }
    board.seeded()
}

fn pours(board: &Routed) -> Vec<(LayerId, String)> {
    board
        .placed.designed.pours
        .iter()
        .map(|p: &BoardPour| (p.layer, p.net.clone()))
        .collect()
}

#[test]
fn the_router_starts_from_what_routes_show_lists_and_routes_no_track_the_fills_join() {
    let mut board = board();
    assert_eq!(
        pours(&board),
        [
            (LayerId::Top, "GND".to_string()),
            (LayerId::Bottom, "GND".to_string())
        ]
    );
    // Without the fills, ground needs four lines between its five pads.
    let gnd = |r: &Ratsnest| r.lines.iter().filter(|l| l.net == "GND").count();
    assert_eq!(gnd(&board.ratsnest_without_pour_fills()), 4);
    // The fills join them: `routes show` lists none, and the router starts from the same list.
    let shown = board.ratsnest();
    assert_eq!(gnd(&shown), 0, "{:?}", shown.lines);
    assert_eq!(board.router_ratsnest(), shown);
    assert_eq!(shown.len(), 2, "the two signals");

    let routing = route_with(&mut board, RouteOptions::default());
    assert!(routing.left.is_empty(), "{:?}", routing.left);
    let ground: Vec<_> = board.tracks.iter().filter(|t| t.net == "GND").collect();
    assert!(ground.is_empty(), "ground tracks the fills make needless: {ground:?}");
    assert!(board.ratsnest().is_empty());
    // netsmith's own check finds every pad joined, and no relief starved.
    let report = netsmith_geom::drc_check(
        &board.kicad_pcb(),
        Some(&board.designed().kicad_pro()),
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let errors: Vec<String> = report.errors().map(|f| f.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
}
