//! Currents and track widths (design 4.7): each net's current from the DC analysis, the pins
//! below their net's, the branches a source states, their IPC-2221 widths at the process's
//! copper, and the note of a net whose tracks are sized for part of its current. The ported
//! examples are held to the committed design files' currents (`examples/<stem>.design.json`)
//! within 1e-9, matched by their pads, since an unnamed net is named otherwise (design 6.2).

use std::collections::BTreeSet;

use netsmith_core::{CurrentFrom, Design, Process};
use netsmith_realize::{Held, Realized, realize};

use crate::common::{errors, messages, ports, resolve_port, resolve_with_std};

/// The committed design file of `examples/<stem>.design.json`, as JSON.
fn committed(stem: &str) -> serde_json::Value {
    let path = crate::common::manifest_dir().join(format!("../../examples/{stem}.design.json"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let file: serde_json::Value = serde_json::from_str(&text).expect("a design file");
    file[0].clone()
}

/// The process the committed file of `stem` gives (design 6.1).
fn process_of(stem: &str) -> Process {
    serde_json::from_value(committed(stem)["process"].clone()).expect("a process")
}

/// Realizes the ported example `name` of `module` with its committed file's process.
fn port(module: &str, name: &str, stem: &str) -> Realized {
    let done = resolve_port(module, name, stem);
    let process = process_of(stem);
    let mut realized = realize(ports(), done, &Held::new(), Some(&process))
        .unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    realized.remove(0)
}

/// Realizes the inline board `T` with the led example's process.
fn inline(src: &str) -> Realized {
    let (checked, done) = resolve_with_std(src, "T");
    assert!(done.is_ok(), "{:?}", errors(&done));
    let mut realized = realize(&checked, &done, &Held::new(), Some(&process_of("led")))
        .unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    realized.remove(0)
}

/// The pads of the net named `net` of `design`, as `refdes:pad`.
fn pads(design: &Design, net: &str) -> BTreeSet<String> {
    let net = design.nets.iter().find(|n| n.name == net).expect("the net");
    net.pins
        .iter()
        .map(|p| format!("{}:{}", p.refdes, p.pin))
        .collect()
}

/// The pads of the committed file's net `net`.
fn old_pads(old: &serde_json::Value, net: &str) -> BTreeSet<String> {
    let net = old["nets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == net)
        .expect("the old net");
    net["pins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| format!("{}:{}", p["refdes"].as_str().unwrap(), p["pin"].as_str().unwrap()))
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    within(a, b, 1e-9)
}

fn within(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * a.abs().max(b.abs())
}

/// How near the committed currents must be. The old file's own two readings of one current
/// differ by 1.1e-9: the LED's 10.560146923783289 mA on `VCC` and `GND` (a sum) and its
/// 10.560146935343436 mA on the LED's net (the old DC analysis). The new analysis's outer
/// bound, 10.56014692379385 mA, is within 1e-12 of the first and 1.1e-9 of the second.
const OLD_SPREAD: f64 = 2e-9;

/// Each net current of the committed file has one on the new design's net of the same pads,
/// equal within 1e-9 with its width and vias; the new design has no other.
fn same_net_currents(stem: &str, new: &Realized) {
    let old = committed(stem);
    let currents = old["features"]["net_currents"].as_array().unwrap();
    assert_eq!(new.design.features.net_currents.len(), currents.len());
    for c in currents {
        let name = c["net"].as_str().unwrap();
        let wanted = old_pads(&old, name);
        let found = new
            .design
            .features
            .net_currents
            .iter()
            .find(|n| pads(&new.design, &n.net) == wanted)
            .unwrap_or_else(|| panic!("no current on the net of {name}'s pads"));
        let (current, width) = (c["current"].as_f64().unwrap(), c["least_width"].as_f64().unwrap());
        println!(
            "{stem} {name}: {} A against {current} A, {} mm against {width} mm",
            found.current, found.least_width
        );
        assert!(within(found.current, current, OLD_SPREAD), "{name}");
        assert!(within(found.least_width, width, OLD_SPREAD), "{name}");
        assert_eq!(found.vias as u64, c["vias"].as_u64().unwrap(), "{name}");
        assert_eq!(found.from, CurrentFrom::Analysis);
        assert!(!found.lower_bound);
        assert_eq!(
            found.source,
            "the most the DC analysis finds into it over every value of its ranges"
        );
    }
}

#[test]
fn the_led_example_has_the_committed_currents() {
    let r = port("ports::led", "LedExample", "led");
    same_net_currents("led", &r);
    let f = &r.design.features;
    // The old file lists the two pins of the LED's net, each at its net's current within
    // 1e-9: no pin carries less than the net it is on.
    let old = committed("led");
    for p in old["features"]["pin_currents"].as_array().unwrap() {
        let net = old["features"]["net_currents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["net"] == p["net"])
            .unwrap();
        assert!(within(
            p["current"].as_f64().unwrap(),
            net["current"].as_f64().unwrap(),
            OLD_SPREAD
        ));
    }
    assert_eq!(f.pin_currents, []);
    assert_eq!(f.branch_currents, []);
    assert_eq!(f.net_widths, []);
    assert_eq!(r.notes, Vec::<String>::new());
}

#[test]
fn the_regulator_example_has_the_committed_currents() {
    let r = port("ports::linear_regulator", "RegulatorExample", "linear_regulator");
    same_net_currents("linear_regulator", &r);
    let f = &r.design.features;
    // Every net is the board's own rail's, where the outside's current comes in through a pad
    // the analysis does not say.
    assert_eq!(f.pin_currents, []);
    // The output header states what its wires carry (the old example stated it on its rail,
    // so the old file has no branch): `p1` carries all of `3V3`'s, and says nothing more;
    // `p2` carries 50 mA of the 100 mA the analysis bounds `GND` by.
    let branches: Vec<(&str, &str, f64)> = f
        .branch_currents
        .iter()
        .map(|b| (b.path.as_str(), b.net.as_str(), b.current))
        .collect();
    assert_eq!(branches, [("power_out.p2", "GND", 0.05)]);
    assert_eq!(f.branch_currents[0].width, 0.1);
    assert_eq!(f.net_widths, []);
    assert_eq!(r.notes, Vec::<String>::new());
}

/// The LMR16006Y's catch diode carries its share of the output, `(1 - D) x IOUT` (07 4.2.10),
/// on top of the switch pin's whole current, so the switch node is sized for both, as the old
/// path sized it (0.32 mm). GND carries the switch pin's return and the input's, which the
/// input header's second pin takes back (07 4.2.7), as the old path sized it (0.42 mm).
#[test]
fn the_bucks_switch_node_and_ground_carry_the_catch_diodes_share_and_the_inputs_return() {
    let r = port("ports::buck_converter", "BuckConverterExample", "buck_converter");
    let f = &r.design.features;
    let current = |net: &str| {
        f.net_currents
            .iter()
            .find(|c| c.net == net)
            .unwrap_or_else(|| panic!("{net}: {:?}", f.net_currents))
            .current
    };
    let pin = |path: &str| {
        f.pin_currents
            .iter()
            .find(|p| p.path == path)
            .unwrap_or_else(|| panic!("{path}: {:?}", f.pin_currents))
            .current
    };
    // The most the output gives, and the off share at the highest input and lowest output.
    let iout = pin("reg.ic.sw.pos");
    let share = pin("reg.ic.catch.cathode");
    assert!(within(iout, 0.5, 1e-3), "{iout}");
    assert!(share > 0.37 && share < 0.38, "{share}");
    assert!(close(current("net-reg.ic.boost.b"), iout + share), "{:?}", f.net_currents);
    // The input header carries what the regulator draws, in on one pin and back on the other.
    let input = current("12V");
    assert!(input > 0.2 && input < 0.21, "{input}");
    // GND carries the IC's ground pin's return, the output's at most, the share and the
    // input's return.
    assert!(within(current("GND"), iout + share + input, 1e-4), "{:?}", f.net_currents);
    let width = |net: &str| f.net_widths.iter().find(|w| w.0 == net).map(|w| w.1);
    assert_eq!(width("net-reg.ic.boost.b"), Some(0.32));
    assert_eq!(width("GND"), Some(0.42));
}

#[test]
fn with_no_process_nothing_is_sized() {
    let done = resolve_port("ports::led", "LedExample", "led");
    let r = realize(ports(), done, &Held::new(), None).unwrap();
    let f = &r[0].design.features;
    assert_eq!(f.net_currents, []);
    assert_eq!(f.net_widths, []);
    assert_eq!(f.pin_currents, []);
    assert_eq!(f.branch_currents, []);
}

/// A resistor that feeds two LEDs: the net between them is the board's own. The analysis does
/// not split the resistor's current between the two, so it bounds their net by both at their
/// largest at once, and each pin carries less than that.
const TWO_LEDS: &str = r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::passive::Led

board T {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .a: Led
    .b: Led
    .r1: Resistor
    .supply.pos ~> .r1 ~> .a ~> .supply.neg
    .r1.b ~ .b.anode
    .b.cathode ~ .supply.neg
}
"#;

#[test]
fn a_pin_below_its_net_is_listed_on_a_net_no_current_enters_from_outside() {
    let r = inline(TWO_LEDS);
    let f = &r.design.features;
    let shared = f
        .net_currents
        .iter()
        .find(|c| c.net == "net-a.anode")
        .expect("the shared net's current");
    let paths: Vec<&str> = f.pin_currents.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(paths, ["a.anode", "b.anode", "r1.b"]);
    for p in &f.pin_currents {
        // VCC and GND are the board's own rail's: no pin on them is held to less.
        assert_eq!(p.net, "net-a.anode");
        assert!(close(p.current, shared.current / 2.0), "{p:?} {shared:?}");
        assert_eq!(p.pins.len(), 1);
    }
}

#[test]
fn a_stated_branch_below_its_net_is_sized_for_its_own_current() {
    let src = r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::passive::Led
import std::parts::connector::Header1x2

board T {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .a: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .supply.pos ~> .r1 ~> .a ~> .supply.neg
    .tap: Header1x2
    .tap.p1 ~ .r1.b
    .tap.p2 ~ .supply.neg
    .tap.p1.current &= 0mA..1mA
    .tap.p2.current &= -1mA..0mA
    .tap.p2.current == -.tap.p1.current
}
"#;
    let r = inline(src);
    let f = &r.design.features;
    // Both of the tap's pins: a milliamp of the LED's net and of the ground's.
    let branches: Vec<(&str, &str)> = f
        .branch_currents
        .iter()
        .map(|b| (b.path.as_str(), b.net.as_str()))
        .collect();
    assert_eq!(branches, [("tap.p1", "net-a.anode"), ("tap.p2", "GND")]);
    for (b, pad) in f.branch_currents.iter().zip(["1", "2"]) {
        assert!(close(b.current, 0.001));
        assert_eq!(b.pins.len(), 1);
        assert_eq!(b.pins[0].pin, pad);
        // At the process's least track, 0.1 mm: a milliamp needs far less.
        assert_eq!(b.width, 0.1);
        assert!(b.least_width < 0.01);
        assert_eq!(b.vias, 1);
        // A branch's pin is not listed again as a pin below its net.
        assert!(f.pin_currents.iter().all(|p| p.path != b.path));
    }
}

#[test]
fn a_large_current_widens_its_nets_tracks() {
    // A load of 2.5 A on the board's wires.
    let src = r#"
import std::sources::Rail
import std::parts::connector::Header1x2

board T {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .power_in: Header1x2
    .load: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
    .supply.pos ~ .load.p1
    .supply.neg ~ .load.p2
    .load.p1.current &= 0A..2.5A
    .load.p2.current &= -2.5A..0A
    .load.p2.current == -.load.p1.current
}
"#;
    let r = inline(src);
    let f = &r.design.features;
    let vcc = f.net_currents.iter().find(|c| c.net == "VCC").unwrap();
    assert!(close(vcc.current, 2.5), "{}", vcc.current);
    // The load's pins carry all of their nets' currents: no branch.
    assert_eq!(f.branch_currents, []);
    // IPC-2221 at 1 oz, 10 K and 20 % tolerance: over a millimetre for 2.5 A.
    let (name, width) = f.net_widths.iter().find(|(n, _)| n == "VCC").unwrap();
    assert_eq!(name, "VCC");
    assert_eq!(*width, (vcc.least_width * 100.0 - 1e-9).ceil() / 100.0);
    assert!(*width > 1.0, "{width}");
    assert_eq!(
        f.net_widths.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        ["GND", "VCC"]
    );
}

#[test]
fn a_net_with_a_pin_not_evaluated_gets_a_note() {
    // A probe's passive pin that nothing states a current of and no DC statement names: the
    // analysis cannot say what it carries.
    let src = r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::passive::Led

part Probe {
    .designator ?= "TP"
    .package &= "TP"
    .mpn &= "TP-1"
    .manufacturer &= "Any"
    pins {
        .t  passive  "T"  "1"
    }
}

board T {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .a: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .supply.pos ~> .r1 ~> .a ~> .supply.neg
    .probe: Probe
    .probe.t ~ .r1.b
}
"#;
    let r = inline(src);
    // The probe's pin leaves its island, the resistor's end and the LED's anode, not
    // evaluated (resolve: what an unknown pin's island gives is not evaluated).
    assert_eq!(
        r.notes,
        ["the current of `.a.anode`, `.probe.t`, `.r1.b` is not evaluated, so the tracks of net `net-a.anode` are the process's least, 0.1 mm, a lower bound: no current on the net is known"]
    );
    let f = &r.design.features;
    assert!(f.net_currents.iter().all(|c| c.net != "net-a.anode"));
    assert!(f.pin_currents.iter().all(|p| p.net != "net-a.anode"));
}

/// A plane's net is sized by no track, and an inner layer is a signal layer only where no area
/// is: the currents read the process with the areas' planes on it. The seam hands realize a
/// build-up whose inner layers are all signal layers (P9 4.8; the areas make the planes), so
/// the four-layer port, given that, has no current on GND or 3V3, which its planes carry, as
/// the old road's design has none, and no inner width on the one net left, VIN.
#[test]
fn a_plane_s_net_has_no_track_and_its_layer_no_inner_width() {
    let done = resolve_port("ports::four_layer", "FourLayerExample", "four_layer");
    let mut process = process_of("four_layer");
    let inner = process.stackup.inner.as_mut().expect("a build-up");
    inner.layers.fill(netsmith_core::InnerUse::Signal);
    let realized = realize(ports(), done, &Held::new(), Some(&process))
        .unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    let design = &realized[0].design;
    let f = &design.features;
    let nets: Vec<&str> = f.net_currents.iter().map(|c| c.net.as_str()).collect();
    assert_eq!(nets, ["VIN"]);
    assert!(f.net_currents[0].inner_least_width.is_none(), "{:?}", f.net_currents);
    assert!(f.branch_currents.iter().all(|b| b.inner_least_width.is_none()));
    // And the design's process is the old road's, its planes on their nets.
    assert_eq!(design.process, Some(process_of("four_layer")));
}
