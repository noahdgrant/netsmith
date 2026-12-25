//! What the router's unit tests build boards from: the same as `netsmith-pcb`'s own fixtures
//! (`board::tests` and `rules` there), which are compiled only into that crate's tests.

use netsmith_core::{Design, Net, Part, PinRef, Process};
use netsmith_pcb::FootprintLibrary;

// The new road's processes, shared with the integration tests (`tests/common`).
#[path = "../../netsmith-placer/tests/common/process.rs"]
mod process;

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

/// The `TwoLayer` process at 1.6 mm, as `netsmith-pcb`'s tests have it (`rules::test_process`),
/// from the new road (`process::process_of`).
pub fn test_process() -> Process {
    process::process_of(&process::board_of(
        "import std::mfg::jlcpcb::TwoLayer",
        "TwoLayer",
        [".stackup.thickness &= 1.6mm"],
    ))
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
    let source = process::board_of("import std::mfg::jlcpcb::FourLayer", "FourLayer", []);
    design.process = Some(process::with_planes(
        process::process_of(&source),
        &[(1, "GND"), (2, "3V3")],
    ));
    design.nets[1].name = "3V3".into();
    design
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
    for (placed, x) in board.poses.iter_mut().zip([8.0, 15.0]) {
        placed.set_at_mm(netsmith_pcb::Pt::new(x, 8.0));
        placed.set_rotation(0.0);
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
