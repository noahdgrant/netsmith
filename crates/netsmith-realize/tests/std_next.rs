//! The new std (`std-next/`, which becomes `std/` at the switch): it checks clean, its catalogs
//! keep today's sources and supplier codes word for word, and each of its definitions has a
//! test board, checked, resolved and realized through the reset stages (semantics, elaborate,
//! resolve, realize), as `netsmith-lint`'s `tests/standard_library.rs` holds today's std.

use netsmith_realize::Held;
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::{Origin, Outcome};
use netsmith_semantics::Severity;

use crate::common::{errors, messages, ports, realize_with_std, resolve_with_std};

const T: &str = "T";

/// A finding: its severity, its check's name (empty for an unnamed check or a relation), its
/// message and its outcome (`fails`, `not evaluated`, `accepted`, `nothing to accept`).
type Found = (Severity, String, String, &'static str);

#[test]
fn the_new_std_checks_clean() {
    let checked = ports();
    assert!(checked.is_ok(), "{}", checked.render());
}

/// What the board `T` of `src` finds: each check's or relation's finding.
fn found(done: &Resolved) -> Vec<Found> {
    let board = &done.elaborated.board;
    done.judged
        .findings
        .iter()
        .map(|f| {
            let name = match f.origin {
                Origin::Check(c) => board.checks[c.index()].name.clone().unwrap_or_default(),
                _ => String::new(),
            };
            let outcome = match f.outcome {
                Outcome::Fails => "fails",
                Outcome::NotEvaluated { .. } => "not evaluated",
                Outcome::Accepted { .. } => "accepted",
                Outcome::NothingToAccept => "nothing to accept",
            };
            (f.severity, name, f.message.clone(), outcome)
        })
        .collect()
}

/// The board `T` of `src`, beside the new std and the ports, resolved.
fn resolved(src: &str) -> Resolved {
    resolve_with_std(src, "T").1
}


/// The board `T` of `src` resolved and realized: the messages of what failed (the resolve's
/// errors, then the realize's), and every finding.
fn built(src: &str) -> (Vec<String>, Vec<Found>) {
    let done = resolved(src);
    let mut failed: Vec<String> = errors(&done).into_iter().map(|(m, _)| m).collect();
    if failed.is_empty()
        && let Err(e) = realize_with_std(src, T, &Held::new())
    {
        failed.extend(messages(&e).into_iter().map(|(m, _)| m));
    }
    (failed, found(&done))
}

/// What of `found` fails with `severity`, by its check's name and its message.
fn failing(
    found: &[Found],
    severity: Severity,
) -> Vec<(String, String)> {
    found
        .iter()
        .filter(|f| f.0 == severity && f.3 == "fails")
        .map(|f| (f.1.clone(), f.2.clone()))
        .collect()
}

/// Asserts the board builds with no error, and gives its findings.
fn builds(src: &str) -> Vec<Found> {
    let (failed, found) = built(src);
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(failing(&found, Severity::Error).is_empty(), "{found:#?}");
    found
}

/// Asserts the board fails, one of its errors saying `words`.
fn refused(src: &str, words: &str) {
    let (failed, found) = built(src);
    let all: Vec<String> = failed
        .into_iter()
        .chain(failing(&found, Severity::Error).into_iter().map(|f| f.1))
        .collect();
    assert!(all.iter().any(|m| m.contains(words)), "no error says {words:?}: {all:#?}");
}

/// A part of the test's own with an inline order row and its temperature range, as a project's
/// part is: what `Part`'s checks are judged on.
fn probe(range: &str) -> String {
    format!(
        r#"
part Probe {{
    pins {{
        .a  passive  "A"  "1"
    }}
    {range}
    order (.mpn, .manufacturer, .package) {{
        "PROBE-1" "Test" "0402" source "a part of this test"
    }}
}}
"#
    )
}

// std::env

/// Each named environment is its range: a part rated for exactly it builds, and one a degree
/// short at either end is refused, with the end it misses.
#[test]
fn each_environment_is_its_range() {
    let environments = [
        ("Commercial", 0, 70),
        ("Industrial", -40, 85),
        ("Automotive", -40, 125),
        ("AutomotiveGrade0", -40, 150),
        ("AutomotiveGrade2", -40, 105),
        ("AutomotiveGrade3", -40, 85),
    ];
    for (env, lo, hi) in environments {
        let board = |lo: i32, hi: i32| {
            format!(
                "import std::env::{env}\n{}\nboard T {{\n    .env: {env}\n    .p: Probe\n}}\n",
                probe(&format!(".temp_min &= {lo}degC\n    .temp_max &= {hi}degC"))
            )
        };
        let found = builds(&board(lo, hi));
        assert_eq!(failing(&found, Severity::Note), [], "{env}");
        refused(&board(lo + 1, hi), "works down to");
        refused(&board(lo, hi - 1), "works up to");
    }
}

/// `Part`: a range the wrong way round is refused; with an environment, a part that states no
/// range is a named note; an environment that asks for AEC refuses a part that does not state
/// it.
#[test]
fn every_part_is_judged_against_the_environment() {
    let board = |part: &str, env: &str| {
        format!(
            "import std::env::{{Industrial, Qualification}}\n{}\nboard T {{\n    {env}\n    .p: Probe\n}}\n",
            probe(part)
        )
    };
    refused(&board(".temp_min &= 85degC\n    .temp_max &= -40degC", ""), "below its lowest");
    let found = builds(&board("", ".env: Industrial"));
    assert_eq!(
        failing(&found, Severity::Note),
        [(
            "no_temperature_range".to_string(),
            "T.p states no operating temperature range from its datasheet, so it is not judged against the board's environment".to_string()
        )]
    );
    let aec = ".env: Industrial { .qualification &= Qualification::Aec }";
    refused(&board("", aec), "is not AEC qualified");
    builds(&board(".qualification &= Qualification::Aec", aec));
}

/// `Board`: a board with no environment is a named note, once; `Environment`'s `.life` at the
/// end of life asks each capacitor for its end-of-life capacitance (`Life`).
#[test]
fn a_board_with_no_environment_is_one_note() {
    let found = builds(&format!("{}\nboard T {{\n    .p: Probe\n}}\n", probe("")));
    assert_eq!(
        failing(&found, Severity::Note),
        [(
            "no_environment".to_string(),
            "T states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged".to_string()
        )]
    );
}

// std::sources

/// A rail across a resistor: the analysis gives the resistor its current, the rail's ground is
/// `GND` unless the board names it, and its `.peak` is the top of its voltage.
#[test]
fn a_rail_gives_its_load_and_names_its_ground() {
    let src = r#"
import std::sources::Rail
import std::parts::passive::Resistor

board T {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .r: Resistor { .resistance &= 10kohm +/- 1% }
    .supply.pos ~> .r ~> .supply.neg
    check .supply.peak <= 5.25V else error "the peak is {.supply.peak}"
}
"#;
    builds(src);
    let realized = realize_with_std(src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let nets: Vec<&str> = realized[0].design.nets.iter().map(|n| n.name.as_str()).collect();
    assert!(nets.contains(&"GND") && nets.contains(&"VCC"), "{nets:?}");
}

/// The rail's rules on an end's bursts and its source's limits, each refused when broken. The
/// load's end draws what its resistor does, 9.2 mA to 10.4 mA.
#[test]
fn a_rails_peaks_bursts_and_floor_are_held() {
    let board = |stated: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::Resistor

module Load {{
    .power: Rail
    .r: Resistor {{ .resistance &= 510ohm +/- 1% }}
    .power.pos ~> .r ~> .power.neg
}}

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5%; .max_peak_current &= 1A }}
    .load: Load {{ {stated} }}
    .supply ~ .load.power
}}
"#
        )
    };
    builds(&board(".power.peak_current &= 0.5A; .power.duty &= 0.01; .power.rms_current &= 5mA"));
    refused(&board(".power.peak_current &= 2A"), "peak_current");
    // The burst's share and the rms current fail for every row of the resistor, so no row fits
    // it. (The message names the rows nearest by value, not the relation: see the decision log.)
    refused(&board(".power.peak_current &= 0.5A; .power.duty &= 0.03"), "no row of resistor fits .load.r");
    refused(&board(".power.rms_current &= 20mA"), "no row of resistor fits .load.r");
    refused(&board(".power.voltage_floor &= 4.9V"), "voltage_floor");
}

/// `Cell` and `Chemistry`: std's `cell` catalog has no row yet, so a board that asks for a
/// cell is refused; a project's cell provides it, and its terminals are a source.
#[test]
fn a_cell_is_a_projects_part() {
    refused(
        r#"
import std::sources::Cell

board T {
    .bt: Cell
}
"#,
        "no row",
    );
    builds(
        r#"
import std::sources::{Cell, Chemistry}
import std::parts::passive::Resistor

part TestCell provides Cell {
    pins {
        .terminals.pos  power  "+"  "1"
        .terminals.neg  power  "-"  "2"
    }
    order (.mpn, .manufacturer, .chemistry, .capacity, .internal_resistance,
           .charge_temperature, .discharge_temperature, .float_voltage, .max_charge_current,
           .package) {
        "TEST-CELL" "Test" Chemistry::LiIon 3.6kC 0.1ohm 0degC..45degC -20degC..60degC 4.2V +/- 50mV 0.5A "Cell" source "a part of this test"
    }
}

board T {
    .bt: TestCell { .terminals.voltage &= 3.0V..4.2V }
    .r: Resistor { .resistance &= 10kohm +/- 1% }
    .bt.terminals.pos ~> .r ~> .bt.terminals.neg
}
"#,
    );
}


// std::parts::passive

/// A supply and a chain across it, as most of the tests below have them.
fn chain(imports: &str, members: &str, chain: &str) -> String {
    format!(
        r#"
import std::sources::Rail
import std::parts::passive::{{{imports}}}

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5% }}
    {members}
    .supply.pos ~> {chain} ~> .supply.neg
}}
"#
    )
}

/// `Resistor`, `CatalogResistor`, `Led`, `CatalogLed` and `Color`: an LED's chain picks both
/// rows; the 0402 resistor is above half its rating, std's named warning; a rating it cannot
/// carry is refused; a tuning range bounds the pick.
#[test]
fn a_resistor_and_an_led_are_picked_from_their_catalogs() {
    let src = chain(
        "Color, Led, Resistor",
        ".led: Led { .current &= 5mA..15mA; .color &= Color::Red }\n    .r1: Resistor",
        ".r1 ~> .led",
    );
    let found = builds(&src);
    assert_eq!(
        failing(&found, Severity::Warning)
            .into_iter()
            .map(|f| f.0)
            .collect::<Vec<_>>(),
        ["power_margin"]
    );
    let realized = realize_with_std(&src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let kinds: Vec<&str> = realized[0].design.parts.iter().map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["CatalogLed", "CatalogResistor"]);
    // Too much current for any LED row: their datasheets allow 30 mA at most.
    refused(
        &chain(
            "Led, Resistor",
            ".led: Led { .current &= 40mA..60mA }\n    .r1: Resistor",
            ".r1 ~> .led",
        ),
        "no row",
    );
    builds(&chain(
        "Resistor",
        ".r: Resistor { .tune &= 9kohm..11kohm }",
        ".r",
    ));
}

/// `Capacitor`, `CatalogCapacitor` and `Dielectric`: a capacitor across a rail keeps what its
/// row's bias curve gives; a row with no curve keeps none that can be counted on; one rated
/// under 1.5 times its voltage is std's named warning; a class gives its range where a row
/// states none.
#[test]
fn a_capacitor_keeps_what_its_bias_curve_gives() {
    let cap = |stated: &str| chain("Capacitor", &format!(".c: Capacitor {{ {stated} }}"), ".c");
    builds(&cap(".effective_capacitance >= 1uF"));
    // CL10A475KO8NNNC, 4.7 uF X5R, has no bias curve.
    refused(&cap(".mpn &= \"CL10A475KO8NNNC\"; .effective_capacitance >= 1uF"), "no row");
    builds(&cap(".mpn &= \"CL10A475KO8NNNC\""));
    // CL05A225MQ5NSNC is rated 6.3 V, under 1.5 times the 5.25 V across it.
    let found = builds(&cap(".mpn &= \"CL05A225MQ5NSNC\""));
    let warnings: Vec<String> = failing(&found, Severity::Warning).into_iter().map(|f| f.0).collect();
    assert_eq!(warnings, ["voltage_margin"]);
    // A project's capacitor that states no range takes its class's: X5R works to 85 C.
    let mine = r#"
import std::env::Automotive
import std::parts::passive::{Capacitor, Dielectric}

part TestCap provides Capacitor {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn, .manufacturer, .capacitance, .max_voltage, .dielectric, .package) {
        "TEST-C" "Test" 1uF +/- 10% 10V Dielectric::X5R "0402" source "a part of this test"
    }
}

board T {
    .env: Automotive
    .c: TestCap
}
"#;
    refused(mine, "works up to");
}

/// `Environment`'s `.life` and `Life`: at the end of life a capacitor whose row states no
/// end-of-life capacitance is std's named note.
#[test]
fn at_the_end_of_life_a_capacitor_states_what_it_keeps() {
    let src = r#"
import std::env::{Industrial, Life}
import std::sources::Rail
import std::parts::passive::Capacitor

board T {
    .env: Industrial { .life &= Life::End }
    .supply: Rail { .voltage &= 3.3V +/- 5% }
    .c: Capacitor { .capacitance &= 100nF +/- 10% }
    .supply.pos ~> .c ~> .supply.neg
}
"#;
    let found = builds(src);
    let notes: Vec<String> = failing(&found, Severity::Note).into_iter().map(|f| f.0).collect();
    assert!(notes.contains(&"no_end_of_life".to_string()), "{found:#?}");
}

/// `Inductor`, `FerriteBead` and `Fuse`, with their catalogs: each is its resistance at DC in a
/// chain, held to its current rating; a fuse is held to the peak of the rail its chain starts on.
#[test]
fn an_inductor_a_bead_and_a_fuse_carry_their_chains_current() {
    let src = chain(
        "FerriteBead, Fuse, Inductor, Resistor",
        ".f: Fuse\n    .fb: FerriteBead\n    .l: Inductor\n    .r: Resistor { .resistance &= 1kohm +/- 1% }",
        ".f ~> .fb ~> .l ~> .r",
    );
    builds(&src);
    refused(
        &chain(
            "Inductor, Resistor",
            ".l: Inductor { .saturation_current <= 1mA }\n    .r: Resistor { .resistance &= 1kohm +/- 1% }",
            ".l ~> .r",
        ),
        "no row",
    );
    refused(
        &chain(
            "Fuse, Resistor",
            ".f: Fuse { .rated_voltage <= 5V }\n    .r: Resistor { .resistance &= 1kohm +/- 1% }",
            ".f ~> .r",
        ),
        "no row",
    );
}

/// `Crystal` and `CatalogCrystal`: a board that joins the case gets a four-pad row; one that
/// leaves it gets any.
#[test]
fn a_crystals_case_is_a_pin_of_the_four_pad_package() {
    let board = |join: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::Crystal

board T {{
    .gnd: Rail {{ .voltage &= 3.3V +/- 5% }}
    .y: Crystal {{ .load_capacitance &= 8pF..20pF }}
    {join}
}}
"#
        )
    };
    builds(&board(""));
    let src = board(".y.case ~ .gnd.neg");
    builds(&src);
    let realized = realize_with_std(&src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let y = realized[0].design.parts.iter().find(|p| p.path == "y").expect("the crystal");
    assert_eq!(y.package.as_deref(), Some("3225"));
}

/// `NtcThermistor`, `Supercap`, `Soldering` and `Switch` have no std rows: a project's part
/// provides each, and std's rules hold it.
#[test]
fn a_projects_part_provides_what_std_has_no_rows_for() {
    let ntc = |stated: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::{{NtcThermistor, Resistor}}

part TestNtc provides NtcThermistor {{
    pins {{
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }}
    order (.mpn, .manufacturer, .resistance_25c, .cold_resistance, .hot_resistance, .package) {{
        "TEST-NTC" "Test" 10kohm +/- 1% 197kohm 0.53kohm "0603" source "a part of this test"
    }}
}}

board T {{
    .supply: Rail {{ .voltage &= 3.3V +/- 5% }}
    .th: TestNtc {{ {stated} }}
    .r: Resistor {{ .resistance &= 10kohm +/- 1% }}
    .supply.pos ~> .r ~> .th ~> .supply.neg
}}
"#
        )
    };
    builds(&ntc(""));
    builds(&ntc(".resistance &= 1.455kohm..27.445kohm"));
    refused(&ntc(".resistance &= 0.1kohm..27.445kohm"), "");

    let supercap = |stated: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::{{Soldering, Supercap}}

part TestSupercap provides Supercap {{
    pins {{
        .p  passive  "+"  "1"
        .n  passive  "-"  "2"
    }}
    order (.mpn, .manufacturer, .capacitance, .esr, .dc_esr, .leakage_current, .max_voltage,
           .cells, .soldering, .package) {{
        "TEST-SC" "Test" 1F +/- 20% 0.1ohm 0.2ohm 10uA steps {{ 65degC: 5.5V, 85degC: 4.2V }} 2 Soldering::Hand "Radial_D8.0mm_P3.50mm" source "a part of this test"
    }}
}}

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5% }}
    .sc: TestSupercap {{ {stated} }}
    .supply.pos ~> .sc ~> .supply.neg
}}
"#
        )
    };
    builds(&supercap(".assembly &= AssemblyMode::Hand"));
    refused(&supercap(""), "may only be soldered by hand");

    let switch = r#"
import std::sources::Rail
import std::parts::passive::Switch

part TestSwitch provides Switch {
    pins {
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }
    order (.mpn, .manufacturer, .rated_current, .rated_voltage, .package) {
        "TEST-SW" "Test" 50mA 12V "SW-SPST" source "a part of this test"
    }
}

board T {
    .sw: TestSwitch { .current &= 0.1A }
}
"#;
    refused(switch, "");
}


// The catalogs

/// The rows of a CSV file, each cell unquoted (`""` is a quote inside a quoted cell).
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let (mut row, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => row.push(std::mem::take(&mut cell)),
            ('\n', false) => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (c, _) => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// A file's rows by their header: each row a map from column to cell.
fn table(path: &std::path::Path) -> Vec<std::collections::BTreeMap<String, String>> {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let mut rows = csv_rows(&text).into_iter();
    let header = rows.next().expect("a header");
    rows.map(|r| header.iter().cloned().zip(r).collect()).collect()
}

/// Each catalog of the new std is today's (`data/jlcpcb/catalog/<family>.csv`) row for row:
/// the same part numbers in the same order, each row's `source` word for word, its LCSC code
/// and class those of `data/offers/lcsc.csv`, a capacitor's bias curve its derating, and every
/// column both have the same cell, but for the temperatures, which today's file writes in kelvin
/// and the new one in degC (a `K` literal is a difference, open question 5). A catalog with no
/// file of today's has no row.
#[test]
fn the_catalogs_keep_todays_rows_and_sources_word_for_word() {
    let root = crate::common::manifest_dir().join("../..");
    let offers: std::collections::BTreeMap<String, (String, String)> =
        table(&root.join("data/offers/lcsc.csv"))
            .into_iter()
            .map(|r| (r["mpn"].clone(), (r["sku"].clone(), r["class"].to_lowercase())))
            .collect();
    let dir = crate::common::std_next_dir().join("catalogs");
    let mut families: Vec<_> = std::fs::read_dir(&dir)
        .expect("the catalogs")
        .map(|e| e.expect("an entry").path())
        .collect();
    families.sort();
    assert!(families.len() >= 9, "{families:?}");
    for new in families {
        let family = new.file_stem().expect("a name").to_string_lossy().into_owned();
        let new = table(&new);
        let today = root.join(format!("data/jlcpcb/catalog/{family}.csv"));
        if !today.exists() {
            // A catalog today's std has no file for (a connector whose row a project adds).
            assert!(new.is_empty(), "{family} has rows and no file of today's");
            continue;
        }
        let old = table(&today);
        let mpns = |t: &[std::collections::BTreeMap<String, String>]| -> Vec<String> {
            t.iter().map(|r| r["mpn"].clone()).collect()
        };
        assert_eq!(mpns(&new), mpns(&old), "{family}");
        for (n, o) in new.iter().zip(&old) {
            let at = format!("{family} {}", n["mpn"]);
            assert_eq!(n["source"], o["source"], "{at}");
            let (sku, class) = &offers[&n["mpn"]];
            assert_eq!((&n["lcsc"], &n["lcsc_class"]), (sku, class), "{at}");
            if let Some(curve) = n.get("bias_ratio") {
                // Today's `derate capacitance by bias: 0:1 2.5:0.99`, as a curve over volts.
                let points: Vec<String> = o["effective_capacitance"]
                    .split_once(':')
                    .expect("a derating")
                    .1
                    .split_whitespace()
                    .map(|p| {
                        let (v, k) = p.split_once(':').expect("a point");
                        format!("{v}V: {k}")
                    })
                    .collect();
                let want = if points.is_empty() {
                    String::new()
                } else {
                    format!("linear {{ {} }}", points.join(", "))
                };
                assert_eq!(curve, &want, "{at} bias_ratio");
            }
            for (column, cell) in n {
                let Some(was) = o.get(column) else { continue };
                if column.starts_with("temp_") && !was.is_empty() {
                    let kelvin: f64 = was.trim_end_matches('K').parse().expect("kelvin");
                    let celsius: f64 = cell.trim_end_matches("degC").parse().expect("degC");
                    assert!((kelvin - 273.15 - celsius).abs() < 1e-9, "{at} {column}");
                } else {
                    assert_eq!(cell, was, "{at} {column}");
                }
            }
        }
    }
}
