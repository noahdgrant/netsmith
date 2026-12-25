//! The ported examples (design 6.1): each checks, elaborates and resolves with no error, and
//! picks the part numbers its example's committed lock records when it prefers them.

use std::collections::BTreeMap;

use crate::common::{def, each_port, errors, example_picks, port_set, project, resolve_port};
use netsmith_resolve::resolve;
use netsmith_resolve::Resolved;

/// Each part's picked part number, by its path.
fn picks(done: &Resolved) -> BTreeMap<String, String> {
    let board = &done.elaborated.board;
    let mut out = BTreeMap::new();
    for pick in &done.picks {
        for &inst in &board.orders[pick.order.index()].insts {
            out.insert(board.inst(inst).path.0.clone(), pick.mpn.clone());
        }
    }
    out
}

each_port!(mod every_port_resolves_with_no_error = resolves_with_no_error);

fn resolves_with_no_error((module, name, stem): (&str, &str, &str)) {
    let checked = port_set(stem);
    let done = resolve(&project(checked), def(checked, module, name));
    assert!(done.elaborated.is_ok(), "{module}::{name} elaborates: {:?}", errors(&done));
    assert_eq!(errors(&done), Vec::new(), "{module}::{name} resolves");
}

/// The order codes the ports invent for the example's invented parts, which the example's
/// lock does not record: its parts had no order table, and a fitted part needs one (06 4.1
/// rule 0).
const INVENTED: &[(&str, &str)] = &[
    ("carrier.mcu", "CONTROLLER-1"),
    ("sensor.sensor", "SPI-SENSOR-1"),
    ("serial.chip", "SERIAL-CHIP-1"),
    // enclosure_sensor's four parts, and the switch, coax jack and receptacle today's std had
    // no part number for (the port's `TactSwitch`, the project's `catalogs/`).
    ("antenna", "CHIP-ANTENNA-1"),
    ("cell", "FLAT-CELL-1"),
    ("mcu", "MEMORY-1"),
    ("plug", "SENSOR-PLUG-16"),
    ("wp_switch", "TACT-SWITCH-1"),
    ("coax", "SMA-JACK-1"),
    ("usb", "USB-C-POWER-1"),
    // two_buck's, schematic_bench's and rp2350_minimal's: the invented ICs and connectors of
    // the examples, and the bench's 1.2 Mohm resistor, which no catalog has.
    ("buck_3v3.stage.ic", "BENCH-BUCK-1"),
    ("buck_5v.stage.ic", "BENCH-BUCK-1"),
    ("adc.amp", "DUAL-OPAMP-1"),
    ("adc.r_top", "BENCH-RESISTOR-1M2"),
    ("mcu.mcu", "MCU97-1"),
    ("buck.ic", "BUCK1V8-1"),
    ("ldo.u", "LDO8-1"),
    ("obd.j", "OBD10-1"),
    ("ten.j", "TEN10-1"),
    // easyduino_esp32s3's DevKitC headers, soldered by hand with no part number.
    ("headers", "DEVKITC-HEADERS-1"),
];

/// `picks` as the example's lock keys them, less [`INVENTED`]. A group of one keeps its index in the path
/// (`reg.input_cap[0]`, the design seam's open question 7), where the old path's bank of one
/// was the bare member (`reg.input_cap`); the group's tail (`reg.input_cap[1..]`) stands for
/// the members past its count, of the head's order, and is no part of its own.
fn as_examples(
    picks: BTreeMap<String, String>,
    example: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    picks
        .into_iter()
        .filter(|(path, mpn)| {
            !path.ends_with("..]") && !INVENTED.contains(&(path.as_str(), mpn.as_str()))
        })
        .map(|(path, mpn)| match path.strip_suffix("[0]") {
            Some(bare) if example.contains_key(bare) => (bare.to_string(), mpn),
            _ => (path, mpn),
        })
        .collect()
}

/// The picks that move from the example's lock, each with its port, its path, the old and the
/// new part number, and the reason (`docs/research/checker-open-questions.md`, "Example ports,
/// batch 3"). Each must still move: a pick that is the old one again fails.
const MOVED: &[(&str, &str, &str, &str, &str)] = &[
    (
        "two_buck/two_buck",
        "bulk_a",
        "CL10A106KP8NNNC",
        "CL10A106MA8NRNC",
        "std-next holds a capacitor to its rating (`abs(.bias) <= .max_voltage`, new std step 1: \
         errors are datasheet limits), and VIN reaches 15.8 V: the old pick is rated 10 V, which \
         today's `Capacitor` does not check, so the 25 V row of the same size takes it",
    ),
    (
        "two_buck/two_buck",
        "bulk_b",
        "CL10A106KP8NNNC",
        "CL10A106MA8NRNC",
        "as `bulk_a`",
    ),
    (
        "two_buck/two_buck",
        "bulk_c",
        "CL10A106KP8NNNC",
        "CL10A106MA8NRNC",
        "as `bulk_a`",
    ),
];

each_port!(mod every_port_can_pick_what_its_example_locks = can_pick_what_its_example_locks);

fn can_pick_what_its_example_locks((module, name, stem): (&str, &str, &str)) {
    let done = resolve_port(module, name, stem);
    assert_eq!(errors(done), Vec::new(), "{module}::{name} resolves");
    let mut example = example_picks(stem);
    let new = as_examples(picks(done), &example);
    for &(port, path, old, moved, reason) in MOVED.iter().filter(|m| m.0 == stem) {
        assert_eq!(example.get(path).map(String::as_str), Some(old), "{port} {path}");
        assert_eq!(
            new.get(path).map(String::as_str),
            Some(moved),
            "{port} {path} moves from {old} ({reason})"
        );
        example.insert(path.to_string(), moved.to_string());
    }
    assert_eq!(new, example, "{module}::{name}");
}
