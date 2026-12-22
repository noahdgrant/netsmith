//! Cases (page 14, 4.1; WP13): only in a board, narrowings only, narrowing something, unique
//! names, and each narrowing lowered as a relation of the case.
//!
//! Beyond the table (awaiting the owner's review): the messages for a statement other than a
//! join in a case, for a case under an `if` or a `match` (`14-case-in-branch`), and for a
//! case that narrows a line's `.pin` (`14-case-narrows-pin`, review finding 7).

use netsmith_semantics::ir::{Def, RelOp, Stmt};
use netsmith_semantics::{Checked, Program};

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "14-case-outside-board",
    "14-case-not-a-narrowing",
    "14-case-narrows-nothing",
    "14-case-twice",
    "14-case-in-branch",
    "14-case-narrows-pin",
];

fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn def<'a>(p: &'a Program, name: &str) -> &'a Def {
    p.defs.iter().find(|d| d.name == name).expect(name)
}

const SUPPLY: &str = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
}
module Usb {
    .vbus: Rail
    .on: Bool
}
";

fn board(body: &str) -> Checked {
    fragment(&format!(
        "{SUPPLY}\nboard Logger {{\n    .usb: Usb\n    .r: Rail\n    .gnd: Rail\n{body}\n}}\n"
    ))
}

#[test]
fn a_case_in_a_board_lowers_its_narrowings() {
    let checked = board("    case backup {\n        .usb.on &= false\n        .usb.vbus.voltage &= 0V\n    }");
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
    assert!(checked.is_ok(), "{}", checked.render());
    let logger = def(&checked.program, "Logger");
    assert_eq!(logger.cases.len(), 1);
    let case = &logger.cases[0];
    assert_eq!(case.name, "backup");
    assert_eq!(case.body.len(), 2);
    for s in &case.body {
        assert!(
            matches!(s, Stmt::Relation(r) if r.op == RelOp::Narrow),
            "{s:?}"
        );
    }
    // The base state leaves the case's narrowings out.
    assert!(
        !logger
            .body
            .iter()
            .any(|s| matches!(s, Stmt::Relation(r) if r.text.contains("false"))),
        "{:?}",
        logger.body
    );
}

#[test]
fn a_case_outside_a_board() {
    let checked = fragment(&format!(
        "{SUPPLY}\nmodule M {{\n    .usb: Usb\n    case backup {{\n        .usb.on &= false\n    }}\n}}\n"
    ));
    assert_eq!(
        mine(&checked),
        vec![(
            "only a board states a case: it names a state of the board's supplies".to_string(),
            "14-case-outside-board"
        )],
        "{}",
        checked.render()
    );
    assert!(def(&checked.program, "M").cases.is_empty());
}

#[test]
fn a_case_in_a_declarations_block_is_outside_the_board() {
    let checked = board("    .x: Usb {\n        case backup {\n            .on &= false\n        }\n    }");
    assert_eq!(
        mine(&checked),
        vec![(
            "only a board states a case: it names a state of the board's supplies".to_string(),
            "14-case-outside-board"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn a_join_in_a_case() {
    let checked = board("    case x {\n        .r ~ .gnd\n    }");
    assert_eq!(
        mine(&checked),
        vec![(
            "a case holds narrowings only; a join is the same in every case".to_string(),
            "14-case-not-a-narrowing"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn other_statements_in_a_case() {
    let checked = board(
        "    case x {\n        .usb.vbus.voltage == 0V\n        .usb.on ?= false\n        .extra: Bool\n        check .usb.on else error \"off\"\n    }",
    );
    assert_eq!(
        mine(&checked),
        vec![
            (
                "a case holds narrowings only; relations are judged in the base state only"
                    .to_string(),
                "14-case-not-a-narrowing"
            ),
            (
                "a case holds narrowings only; a case states its value: write `&=`".to_string(),
                "14-case-not-a-narrowing"
            ),
            (
                "a case holds narrowings only; a member is the same in every case: declare it in the board"
                    .to_string(),
                "14-case-not-a-narrowing"
            ),
            (
                "a case holds narrowings only; every check of the board is judged again in every case"
                    .to_string(),
                "14-case-not-a-narrowing"
            ),
        ],
        "{}",
        checked.render()
    );
}

#[test]
fn a_case_that_narrows_nothing() {
    let checked = board("    case x { }");
    assert_eq!(
        mine(&checked),
        vec![(
            "the case `x` narrows nothing".to_string(),
            "14-case-narrows-nothing"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn two_cases_with_one_name() {
    // Blank lines put the first case on line 30, as in the spec's message.
    let pad = "\n".repeat(30 - 16);
    let checked = board(&format!(
        "{pad}    case backup {{\n        .usb.on &= false\n    }}\n    case backup {{\n        .usb.on &= true\n    }}"
    ));
    let first = def(&checked.program, "Logger").cases[0].at;
    assert_eq!(checked.sources.line_col(first).0, 30);
    assert_eq!(
        mine(&checked),
        vec![(
            "the board already has a case named `backup` (line 30)".to_string(),
            "14-case-twice"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn a_case_under_an_if() {
    let checked = board("    if .usb.on {\n        case backup {\n            .usb.on &= false\n        }\n    }");
    assert_eq!(
        mine(&checked),
        vec![(
            "a case is a state of the whole board, solved once: write it outside the `if` or `match`"
                .to_string(),
            "14-case-in-branch"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

#[test]
fn a_case_does_not_narrow_a_lines_pin() {
    // 14 4.1.2: the pin assignment is the same in every case.
    let src = "part Chip {\n    pins {\n        .p0 bidirectional \"P0\" \"1\" in App\n        .p1 bidirectional \"P1\" \"2\" in App\n    }\n    offer .gpio: Pin bidirectional on App\n}\nboard B {\n    .u: Chip\n    .u.gpio.pin &= {.u.p0, .u.p1}\n    case low {\n        .u.gpio.pin &= .u.p0\n    }\n}\n";
    let checked = fragment(src);
    assert_eq!(
        mine(&checked),
        [(
            "a case cannot narrow a line's `.pin`: the pin assignment is the same in every case"
                .to_string(),
            "14-case-narrows-pin"
        )],
        "{}",
        checked.render()
    );
    // Reported once: the offers' pass does not walk a case.
    assert_eq!(checked.diagnostics.len(), 1, "{}", checked.render());
    assert!(def(&checked.program, "B").cases[0].body.is_empty());
}
