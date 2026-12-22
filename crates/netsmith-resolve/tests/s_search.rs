//! P8: the value search (02; 04 4.3.2, 4.5.1, 4.5.4; 09 4.3; design 4.4): static constraints
//! refuse no row, coupled orders are searched together and uncoupled ones apart, a failure
//! jumps back to the choice it comes from, warnings steer the pick under `prefer`, and every
//! trial is counted and may be cancelled.
//!
//! Messages of this file that await the owner's review: ``nothing limits the pick of `.a`:
//! it took ZA-1; any row would do`` (`04-unlimited`), and the others of `search/dfs.rs`.
//!
//! The parts `Za`, `Zb` and `Zc` are invented for these tests, and say so in their rows.

use netsmith_core::job::{self, Cancel, Cancelled};
use netsmith_resolve::internals::{SEARCH_BUDGET, STOPPED, UNLIMITED};
use netsmith_resolve::messages::{NO_ORDER_CODE, NO_ROW};
use netsmith_resolve::{Preferences, Project, Resolved, WarningLevel, resolve};

use crate::common::{BOARDS, def, mine, project, resolve_board, resolve_with, with};

/// Three invented parts, each a value `.x` in three rows.
const PARTS: &str = r#"
part Za {
    pins { .p passive "P" "1" }
    .x: Voltage
    order (.mpn, .x) {
        "ZA-1" 0.01V  source "invented for netsmith's solver tests"
        "ZA-2" -1.6V  source "invented for netsmith's solver tests"
        "ZA-3" 2.5V   source "invented for netsmith's solver tests"
    }
}

part Zb {
    pins { .p passive "P" "1" }
    .x: Voltage
    order (.mpn, .x) {
        "ZB-1" 1V  source "invented for netsmith's solver tests"
        "ZB-2" 2V  source "invented for netsmith's solver tests"
        "ZB-3" 3V  source "invented for netsmith's solver tests"
    }
}

part Zc {
    pins { .p passive "P" "1" }
    .x: Voltage
    order (.mpn, .x) {
        "ZC-1" 1V     source "invented for netsmith's solver tests"
        "ZC-2" 3.45V  source "invented for netsmith's solver tests"
        "ZC-3" 5V     source "invented for netsmith's solver tests"
    }
}
"#;

fn mpns(done: &Resolved) -> Vec<&str> {
    done.picks.iter().map(|p| p.mpn.as_str()).collect()
}

fn board(body: &str) -> String {
    format!("{PARTS}\nboard T {{\n{body}\n}}\n")
}

fn resolve_at(src: &str, warnings: WarningLevel) -> Resolved {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let project = Project {
        checked: &checked,
        prefs: Preferences {
            warnings,
            ..Preferences::default()
        },
        lock: None,
        locked: false,
    };
    resolve(&project, def(&checked, "fx::t", "T"))
}

#[test]
fn a_failure_jumps_back_past_a_choice_it_does_not_read() {
    // `.c` needs `.a` and has nothing to do with `.b`. With `.a` at ZA-1 no row of `.c`
    // holds, which the search sees only at `.c`: it jumps back to `.a` without trying `.b`'s
    // other rows. (ZA-2 is refused before the search: no `.c` lifts it to 3.5V.)
    let src = board(
        r#"
    .a: Za
    .b: Zb
    .c: Zc
    .a.x + .c.x >= 3.5V
    .a.x + .c.x <= 3.6V
    .a.x + .b.x <= 100V
"#,
    );
    let (_, done) = resolve_with(&src, "T");
    assert_eq!(mpns(&done), ["ZA-3", "ZB-1", "ZC-1"], "{:?}", done.diagnostics);
    // ZA-1, ZB-1, then the three rows of `.c`; ZA-3, ZB-1, ZC-1. Going back one choice at a
    // time would try every row of `.b` with every row of `.c` under ZA-1: 16 trials.
    assert_eq!(done.work.trials, 8);
}

#[test]
fn independent_lamps_add_their_trials() {
    let lamp = |n: &str| {
        format!(
            "    .led{n}: Led {{ .current &= 5mA..15mA; .color &= Color::Red }}\n    .r{n}: \
             Resistor\n    .supply.pos ~> .r{n} ~> .led{n} ~> .supply.neg\n"
        )
    };
    let src = |lamps: &[&str]| {
        let body: String = lamps.iter().map(|n| lamp(n)).collect();
        format!(
            "import proof::sources::Rail\nimport proof::passive::Resistor\nimport \
             fx::parts::{{Color, Led}}\n\nboard T {{\n    .supply: Rail {{ .voltage &= 3.3V \
             +/- 5%; .pos.net &= \"3V3\" }}\n{body}}}\n"
        )
    };
    let (_, one) = resolve_with(&src(&["1"]), "T");
    let (_, two) = resolve_with(&src(&["1", "2"]), "T");
    assert_eq!(mpns(&one), ["KT-0603R", "0603WAF1200T5E"]);
    assert_eq!(mpns(&two).len(), 4, "{:?}", two.diagnostics);
    assert_eq!(two.work.trials, 2 * one.work.trials);
}

#[test]
fn a_static_error_check_refuses_no_row() {
    // The check reads no choice: the judge reports it, and the pick is made as without it.
    let src = board(
        r#"
    .v: Voltage
    .v &= 3V
    check .v <= 1V else error "{self}: .v is too high"
    .a: Za
    .a.x >= 0V
"#,
    );
    let (_, done) = resolve_with(&src, "T");
    assert_eq!(mpns(&done), ["ZA-1"]);
    assert_eq!(mine(&done, &[NO_ORDER_CODE, NO_ROW]), vec![]);
}

#[test]
fn an_error_check_refuses_rows() {
    let src = board(
        r#"
    .a: Za
    check .a.x >= 1V else error "{self}: too low"
"#,
    );
    let (_, done) = resolve_with(&src, "T");
    assert_eq!(mpns(&done), ["ZA-3"]);
}

#[test]
fn prefer_avoids_a_warning_when_it_can() {
    let src = board(
        r#"
    .a: Za
    .a.x >= -2V
    check .a.x >= 1V else warning "{self}: low"
"#,
    );
    assert_eq!(mpns(&resolve_at(&src, WarningLevel::Report)), ["ZA-1"]);
    assert_eq!(mpns(&resolve_at(&src, WarningLevel::Prefer)), ["ZA-3"]);
    assert_eq!(mpns(&resolve_at(&src, WarningLevel::Error)), ["ZA-3"]);
    // A warning no row avoids: `prefer` picks as `report` does.
    let never = src.replace(">= 1V else warning", ">= 9V else warning");
    assert_eq!(mpns(&resolve_at(&never, WarningLevel::Prefer)), ["ZA-1"]);
}

#[test]
fn a_pick_nothing_limits_is_a_note() {
    let (_, done) = resolve_with(&board("    .a: Za\n"), "T");
    assert_eq!(mpns(&done), ["ZA-1"]);
    assert_eq!(
        mine(&done, &[UNLIMITED]),
        vec![(
            "nothing limits the pick of `.a`: it took ZA-1; any row would do".to_string(),
            UNLIMITED
        )]
    );
    let note = done.diagnostics.iter().find(|d| d.rule == UNLIMITED).unwrap();
    assert_eq!(note.severity, netsmith_semantics::Severity::Note);
}

#[test]
fn a_cancel_at_a_checkpoint_does_no_trial_after_it() {
    let src = board(
        r#"
    .a: Za
    .b: Zb
    .c: Zc
    .a.x + .c.x >= 3.5V
    .a.x + .c.x <= 3.6V
    .a.x + .b.x <= 100V
"#,
    );
    let checked = with(&src);
    let unit = def(&checked, "fx::t", "T");
    let p = project(&checked);
    let whole = Cancel::new();
    job::catch(|| job::scope(&whole, || resolve(&p, unit))).expect("not cancelled");
    let reached = whole.checkpoints();
    assert!(reached > 8, "{reached}");
    for n in [1, reached / 2, reached - 1] {
        let token = Cancel::at_checkpoint(n);
        let result = job::catch(|| job::scope(&token, || resolve(&p, unit)));
        assert!(matches!(result, Err(Cancelled)), "at {n} of {reached}");
        assert_eq!(token.checkpoints(), n, "the resolve went past checkpoint {n}");
    }
}

#[test]
fn the_logger_fails_in_its_backup_case_once_it_is_picked() {
    let (_, done) = resolve_board("fx::boards::logger", "Logger");
    assert_eq!(mine(&done, &[NO_ORDER_CODE, NO_ROW]), vec![]);
    assert!(
        done.judged
            .findings
            .iter()
            .any(|f| f.case.is_some() && f.message.starts_with("in the case backup: ")),
        "{:#?}",
        done.judged.findings
    );
}

/// Resolves the fixture board `name` of `module` and asserts this package's rules are quiet.
fn quiet(module: &str, name: &str) {
    let (_, done) = resolve_board(module, name);
    let found = mine(&done, &[NO_ORDER_CODE, NO_ROW, UNLIMITED]);
    assert!(found.is_empty(), "{module}::{name}: {found:#?}");
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    // The heavier boards have tests of their own, below. The buck boards (BuckSupply,
    // BuckOpen, BuckLoad, BuckTps) wait on the DC model: a rail's ground current and its port
    // sum have opposite signs, so every divider is refused (P8's report).
    for (module, name) in BOARDS {
        if module.contains("buck") || module.ends_with("sensor_node") || *name == "Pair" {
            continue;
        }
        quiet(module, name);
    }
}

#[test]
fn its_rules_are_quiet_on_the_sensor_node() {
    quiet("src::boards::sensor_node", "SensorNode");
}

#[test]
fn its_rules_are_quiet_on_the_pair() {
    quiet("src::boards::pair", "Pair");
}


#[test]
fn a_search_with_no_end_in_sight_stops_at_its_budget() {
    // Thirteen values of 1V..3V whose sum must be 26.5V..26.6V, which no whole sum is: every
    // partial sum can still reach it, so nothing is refused before the last choice, and the
    // search would try up to 3^13 combinations.
    let n = 13;
    let mut body = String::new();
    let mut sum = Vec::new();
    for i in 0..n {
        body.push_str(&format!("    .b{i}: Zb\n"));
        sum.push(format!(".b{i}.x"));
    }
    let sum = sum.join(" + ");
    body.push_str(&format!("    {sum} >= 26.5V\n    {sum} <= 26.6V\n"));
    let (_, done) = resolve_with(&board(&body), "T");
    assert_eq!(
        mine(&done, &[STOPPED]),
        vec![(
            format!("the search stopped after {} tries", done.work.trials),
            STOPPED
        )]
    );
    assert!(done.work.trials < 3u64.pow(n), "{:?}", done.work);
    // It stops within one trial's work of its budget.
    assert!(done.work.work >= SEARCH_BUDGET, "{:?}", done.work);
    assert!(done.picks.is_empty());
}
