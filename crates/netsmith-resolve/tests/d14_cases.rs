//! Cases (P6; 14 4.1, design 3.8): each case's narrowings over the box, its sources off, its
//! regulators regulating, tracking or off, the reverse paths, the operating point again, and
//! the nets no source that is on reaches.
//!
//! Awaiting the owner's review: this file reports no message of its own beyond
//! `d07_ranges.rs`'s.

use netsmith_elaborate::model::CaseId;
use netsmith_resolve::internals::dc::{BUDGET, COLLAPSE, Ranges, case_point};
use netsmith_resolve::model::{DcOracle, DcQ, DcResult};

use crate::common::{BOARDS, mine, with_resolved};
use crate::d07_ranges::{Fx, assert_exact};

fn case(fx: &Fx, name: &str) -> (DcResult, Vec<netsmith_semantics::Diagnostic>, netsmith_resolve::Work) {
    let c = fx
        .b()
        .cases
        .iter()
        .position(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"));
    case_point(
        &fx.checked.program,
        fx.b(),
        fx.done.system.as_ref(),
        &fx.graph,
        &fx.netlist,
        &fx.sub,
        CaseId::new(c),
    )
}

#[test]
fn unplugged_the_sensor_nodes_supply_nets_are_off() {
    let fx = Fx::board("src::boards::sensor_node", "SensorNode");
    let base = Ranges::new(fx.b(), &fx.graph, &fx.netlist).result(&fx.sub);
    assert!(base.off_nets.is_empty(), "{:?}", base.off_nets);
    let (dc, _, _) = case(&fx, "unplugged");
    for pin in [".vin.pos", ".v3v3.pos", ".reg.ic.sw.pos", ".led.anode"] {
        assert!(dc.off_nets.contains(&fx.net(pin)), "{pin}: {:?}", dc.off_nets);
    }
}

/// Page 14's `Logger` (`fx::boards::logger`). The monitor states its supply current
/// (`fx::parts::SupplyMonitor`): with none, the 3.3 V rail's network would wait for it once
/// the regulator no longer holds the rail.
const LOGGER: &str = r#"
import proof::sources::Rail
import proof::passive::Resistor
import fx::parts::{CoinCell, SupplyMonitor, UsbPower, Zdiode, Zload, Zreg33}

board Logger {
    .usb: UsbPower
    .cell: CoinCell
    .reg: Zreg33
    .backup: Zdiode
    .mon: SupplyMonitor
    .mon_top: Resistor { .mpn &= "0402WGF4702TCE" }
    .mon_bottom: Resistor { .mpn &= "0402WGF2202TCE" }
    .load: Zload
    .v3v3: Rail { .pos.net &= "3V3" }

    .usb.vbus ~ .reg.vin
    .reg.vout ~ .v3v3
    .v3v3 ~ .load.vdd
    .v3v3 ~ .mon.vdd
    .cell.rail.pos ~> .backup ~> .v3v3.pos
    .cell.rail.neg ~ .v3v3.neg
    .usb.vbus.pos ~> .mon_top ~> .mon.det.line ~> .mon_bottom ~> .usb.vbus.neg

    case backup {
        .usb.on &= false
    }
}
"#;

fn logger() -> Fx {
    let mut fx = Fx::inline(LOGGER, "Logger");
    fx.set(".mon_top.resistance", 47e3, 47e3)
        .set(".mon_bottom.resistance", 22e3, 22e3);
    fx
}

#[test]
fn in_the_base_state_the_regulator_holds_the_rail_and_the_backup_diode_blocks() {
    let fx = logger();
    let mut ranges = Ranges::new(fx.b(), &fx.graph, &fx.netlist);
    let v3 = ranges.bounds(fx.voltage(".v3v3.pos", ".v3v3.neg"), &fx.sub);
    assert_exact(v3, 3.234, 3.366);
    let backup = ranges.bounds(DcQ::PinCurrent(fx.pin(".backup.anode")), &fx.sub);
    assert_exact(backup, 0.0, 0.0);
}

#[test]
fn in_backup_the_cell_feeds_the_rail_and_the_body_diode_feeds_the_monitor() {
    let fx = logger();
    let (dc, notes, work) = case(&fx, "backup");
    assert!(notes.is_empty(), "{notes:?}");
    assert!(work.dc_solves > 0, "{work:?}");
    assert!(dc.off_nets.is_empty(), "{:?}", dc.off_nets);
    // The cell through the Schottky: 2.8V..3.2V less 0.2V..0.45V.
    let v3 = dc.voltages[&(fx.net(".v3v3.pos"), fx.net(".v3v3.neg"))];
    assert_exact(v3, 2.8 - 0.45, 3.2 - 0.2);
    // The rail feeds the regulator's input from behind, through its body diode.
    let vin = dc.voltages[&(fx.net(".usb.vbus.pos"), fx.net(".usb.vbus.neg"))];
    assert_exact(vin, 2.8 - 0.45 - 0.9, 3.2 - 0.2 - 0.4);
    // The monitor's divider reads it: the rail less the body diode over 69 kohm.
    let divider = dc.pin_currents[&fx.pin(".mon_top.a")];
    assert_exact(divider, (2.8 - 0.45 - 0.9) / 69e3, (3.2 - 0.2 - 0.4) / 69e3);
    // The cell gives the load, the monitor and the divider: the load's current, a little more.
    let cell = dc.pin_currents[&fx.pin(".cell.rail.pos")];
    let inner = cell.inner.expect("an inner bound");
    assert!(inner.hi < -0.1 && inner.lo > -0.5 - 1e-3, "{cell:?}");
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for &(module, name) in BOARDS {
        let (found, solved, cases) = with_resolved(module, name, |done| {
            let found = mine(done, &[BUDGET, COLLAPSE]);
            (found, done.cases.len(), done.elaborated.board.cases.len())
        });
        assert!(found.is_empty(), "{module}::{name}: {found:?}");
        // Every case of the board is solved.
        assert_eq!(solved, cases, "{module}::{name}");
    }
}

const LOW: &str = r#"
import proof::sources::Rail
import fx::parts::{UsbPower, Zload, Zreg33}

board Low {
    .usb: UsbPower
    .reg: Zreg33
    .load: Zload
    .usb.vbus ~ .reg.vin
    .reg.vout ~ .load.vdd

    case sagging {
        .usb.vbus.voltage &= 2.9V..3.1V
    }
}
"#;

#[test]
fn a_regulator_whose_input_falls_below_its_output_tracks_it() {
    // Open question 15: with no `dropout:` operand, a tracking output is anywhere from 0 V to
    // the lower of its value and its input.
    let fx = Fx::inline(LOW, "Low");
    let mut ranges = Ranges::new(fx.b(), &fx.graph, &fx.netlist);
    let out = fx.voltage(".reg.vout.pos", ".reg.vin.neg");
    assert_exact(ranges.bounds(out, &fx.sub), 3.234, 3.366);
    let (dc, _, _) = case(&fx, "sagging");
    let key = (fx.net(".reg.vout.pos"), fx.net(".reg.vin.neg"));
    let v = dc
        .voltages
        .get(&key)
        .or_else(|| dc.voltages.get(&(key.0, fx.net(".reg.vout.neg"))))
        .copied()
        .unwrap_or_else(|| panic!("{:?}", dc.voltages.keys()));
    assert_exact(v, 0.0, 3.1);
    // The supply's narrowing replaces its stated range.
    let vin = dc.voltages[&(fx.net(".usb.vbus.pos"), fx.net(".usb.vbus.neg"))];
    assert_exact(vin, 2.9, 3.1);
}

const DEFAULTED: &str = r#"
import proof::sources::Rail
import proof::passive::Resistor

/// A supply whose voltage is a default. Invented.
part Zsrc {
    .vbus: Rail
    .vbus.voltage ?= 5V +/- 10%
    .on: Bool
    .on ?= true
    pins {
        .vbus.pos  power  "VBUS"  "1"
        .vbus.neg  power  "GND"   "2"
    }
    dc source(rail: .vbus, on: .on)
    order (.mpn) {
        "ZSRC-1" source "invented"
    }
}

board T {
    .u: Zsrc
    .r: Resistor { .mpn &= "0402WGF4702TCE" }
    .u.vbus.pos ~> .r ~> .u.vbus.neg

    case low {
        .u.vbus.voltage &= 3V..5V
    }
}
"#;

#[test]
fn a_cases_narrowing_replaces_a_default_rather_than_meeting_it() {
    let mut fx = Fx::inline(DEFAULTED, "T");
    fx.set(".r.resistance", 47e3, 47e3);
    let (dc, _, _) = case(&fx, "low");
    let pair = (fx.net(".u.vbus.pos"), fx.net(".u.vbus.neg"));
    let v = dc.voltages.get(&pair).copied().expect("a voltage");
    assert_exact(v, 3.0, 5.0);
}

/// A source whose `on:` nothing states: a `Bool` left either. Invented.
const EITHER: &str = r#"
import proof::sources::Rail
import proof::passive::Resistor

part Zplug {
    .vbus: Rail
    .vbus.voltage &= 5V
    .on: Bool

    pins {
        .vbus.pos  power  "VBUS"  "1"
        .vbus.neg  power  "GND"   "2"
    }

    dc source(rail: .vbus, on: .on)

    order (.mpn) {
        "ZPLUG-1"  source "invented for netsmith's solver tests"
    }
}

board T {
    .usb: Zplug
    .r: Resistor { .mpn &= "0402WGF2202TCE" }
    .usb.vbus.pos ~> .r ~> .usb.vbus.neg
    check .r.current >= 100uA
        else warning "{self}: the load can draw as little as {.r.current}"
}
"#;

#[test]
fn an_on_that_may_be_either_is_judged_on_and_off() {
    // The owner's decision of 2026-12-22: the DC is the hull of the source on and off, and the
    // check is judged over both, so it fails in the off state.
    let (checked, done) = crate::common::resolve_with(EITHER, "T");
    let b = &done.elaborated.board;
    let net = |path: &str| {
        let pin = (0..b.pins.len())
            .map(netsmith_elaborate::model::PinId::new)
            .find(|&p| netsmith_resolve::messages::pin_path(&checked.program, b, p) == path)
            .unwrap();
        b.pin(pin).net
    };
    let (pos, neg) = (net(".usb.vbus.pos"), net(".usb.vbus.neg"));
    let v = done
        .dc
        .voltages
        .get(&(pos, neg))
        .copied()
        .unwrap_or_else(|| panic!("{:?}", done.dc.voltages));
    assert!(v.outer.lo <= 0.0 && v.outer.hi >= 5.0, "{v:?}");
    assert_eq!(
        mine(&done, &["09-check"])
            .into_iter()
            .filter(|(m, _)| m.starts_with("T: "))
            .collect::<Vec<_>>(),
        vec![(
            "T: the load can draw as little as 0A..229.568uA".to_string(),
            "09-check"
        )]
    );
    // Stated on, it is one state: the check holds.
    let on = EITHER.replace("    .usb: Zplug\n", "    .usb: Zplug { .on &= true }\n");
    let (_, done) = crate::common::resolve_with(&on, "T");
    assert!(
        !crate::common::messages(&done)
            .iter()
            .any(|(m, _)| m.starts_with("T: the load")),
        "{:#?}",
        done.diagnostics
    );
}
