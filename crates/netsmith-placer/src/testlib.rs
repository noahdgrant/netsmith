//! What the placer's unit tests build boards from: the same as `netsmith-pcb`'s own fixtures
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

/// The process `name` of std-next's `module` (no thickness stated), with the inner layers of
/// `planes` planes on their nets and the others signal layers, as `netsmith-pcb`'s
/// `rules::four_layer_process` and its siblings have it.
fn layered_process(module: &str, name: &str, planes: &[(usize, &str)]) -> Process {
    let source = process::board_of(&format!("import std::mfg::{module}::{name}"), name, []);
    process::with_planes(process::process_of(&source), planes)
}

/// The LED board on four layers: ground and 3.3 V planes, and the supply net called `3V3`.
pub fn four_layer_design() -> Design {
    let mut design = led_design();
    design.process = Some(layered_process(
        "jlcpcb",
        "FourLayer",
        &[(1, "GND"), (2, "3V3")],
    ));
    design.nets[1].name = "3V3".into();
    design
}

/// The LED board on six layers: GND on the first inner layer, 3V3 on the last, two signal
/// layers between them.
pub fn six_layer_design() -> Design {
    let mut design = led_design();
    design.process = Some(layered_process(
        "jlcpcb",
        "SixLayer",
        &[(1, "GND"), (4, "3V3")],
    ));
    design.nets[1].name = "3V3".into();
    design
}

/// The LED board on ACME's ten layers: ground on the first inner layer, 3.3 V on the last.
pub fn ten_layer_design() -> Design {
    let mut design = led_design();
    design.process = Some(layered_process(
        "acme",
        "TenLayer",
        &[(1, "GND"), (8, "3V3")],
    ));
    design.nets[1].name = "3V3".into();
    design
}
