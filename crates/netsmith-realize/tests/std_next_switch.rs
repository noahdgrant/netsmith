//! The new std's `std::parts::switch` and `std::parts::logic` (`std-next/parts/switch.nsm`,
//! `std-next/parts/logic.nsm`, step 7) and the passive `Switch` in a chain: a board for each
//! definition, checked, resolved and realized through the reset stages, as `std_next.rs` does for
//! the files before them. The order rows written inline keep today's source and LCSC code word
//! for word.

use netsmith_core::Design;
use netsmith_realize::{Held, realize};
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::Outcome;
use netsmith_semantics::source::{ModulePath, SourceFile};
use netsmith_semantics::{CatalogFile, CatalogOrigin, Checked, Severity, check};

use crate::common::{def, errors, messages, project, std_next_dir, std_options, std_sources};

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

struct Built {
    /// The resolve's errors, the realize's, then the failing error findings.
    errors: Vec<String>,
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
    failed.extend(failing_errors(&done));
    Built {
        errors: failed,
        picks: picks(&done),
        designs,
    }
}

fn failing_errors(done: &Resolved) -> Vec<String> {
    done.judged
        .findings
        .iter()
        .filter(|f| matches!(f.outcome, Outcome::Fails) && f.severity == Severity::Error)
        .map(|f| f.message.clone())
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
fn builds_with(src: &str, catalogs: &[(&str, &str)]) -> Built {
    let built = build_with(src, catalogs);
    assert!(built.errors.is_empty(), "{:#?}", built.errors);
    assert_eq!(built.designs.len(), 1);
    built
}

fn builds(src: &str) -> Built {
    builds_with(src, &[])
}

/// Asserts the board fails, one of its errors saying `words`.
fn refused_with(src: &str, catalogs: &[(&str, &str)], words: &str) {
    let built = build_with(src, catalogs);
    assert!(
        built.errors.iter().any(|m| m.contains(words)),
        "no error says {words:?}: {:#?}",
        built.errors
    );
}

fn refused(src: &str, words: &str) {
    refused_with(src, &[], words)
}

/// The part number picked for `path`.
fn pick<'a>(built: &'a Built, path: &str) -> Option<&'a str> {
    built
        .picks
        .iter()
        .find(|(p, _)| p == path)
        .map(|(_, m)| m.as_str())
}

/// The name of the net of the pad `pad` of the part at `path`.
fn net_of(design: &Design, path: &str, pad: &str) -> String {
    let part = design.parts.iter().find(|p| p.path == path);
    let at = part.unwrap_or_else(|| panic!("no part {path}")).refdes.clone();
    let net = design
        .nets
        .iter()
        .find(|n| n.pins.iter().any(|p| p.refdes == at && p.pin == pad));
    net.unwrap_or_else(|| panic!("{path} pad {pad} is on no net")).name.clone()
}

/// A test part that draws `current` from its `vdd`.
fn load(current: &str) -> String {
    format!(
        r#"
part Load {{
    .vdd: Rail
    .vdd.current &= {current}
    pins {{
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
    }}
    order (.mpn, .manufacturer, .package) {{
        "LOAD-1" "Test" "SOT-23" source "a part of this test"
    }}
}}
"#
    )
}

/// A test part on `vdd` whose `gpio` drives rail to rail.
const DRIVER: &str = r#"
part Driver {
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
"#;

// std::parts::switch

/// A project's load switch IC, with `max` its largest current.
fn test_switch(max: &str) -> String {
    format!(
        r#"
part TestSwitch provides LoadSwitch {{
    .on_resistance &= 0mohm..60mohm
    .max_current &= {max}
    pins {{
        .in.pos   power  "IN"   "1"
        .in.neg   power  "GND"  "2"
        .enable   input  "EN"   "3"
        .out.pos  power  "OUT"  "4"
    }}
    order (.mpn, .manufacturer, .package) {{
        "TEST-LSW" "Test" "SOT-23-5" source "a part of this test"
    }}
}}
"#
    )
}

/// `LoadSwitch`: a host's pin drives the enable, the output gives its load from the input
/// through the on resistance, and a load over the switch's largest current is refused.
#[test]
fn a_load_switch_ic_passes_its_input_to_its_load() {
    let board = |max: &str, load_current: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::switch::LoadSwitch
{}{}{DRIVER}
board T {{
    .input: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= "VIN" }}
    .host: Driver
    .sw: TestSwitch
    .load: Load
    .input ~ .host.vdd
    .input ~ .sw.in
    .host.gpio ~ .sw.enable
    .sw.out ~ .load.vdd
    .sw.out.pos.net &= "VSW"
    check max(.load.vdd.voltage) <= 5.25V and min(.load.vdd.voltage) >= 4.7V
        else error "the output is {{.load.vdd.voltage}}"
}}
"#,
            test_switch(max),
            load(load_current)
        )
    };
    let built = builds(&board("2A", "100mA..500mA"));
    let design = &built.designs[0];
    assert_eq!(net_of(design, "sw", "1"), "VIN");
    assert_eq!(net_of(design, "sw", "4"), "VSW");
    assert_eq!(net_of(design, "load", "1"), "VSW");
    refused(&board("0.2A", "100mA..500mA"), "max_current");
}

/// `PmosLoadSwitch`: the MOSFET is picked from the `p_mosfet` catalog, its gate grounded to
/// hold it on, and a load past every row's drain current is refused.
#[test]
fn a_pmos_load_switch_picks_its_mosfet() {
    let board = |load_current: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::switch::PmosLoadSwitch
{}
board T {{
    .input: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= "VIN" }}
    .sw: PmosLoadSwitch
    .load: Load
    .input ~ .sw.in
    .sw.enable ~ .input.neg
    .sw.out ~ .load.vdd
    .sw.out.pos.net &= "VSW"
    check max(.sw.q.current) >= 100mA else error "the switch carries {{.sw.q.current}}"
}}
"#,
            load(load_current)
        )
    };
    let built = builds(&board("100mA..500mA"));
    assert!(pick(&built, "sw.q").is_some_and(|m| m.starts_with("AO34")), "{:?}", built.picks);
    let design = &built.designs[0];
    assert_eq!(net_of(design, "load", "1"), "VSW");
    refused(&board("8A..9A"), "max_drain_current");
}

// std::parts::passive::Switch

/// `Switch`: a chain passes through the closed contact, which the analysis gives the chain's
/// current, held to the switch's rating.
#[test]
fn a_switch_carries_its_chains_current() {
    let board = |rating: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::{{Resistor, Switch}}

part TestButton provides Switch {{
    pins {{
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }}
    order (.mpn, .manufacturer, .rated_current, .rated_voltage, .package) {{
        "TEST-SW" "Test" {rating} 12V "SW-SPST" source "a part of this test"
    }}
}}

part TestResistor provides Resistor {{
    pins {{
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }}
    order (.mpn, .manufacturer, .resistance, .max_power, .package) {{
        "TEST-R" "Test" 1kohm +/- 1% 250mW "0603" source "a part of this test"
    }}
}}

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5% }}
    .r: TestResistor
    .sw: TestButton
    .supply.pos ~> .r ~> .sw ~> .supply.neg
    check max(.sw.current) >= 4.5mA else error "the switch carries {{.sw.current}}"
}}
"#
        )
    };
    builds(&board("10mA"));
    refused(&board("1mA"), "rated_current");
}

// std::parts::logic

/// A board with an SN74LVC1G04 on a supply of `vcc`, its input driven by a host on it.
fn inverter(vcc: &str) -> String {
    format!(
        r#"
import std::sources::Rail
import std::parts::logic::Sn74lvc1g04
{DRIVER}
board T {{
    .supply: Rail {{ .voltage &= {vcc}; .pos.net &= "3V3" }}
    .host: Driver
    .u: Sn74lvc1g04 {{ .vcc.current &= 10uA }}
    .supply ~ .host.vdd
    .supply ~ .u.vcc
    .host.gpio ~ .u.a.line
    unused .u.y.line
}}
"#
    )
}

/// `Sn74lvc1g04`: its one order code is picked, its pads are today's, and a supply outside
/// table 5.3's 3 V to 3.6 V is refused.
#[test]
fn the_sn74lvc1g04_is_its_order_code() {
    let built = builds(&inverter("3.3V +/- 5%"));
    assert_eq!(pick(&built, "u"), Some("SN74LVC1G04DBVR"), "{:?}", built.picks);
    let design = &built.designs[0];
    assert_eq!(net_of(design, "u", "5"), "3V3");
    assert_eq!(net_of(design, "u", "3"), "GND");
    refused(&inverter("5V +/- 5%"), "must be at most 3.6V");
}

/// A project's `level_translator` row: a translator from 1.8 V to 3.3 V, its supply 1.65 V to
/// 5.5 V. Invented for the test.
const TRANSLATOR_ROW: &str = "mpn,manufacturer,vcc_min,vcc_max,vcc_abs_max,a_abs_max,vt_plus_max,vt_minus_min,max_output_current,max_supply_current,package,temp_min,temp_max,source,lcsc,lcsc_class\nTEST-LT1,Test,1.65V,5.5V,6.5V,6.5V,1.2V,0.5V,8mA,10uA,SOT-23-5,-40degC,85degC,a row of this test,,\n";

/// A board with a level translator on `vcc`, its input driven from 1.8 V, with `stated` stated of
/// it.
fn translator(vcc: &str, stated: &str) -> String {
    format!(
        r#"
import std::sources::Rail
import std::parts::logic::LevelTranslator
{DRIVER}
board T {{
    .low: Rail {{ .voltage &= 1.8V +/- 5%; .pos.net &= "1V8" }}
    .supply: Rail {{ .voltage &= {vcc}; .pos.net &= "3V3" }}
    .host: Driver
    .u: LevelTranslator {{ {stated} }}
    .low ~ .host.vdd
    .supply ~ .u.vcc
    .host.vdd.neg ~ .u.vcc.neg
    .host.gpio ~ .u.a.line
    unused .u.y.line
}}
"#
    )
}

/// `LevelTranslator`: std's catalog has no row, so a project's row is picked; the supply is held
/// to the row's range, the output current to its rating and the input's peak to its absolute
/// maximum.
#[test]
fn a_level_translator_is_a_projects_row() {
    let rows = [("level_translator", TRANSLATOR_ROW)];
    let ok = ".a_peak &= 1.9V; .output_current &= 1mA";
    let built = builds_with(&translator("3.3V +/- 5%", ok), &rows);
    assert_eq!(pick(&built, "u"), Some("TEST-LT1"), "{:?}", built.picks);
    assert_eq!(net_of(&built.designs[0], "u", "5"), "3V3");
    refused_with(&translator("6V +/- 5%", ok), &rows, "vcc_max");
    let over = ".a_peak &= 1.9V; .output_current &= 20mA";
    refused_with(&translator("3.3V +/- 5%", over), &rows, "max_output_current");
    let peak = ".a_peak &= 7V; .output_current &= 1mA";
    refused_with(&translator("3.3V +/- 5%", peak), &rows, "a_abs_max");
}

// The order rows

/// Each one-row catalog of today that became an inline order table keeps its row's source and
/// LCSC code word for word: `SN74LVC1G04DBVR` and `LMR16006YDDCR`.
#[test]
fn the_inline_order_rows_keep_todays_sources_word_for_word() {
    let root = crate::common::manifest_dir().join("../..");
    for (file, family) in [
        ("parts/logic.nsm", "sn74lvc1g04"),
        ("parts/regulator.nsm", "lmr16006y"),
    ] {
        let text = std::fs::read_to_string(std_next_dir().join(file)).expect("the std file");
        let csv = std::fs::read_to_string(root.join(format!("data/jlcpcb/catalog/{family}.csv")))
            .expect("today's catalog");
        let offers = std::fs::read_to_string(root.join("data/offers/lcsc.csv")).expect("offers");
        let mut lines = csv.lines();
        let header: Vec<&str> = lines.next().expect("a header").split(',').collect();
        let row = lines.next().expect("one row");
        assert!(lines.next().is_none(), "{family} has one row");
        let mpn = row.split(',').next().expect("an mpn");
        let source_at = header.iter().position(|h| *h == "source").expect("a source");
        // The source is the one quoted cell before `notes`.
        let source = row.split('"').nth(1).expect("a quoted source");
        assert!(row.split(',').nth(source_at).is_some_and(|c| c.starts_with('"')));
        let offer = offers
            .lines()
            .find(|l| l.split(',').nth(1) == Some(mpn))
            .unwrap_or_else(|| panic!("{mpn} has an offer"));
        let cells: Vec<&str> = offer.split(',').collect();
        let (sku, class) = (cells[2], cells[3].to_lowercase());
        let want = format!("\"{mpn}\" ");
        assert!(text.contains(&want), "{file} has no row {mpn}");
        let tail = format!("source \"{source}\" lcsc \"{sku}\" {class}");
        assert!(text.contains(&tail), "{file}: {mpn}'s row does not end {tail}");
    }
}
