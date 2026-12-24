//! The new std's diodes and transistors (`std-next/parts/diode.nsm` and `transistor.nsm`,
//! porting step 4): a test board for each definition, checked, resolved and realized through
//! the reset stages, as `std_next.rs` does for steps 1 to 3. The catalogs are held to today's
//! files by `std_next::the_catalogs_keep_todays_rows_and_sources_word_for_word`.

use netsmith_realize::Held;
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::{Origin, Outcome};
use netsmith_semantics::Severity;

use crate::common::{errors, messages, realize_with_std, resolve_with_std};

const T: &str = "T";

/// A finding: its severity, its check's name (empty for an unnamed check or a relation), its
/// message and its outcome.
type Found = (Severity, String, String, &'static str);

/// What the board `T` finds: each check's or relation's finding.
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

/// The board `T` of `src` resolved and realized: the messages of what failed (the resolve's
/// errors, then the realize's), and every finding.
fn built(src: &str) -> (Vec<String>, Vec<Found>) {
    let done = resolve_with_std(src, T).1;
    let mut failed: Vec<String> = errors(&done).into_iter().map(|(m, _)| m).collect();
    if failed.is_empty()
        && let Err(e) = realize_with_std(src, T, &Held::new())
    {
        failed.extend(messages(&e).into_iter().map(|(m, _)| m));
    }
    (failed, found(&done))
}

/// The messages of what in `found` fails with an error.
fn failing_errors(found: &[Found]) -> Vec<String> {
    found
        .iter()
        .filter(|f| f.0 == Severity::Error && f.3 == "fails")
        .map(|f| f.2.clone())
        .collect()
}

/// Asserts the board builds with no error, and gives its findings.
fn builds(src: &str) -> Vec<Found> {
    let (failed, found) = built(src);
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(failing_errors(&found).is_empty(), "{found:#?}");
    found
}

/// Asserts the board fails, one of its errors saying `words`.
fn refused(src: &str, words: &str) {
    let (failed, found) = built(src);
    let all: Vec<String> = failed.into_iter().chain(failing_errors(&found)).collect();
    assert!(
        all.iter().any(|m| m.contains(words)),
        "no error says {words:?}: {all:#?}"
    );
}

/// The part number and the kind of the part at `path` of the realized board.
fn picked(src: &str, path: &str) -> (String, String) {
    let realized = realize_with_std(src, T, &Held::new()).unwrap_or_else(|e| panic!("{e:?}"));
    let r = &realized[0];
    let at = r
        .design
        .parts
        .iter()
        .position(|p| p.path == path)
        .unwrap_or_else(|| panic!("no part {path}"));
    (
        r.sourcing[at].mpn.clone().unwrap_or_default(),
        r.design.parts[at].kind.clone(),
    )
}

/// A board `T` with a supply rail `.supply` (`rail` its narrowings), `members` and `body`.
fn board(imports: &str, rail: &str, members: &str, body: &str) -> String {
    format!(
        r#"
import std::sources::Rail
{imports}

board T {{
    .supply: Rail {{ {rail} }}
    {members}
    {body}
}}
"#
    )
}

const FIVE: &str = ".voltage &= 5V +/- 5%";

// Diode and Schottky

/// `Diode` and `CatalogDiode`: in a chain it conducts and is picked from its catalog; across a
/// rail it blocks with its cathode on `pos`, and a rail above its rating is refused. (One wired
/// to conduct across a rail is a gap: see `std-next/GAPS.md`.)
#[test]
fn a_diode_conducts_in_its_chain_and_blocks_across_a_rail() {
    let imports = "import std::parts::passive::Resistor\nimport std::parts::diode::Diode";
    let src = board(
        imports,
        FIVE,
        ".d: Diode\n    .r: Resistor { .resistance &= 1kohm +/- 1% }",
        ".supply.pos ~> .d ~> .r ~> .supply.neg",
    );
    builds(&src);
    assert_eq!(picked(&src, "d"), ("1N4148W".into(), "CatalogDiode".into()));
    let across = |join: &str, rail: &str| {
        board(
            "import std::parts::diode::Diode",
            rail,
            ".d: Diode",
            join,
        )
    };
    builds(&across(".d.cathode ~ .supply.pos\n    .d.anode ~ .supply.neg", FIVE));
    // No row blocks 2 kV.
    refused(
        &across(
            ".d.cathode ~ .supply.pos\n    .d.anode ~ .supply.neg",
            ".voltage &= 2kV +/- 5%",
        ),
        "no row of diode fits",
    );
}

/// The first part with a reverse rating in a chain from a rail that states a `.reverse_peak`
/// blocks it (ADR 0091, `Rail.reverse_peak`): the 75 V 1N4148W is refused for 100 V, and the
/// 1000 V M7 is picked; a diode behind it is not held to it.
#[test]
fn the_first_diode_of_a_chain_blocks_its_rails_reverse_peak() {
    let imports = "import std::parts::passive::Resistor\nimport std::parts::diode::Diode";
    let rail = ".voltage &= 12V +/- 10%; .reverse_peak &= 100V";
    let one = |stated: &str| {
        board(
            imports,
            rail,
            &format!(".d: Diode {{ {stated} }}\n    .r: Resistor {{ .resistance &= 10kohm +/- 1% }}"),
            ".supply.pos ~> .d ~> .r ~> .supply.neg",
        )
    };
    assert_eq!(picked(&one(""), "d").0, "M7");
    refused(&one(".mpn &= \"1N4148W\""), "the wrong way round");
    // The rail states no reverse peak: the check is not evaluated, and the first row is taken.
    let quiet = board(
        imports,
        ".voltage &= 12V +/- 10%",
        ".d: Diode\n    .r: Resistor { .resistance &= 10kohm +/- 1% }",
        ".supply.pos ~> .d ~> .r ~> .supply.neg",
    );
    assert_eq!(picked(&quiet, "d").0, "1N4148W");
    // A diode behind the first is protected by it.
    let behind = board(
        imports,
        rail,
        ".d1: Diode { .mpn &= \"M7\" }\n    .d2: Diode { .mpn &= \"1N4148W\" }\n    .r: Resistor { .resistance &= 10kohm +/- 1% }",
        ".supply.pos ~> .d1 ~> .d2 ~> .r ~> .supply.neg",
    );
    builds(&behind);
}

/// A diode behind a fuse carries what the fuse lets through (`Fuse.limit_current`, over
/// `upstream(Fuse)`): the 150 mA 1N4148W is refused behind a 200 mA fuse, and the 1 A M7 is
/// picked.
#[test]
fn a_diode_behind_a_fuse_is_rated_for_what_the_fuse_lets_through() {
    let imports = "import std::parts::passive::{Fuse, Resistor}\nimport std::parts::diode::Diode";
    let src = |stated: &str| {
        board(
            imports,
            FIVE,
            &format!(
                ".f: Fuse {{ .rated_current &= 0.2A }}\n    .d: Diode {{ {stated} }}\n    .r: Resistor {{ .resistance &= 10kohm +/- 1% }}"
            ),
            ".supply.pos ~> .f ~> .d ~> .r ~> .supply.neg",
        )
    };
    assert_eq!(picked(&src(""), "d").0, "M7");
    refused(&src(".mpn &= \"1N4148W\""), "the fuse in front of it lets");
    // A fuse behind the diode gives it nothing.
    let after = board(
        imports,
        FIVE,
        ".f: Fuse { .rated_current &= 0.2A }\n    .d: Diode { .mpn &= \"1N4148W\" }\n    .r: Resistor { .resistance &= 10kohm +/- 1% }",
        ".supply.pos ~> .d ~> .f ~> .r ~> .supply.neg",
    );
    builds(&after);
}

/// `Schottky` and `CatalogSchottky` have `Diode`'s rules: picked from their own catalog, held to
/// a rail's reverse peak (the 100 V SS210 for 60 V).
#[test]
fn a_schottky_has_the_rules_of_a_diode() {
    let imports = "import std::parts::passive::Resistor\nimport std::parts::diode::Schottky";
    let src = |rail: &str| {
        board(
            imports,
            rail,
            ".d: Schottky\n    .r: Resistor { .resistance &= 1kohm +/- 1% }",
            ".supply.pos ~> .d ~> .r ~> .supply.neg",
        )
    };
    assert_eq!(picked(&src(FIVE), "d"), ("1N5819WS".into(), "CatalogSchottky".into()));
    assert_eq!(picked(&src(".voltage &= 12V +/- 10%; .reverse_peak &= 60V"), "d").0, "SS210");
}

// Zener

/// `Zener` and `CatalogZener` across a rail: a rail above every breakdown of the row is refused
/// (ADR 0098), one with no breakdown stated is given a row whose breakdown reaches the rail, and
/// one wired the wrong way round is refused. A Zener is no DC element (a gap), so it is joined
/// with `~`, and the rail has a load the analysis solves.
#[test]
fn a_zener_across_a_rail_does_not_surely_conduct() {
    let src = |stated: &str, join: &str| {
        board(
            "import std::parts::passive::Resistor\nimport std::parts::diode::Zener",
            ".voltage &= 12V +/- 5%",
            &format!(".z: Zener {{ {stated} }}\n    .load: Resistor {{ .resistance &= 10kohm +/- 1% }}"),
            &format!("{join}\n    .supply.pos ~> .load ~> .supply.neg"),
        )
    };
    let right = ".z.cathode ~ .supply.pos\n    .z.anode ~ .supply.neg";
    assert_eq!(picked(&src("", right), "z"), ("BZT52C12".into(), "CatalogZener".into()));
    refused(&src(".zener_voltage &= 3.1V..3.5V", right), "no row of zener fits");
    refused(
        &src(
            ".mpn &= \"BZT52C12\"",
            ".z.anode ~ .supply.pos\n    .z.cathode ~ .supply.neg",
        ),
        ".z.bias must be at least 0V",
    );
}

/// A Zener's voltage over temperature: the board's environment gives the shift from 25 C, and
/// the row's coefficient moves the breakdown over it (BZT52C15: 15.6 V + 13 mV * 100 = 16.9 V at
/// 125 C). With no environment and no shift there is none, and a bound on it is not evaluated.
#[test]
fn a_zeners_voltage_follows_the_environment() {
    let src = |env: &str, limit: &str| {
        format!(
            r#"
import std::env::Automotive
import std::parts::diode::Zener

board T {{
    {env}
    .z: Zener {{ .zener_voltage &= 13V..16V }}
    check .z.voltage_over_temperature <= {limit}
        else error "the clamp reaches {{.z.voltage_over_temperature}}"
}}
"#
        )
    };
    builds(&src(".env: Automotive", "17V"));
    refused(&src(".env: Automotive", "16.5V"), "the clamp reaches");
    let found = builds(&src("", "16.5V"));
    assert!(
        found.iter().any(|f| f.2.contains("the clamp reaches") && f.3 == "not evaluated"),
        "{found:#?}"
    );
}

// Tvs and TvsBidirectional

/// `Tvs` and `CatalogTvs` across a rail: the rail stays under its stand-off and its clamp under
/// what it protects; one wired the wrong way round is refused; a design that asks for a
/// breakdown voltage gets the one row that records it (SMDJ36A).
#[test]
fn a_tvs_diode_stands_off_its_rail_and_clamps_under_what_it_protects() {
    let src = |stated: &str, chain: &str| {
        board(
            "import std::parts::diode::Tvs",
            ".voltage &= 12V +/- 10%",
            &format!(".t: Tvs {{ {stated} }}"),
            chain,
        )
    };
    let right = ".supply.pos ~> .t ~> .supply.neg";
    let sixty = ".protected_limit &= 60V";
    assert_eq!(picked(&src(sixty, right), "t"), ("SMAJ24A".into(), "CatalogTvs".into()));
    // SMAJ15A stands off 15 V and clamps at 24.4 V, under a 30 V limit.
    assert_eq!(picked(&src(".protected_limit &= 30V", right), "t").0, "SMAJ15A");
    refused(&src(&format!("{sixty}; .standoff_voltage <= 12V"), right), "no row of tvs fits");
    refused(
        &src(&format!("{sixty}; .mpn &= \"SMAJ24A\""), ".t.anode ~ .supply.pos\n    .t.cathode ~ .supply.neg"),
        ".t.bias",
    );
    let vbr = board(
        "import std::parts::diode::Tvs",
        ".voltage &= 12V +/- 10%",
        ".t: Tvs { .protected_limit &= 60V }",
        &format!("{right}\n    check (.t.breakdown_voltage else 0V) >= 35V else error \"no VBR\""),
    );
    assert_eq!(picked(&vbr, "t").0, "SMDJ36A");
}

/// A unidirectional TVS diode first in a chain from a rail that can be reversed conducts the
/// reversed supply, and is refused (ADR 0091); behind a blocking diode it is not.
#[test]
fn a_tvs_diode_first_on_a_reversed_rail_is_refused() {
    let rail = ".voltage &= 12V +/- 10%; .reverse_peak &= 30V";
    refused(
        &board(
            "import std::parts::diode::Tvs",
            rail,
            ".t: Tvs { .protected_limit &= 60V }",
            ".supply.pos ~> .t ~> .supply.neg",
        ),
        "conducts the reversed supply",
    );
    builds(&board(
        "import std::parts::passive::Resistor\nimport std::parts::diode::{Schottky, Tvs}",
        rail,
        ".d: Schottky\n    .t: Tvs { .protected_limit &= 60V }\n    .r: Resistor { .resistance &= 10kohm +/- 1% }",
        ".supply.pos ~> .d ~> .t ~> .supply.neg\n    .d.cathode ~> .r ~> .supply.neg",
    ));
}

/// `TvsBidirectional` and its catalog: either way round across a rail, held to its stand-off.
#[test]
fn a_bidirectional_tvs_diode_works_either_way_round() {
    let src = |rail: &str, join: &str| {
        board(
            "import std::parts::diode::TvsBidirectional",
            rail,
            ".t: TvsBidirectional { .protected_limit &= 60V }",
            join,
        )
    };
    let one = ".t.a1 ~ .supply.pos\n    .t.a2 ~ .supply.neg";
    let other = ".t.a2 ~ .supply.pos\n    .t.a1 ~ .supply.neg";
    let twelve = ".voltage &= 12V +/- 5%";
    assert_eq!(
        picked(&src(twelve, one), "t"),
        ("SMDJ36CA".into(), "CatalogTvsBidirectional".into())
    );
    builds(&src(twelve, other));
    refused(&src(".voltage &= 48V +/- 5%", one), "no row of tvs_bidirectional fits");
}

// NMosfet and PMosfet

/// `NMosfet` and `CatalogNMosfet` as a low-side switch: entered at its drain, it carries its
/// load's current while on (the analysis judges it off too); a drive under the row's `.on_resistance_vgs` refuses the row (the 2N7002 is
/// guaranteed at 5 V, the AO3400A at 2.5 V, and a drive of 5 V +/- 5 % is under 5 V at its low
/// end); a blocked voltage over every rating is refused.
#[test]
fn an_n_channel_mosfet_switches_its_load_low_side() {
    let src = |drive: &str, stated: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::transistor::NMosfet

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5% }}
    .drive: Rail {{ .voltage &= {drive} }}
    .supply.neg ~ .drive.neg
    .r: Resistor {{ .resistance &= 1kohm +/- 1% }}
    .q: NMosfet {{ .gate_source_voltage &= {drive}; {stated} }}
    .q.gate ~ .drive.pos
    .supply.pos ~> .r ~> .q ~> .supply.neg
    check max(.q.current) >= 4mA else error "the switch carries {{.q.current}}"
}}
"#
        )
    };
    // 5 V +/- 5% does not meet the 2N7002's guarantee at 5 V; 6 V +/- 5% does.
    let five = "6V +/- 5%";
    let off = ".drain_source_voltage &= 5.25V";
    assert_eq!(picked(&src(five, off), "q"), ("2N7002".into(), "CatalogNMosfet".into()));
    assert_eq!(picked(&src("3.3V +/- 3%", off), "q").0, "AO3400A");
    refused(&src("3.3V +/- 3%", &format!("{off}; .mpn &= \"2N7002\"")), "guarantees");
    refused(&src(five, ".drain_source_voltage &= 100V"), "no row of n_mosfet fits");
}

/// `PMosfet` and `CatalogPMosfet` as a high-side switch: entered at its source, it carries its
/// load's current while on, and its drive is a magnitude.
#[test]
fn a_p_channel_mosfet_switches_its_load_high_side() {
    let src = |drive: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::transistor::PMosfet

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5% }}
    .r: Resistor {{ .resistance &= 1kohm +/- 1% }}
    .q: PMosfet {{ .drain_source_voltage &= 5.25V; .gate_source_voltage &= {drive} }}
    .q.gate ~ .supply.neg
    .supply.pos ~> .q ~> .r ~> .supply.neg
    check max(.q.current) >= 4mA else error "the switch carries {{.q.current}}"
}}
"#
        )
    };
    assert_eq!(picked(&src("5V +/- 5%"), "q"), ("AO3401A".into(), "CatalogPMosfet".into()));
    // Over the AO3401A's 12 V and under the AO3407A's 20 V.
    assert_eq!(picked(&src("15V"), "q").0, "AO3407A");
    refused(&src("25V"), "no row of p_mosfet fits");
}



