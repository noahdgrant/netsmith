//! Branches whose conditions are known before the solve (EP3; page 11, 4.1 and 4.3.5–4.3.7;
//! design 3.4): the flow decides them, a join under a condition it cannot decide is an
//! error, a condition that changes after it was decided is an error, and so is a read of a
//! member whose branch is not taken.

use netsmith_elaborate::Choices;
use netsmith_elaborate::model::BranchState;

use crate::common::{BOARDS, board_with, check_fixtures, def, mine};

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

const ROW_8: &str = "\
import proof::sources::Rail
import src::ldo::{Ldo, Zldo}
import src::parts::Zled

board T {
    .input: Rail
    .reg: Ldo<Zldo>
    .led: Zled
    .input ~ .reg.vin
    .reg.control ~ .led.anode
}
";

/// Row 8 (11 4.3.7): `.reg.enable`'s default `Tied` takes the first arm, so `.reg.control`
/// does not exist, and joining it is an error that names the condition.
#[test]
fn a_member_whose_branch_is_not_taken_is_absent() {
    let (checked, done) = board_with(ROW_8, "T", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.reg.control` exists only when `.reg.enable` is `Enable::External`, and it is `Tied`"
                .to_string(),
            "11-branch-not-taken"
        )]
    );
    let d = done
        .diagnostics
        .iter()
        .find(|d| d.rule == "11-branch-not-taken")
        .unwrap();
    assert_eq!(netsmith_semantics::diag::line_of(&checked.sources, d.at), 10);

    // Narrowed to `External`, the member is there and the join is no error.
    let external = ROW_8.replace(".reg: Ldo<Zldo>", ".reg: Ldo<Zldo> { .enable &= Enable::External }")
        .replace("{Ldo, Zldo}", "{Ldo, Zldo, Enable}");
    let (_, done) = board_with(&external, "T", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
    let reg = done.board.inst_at("reg").unwrap();
    let b = done.board.branches.iter().find(|b| b.inst == reg).unwrap();
    assert_eq!(b.state, BranchState::Taken(1));
}

const ROW_8_IF: &str = "\
module W {
    .on: Bool
    .on ?= false
    if .on {
        .p: Pin
    }
}

board B {
    .w: W
    .q: Pin
    .w.p ~ .q
}
";

/// Row 8 for an `if` (wording awaiting review, open question 9).
#[test]
fn a_member_of_an_if_not_taken_is_absent() {
    let (_, done) = board_with(ROW_8_IF, "B", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.w.p` exists only when `.on`, and it is false".to_string(),
            "11-branch-not-taken"
        )]
    );
}

const EITHER: &str = "\
import proof::sources::Rail
import proof::passive::Resistor

board E {
    .a: Rail
    .r: Resistor
    .on: Bool
    if .on {
        .r.a ~ .a.pos
    }
    if .on {
        .r.resistance &= 1000ohm
    }
}
";

/// 11 4.3.6, the board's half: a join under a condition the design leaves to the solver is
/// an error (wording awaiting review, open question 9); a relation under one is guarded.
#[test]
fn a_join_under_a_condition_left_to_the_solver_is_an_error() {
    let (_, done) = board_with(EITHER, "E", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "a join's condition must be known before the solve; `.on` has no value on this board"
                .to_string(),
            "11-condition-unknown"
        )]
    );
    let states: Vec<&BranchState> = done
        .board
        .branches
        .iter()
        .filter(|b| b.inst == netsmith_elaborate::model::InstId::BOARD)
        .map(|b| &b.state)
        .collect();
    assert_eq!(states, [&BranchState::Either, &BranchState::Either]);

    // Stated, the condition decides the branch.
    let stated = EITHER.replace("    .on: Bool\n", "    .on: Bool\n    .on &= true\n");
    let (_, done) = board_with(&stated, "E", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
}

const CHANGES: &str = "\
import proof::passive::Resistor

interface Link {
    .p: Pin
    .fast: Bool
}

module Src {
    .out: Link
    .out.fast &= false
}

board N {
    .sel: Bool
    .sel &= true
    .link: Link
    .link.fast ?= true
    if .sel {
        .src: Src
        .src.out ~ .link
    }
    if .link.fast {
        .r: Resistor
    }
}
";

/// Design 3.4, step 5: the second branch is decided by `.link.fast`'s default before the
/// module the first branch declares states it through a join; the final pass finds that the
/// condition changed (wording awaiting review, open question 9).
#[test]
fn a_condition_that_changes_after_it_is_decided_is_an_error() {
    let (_, done) = board_with(CHANGES, "N", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "the condition at line 22 changes once `.link.fast` is stated at line 10; state it where the condition can see it"
                .to_string(),
            "11-condition-changed"
        )]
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

/// Row 8 from a check's condition and from the body of a `for`, whose places start at its
/// binder (finding 4).
#[test]
fn a_check_or_a_for_that_reads_an_absent_member_is_row_8() {
    let src = "\
import proof::sources::Rail
import src::ldo::{Ldo, Zldo}

board T {
    .input: Rail
    .out: Rail
    .reg: Ldo<Zldo>
    .regs: 2 x Ldo<Zldo>
    .input ~ .reg.vin
    .reg.vout ~ .out
    check .input.current >= .reg.control.current else error \"x\"
    for r in .regs {
        r.control.current <= 1A
    }
}
";
    let (_, done) = board_with(src, "T", &Choices::none());
    // `.reg.control` exists only when `.reg.enable` is external.
    let message = |reg: &str| {
        format!(
            "`{reg}.control` exists only when `{reg}.enable` is `Enable::External`, and it is `Tied`"
        )
    };
    assert_eq!(
        mine(&done, RULES),
        [
            (message(".reg"), "11-branch-not-taken"),
            (message(".regs[0]"), "11-branch-not-taken"),
            (message(".regs[1]"), "11-branch-not-taken"),
        ]
    );
}

/// A branch in a group's block is decided per member: the members' values may differ by
/// what each is joined to, and one member's arm is not the other's (finding 22).
#[test]
fn a_branch_in_a_groups_block_is_decided_per_member() {
    let src = "\
import proof::sources::Rail

board T {
    .a: Rail { .voltage &= 3V }
    .b: Rail { .voltage &= 12V }
    .r: 2 x Rail {
        if .voltage <= 5V {
            .peak &= 5V
        } else {
            .peak &= 20V
        }
    }
    .r[0] ~ .a
    .r[1] ~ .b
}
";
    let (checked, done) = board_with(src, "T", &Choices::none());
    assert!(done.diagnostics.is_empty(), "{:?}", done.diagnostics);
    let printed = netsmith_elaborate::print::board(&checked.program, &done.board);
    let branches: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(branch .r[") && l.contains(" T "))
        .collect();
    assert_eq!(
        branches,
        ["(branch .r[0] T 0 (taken 0))", "(branch .r[1] T 0 (taken 1))"],
        "{printed}"
    );
    // Each member's arm holds for it alone, with no guard.
    let peaks: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(relation") && l.contains("(&= .r["))
        .collect();
    assert_eq!(
        peaks,
        [
            "(relation @2 .r[0] (&= .r[0].peak 5))",
            "(relation @3 .r[1] (&= .r[1].peak 20))",
        ],
        "{printed}"
    );
}

/// A stage over a type parameter ties its IC's optional enable pin (11 4.3.6, a reading taken
/// with std's step 6): the parameter is one known part in each instance, so the condition
/// reads through it and is decided before the solve, taken for an IC with the pin and not for
/// one without.
#[test]
fn a_condition_through_a_type_parameter_is_decided_for_each_instance() {
    let src = "\
import proof::sources::Rail

generic Ic {
    .vin: Rail
    .en: Pin input optional
}

part WithEn provides Ic {
    pins {
        .vin.pos  power  \"VIN\"  \"1\"
        .vin.neg  power  \"GND\"  \"2\"
        .en       input  \"EN\"   \"3\"
    }
}

part WithoutEn provides Ic {
    pins {
        .vin.pos  power  \"VIN\"  \"1\"
        .vin.neg  power  \"GND\"  \"2\"
    }
}

module Stage<I: Ic> {
    .vin: Rail
    .ic: I
    .ic.vin ~ .vin
    if given(.ic.en) {
        .ic.en ~ .vin.pos
    }
}

board T {
    .input: Rail
    .a: Stage<WithEn>
    .b: Stage<WithoutEn>
    .input ~ .a.vin
    .input ~ .b.vin
}
";
    let (_, done) = board_with(src, "T", &Choices::none());
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
    for (path, state) in [("a", BranchState::Taken(0)), ("b", BranchState::Taken(1))] {
        let inst = done.board.inst_at(path).unwrap();
        let b = done.board.branches.iter().find(|b| b.inst == inst).unwrap();
        assert_eq!(b.state, state, "{path}");
    }
}
