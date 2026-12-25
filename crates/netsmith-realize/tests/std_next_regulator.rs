//! The new std's regulators (`std-next/parts/regulator.nsm`, step 6): each definition with a
//! test board, checked, resolved and realized through the reset stages, as `std_next.rs` holds
//! steps 1 to 3.

use netsmith_core::Design;
use netsmith_realize::{Held, realize};
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::{Origin, Outcome};
use netsmith_semantics::source::{ModulePath, SourceFile};
use netsmith_semantics::{CatalogFile, CatalogOrigin, Checked, Severity, check};

use crate::common::{def, errors, messages, ports, project, std_options, std_sources};

/// The new std, the ports and `src` as `ports::t`, with `catalogs` as the project's catalogs
/// (each a family and its text).
fn checked(src: &str, catalogs: &[(&str, &str)]) -> Checked {
    let mut set = std_sources();
    set.modules.insert(
        ModulePath::parse("ports::t"),
        SourceFile {
            name: "ports/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    for (family, text) in catalogs {
        set.catalogs.push(CatalogFile {
            family: family.to_string(),
            name: format!("catalogs/{family}.csv"),
            text: text.to_string(),
            origin: CatalogOrigin::Project,
        });
    }
    let checked = check(&set, &std_options());
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    checked
}

/// What a board found: each failing check's or relation's severity, check name and message.
type Found = (Severity, String, String);

struct Built {
    /// The resolve's errors, then the realize's.
    failed: Vec<String>,
    found: Vec<Found>,
    picks: Vec<(String, String)>,
    designs: Vec<Design>,
}

/// The board `T` of `src`, resolved and realized.
fn build_with(src: &str, catalogs: &[(&str, &str)]) -> Built {
    let checked = checked(src, catalogs);
    let done = netsmith_resolve::resolve(&project(&checked), def(&checked, "ports::t", "T"));
    let mut failed: Vec<String> = errors(&done).into_iter().map(|(m, _)| m).collect();
    let mut designs = Vec::new();
    if failed.is_empty() {
        match realize(&checked, &done, &Held::new(), None) {
            Ok(r) => designs = r.into_iter().map(|r| r.design).collect(),
            Err(e) => failed.extend(messages(&e).into_iter().map(|(m, _)| m)),
        }
    }
    Built {
        failed,
        found: found(&done),
        picks: picks(&done),
        designs,
    }
}

fn build(src: &str) -> Built {
    build_with(src, &[])
}

fn found(done: &Resolved) -> Vec<Found> {
    let board = &done.elaborated.board;
    done.judged
        .findings
        .iter()
        .filter(|f| matches!(f.outcome, Outcome::Fails))
        .map(|f| {
            let name = match f.origin {
                Origin::Check(c) => board.checks[c.index()].name.clone().unwrap_or_default(),
                _ => String::new(),
            };
            (f.severity, name, f.message.clone())
        })
        .collect()
}

/// Each picked part number, by the path of its part.
fn picks(done: &Resolved) -> Vec<(String, String)> {
    let board = &done.elaborated.board;
    let mut out = Vec::new();
    for pick in &done.picks {
        for &inst in &board.orders[pick.order.index()].insts {
            out.push((board.inst(inst).path.0.clone(), pick.mpn.clone()));
        }
    }
    out.sort();
    out
}

/// Asserts the board builds with no error.
fn builds(src: &str) -> Built {
    let built = build(src);
    assert!(built.failed.is_empty(), "{:#?}", built.failed);
    let errors: Vec<&Found> = built.found.iter().filter(|f| f.0 == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    built
}

/// Asserts the board fails, one of its errors saying `words`.
fn refused(src: &str, words: &str) {
    let built = build(src);
    let all: Vec<String> = built
        .failed
        .into_iter()
        .chain(
            built
                .found
                .into_iter()
                .filter(|f| f.0 == Severity::Error)
                .map(|f| f.2),
        )
        .collect();
    assert!(all.iter().any(|m| m.contains(words)), "no error says {words:?}: {all:#?}");
}

/// The net of the pad `pad` of the part at `path`, and every pin on it, by its part's path and
/// pad.
fn net_of(design: &Design, path: &str, pad: &str) -> (String, Vec<(String, String)>) {
    let refdes = |path: &str| {
        let part = design.parts.iter().find(|p| p.path == path);
        part.unwrap_or_else(|| panic!("no part {path}")).refdes.clone()
    };
    let at = refdes(path);
    let net = design
        .nets
        .iter()
        .find(|n| n.pins.iter().any(|p| p.refdes == at && p.pin == pad))
        .unwrap_or_else(|| panic!("{path} pad {pad} is on no net"));
    let pins = net
        .pins
        .iter()
        .map(|p| {
            let part = design.parts.iter().find(|q| q.refdes == p.refdes).expect("a part");
            (part.path.clone(), p.pin.clone())
        })
        .collect();
    (net.name.clone(), pins)
}

/// The part number picked for `path`.
fn pick<'a>(built: &'a Built, path: &str) -> Option<&'a str> {
    built
        .picks
        .iter()
        .find(|(p, _)| p == path)
        .map(|(_, m)| m.as_str())
}

/// A buck board: `reg` is the stage's declaration, from a 12 V input to `3V3`, with a load of
/// 200 mA to 500 mA on the output.
fn buck(imports: &str, input: &str, reg: &str, extra: &str) -> String {
    format!(
        r#"
import std::env::Commercial
import std::sources::Rail
import std::parts::regulator::{{{imports}}}

part Load {{
    .vdd: Rail
    .vdd.current &= 200mA..500mA
    pins {{
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
    }}
    order (.mpn, .manufacturer, .package) {{
        "LOAD-1" "Test" "SOT-23" source "a part of this test"
    }}
}}

board T {{
    .env: Commercial
    .input: Rail {{ .voltage &= {input}; .pos.net &= "VIN" }}
    .reg: {reg}
    .out: Rail {{ .pos.net &= "3V3" }}
    .load: Load
    .input ~ .reg.vin
    .reg.vout ~ .out
    .out ~ .load.vdd
    {extra}
}}
"#
    )
}

const TPS: &str = "Buck<Tps54202> { .vout.voltage &= 3.3V +/- 5% }";

#[test]
fn the_regulators_check_clean() {
    let checked = ports();
    assert!(checked.is_ok(), "{}", checked.render());
}

// Buck converters

/// `Buck<Tps54202>`: the IC's row, its bootstrap capacitor, the inductor, the divider and the
/// capacitors are picked; its enable pin is left open, as its datasheet keeps it on
/// (`AlwaysOn::Float`), and the stage is held to the IC's input range.
#[test]
fn a_buck_on_the_tps54202_builds_with_its_enable_left_open() {
    let built = builds(&buck("Buck, Tps54202", "12V +/- 10%", TPS, ""));
    assert_eq!(pick(&built, "reg.ic"), Some("TPS54202DDCR"), "{:?}", built.picks);
    let design = &built.designs[0];
    for path in ["reg.ic.boost", "reg.inductor", "reg.divider.rtop", "reg.divider.rbottom"] {
        assert!(design.parts.iter().any(|p| p.path == path), "{path}: {:?}", built.picks);
    }
    assert_eq!(net_of(design, "reg.ic", "3").0, "VIN");
    // EN, left open, is joined to nothing, so on no net.
    let en = design.parts.iter().find(|p| p.path == "reg.ic").expect("the IC").refdes.clone();
    assert!(
        !design
            .nets
            .iter()
            .any(|n| n.pins.iter().any(|p| p.refdes == en && p.pin == "5"))
    );
    refused(&buck("Buck, Tps54202", "30V +/- 5%", TPS, ""), "max_input_voltage");
}

/// `Buck<Rt8059>`: `Enable::Tied` joins EN to the input, as its datasheet asks; with
/// `Enable::External` the board drives it through the stage's `.control`.
#[test]
fn a_buck_on_the_rt8059_ties_its_enable_or_lets_the_board_drive_it() {
    let rt = "Buck<Rt8059> { .vout.voltage &= 3.3V +/- 5% }";
    let built = builds(&buck("Buck, Rt8059", "5V +/- 5%", rt, ""));
    assert_eq!(pick(&built, "reg.ic"), Some("RT8059GJ5"), "{:?}", built.picks);
    assert_eq!(net_of(&built.designs[0], "reg.ic", "1").0, "VIN");

    let driver = r#"
    .driver: Driver
    .input ~ .driver.vdd
    .driver.gpio ~ .reg.control"#;
    let src = buck(
        "Buck, Enable, Rt8059",
        "5V +/- 5%",
        "Buck<Rt8059> { .vout.voltage &= 3.3V +/- 5%; .enable &= Enable::External }",
        driver,
    )
    .replace(
        "board T {",
        r#"part Driver {
    .vdd: Rail
    .vdd.current &= 1mA
    pins {
        .vdd.pos  power   "VDD"   "1"
        .vdd.neg  power   "GND"   "2"
        .gpio     output  "GPIO"  "3"
    }
    order (.mpn, .manufacturer, .package) {
        "DRIVER-1" "Test" "SOT-23" source "a part of this test"
    }
}

board T {"#,
    );
    let built = builds(&src);
    let (_, pins) = net_of(&built.designs[0], "reg.ic", "1");
    assert!(pins.contains(&("driver".to_string(), "3".to_string())), "{pins:?}");
}

/// `Buck<Lmr16006y>`: the IC's one order code, its bootstrap capacitor, its catch Schottky (from
/// ground to SW, rated for 1.25 times the input) and its 100 kohm pull-up on SHDN, which `Tied`
/// leaves to the pull-up; an input over its 60 V is refused.
#[test]
fn a_buck_on_the_lmr16006y_has_its_catch_diode_and_its_pull_up() {
    let lmr = "Buck<Lmr16006y> { .vout.voltage &= 3.3V +/- 5% }";
    let built = builds(&buck("Buck, Lmr16006y", "12V +/- 10%", lmr, ""));
    assert_eq!(pick(&built, "reg.ic"), Some("LMR16006YDDCR"), "{:?}", built.picks);
    let design = &built.designs[0];
    for path in ["reg.ic.boost", "reg.ic.catch", "reg.ic.shdn_pullup", "reg.inductor"] {
        assert!(design.parts.iter().any(|p| p.path == path), "{path}: {:?}", built.picks);
    }
    assert_eq!(net_of(design, "reg.ic", "5").0, "VIN");
    let (sw, pins) = net_of(design, "reg.ic", "6");
    assert!(pins.contains(&("reg.ic.catch".to_string(), "1".to_string())), "{sw}: {pins:?}");
    assert_eq!(net_of(design, "reg.ic.catch", "2").0, "GND");
    let (_, shdn) = net_of(design, "reg.ic", "4");
    assert!(shdn.iter().any(|(p, _)| p == "reg.ic.shdn_pullup"), "{shdn:?}");
    refused(&buck("Buck, Lmr16006y", "62V +/- 5%", lmr, ""), "max_input_voltage");
}

/// `BuckConverter`: a board that names no IC gets the first of std's that holds, here the
/// LMR16006Y, first in the order as today (the LT8641 has no row, the RT8059 takes 5.5 V at
/// most, and the TPS54202 comes after it).
#[test]
fn a_buck_converter_is_picked_from_stds_ics() {
    let built = builds(&buck(
        "BuckConverter",
        "12V +/- 10%",
        "BuckConverter { .vout.voltage &= 3.3V +/- 5% }",
        "",
    ));
    assert_eq!(pick(&built, "reg.ic"), Some("LMR16006YDDCR"), "{:?}", built.picks);
}

/// The project's row of the LT8641, which its catalog lacks, and its buck.
const LT8641_ROW: &str = "mpn,manufacturer,package,source,lcsc,lcsc_class\nLT8641IUDC#WTRPBF,Analog Devices,UDC20(18),a row of this test,,\n";
const LT8641_BUCK: &str = "Buck<Lt8641> { .vout.voltage &= 5V +/- 5% }";

/// `Lt8641`: its catalog has no row, so a project adds the code it buys. Its application
/// circuit comes with it, and EN/UV and BIAS are tied.
#[test]
fn a_buck_on_the_lt8641_builds_with_a_projects_row() {
    let (row, lt) = (LT8641_ROW, LT8641_BUCK);
    let built = build_with(&buck("Buck, Lt8641", "12V +/- 10%", lt, ""), &[("lt8641", row)]);
    assert!(built.failed.is_empty(), "{:#?}", built.failed);
    assert_eq!(pick(&built, "reg.ic"), Some("LT8641IUDC#WTRPBF"), "{:?}", built.picks);
    let design = &built.designs[0];
    for path in ["reg.ic.boost", "reg.ic.intvcc_cap", "reg.ic.vin1_cap", "reg.ic.vin2_cap", "reg.ic.soft_start", "reg.ic.rt_resistor"] {
        assert!(design.parts.iter().any(|p| p.path == path), "{path}: {:?}", built.picks);
    }
    assert_eq!(net_of(design, "reg.ic", "14").0, "VIN");
    assert_eq!(net_of(design, "reg.ic", "1").0, "GND");
}

/// An input over the LT8641's 65 V is refused.
#[test]
fn a_buck_on_the_lt8641_refuses_an_input_over_its_rating() {
    let (row, lt) = (LT8641_ROW, LT8641_BUCK);
    let high = build_with(&buck("Buck, Lt8641", "68V +/- 5%", lt, ""), &[("lt8641", row)]);
    let errors: Vec<&String> = high.failed.iter().chain(high.found.iter().filter(|f| f.0 == Severity::Error).map(|f| &f.2)).collect();
    assert!(errors.iter().any(|m| m.contains("65V")), "{errors:#?}");
}

// Linear regulators

/// `Ldo<CatalogLdo>` and `LinearRegulator`: the XC6206's row and a capacitor on each side; a
/// load over its rating is refused; the catalog's LDO has no enable pin, so the board cannot
/// drive one.
#[test]
fn an_ldo_stage_is_its_ic_and_two_capacitors() {
    let ldo = |reg: &str, load: &str| {
        buck("CatalogLdo, Enable, Ldo, LinearRegulator", "5V +/- 5%", reg, "")
            .replace("200mA..500mA", load)
    };
    for reg in ["Ldo<CatalogLdo>", "LinearRegulator { .vout.voltage &= 3.3V +/- 5% }"] {
        let built = builds(&ldo(reg, "10mA..50mA"));
        assert_eq!(pick(&built, "reg.ic"), Some("XC6206P332MR-G"), "{reg}: {:?}", built.picks);
        for path in ["reg.input_cap", "reg.output_cap"] {
            assert!(built.picks.iter().any(|(p, _)| p == path), "{reg}: {:?}", built.picks);
        }
    }
    refused(&ldo("Ldo<CatalogLdo>", "120mA..150mA"), "max_current");
    refused(
        &ldo("Ldo<CatalogLdo> { .enable &= Enable::External }", "10mA..50mA"),
        "has no enable pin",
    );
}

// The feedback divider

/// `FeedbackDivider` alone: two resistors in the one package a board names, inside the bound
/// on their current.
#[test]
fn a_feedback_divider_picks_two_resistors_in_one_package() {
    let built = builds(
        r#"
import std::sources::Rail
import std::parts::regulator::FeedbackDivider

board T {
    .supply: Rail { .voltage &= 3.3V +/- 5% }
    .d: FeedbackDivider {
        .vref &= 0.6V +/- 1%
        .vout &= 3.3V +/- 5%
        .current_range &= 10uA..1mA
        .package &= "0603"
    }
    .supply.pos ~ .d.top
    .supply.neg ~ .d.bottom
    unused .d.fb
}
"#,
    );
    let packages: Vec<_> = built.designs[0].parts.iter().map(|p| p.package.clone()).collect();
    assert_eq!(packages, [Some("0603".to_string()), Some("0603".to_string())]);
}

// Chargers

/// A board with a charger and a cell, both the test's own parts: `float`, `current` and `limit`
/// are the charger's float voltage, charge current and the rail's charge-time limit.
fn charger(float: &str, current: &str, limit: &str) -> String {
    format!(
        r#"
import std::sources::{{Cell, Chemistry, Rail}}
import std::parts::regulator::Charger

part TestCell provides Cell {{
    pins {{
        .terminals.pos  power  "+"  "1"
        .terminals.neg  power  "-"  "2"
    }}
    order (.mpn, .manufacturer, .chemistry, .capacity, .internal_resistance,
           .charge_temperature, .discharge_temperature, .float_voltage, .max_charge_current,
           .package) {{
        "TEST-CELL" "Test" Chemistry::LiIon 3.6kC 0.1ohm 0degC..45degC -20degC..60degC 4.2V +/- 50mV 0.5A "Cell" source "a part of this test"
    }}
}}

part TestCharger provides Charger {{
    pins {{
        .vin.pos  power  "VIN"  "1"
        .vin.neg  power  "GND"  "2"
        .out.pos  power  "BAT"  "3"
    }}
    .float_voltage &= {float}
    .charge_current &= {current}
    .thermistor_window &= 0degC..45degC
    order (.mpn, .manufacturer, .package) {{
        "TEST-CHARGER" "Test" "SOT-23" source "a part of this test"
    }}
}}

board T {{
    .usb: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= "VBUS" }}
    .charger: TestCharger
    .bt: TestCell {{ .terminals.voltage &= 3.0V..4.2V }}
    .usb ~ .charger.vin
    .charger.out ~ .bt.terminals
    {limit}
}}
"#
    )
}

/// `Charger`: the cell on its output is held to it, its float voltage, its charge current and
/// the time a charge takes.
#[test]
fn a_charger_is_held_to_the_cell_it_charges() {
    builds(&charger("4.2V +/- 1%", "450mA..500mA", ".bt.terminals.charge_time_limit &= ..10.8ks"));
    refused(&charger("4.35V +/- 1%", "450mA..500mA", ""), "floats");
    refused(&charger("4.2V +/- 1%", "0.9A..1A", ""), "charges");
    refused(
        &charger("4.2V +/- 1%", "450mA..500mA", ".bt.terminals.charge_time_limit &= ..1ks"),
        "to charge",
    );
}
