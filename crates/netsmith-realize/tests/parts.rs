//! The design's parts, their pins and their sourcing (design 1.3, 4.4, 6.4): designators by
//! path and from the lock, kinds, provides, values, packages, the pin table of the package,
//! the function of a line, and where each part comes from.

use netsmith_core::{Assembly, Part, PartKind, PinKind};
use netsmith_realize::{Held, Realized, messages as m};

use crate::common::{messages, realize_board, realize_board_with, realize_port, realize_with};

/// A part of one row, a 10 uF capacitor in 0402.
const PAD: &str = r#"
part Pad {
    .designator ?= "C"
    .kind ?= PartKind::Capacitor
    pins "0402" {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    .value: Capacitance
    order (.mpn, .manufacturer, .value, .package) {
        "X1" "Acme" 10uF "0402" source "a test's row" lcsc "C1" basic
    }
}
"#;

/// The board `T` of `body` beside [`PAD`], realized with `held`.
fn pads(body: &str, held: &Held) -> Result<Vec<Realized>, Vec<netsmith_semantics::Diagnostic>> {
    realize_with(&format!("{PAD}\nboard T {{\n{body}\n}}\n"), "T", held)
}

fn one(done: Result<Vec<Realized>, Vec<netsmith_semantics::Diagnostic>>) -> Realized {
    let mut done = done.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(done.len(), 1);
    done.remove(0)
}

fn refdes(r: &Realized) -> Vec<(&str, &str)> {
    r.design
        .parts
        .iter()
        .map(|p| (p.path.as_str(), p.refdes.as_str()))
        .collect()
}

fn part<'a>(r: &'a Realized, path: &str) -> &'a Part {
    r.design
        .parts
        .iter()
        .find(|p| p.path == path)
        .unwrap_or_else(|| panic!("no part {path}"))
}

/// Each pin as `(name, datasheet, kind, pads)`.
fn pins(p: &Part) -> Vec<(&str, &str, PinKind, Vec<&str>)> {
    p.pins
        .iter()
        .map(|q| {
            (
                q.name.as_str(),
                q.datasheet.as_str(),
                q.kind,
                q.pads.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

#[test]
fn the_led_example_has_its_parts() {
    let (_, done) = realize_port("ports::led", "LedExample", "led");
    let r = one(done);
    assert_eq!(
        refdes(&r),
        [("led", "D1"), ("power_in", "J1"), ("r1", "R1")]
    );
    let led = part(&r, "led");
    assert_eq!(led.kind, "CatalogLed");
    assert_eq!(led.declared_kind, Some(PartKind::Led));
    assert_eq!(led.value, "KT-0603R");
    assert_eq!(led.package.as_deref(), Some("0603"));
    assert_eq!(
        pins(led),
        [
            ("anode", "A", PinKind::Passive, vec!["2"]),
            ("cathode", "K", PinKind::Passive, vec!["1"]),
        ]
    );
    let header = part(&r, "power_in");
    assert_eq!(header.kind, "Header1x2");
    assert_eq!(header.provides, ["MatingConnector", "Connector"]);
    assert_eq!(header.declared_kind, Some(PartKind::Connector));
    assert_eq!(header.value, "Conn_01x02");
    assert_eq!(header.package.as_deref(), Some("PinHeader_1x02_P2.54mm"));
    assert_eq!(
        pins(header),
        [
            ("p1", "P1", PinKind::Passive, vec!["1"]),
            ("p2", "P2", PinKind::Passive, vec!["2"]),
        ]
    );
    let r1 = part(&r, "r1");
    // std's catalog part, which provides the family `Resistor` (the owner's decision of
    // 2026-12-24); `.designator ?= "R"` and `.kind` are the generic's defaults.
    assert_eq!(r1.kind, "CatalogResistor");
    assert_eq!(r1.provides, ["Resistor"]);
    assert_eq!(r1.declared_kind, Some(PartKind::Resistor));
    assert_eq!(r1.package.as_deref(), Some("0402"));
    assert_eq!(r.designators.get("r1").map(String::as_str), Some("R1"));
}

#[test]
fn a_provider_is_its_own_kind_in_its_packages_pins() {
    let (_, done) = realize_port(
        "ports::linear_regulator",
        "RegulatorExample",
        "linear_regulator",
    );
    let r = one(done);
    let reg = part(&r, "stage.regulator");
    assert_eq!(reg.refdes, "U1");
    // std's `ldo` catalog part, which provides the std generic `LdoIc`.
    assert_eq!(reg.kind, "CatalogLdo");
    assert_eq!(reg.provides, ["LdoIc"]);
    assert_eq!(reg.declared_kind, Some(PartKind::Ic));
    assert_eq!(reg.value, "XC6206P332MR-G");
    assert_eq!(reg.package.as_deref(), Some("SOT-23"));
    assert_eq!(
        pins(reg),
        [
            ("vin.pos", "IN", PinKind::Power, vec!["3"]),
            ("vin.neg", "GND", PinKind::Power, vec!["1"]),
            ("vout.pos", "OUT", PinKind::Power, vec!["2"]),
        ]
    );
}

#[test]
fn provides_lists_the_std_generics() {
    let (_, done) = realize_board("fx::boards::buck_tps", "BuckTps");
    let r = one(done);
    let ic = r
        .design
        .parts
        .iter()
        .find(|p| p.kind == "Tps54202")
        .expect("the buck's IC");
    assert_eq!(ic.provides, ["BuckIc"]);
}

#[test]
fn the_lock_keeps_a_designator() {
    let held = Held::from([("p1".to_string(), "C7".to_string())]);
    let r = one(pads("    .p0: Pad\n    .p1: Pad\n    .p2: Pad", &held));
    assert_eq!(refdes(&r), [("p0", "C8"), ("p1", "C7"), ("p2", "C9")]);
    assert_eq!(r.designators.get("p1").map(String::as_str), Some("C7"));
}

#[test]
fn nothing_held_numbers_from_one() {
    let r = one(pads("    .p2: Pad\n    .p10: Pad\n    .p1: Pad", &Held::new()));
    assert_eq!(refdes(&r), [("p1", "C1"), ("p2", "C2"), ("p10", "C3")]);
}

#[test]
fn two_lock_entries_with_one_designator_are_an_error() {
    let held = Held::from([
        ("p0".to_string(), "C1".to_string()),
        ("p1".to_string(), "C1".to_string()),
    ]);
    let e = pads("    .p0: Pad\n    .p1: Pad", &held).expect_err("an error");
    assert_eq!(
        messages(&e),
        [(
            "the pick lock gives `.p0` and `.p1` the same designator C1, and a designator names one part: give one of them another in the lock's `designators` table, or renumber with `netsmith project lock --update --renumber`".to_string(),
            m::DESIGNATOR_TWICE
        )]
    );
}

#[test]
fn letters_that_are_not_capitals_are_an_error() {
    let e = pads("    .p0: Pad { .designator &= \"c\" }", &Held::new()).expect_err("an error");
    assert_eq!(
        messages(&e),
        [(
            "`.p0` has `.designator` \"c\", which is not one or more capital letters such as \"R\" or \"IC\"".to_string(),
            m::DESIGNATOR_LETTERS
        )]
    );
}

#[test]
fn capital_letters_are_no_error() {
    let r = one(pads("    .p0: Pad { .designator &= \"CX\" }", &Held::new()));
    assert_eq!(refdes(&r), [("p0", "CX1")]);
}

#[test]
fn a_part_not_fitted_is_dnp() {
    let r = one(pads(
        "    .p0: Pad { .fitted &= false }\n    .p1: Pad",
        &Held::new(),
    ));
    assert_eq!(part(&r, "p0").value, "DNP X1");
    assert_eq!(part(&r, "p1").value, "X1");
    assert!(r.sourcing[0].not_fitted);
    assert!(!r.sourcing[1].not_fitted);
}

#[test]
fn the_sourcing_is_the_picks() {
    let (_, done) = realize_port("ports::led", "LedExample", "led");
    let r = one(done);
    let words: Vec<_> = r
        .sourcing
        .iter()
        .map(|s| {
            (
                s.refdes.as_str(),
                s.manufacturer.as_deref(),
                s.mpn.as_deref(),
                s.suppliers
                    .iter()
                    .map(|x| (x.supplier.as_str(), x.code.as_str(), x.class.as_deref()))
                    .collect::<Vec<_>>(),
                s.assembly,
                s.assembly_stated,
            )
        })
        .collect();
    assert_eq!(
        words,
        [
            (
                "D1",
                Some("Hubei KENTO Elec"),
                Some("KT-0603R"),
                vec![("lcsc", "C2286", Some("basic"))],
                Assembly::Fab,
                false
            ),
            (
                "J1",
                Some("JXTCONN"),
                Some("PH2.54-1X2P-H25"),
                vec![("lcsc", "C42431798", Some("extended"))],
                Assembly::Hand,
                true
            ),
            (
                "R1",
                Some("UNI-ROYAL"),
                Some("0402WGF3300TCE"),
                vec![("lcsc", "C25104", Some("basic"))],
                Assembly::Fab,
                false
            ),
        ]
    );
}

#[test]
fn a_narrowed_assembly_is_stated() {
    let r = one(pads(
        "    .p0: Pad { .assembly &= AssemblyMode::Consigned }\n    .p1: Pad",
        &Held::new(),
    ));
    assert_eq!(r.sourcing[0].assembly, Assembly::Consigned);
    assert!(r.sourcing[0].assembly_stated);
    assert_eq!(r.sourcing[1].assembly, Assembly::Fab);
    assert!(!r.sourcing[1].assembly_stated);
}

/// A part in two packages, the larger with a third pin.
const TWO_PACKAGES: &str = r#"
part Zdual {
    pins "SOT-23" {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    pins "SOT-23-5" {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
        .c  passive  "C"  "5"
    }
    order (.mpn, .package) {
        "Z-3" "SOT-23" source "a test's row"
        "Z-5" "SOT-23-5" source "a test's row"
    }
}
"#;

#[test]
fn a_pin_its_package_lacks_is_left_out() {
    let small = one(realize_with(
        &format!("{TWO_PACKAGES}\nboard T {{\n    .u: Zdual {{ .package &= \"SOT-23\" }}\n}}\n"),
        "T",
        &Held::new(),
    ));
    let names: Vec<&str> = small.design.parts[0]
        .pins
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(small.work.pins, 2);
    let large = one(realize_with(
        &format!("{TWO_PACKAGES}\nboard T {{\n    .u: Zdual {{ .package &= \"SOT-23-5\" }}\n}}\n"),
        "T",
        &Held::new(),
    ));
    assert_eq!(
        pins(&large.design.parts[0]),
        [
            ("a", "A", PinKind::Passive, vec!["1"]),
            ("b", "B", PinKind::Passive, vec!["2"]),
            ("c", "C", PinKind::Passive, vec!["5"]),
        ]
    );
}

/// Each pin of the part at `path` with a function, and the function.
fn functions<'a>(r: &'a Realized, path: &str) -> Vec<(&'a str, &'a str)> {
    part(r, path)
        .pins
        .iter()
        .filter_map(|p| Some((p.name.as_str(), p.function.as_deref()?)))
        .collect()
}

#[test]
fn a_lines_pin_carries_its_function() {
    let src = r#"
import proof::sources::Rail
import fx::bus::Uart
import fx::parts::{Zfour, Zmcu}

part Zconsole {
    .vdd: Rail
    .uart: Uart
    pins {
        .vdd.pos  power    "VDD"  "1"
        .vdd.neg  power    "GND"  "2"
        .uart.tx  passive  "TX"   "3"
        .uart.rx  passive  "RX"   "4"
    }
    order (.mpn) {
        "ZCONSOLE-1"  source "a test's row"
    }
}

board T {
    .s: Rail { .voltage &= 3.3V }
    .u: Zmcu
    .g: Zfour
    .console: Zconsole
    .s ~ .u.vdd
    .s ~ .g.vdd
    .s ~ .console.vdd
    .u.uart0 ~ .console.uart
    .a: .g.gpio
}
"#;
    let r = one(realize_with(src, "T", &Held::new()));
    assert_eq!(
        functions(&r, "u"),
        [("p00", "uart0.tx"), ("p01", "uart0.rx")]
    );
    assert_eq!(functions(&r, "g"), [("p0", "gpio")]);
    assert_eq!(functions(&r, "console"), []);
}

#[test]
fn each_board_of_a_system_keeps_its_own_designators() {
    let held = Held::from([
        ("host.mcu".to_string(), "U5".to_string()),
        ("sensor.t".to_string(), "U5".to_string()),
    ]);
    let (_, done) = realize_board_with("src::boards::pair", "Pair", &held, None);
    let done = done.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    let host = &done[0];
    assert_eq!(part(host, "mcu").refdes, "U5");
    assert_eq!(host.designators.get("host.mcu").map(String::as_str), Some("U5"));
    let sensor = &done[1];
    assert_eq!(part(sensor, "t").refdes, "U5");
    assert_eq!(sensor.designators.get("sensor.t").map(String::as_str), Some("U5"));
}
