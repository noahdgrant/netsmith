//! P10: providers (06 4.3.2; 13 4.4; design 4.2; row S3). The solver tries each open key's
//! providers, the lock's first, prunes each on its elaboration and its static relations, and
//! takes the first whose design holds; when none does, `no provider of BuckConverter works for
//! .reg: ...` lists each provider with its first failure, nearest first.
//!
//! Awaiting the owner's review: every word of S3 after its prefix (`the nearest, X, fails
//! because …; Y fails because …`, and `every provider fails because …` when the contract view
//! already fails), and the lock's note `13-lock-moved` (`the lock's GaugeA for `.g` no longer
//! works; picked GaugeB`).

use std::collections::BTreeMap;

use netsmith_resolve::messages::{LOCK_MOVED, NO_PROVIDER};
use netsmith_resolve::model::BoardLock;
use netsmith_resolve::{Project, Resolved, resolve};
use netsmith_semantics::Severity;

use crate::common::{BOARDS, check_fixtures, def, mine, project, resolve_board, with};

/// Row S3 of 06, as the rules table writes it.
const S3_ROW: &str = r#"no provider of BuckConverter works for .reg: ..."#;

/// This package's rule codes.
const RULES: &[&str] = &[NO_PROVIDER, LOCK_MOVED];

/// A generic of one value, two part providers and a board that asks for it, with `ask` in
/// the board. Every part is invented.
fn gauge(ask: &str) -> String {
    format!(
        r#"
/// A value, and nothing else. Invented.
generic Gauge {{
    .v: Voltage
}}

/// Invented.
part GaugeA provides Gauge {{
    .v &= 2V
    order (.mpn) {{
        "GAUGE-A" source "invented for netsmith's solver tests"
    }}
}}

/// Invented.
part GaugeB provides Gauge {{
    .v &= 4V
    order (.mpn) {{
        "GAUGE-B" source "invented for netsmith's solver tests"
    }}
}}

board T {{
    .g: Gauge
    {ask}
}}
"#
    )
}

/// Resolves the board `T` of `src` with `lock`.
fn resolve_locked(src: &str, lock: Option<&BoardLock>, locked: bool) -> Resolved {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "fx::t", "T");
    let p = Project {
        lock,
        locked,
        ..project(&checked)
    };
    resolve(&p, unit)
}

/// The mpns picked.
fn mpns(done: &Resolved) -> Vec<&str> {
    done.picks.iter().map(|p| p.mpn.as_str()).collect()
}

#[test]
fn the_first_provider_that_holds_is_picked_and_locked() {
    let done = resolve_locked(&gauge(".g.v >= 3V"), None, false);
    assert_eq!(mine(&done, RULES), vec![]);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    assert_eq!(mpns(&done), ["GAUGE-B"]);
    assert_eq!(
        done.lock.providers,
        BTreeMap::from([("g".to_string(), "fx::t::GaugeB".to_string())])
    );
    // The contract view, then GaugeA (pruned on its static relation), then GaugeB.
    assert_eq!(done.work.elaborations, 3);
    assert!(done.work.trials >= 2, "{:?}", done.work);
}

#[test]
fn with_no_narrowing_the_first_provider_is_picked() {
    let done = resolve_locked(&gauge(""), None, false);
    assert_eq!(mine(&done, RULES), vec![]);
    assert_eq!(mpns(&done), ["GAUGE-A"]);
}

#[test]
fn no_provider_works_lists_each_with_its_failure_nearest_first() {
    let done = resolve_locked(&gauge(".g.v <= 1V"), None, false);
    assert_eq!(
        mine(&done, RULES),
        vec![(
            "no provider of Gauge works for .g: the nearest, GaugeA, fails because .g.v must be \
             at most 1V, but 2V can be above 1V; GaugeB fails because .g.v must be at most 1V, \
             but 4V can be above 1V"
                .to_string(),
            NO_PROVIDER
        )]
    );
    assert_eq!(done.picks, vec![]);
    // The nearest is the least broken, not the first tried.
    let done = resolve_locked(&gauge(".g.v >= 5V"), None, false);
    let found = mine(&done, RULES);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .0
            .starts_with("no provider of Gauge works for .g: the nearest, GaugeB, fails because"),
        "{found:?}"
    );
}

#[test]
fn the_contract_view_that_fails_tries_no_provider() {
    // The board's relation on the generic's member breaks in the contract view: every
    // provider fails, and S3 says so.
    let src = gauge(".g.v &= 1V\n    .g.v >= 2V");
    let done = resolve_locked(&src, None, false);
    assert_eq!(
        mine(&done, RULES),
        vec![(
            "no provider of Gauge works for .g: every provider fails because .g.v must be at \
             least 2V, but 1V can be below 2V"
                .to_string(),
            NO_PROVIDER
        )]
    );
    assert_eq!(done.work.elaborations, 1, "{:?}", done.work);
    // A search that tries every provider elaborates each.
    let tried = resolve_locked(&gauge(".g.v <= 1V"), None, false);
    assert_eq!(tried.work.elaborations, 3, "{:?}", tried.work);
    assert!(done.work.elaborations < tried.work.elaborations);
}

#[test]
fn the_locked_provider_is_tried_first() {
    let lock = BoardLock {
        providers: BTreeMap::from([("g".to_string(), "fx::t::GaugeB".to_string())]),
        ..BoardLock::default()
    };
    let done = resolve_locked(&gauge(""), Some(&lock), false);
    assert_eq!(mine(&done, RULES), vec![]);
    assert_eq!(mpns(&done), ["GAUGE-B"]);
    assert_eq!(done.lock.providers, lock.providers);
}

#[test]
fn providers_rank_by_the_lock_then_the_preferred_list_then_the_program() {
    // The owner's decision of 2026-12-22 (13 4.4.3): the preferred list names GaugeB's row, so
    // it is tried before GaugeA, which the program lists first; the lock still comes first.
    let src = gauge("");
    let checked = with(&src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "fx::t", "T");
    let base = project(&checked);
    let prefs = netsmith_resolve::Preferences {
        preferred: vec![(None, "GAUGE-B".to_string())],
        ..base.prefs.clone()
    };
    let preferring = Project {
        prefs: prefs.clone(),
        ..base.clone()
    };
    let done = resolve(&preferring, unit);
    assert_eq!(mine(&done, RULES), vec![]);
    assert_eq!(mpns(&done), ["GAUGE-B"]);
    let lock = BoardLock {
        providers: BTreeMap::from([("g".to_string(), "fx::t::GaugeA".to_string())]),
        ..BoardLock::default()
    };
    let locked = Project {
        lock: Some(&lock),
        prefs,
        ..base
    };
    let done = resolve(&locked, unit);
    assert_eq!(mine(&done, RULES), vec![]);
    assert_eq!(mpns(&done), ["GAUGE-A"]);
}

#[test]
fn a_locked_provider_that_no_longer_works_is_searched_again_with_a_note() {
    let lock = BoardLock {
        providers: BTreeMap::from([("g".to_string(), "fx::t::GaugeA".to_string())]),
        ..BoardLock::default()
    };
    let src = gauge(".g.v >= 3V");
    let done = resolve_locked(&src, Some(&lock), false);
    let note = "the lock's GaugeA for `.g` no longer works; picked GaugeB".to_string();
    assert_eq!(mine(&done, RULES), vec![(note.clone(), LOCK_MOVED)]);
    let d = done.diagnostics.iter().find(|d| d.rule == LOCK_MOVED).unwrap();
    assert_eq!(d.severity, Severity::Note);
    assert_eq!(mpns(&done), ["GAUGE-B"]);
    // With `locked`, it is an error.
    let done = resolve_locked(&src, Some(&lock), true);
    let d = done.diagnostics.iter().find(|d| d.rule == LOCK_MOVED).unwrap();
    assert_eq!((d.message.clone(), d.severity), (note, Severity::Error));
}

/// `buck_open` with its input at `input`.
fn buck_open(input: &str) -> String {
    format!(
        r#"
import proof::sources::Rail
import proof::regulator::BuckConverter

board T {{
    .input: Rail {{ .voltage &= {input}; .pos.net &= "VIN" }}
    .reg: BuckConverter {{ .vout.voltage &= 3.3V +/- 3% }}
    .out: Rail {{ .pos.net &= "3V3" }}
    .input ~ .reg.vin
    .reg.vout ~ .out
}}
"#
    )
}

#[test]
fn no_provider_of_buck_converter_works_at_30v() {
    // Zbuck's elaboration fails (its enable pin is joined to nothing), so it has no violation
    // and comes last; the other two break their input range, the least broken first.
    let done = resolve_locked(&buck_open("30V"), None, false);
    let found = mine(&done, RULES);
    assert_eq!(found.len(), 1, "{found:?}");
    let prefix = S3_ROW.trim_end_matches("...");
    assert!(found[0].0.starts_with(prefix), "{found:?}");
    assert_eq!(
        found[0].0,
        "no provider of BuckConverter works for .reg: the nearest, Buck<Tps54202>, fails \
         because .reg.vin.voltage must be at most .reg.ic.max_input_voltage, but 30V can be \
         above 28V; Buck<Zbuck2> fails because .reg.vin.voltage must be at most \
         .reg.ic.max_input_voltage, but 30V can be above 17V; Buck<Zbuck> fails because its \
         elaboration fails: `.reg.ic.en` (EN, input) is joined to nothing; join it, or mark it \
         unused"
    );
    assert_eq!(found[0].1, NO_PROVIDER);
}

#[test]
fn buck_open_at_12v_picks_buck_zbuck2_and_locks_both_keys() {
    // Zbuck has an enable pin, which `buck_open` cannot join: its elaboration fails, and
    // Zbuck2, the next in the program's order, is picked.
    let (_, done) = resolve_board("src::boards::buck_open", "BuckOpen");
    assert_eq!(mine(&done, RULES), vec![]);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    assert_eq!(
        done.lock.providers,
        BTreeMap::from([
            ("reg".to_string(), "proof::regulator::Buck".to_string()),
            ("reg<Ic>".to_string(), "src::parts::Zbuck2".to_string()),
        ])
    );
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    // The boards with a generic member wait on the DC model (the buck boards: P8's report);
    // the rest name every provider, so the search is the contract view alone.
    let checked = check_fixtures();
    for (module, name) in BOARDS {
        if module.contains("buck") || module.ends_with("sensor_node") || *name == "Pair" {
            continue;
        }
        let unit = def(&checked, module, name);
        let done = resolve(&project(&checked), unit);
        assert_eq!(mine(&done, RULES), vec![], "{module}::{name}");
    }
}

/// A board's resistor with a project's own part that provides `Resistor` beside std's catalog
/// part (every family is a generic, the owner's decision of 2026-12-24), asking `ask` of it.
fn shunt(ask: &str) -> String {
    format!(
        r#"
import proof::passive::Resistor

/// A four-pad shunt. Invented.
part Shunt provides Resistor {{
    pins {{
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }}
    order (.mpn, .manufacturer, .resistance, .max_power, .package) {{
        "SHUNT-10M" "Invented" 10mohm +/- 1% 1W "2512" source "invented for netsmith's solver tests"
    }}
}}

board T {{
    .r: Resistor {{ {ask} }}
}}
"#
    )
}

/// A project's own provider of a family is a candidate beside the catalog's rows: the search
/// takes the catalog part where a row of it holds, and the project's part where none does, and
/// the lock names the provider, now that there is a choice.
#[test]
fn a_projects_own_provider_of_a_family_is_a_candidate_beside_the_catalog() {
    let done = resolve_locked(&shunt(".resistance &= 9mohm..11mohm"), None, false);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    assert_eq!(mpns(&done), ["SHUNT-10M"]);
    assert_eq!(
        done.lock.providers,
        BTreeMap::from([("r".to_string(), "fx::t::Shunt".to_string())])
    );

    let done = resolve_locked(&shunt(".resistance &= 330ohm +/- 5%"), None, false);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    assert_eq!(done.picks.len(), 1);
    assert_ne!(mpns(&done), ["SHUNT-10M"]);
    assert_eq!(
        done.lock.providers,
        BTreeMap::from([(
            "r".to_string(),
            "proof::passive::CatalogResistor".to_string()
        )])
    );
}

/// With std's catalog part the one provider of `Resistor`, a resistor is no choice: it is
/// neither a trial nor in the lock's providers, and a row that no value fits is reported as
/// the catalog's own failure, not as a provider's.
#[test]
fn a_lone_catalog_provider_is_no_choice() {
    let src = "import proof::passive::Resistor\n\nboard T {\n    .r: Resistor { .resistance &= 330ohm +/- 5% }\n}\n";
    let done = resolve_locked(src, None, false);
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    assert_eq!(done.picks.len(), 1);
    assert!(done.lock.providers.is_empty(), "{:?}", done.lock.providers);
    assert_eq!(done.work.trials, 1, "{:?}", done.work);

    let src = "import proof::passive::Resistor\n\nboard T {\n    .r: Resistor { .resistance &= 3mohm..4mohm }\n}\n";
    let done = resolve_locked(src, None, false);
    assert_eq!(mine(&done, RULES), vec![]);
    assert!(
        done.diagnostics
            .iter()
            .any(|d| d.rule == netsmith_resolve::messages::NO_ROW),
        "{:?}",
        done.diagnostics
    );
}

#[test]
fn a_relation_of_the_design_that_the_contract_view_breaks_is_reported_as_itself() {
    // Issue #1896: a relation that reads nothing of `.g` fails whatever the provider, so the
    // generic is not blamed: the relation's own message (S2) is reported, and no provider is
    // tried.
    let src = gauge(".x: Voltage\n    .x &= 1V\n    .x >= 2V");
    let done = resolve_locked(&src, None, false);
    let found: Vec<(String, &str)> = done
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message.clone(), d.rule))
        .collect();
    assert_eq!(
        found,
        vec![(
            ".x must be at least 2V, but 1V can be below 2V".to_string(),
            netsmith_resolve::messages::BOUND
        )]
    );
    assert_eq!(done.work.elaborations, 1, "{:?}", done.work);
}

#[test]
fn a_pick_that_fails_under_every_provider_is_reported_as_itself() {
    // Issue #1896: `.p`'s rows fail whichever Gauge is picked, so the failure is `.p`'s own
    // (S4), not "no provider of Gauge works".
    let src = gauge(".p: Pick\n    .p.w >= 3V").replace(
        "board T {",
        r#"/// Invented.
part Pick {
    .designator &= "U"
    .w: Voltage
    order (.mpn, .w) {
        "PICK-1" 1V source "invented for netsmith's solver tests"
        "PICK-2" 2V source "invented for netsmith's solver tests"
    }
}

board T {"#,
    );
    let done = resolve_locked(&src, None, false);
    let found: Vec<(String, &str)> = done
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.message.clone(), d.rule))
        .collect();
    assert_eq!(
        found,
        vec![(
            "no order code of Pick fits: the nearest, PICK-2, fails because .p.w must be at \
             least 3V, but 2V can be below 3V; PICK-1 fails because .p.w must be at least 3V, \
             but 1V can be below 3V"
                .to_string(),
            netsmith_resolve::messages::NO_ORDER_CODE
        )]
    );
    assert_eq!(done.picks, vec![]);
}
