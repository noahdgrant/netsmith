//! P8: the value search (02; 04 4.3.2, 4.5.1, 4.5.4; 09 4.3; design 4.4): static constraints
//! refuse no row, coupled orders are searched together and uncoupled ones apart, a failure
//! jumps back to the choice it comes from, warnings steer the pick under `prefer`, and every
//! trial is counted and may be cancelled.
//!
//! Messages of this file that await the owner's review: ``nothing limits the pick of `.a`:
//! it took ZA-1; any row would do`` (`04-unlimited`), and the others of `search/dfs.rs`.
//!
//! P8b: the rails of a buck share their ground, and each rail's `.neg.current` is its share
//! of the pin or port they share (`graph/nodes.rs`), so the buck boards resolve; the buck
//! holds 3.3V +/- 3% with 68k and 22k and the fewest output capacitors; and its resolve is
//! counted in operating points. An `if` whose condition is not given takes neither arm, so
//! what reads it is not evaluated (the owner's decision of 2026-12-22). Awaiting the owner's
//! review: the agreement of shares that do not sum to the shared current keeps the `04-agree`
//! wording, named after the first pin.
//!
//! The parts `Za`, `Zb` and `Zc` are invented for these tests, and say so in their rows.

use netsmith_core::job::{self, Cancel, Cancelled};
use netsmith_elaborate::model::{CountId, SlotId};
use netsmith_resolve::internals::dc::WORK_PER_SOLVE;
use netsmith_resolve::internals::{SEARCH_BUDGET, STOPPED, UNEVALUATED, UNLIMITED};
use netsmith_resolve::messages::{NO_ORDER_CODE, NO_ROW, slot_path};
use netsmith_resolve::model::Iv;
use netsmith_resolve::{Preferences, Project, Resolved, WarningLevel, resolve};
use netsmith_semantics::Program;

use crate::common::{
    BOARDS, def, mine, project, resolve_board, resolve_with, with, with_resolved,
};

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

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for &(module, name) in BOARDS {
        let found = with_resolved(module, name, |done| {
            mine(done, &[NO_ORDER_CODE, NO_ROW, UNLIMITED])
        });
        assert!(found.is_empty(), "{module}::{name}: {found:#?}");
    }
}

/// The bounds of the slot at `path` (`.reg.vout.voltage`) in a resolve of `program`.
fn value(program: &Program, done: &Resolved, path: &str) -> Iv {
    let board = &done.elaborated.board;
    let slot = (0..board.slots.len())
        .map(SlotId::new)
        .find(|&s| slot_path(program, board, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    done.values[slot.index()].outer
}

/// The row picked for the instance at `path` (`reg.divider.rtop`).
fn pick<'a>(done: &'a Resolved, path: &str) -> &'a str {
    let board = &done.elaborated.board;
    let inst = board.inst_at(path).unwrap_or_else(|| panic!("no instance {path}"));
    let order = board
        .orders
        .iter()
        .position(|o| o.insts.contains(&inst))
        .unwrap_or_else(|| panic!("{path} has no order"));
    let p = done.picks.iter().find(|p| p.order.index() == order);
    p.unwrap_or_else(|| panic!("{path} is not picked")).mpn.as_str()
}

/// The count picked for the group `member` of the instance at `owner` (no leading dot).
fn count(program: &Program, done: &Resolved, owner: &str, member: &str) -> u32 {
    let board = &done.elaborated.board;
    let owner = board.inst_at(owner).expect("the group's owner");
    let (i, _) = board
        .counts
        .iter()
        .enumerate()
        .find(|(_, c)| {
            c.owner == owner && program.member(board.inst(owner).def, c.member).name == member
        })
        .unwrap_or_else(|| panic!("no group {member}"));
    done.counts[&CountId::new(i)]
}

/// The fixtures' `BuckSupply` on a board that states its environment and leaves `.life`, so
/// its capacitor banks are judged new and at the end of life (with no environment, what reads
/// `.life` is not evaluated). The catalogs' capacitors give no end-of-life figure, so each is
/// judged as losing none.
const BUCK_IN_AN_ENVIRONMENT: &str = r#"
import proof::sources::Rail
import proof::regulator::Buck
import proof::env::Industrial
import src::parts::Zbuck

board T {
    .env: Industrial
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .reg: Buck<Zbuck> { .vout.voltage &= 3.3V +/- 3% }
    .out: Rail { .pos.net &= "3V3" }
    .input ~ .reg.vin
    .reg.vout ~ .out
    .reg.ic.en ~ .input.pos
}
"#;

#[test]
fn the_buck_holds_its_output_with_a_divider_pair_and_the_fewest_output_caps() {
    let (checked, done) = resolve_with(BUCK_IN_AN_ENVIRONMENT, "T");
    let program = &checked.program;
    assert_eq!(mine(&done, &[NO_ORDER_CODE, NO_ROW, STOPPED]), vec![]);
    // 0.8V * (1 + 68k/22k), both 1 %: inside 3.3V +/- 3%.
    assert_eq!(pick(&done, "reg.divider.rtop"), "0603WAF6802T5E");
    assert_eq!(pick(&done, "reg.divider.rbottom"), "0402WGF2202TCE");
    let vout = value(program, &done, ".reg.vout.voltage");
    assert!(3.3 * 0.97 <= vout.lo && vout.hi <= 3.3 * 1.03, "{vout:?}");
    // The first output capacitor in file order that is rated for the rail: 47uF, of which
    // one keeps 16.4uF..26.2uF at 3.3V, under the IC's 22uF at its low end, and two do not.
    assert_eq!(pick(&done, "reg.output_cap[0]"), "CL21A476MQYNNNE");
    let one = value(program, &done, ".reg.output_cap[0].effective_capacitance");
    assert!(one.lo < 22e-6 && 2.0 * one.lo >= 22e-6, "{one:?}");
    assert_eq!(count(program, &done, "reg", "output_cap"), 2);
}

/// The fixtures' `BuckSupply` on a board that states no environment.
const BUCK_WITH_NO_ENVIRONMENT: &str = r#"
import proof::sources::Rail
import proof::regulator::Buck
import src::parts::Zbuck

board T {
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .reg: Buck<Zbuck> { .vout.voltage &= 3.3V +/- 3% }
    .out: Rail { .pos.net &= "3V3" }
    .input ~ .reg.vin
    .reg.vout ~ .out
    .reg.ic.en ~ .input.pos
}
"#;

#[test]
fn the_buck_with_no_environment_picks_its_banks_without_their_sums() {
    // No environment: each bank's sum reads `.life`, is not evaluated, and the bank is picked
    // without it (04 rule 1), with a note for each; and std's `Board` notes the board once.
    let (_, done) = resolve_with(BUCK_WITH_NO_ENVIRONMENT, "T");
    let notes: Vec<String> = mine(&done, &[UNEVALUATED])
        .into_iter()
        .map(|(m, _)| m)
        .filter(|m| m.contains("effective_capacitance"))
        .collect();
    assert!(
        notes.iter().any(|m| m.starts_with("`.reg.input_cap[0]` was picked while `sum(")),
        "{notes:#?}"
    );
    assert!(
        notes.iter().any(|m| m.starts_with("`.reg.output_cap[0]` was picked while `sum(")),
        "{notes:#?}"
    );
    let noted: Vec<(String, &str)> = mine(&done, &["09-check"])
        .into_iter()
        .filter(|(m, _)| m.contains("states no environment"))
        .collect();
    assert_eq!(
        noted,
        vec![(
            "T states no environment, so the checks that read it are not judged".to_string(),
            "09-check"
        )]
    );
}

#[test]
fn a_buck_is_resolved_with_a_bounded_count_of_operating_points() {
    // Counted, never timed. Each value and relation that reads DC spends its budget in work
    // units, the operating points it asks the DC analysis for included (16 units each), and
    // a relation its first bounds decide is not closed further: the buck takes about 30,000
    // point solves. Judging through DC to the end of every budget, as before, took more than
    // 2 million and stopped the search; a value whose budget leaves out the DC work it asks
    // for comes back the same way.
    let work = with_resolved("src::boards::buck", "BuckSupply", |done| done.work);
    assert!(work.dc_solves > 0, "{work:?}");
    assert!(work.dc_solves <= 50_000, "{work:?}");
    assert!(work.dc_solves * WORK_PER_SOLVE <= work.work, "{work:?}");
}

#[test]
fn every_buck_board_resolves_its_picks() {
    // The rails of a buck share their ground: the IC's GND pin carries its input's return and
    // its switch node's, and the module's and the board's ground ports carry both rails'. Each
    // rail's `.neg.current == -.current` is its share, and the shares sum to what the pin or
    // the port carries, so no row is refused for the sign of a ground current.
    for (module, name) in [
        ("src::boards::buck", "BuckSupply"),
        ("src::boards::buck_open", "BuckOpen"),
        ("fx::boards::buck_load", "BuckLoad"),
        ("fx::boards::buck_tps", "BuckTps"),
    ] {
        let (found, picked, orders) = with_resolved(module, name, |done| {
            let found = mine(done, &[NO_ORDER_CODE, NO_ROW, STOPPED, "04-agree"]);
            (found, done.picks.len(), done.elaborated.board.orders.len())
        });
        assert!(found.is_empty(), "{module}::{name}: {found:#?}");
        assert_eq!(picked, orders, "{module}::{name}");
    }
}

#[test]
fn a_bank_with_no_environment_is_picked_without_the_sum_its_life_leaves_unevaluated() {
    // No environment: `board(Environment).life` is not given, so `.effective_capacitance`'s
    // `if ... == Life::End` takes neither arm, and the sum that reads it is not evaluated (the
    // owner's decision of 2026-12-22). The bank is picked without it, the fewest of the first
    // row, and a note says so (04 rule 1).
    let src = r#"
import proof::sources::Rail
import proof::passive::Capacitor

board T {
    .s: Rail { .voltage &= 3.3V +/- 3% }
    .c: 1..8 x Capacitor
    .s.pos ~> .c ~> .s.neg
    sum(c in .c: c.effective_capacitance) >= 22uF
}
"#;
    let (_, done) = resolve_with(src, "T");
    assert_eq!(
        mine(&done, &[NO_ORDER_CODE, NO_ROW, UNEVALUATED]),
        vec![(
            "`.c[0]` was picked while `sum({.c[0].effective_capacitance, \
             .c[1..].effective_capacitance...}) >= 22uF` is not evaluated: a member it reads \
             has no value"
                .to_string(),
            UNEVALUATED
        )]
    );
    assert_eq!(done.counts.values().copied().collect::<Vec<_>>(), [1]);
}

#[test]
fn a_bank_with_an_environment_is_picked_by_its_bias_curves() {
    // With an environment and `.life` stated, a row with no curve (`.bias_ratio` 1) reads as 1
    // at every bias. The 18pF row is refused, and two 47uF hold 22uF at 3.3V.
    let src = r#"
import proof::sources::Rail
import proof::passive::Capacitor
import proof::env::{Industrial, Life}

board T {
    .env: Industrial { .life &= Life::New }
    .s: Rail { .voltage &= 3.3V +/- 3% }
    .c: 1..8 x Capacitor
    .s.pos ~> .c ~> .s.neg
    sum(c in .c: c.effective_capacitance) >= 22uF
}
"#;
    let (_, done) = resolve_with(src, "T");
    assert_eq!(mine(&done, &[NO_ORDER_CODE, NO_ROW, UNEVALUATED]), vec![]);
    assert_eq!(mpns(&done), ["CL21A476MQYNNNE"]);
    assert_eq!(done.counts.values().copied().collect::<Vec<_>>(), [2]);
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
    // An error, which names the parts it left with no row: the board cannot be built.
    let stopped: Vec<_> = done.diagnostics.iter().filter(|d| d.rule == STOPPED).collect();
    assert_eq!(stopped.len(), 1, "{stopped:#?}");
    assert_eq!(stopped[0].severity, netsmith_semantics::Severity::Error);
    let message = &stopped[0].message;
    assert!(
        message.starts_with(&format!(
            "the search stopped after {} tries, and left `.b",
            done.work.trials
        )) && message.ends_with("` and 9 more with no row"),
        "{message}"
    );
    assert!(done.work.trials < 3u64.pow(n), "{:?}", done.work);
    // It stops within one trial's work of its budget.
    assert!(done.work.work >= SEARCH_BUDGET, "{:?}", done.work);
    assert!(done.picks.is_empty());
}
