//! The design-stated value flow (EP3; pages 03, 04 4.1, 4.4, 05 4.2.2): value classes over
//! joins, constant narrowings and their contradictions, the default in force, and what a
//! condition reads.

use netsmith_elaborate::model::{Design, SlotId};
use netsmith_elaborate::{Choices, Elaborated, messages, print};
use netsmith_semantics::Checked;
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::ir::Value;

use crate::common::{BOARDS, board, board_with, check_fixtures, def, mine};

/// EP3's rule codes.
const RULES: &[&str] = &[
    "04-contradiction",
    "03-contradiction",
    "03-set-stated-once",
    "04-two-defaults",
    "11-condition-unknown",
    "11-condition-changed",
    "11-branch-not-taken",
];

/// The slot at `path` (`.reg.ic.reverse_drop`).
fn slot(checked: &Checked, done: &Elaborated, path: &str) -> SlotId {
    (0..done.board.slots.len())
        .map(SlotId::new)
        .find(|s| messages::slot_path(&checked.program, &done.board, *s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"))
}

/// What the design says of the slot at `path`.
fn design(checked: &Checked, done: &Elaborated, path: &str) -> Design {
    let s = slot(checked, done, path);
    done.board.class(done.board.slot(s).class).design.clone()
}

fn range(lo: f64, hi: f64) -> Design {
    Design::Known(Value::Range(ConstRange::new(Some(lo), Some(hi))))
}

/// Whether two designs are the same range, to rounding.
fn near(a: &Design, b: &Design) -> bool {
    match (a, b) {
        (Design::Known(Value::Range(x)), Design::Known(Value::Range(y))) => {
            let close = |p: Option<f64>, q: Option<f64>| match (p, q) {
                (Some(p), Some(q)) => (p - q).abs() <= 1e-9 * p.abs().max(q.abs()).max(1e-12),
                (p, q) => p == q,
            };
            close(x.lo, y.lo) && close(x.hi, y.hi)
        }
        _ => a == b,
    }
}

const ROW_2: &str = "\
board V {
    .v: Voltage
    .w: Voltage
    .v &= 3.3V
    .w &= 1V
    // two lines
    // between
    // the narrowings
    .v &= 5V
}
";

/// Row 2 (04 4.1.1): two constant narrowings of one class that do not overlap.
#[test]
fn two_narrowings_that_do_not_overlap_are_a_contradiction() {
    let (_, done) = board_with(ROW_2, "V", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "contradiction on `.v`: 3.3V (line 4) and 5V (line 9) do not overlap".to_string(),
            "04-contradiction"
        )]
    );
}

const ACROSS: &str = "\
import proof::sources::Rail

module M {
    .supply: Rail
    .supply.voltage &= 3.3V
}

board A {
    .m: M
    .rail: Rail { .voltage &= 5V }
    .m.supply ~ .rail
}
";

/// A class spans every member a join holds equal (05 4.2.2): a contradiction across a join
/// names the member of its first narrowing (open question 4).
#[test]
fn a_contradiction_across_a_join_names_the_first_narrowing() {
    let (_, done) = board_with(ACROSS, "A", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "contradiction on `.m.supply.voltage`: 3.3V (line 5) and 5V (line 10) do not overlap"
                .to_string(),
            "04-contradiction"
        )]
    );
}

const ROW_1: &str = "\
enum SimClass { A; B; C }

board S {
    .classes: {SimClass}
    .classes &= SimClass::{B, C}
    .classes &= SimClass::{A}
}
";

/// Row 1 (03, sets of variants): a set member is stated once, even by overlapping sets.
#[test]
fn a_set_member_stated_twice_is_a_contradiction() {
    let (_, done) = board_with(ROW_1, "S", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "contradiction on `.classes`: it is already {B, C}; a set member is stated once"
                .to_string(),
            "03-set-stated-once"
        )]
    );
    let same = ROW_1.replace("SimClass::{A}", "SimClass::{B, C}");
    let (_, done) = board_with(&same, "S", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
}

const ENUM: &str = "\
enum Color { Red; Green; Blue }

board C {
    .color: Color
    .color &= Color::{Red, Green}
    .color &= Color::Red
    .color &= Color::Green
}
";

/// 03 rule 1: narrowing intersects the variants; an empty result names what it already is.
#[test]
fn narrowings_that_leave_no_variant_are_a_contradiction() {
    let (_, done) = board_with(ENUM, "C", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "contradiction on `.color`: it is already Color::Red, which is not Color::Green"
                .to_string(),
            "03-contradiction"
        )]
    );
}

const DEFAULTS: &str = "\
import proof::sources::Rail

module M {
    .supply: Rail
    .supply.voltage ?= 3.3V
}

board D {
    .m: M
    .rail: Rail
    .rail.voltage ?= 5V
    .m.supply ~ .rail
}
";

/// 04 4.4.3: two defaults on members a join holds equal are an error, unless they give the
/// same value.
#[test]
fn two_defaults_across_a_join_are_an_error_unless_they_agree() {
    let (checked, done) = board_with(DEFAULTS, "D", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            ".m.supply.voltage has two defaults, at line 5 and line 11; keep one, and state the other with &="
                .to_string(),
            "04-two-defaults"
        )]
    );
    // No narrowing states the class, and its defaults differ: nothing is known of it.
    assert_eq!(design(&checked, &done, ".rail.voltage"), Design::Either);

    let same = DEFAULTS.replace("?= 5V", "?= 3.3V");
    let (checked, done) = board_with(&same, "D", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
    assert_eq!(
        design(&checked, &done, ".rail.voltage"),
        Design::Known(Value::Range(ConstRange::single(3.3)))
    );
}

const LAMP: &str = "\
import proof::sources::Rail
import proof::passive::Resistor
import src::parts::Zled

module Lamp {
    .supply: Rail
    .current: Current
    .current ?= 2mA..3mA                  // a board may ask for another current

    .led: Zled
    .r: Resistor
    .supply.pos ~> .r ~> .led ~> .supply.neg
    .led.current == .current
}

board Panel {
    .input: Rail { .voltage &= 5V +/- 5% }
    .dim: Lamp
    .bright: Lamp { .current &= 6mA..9mA }
    .input ~ .dim.supply
    .input ~ .bright.supply
}
";

/// 04 3 and 4.4.1–2: a default stands where nothing states the member, and a narrowing from
/// a block above replaces it; a join makes one class of the rails' shared voltage.
#[test]
fn a_default_gives_way_to_a_narrowing_at_depth() {
    let (checked, done) = board_with(LAMP, "Panel", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
    assert!(near(
        &design(&checked, &done, ".dim.current"),
        &range(2e-3, 3e-3)
    ));
    assert!(near(
        &design(&checked, &done, ".bright.current"),
        &range(6e-3, 9e-3)
    ));
    let class = |path: &str| {
        let s = slot(&checked, &done, path);
        done.board.class(done.board.slot(s).class).clone()
    };
    assert!(class(".dim.current").default.is_some(), "the default is in force");
    assert!(class(".bright.current").default.is_none(), "the narrowing replaces it");
    assert_eq!(class(".bright.current").narrowings.len(), 1);

    // The three rails' `.voltage` are one class: the joins hold them equal.
    let input = slot(&checked, &done, ".input.voltage");
    let dim = slot(&checked, &done, ".dim.supply.voltage");
    let bright = slot(&checked, &done, ".bright.supply.voltage");
    let c = done.board.slot(input).class;
    assert_eq!(done.board.slot(dim).class, c);
    assert_eq!(done.board.slot(bright).class, c);
    assert!(near(&done.board.class(c).design, &range(4.75, 5.25)));
    // A rail's `.current` is `own`: each end has its own.
    assert_ne!(
        done.board.slot(slot(&checked, &done, ".input.current")).class,
        done.board.slot(slot(&checked, &done, ".dim.supply.current")).class
    );
    let printed = print::board(&checked.program, &done.board);
    assert!(printed.contains(".input.voltage .dim.supply.voltage .bright.supply.voltage"));
}

/// 11 4.1 over `BuckIc`'s `if not .reverse_blocks`: the default `false` stands in `Zbuck`, so
/// the branch is taken and `.reverse_drop`'s default is in force.
#[test]
fn a_default_decides_a_branch_and_its_arm_defaults_a_member() {
    let (checked, done) = board("src::boards::buck", "BuckSupply", &Choices::none());
    let p = &checked.program;
    let ic = done.board.inst_at("reg.ic").expect("the IC");
    let branch = done
        .board
        .branches
        .iter()
        .find(|b| b.inst == ic && p.def(b.def).name == "BuckIc")
        .expect("BuckIc's branch at .reg.ic");
    assert_eq!(
        branch.state,
        netsmith_elaborate::model::BranchState::Taken(0)
    );
    assert!(near(
        &design(&checked, &done, ".reg.ic.reverse_drop"),
        &range(0.4, 1.2)
    ));
    let s = slot(&checked, &done, ".reg.ic.reverse_drop");
    assert!(done.board.class(done.board.slot(s).class).default.is_some());
    // The board's narrowings flow through `Buck`'s joins to the IC's rails.
    assert!(near(
        &design(&checked, &done, ".reg.ic.vin.voltage"),
        &range(10.8, 13.2)
    ));
}

/// The contract view (1.3): what an open generic's provider could still state waits for the
/// choice.
#[test]
fn a_default_inside_an_open_contract_waits_for_the_choice() {
    let (checked, done) = board("src::boards::buck_open", "BuckOpen", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
    // `.reg` is a contract of `BuckConverter`; the board narrows its output, which no
    // provider can widen.
    assert!(near(
        &design(&checked, &done, ".reg.vout.voltage"),
        &range(3.3 * 0.97, 3.3 * 1.03)
    ));
}

const LANES: &str = "\
board L {
    .width: Number
    .lanes: .width x Pin
}
";

/// 02 rule 7: a group whose count is a member nothing states waits, on the not-evaluated
/// list; once the flow gives the member a value, the group has its members.
#[test]
fn a_member_count_group_waits_for_its_member() {
    let (checked, done) = board_with(LANES, "L", &Choices::none());
    let lines: Vec<String> = print::board(&checked.program, &done.board)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| l.starts_with("(inst "))
        .collect();
    assert_eq!(lines, ["(inst . L board (waiting .lanes))"]);
    let width = slot(&checked, &done, ".width");
    assert!(
        done.board
            .not_evaluated
            .iter()
            .any(|n| n.why == netsmith_elaborate::model::Why::Count(width)),
        "{:?}",
        done.board.not_evaluated
    );

    let four = LANES.replace(".lanes: .width x Pin", ".lanes: .width x Pin\n    .width &= 4");
    let (checked, done) = board_with(&four, "L", &Choices::none());
    let lines: Vec<String> = print::board(&checked.program, &done.board)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| l.starts_with("(inst "))
        .collect();
    assert_eq!(lines, ["(inst . L board (group .lanes 4 .width))"]);
    assert!(
        !done
            .board
            .not_evaluated
            .iter()
            .any(|n| matches!(n.why, netsmith_elaborate::model::Why::Count(_)))
    );
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    for (module, name) in BOARDS {
        let unit = def(&checked, module, name);
        let done = netsmith_elaborate::elaborate(&checked, unit, &Choices::none());
        assert!(mine(&done, RULES).is_empty(), "{name}: {:?}", mine(&done, RULES));
    }
}

/// Two defaults in two files name both files (as the checker does, and as `.net`'s two
/// defaults do); a fault of a group's block is reported once, not once per member (findings
/// 8 and 9).
#[test]
fn two_defaults_in_two_files_name_both_and_a_groups_block_reports_once() {
    let src = "\
import proof::sources::Rail

board T {
    .r: 3 x Rail { .peak ?= 1V }
    .s: Rail { .peak ?= 2V }
}
";
    let (_, done) = board_with(src, "T", &Choices::none());
    let found = mine(&done, RULES);
    let line = |path: &str, n: u32| {
        format!(
            "{path} has two defaults, at proof/sources.nsm line 23 and src/t.nsm line {n}; keep one, and state the other with &="
        )
    };
    assert_eq!(
        found,
        [
            (line(".r[0].peak", 4), "04-two-defaults"),
            (line(".s.peak", 5), "04-two-defaults"),
        ]
    );
}

/// A default that a narrowing states gave way, and one that narrowings in arms left to the
/// solver state holds only where none of them does; the relations say so (findings 13 and
/// 14).
#[test]
fn a_default_says_whether_it_gave_way_or_where_it_holds() {
    let src = "\
board T {
    .x: Voltage
    .x ?= 1V
    .b: Bool
    if .b {
        .x &= 2V
    }
    .y: Voltage
    .y ?= 1V
    .y &= .x
    .z: Voltage
    .z ?= 1V
}
";
    let (checked, done) = board_with(src, "T", &Choices::none());
    assert!(done.diagnostics.is_empty(), "{:?}", done.diagnostics);
    let printed = print::board(&checked.program, &done.board);
    let relations: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(relation"))
        // The board's last line closes the board too.
        .map(|l| {
            if l.matches(')').count() > l.matches('(').count() {
                &l[..l.len() - 1]
            } else {
                l
            }
        })
        .collect();
    assert_eq!(
        relations,
        [
            "(relation @0 . (?= .x 1) (guard (not .b)) (unless @1))",
            "(relation @1 . (&= .x 2) (guard .b))",
            "(relation @2 . (?= .y 1) gave-way)",
            "(relation @3 . (&= .y .x))",
            "(relation @4 . (?= .z 1))",
        ],
        "{printed}"
    );
    let classes: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(class"))
        .collect();
    assert_eq!(
        classes,
        [
            "(class 0 (.x) (narrowings @1) (default @0) either)",
            "(class 1 (.b) either)",
            "(class 2 (.y) (narrowings @3) either)",
            "(class 3 (.z) (default @4) (known 1V))",
        ],
        "{printed}"
    );
}
