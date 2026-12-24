//! The ported examples (design 6.1): each checks, elaborates and resolves with no error, and
//! picks the part numbers its example's committed lock records when it prefers them.

use std::collections::BTreeMap;

use crate::common::{PORTS, def, errors, example_picks, port_set, project, resolve_port};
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

#[test]
fn every_port_resolves_with_no_error() {
    for &(module, name, stem) in PORTS {
        let checked = port_set(stem);
        let done = resolve(&project(checked), def(checked, module, name));
        assert!(done.elaborated.is_ok(), "{module}::{name} elaborates: {:?}", errors(&done));
        assert_eq!(errors(&done), Vec::new(), "{module}::{name} resolves");
    }
}

/// The order codes the ports invent for the example's invented parts, which the example's
/// lock does not record: its parts had no order table, and a fitted part needs one (06 4.1
/// rule 0).
const INVENTED: &[(&str, &str)] = &[
    ("carrier.mcu", "CONTROLLER-1"),
    ("sensor.sensor", "SPI-SENSOR-1"),
    ("serial.chip", "SERIAL-CHIP-1"),
    // enclosure_sensor's four parts, and the switch, coax jack and receptacle today's std had
    // no part number for (the port's `TactSwitch`, `tests/fixtures/catalogs`).
    ("antenna", "CHIP-ANTENNA-1"),
    ("cell", "FLAT-CELL-1"),
    ("mcu", "MEMORY-1"),
    ("plug", "SENSOR-PLUG-16"),
    ("wp_switch", "TACT-SWITCH-1"),
    ("coax", "SMA-JACK-1"),
    ("usb", "USB-C-POWER-1"),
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

#[test]
fn every_port_can_pick_what_its_example_locks() {
    for &(module, name, stem) in PORTS {
        let done = resolve_port(module, name, stem);
        assert_eq!(errors(&done), Vec::new(), "{module}::{name} resolves");
        let example = example_picks(stem);
        assert_eq!(as_examples(picks(&done), &example), example, "{module}::{name}");
    }
}
