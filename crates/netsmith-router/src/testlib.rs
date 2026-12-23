//! What the router's unit tests build boards from: the same as `netsmith-pcb`'s own fixtures
//! (`board::tests` and `rules` there), which are compiled only into that crate's tests.

use netsmith_core::{Design, Net, Part, PinRef, Process};
use netsmith_pcb::FootprintLibrary;

pub fn fixtures() -> FootprintLibrary {
    FootprintLibrary::at(netsmith_testkit::sample_footprints())
}

fn part(refdes: &str, kind: &str, value: &str, package: Option<&str>) -> Part {
    Part {
        provides: Vec::new(),
        declared_kind: netsmith_testkit::std_kind(kind)
            .and_then(netsmith_core::PartKind::from_word),
        refdes: refdes.into(),
        kind: kind.into(),
        value: value.into(),
        package: package.map(str::to_string),
        path: String::new(),
        pins: Vec::new(),
    }
}

fn net(name: &str, pins: &[(&str, &str)]) -> Net {
    Net {
        name: name.into(),
        pins: pins
            .iter()
            .map(|(r, p)| PinRef {
                refdes: (*r).into(),
                pin: (*p).into(),
            })
            .collect(),
    }
}

/// The `TwoLayer` process at 1.6 mm, as `netsmith-pcb`'s tests have it (`rules::test_process`).
pub fn test_process() -> Process {
    process_of(
        "import std::mfg::jlcpcb::TwoLayer\nimport std::parts::passive::Resistor\nboard T {\n    .process: TwoLayer {\n        .stackup.thickness &= 1.6mm\n    }\n    .r: Resistor\n}\n",
    )
}

/// The same circuit as `examples/led.nsm`.
pub fn led_design() -> Design {
    Design {
        modules: Vec::new(),
        name: "LedExample".into(),
        process: Some(test_process()),
        features: Default::default(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        parts: vec![
            part("D1", "Led", "LED", None),
            part("J1", "Header1x2", "Conn_01x02", None),
            part("R1", "Resistor", "300", Some("0402")),
        ],
        nets: vec![
            net("GND", &[("D1", "1"), ("J1", "2")]),
            net("VCC", &[("J1", "1"), ("R1", "1")]),
            net("net-led.anode", &[("D1", "2"), ("R1", "2")]),
        ],
    }
}

/// The LED board on four layers: ground and 3.3 V planes, and the supply net called `3V3`.
pub fn four_layer_design() -> Design {
    let mut design = led_design();
    design.process = Some(process_of(
        "import std::mfg::jlcpcb::FourLayer\nimport std::parts::passive::Resistor\nboard T {\n    .process: FourLayer {\n        .inner1.net &= \"GND\"\n        .inner2.net &= \"3V3\"\n    }\n    .r: Resistor {\n        .a.net &= \"GND\"\n        .b.net &= \"3V3\"\n    }\n}\n",
    ));
    design.nets[1].name = "3V3".into();
    design
}

/// The process of the one board of `source`, as the check, the solver and the design stage
/// resolve it: what `netsmith_pipeline::build_with` gives, without the netsmith crate.
fn process_of(source: &str) -> Process {
    let checked = netsmith_check::check("t.nsm", source, &netsmith_check::Loader::std());
    assert!(checked.is_ok(), "{}", checked.render());
    let board = &checked.boards[0];
    let solution = netsmith_solve::solve(board, &netsmith_solve::Catalogs::jlcpcb());
    assert!(
        solution.diagnostics.is_empty(),
        "{:?}",
        solution.diagnostics
    );
    netsmith_design::design_board(board, &solution)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .design
        .process
        .expect("the board has a process")
}

/// Two 0402 resistors on the front of a two-layer board poured with GND on both faces: R1 at
/// (8, 8) and R2 at (15, 8), each with pad 1 on GND, and their pads 2 on S.
pub fn poured_board() -> netsmith_pcb::stage::Routed {
    let design = Design {
        modules: Vec::new(),
        name: "Poured".into(),
        process: Some(test_process()),
        features: Default::default(),
        interfaces: Vec::new(),
        notes: Vec::new(),
        parts: vec![
            part("R1", "Resistor", "1k", Some("0402")),
            part("R2", "Resistor", "1k", Some("0402")),
        ],
        nets: vec![
            net("GND", &[("R1", "1"), ("R2", "1")]),
            net("S", &[("R1", "2"), ("R2", "2")]),
        ],
    };
    let mut board =
        crate::board_from_design(&design, &netsmith_kicad::Mapping::standard(), &fixtures())
            .unwrap();
    for (placed, x) in board.designed.parts.iter_mut().zip([8.0, 15.0]) {
        placed.at = netsmith_pcb::Pt::new(x, 8.0);
        placed.rotation = 0.0;
        placed.reference_side = netsmith_pcb::ReferenceSide::default();
    }
    board.designed.outline = netsmith_pcb::Rect::new(
        netsmith_pcb::Pt::new(3.0, 3.0),
        netsmith_pcb::Pt::new(20.0, 13.0),
    );
    for layer in [netsmith_pcb::LayerId::Top, netsmith_pcb::LayerId::Bottom] {
        board.designed.pours.push(netsmith_pcb::BoardPour {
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
    netsmith_pcb::stage::Routed::seed(board)
}
