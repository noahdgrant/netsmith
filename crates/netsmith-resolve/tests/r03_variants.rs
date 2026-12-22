//! The owner's decisions of 2026-12-22 on members that may be several variants, and on empty
//! catalog cells (03 rule 8; 11 4.3.1–4.3.2; 14 4.3.2; 08 4.1.5):
//!
//! - **An enum member nobody states,** and that is not `optional`, is every variant: an `if`
//!   on it gives the hull of both arms and a `match` the hull of the arms it may take, so a
//!   board that leaves `.life` is judged new and at the end of life. The member is a discrete
//!   atom, split on as a driven pin is (ADR 0150), so a value read in both arms is not
//!   widened.
//! - **A check that asks `==` of one variant** of such a member is not evaluated.
//! - **An empty cell of an `optional` member with no default** is not given, so `.x else 1`
//!   is 1 for its row (it read as any value before).
//!
//! Awaiting the owner's review: the reason a check that asks `==` of one variant is not
//! evaluated, ``.g` may be Grade::Low or Grade::High`.

use netsmith_elaborate::model::SlotId;
use netsmith_resolve::messages::{CHECK, slot_path};
use netsmith_resolve::model::{Iv, Outcome};
use netsmith_resolve::{Resolved, resolve};
use netsmith_semantics::ir::Program;
use netsmith_semantics::source::{CatalogFile, ModulePath, SourceFile};
use netsmith_semantics::{CatalogOrigin, Checked, check};

use crate::common::{def, mine, options, project, resolve_with, sources};

/// The outer bound of the slot at `path`.
fn value(program: &Program, done: &Resolved, path: &str) -> Iv {
    let board = &done.elaborated.board;
    let slot = (0..board.slots.len())
        .map(SlotId::new)
        .find(|&s| slot_path(program, board, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    done.values[slot.index()].outer
}

fn close(iv: Iv, lo: f64, hi: f64) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs().max(1e-12);
    near(iv.lo, lo) && near(iv.hi, hi)
}

#[test]
fn an_if_on_an_enum_nobody_states_is_the_hull_of_both_arms() {
    let src = |life: &str| {
        format!(
            r#"
import proof::env::{{Environment, Industrial, Life}}

board T {{
    .env: Industrial {{ {life} }}
    .k: Number
    .k == if board(Environment).life == Life::End then 0.8 else 1
}}
"#
        )
    };
    for (life, lo, hi) in [
        ("", 0.8, 1.0),
        (".life &= Life::New", 1.0, 1.0),
        (".life &= Life::End", 0.8, 0.8),
        (".life &= Life::{New, End}", 0.8, 1.0),
    ] {
        let (checked, done) = resolve_with(&src(life), "T");
        let k = value(&checked.program, &done, ".k");
        assert!(close(k, lo, hi), "{life:?}: {k:?}");
    }
}

#[test]
fn a_match_on_an_enum_nobody_states_is_the_hull_of_its_arms() {
    let src = |stated: &str| {
        format!(
            r#"
enum Grade {{
    Low
    Mid
    High
}}

board T {{
    .g: Grade
    {stated}
    .y: Voltage
    .y == match .g {{
        Grade::Low => 1V
        Grade::Mid => 2V
        Grade::High => 4V
    }}
}}
"#
        )
    };
    for (stated, lo, hi) in [
        ("", 1.0, 4.0),
        (".g &= Grade::{Low, Mid}", 1.0, 2.0),
        (".g &= Grade::High", 4.0, 4.0),
    ] {
        let (checked, done) = resolve_with(&src(stated), "T");
        let y = value(&checked.program, &done, ".y");
        assert!(close(y, lo, hi), "{stated:?}: {y:?}");
    }
}

#[test]
fn an_optional_enum_nobody_states_is_not_given() {
    let src = r#"
enum Grade {
    Low
    High
}

board T {
    .g: Grade optional
    .y: Voltage
    .y == if given(.g) then 1V else 2V
}
"#;
    let (checked, done) = resolve_with(src, "T");
    let y = value(&checked.program, &done, ".y");
    assert!(close(y, 2.0, 2.0), "{y:?}");
}

#[test]
fn a_value_read_in_both_arms_is_split_on_the_condition_and_not_widened() {
    // At `Life::End` the value is `.x - .x`, 0V; new it is `2 * .x - .x`, `.x`. Split on
    // `.life` (a discrete atom, ADR 0150) the hull is 0V..2V; judged over the whole box at
    // once it would be (1V..4V) - (1V..2V), -1V..3V.
    let src = r#"
import proof::env::{Environment, Industrial, Life}

board T {
    .env: Industrial
    .x: Voltage
    .x &= 1V..2V
    .z: Voltage
    .z == (if board(Environment).life == Life::End then .x else 2 * .x) - .x
}
"#;
    let (checked, done) = resolve_with(src, "T");
    let z = value(&checked.program, &done, ".z");
    assert!(close(z, 0.0, 2.0), "{z:?}");
}

#[test]
fn a_check_that_asks_for_one_variant_of_several_is_not_evaluated() {
    let src = |stated: &str| {
        format!(
            r#"
import proof::env::Industrial

enum Grade {{
    Low
    High
}}

board T {{
    .env: Industrial
    .g: Grade
    {stated}
    check .g == Grade::High else error "{{self}} is not of the high grade"
    check (if .g == Grade::High then 1V else 2V) <= 3V
        else error "{{self}} reaches more than 3V"
}}
"#
        )
    };
    // Either variant: the `==` is not evaluated, and the `if` over it is judged on both arms
    // and holds.
    let (_, done) = resolve_with(&src(""), "T");
    let found: Vec<(String, Outcome)> = done
        .judged
        .findings
        .iter()
        .filter(|f| f.message.contains("grade"))
        .map(|f| (f.message.clone(), f.outcome.clone()))
        .collect();
    assert_eq!(
        found,
        vec![(
            "T is not of the high grade".to_string(),
            Outcome::NotEvaluated {
                waits: found_waits(&done),
                why: "`.g` may be Grade::Low or Grade::High".to_string(),
            }
        )]
    );
    // One variant: the check is judged.
    let (_, done) = resolve_with(&src(".g &= Grade::Low"), "T");
    assert_eq!(
        mine(&done, &[CHECK]),
        vec![("T is not of the high grade".to_string(), CHECK)]
    );
    let (_, done) = resolve_with(&src(".g &= Grade::High"), "T");
    assert_eq!(mine(&done, &[CHECK]), vec![]);
}

/// The slots the grade's finding of `done` waits for.
fn found_waits(done: &Resolved) -> Vec<SlotId> {
    let finding = done.judged.findings.iter().find(|f| f.message.contains("grade"));
    match &finding.expect("a finding").outcome {
        Outcome::NotEvaluated { waits, .. } => waits.clone(),
        other => panic!("{other:?}"),
    }
}

/// The proof and the fixtures with `src` as `fx::t` and `csv` as the project catalog `ecap`.
fn with_ecap(src: &str, csv: &str) -> Checked {
    let mut set = sources();
    set.modules.insert(
        ModulePath::parse("fx::t"),
        SourceFile {
            name: "fx/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    set.catalogs.push(CatalogFile {
        family: "ecap".to_string(),
        name: "catalogs/ecap.csv".to_string(),
        text: csv.to_string(),
        origin: CatalogOrigin::Project,
    });
    check(&set, &options())
}

/// An invented capacitor whose rows may give what it keeps at the end of its life, in a bank
/// that must keep 30uF.
const BANK: &str = r#"
import proof::env::{Environment, Industrial, Life}
import proof::sources::Rail

/// Invented: a capacitor that may state what it keeps at the end of its life.
part Ecap {
    .designator ?= "C"
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    dc open(a: .a, b: .b)
    .capacitance: Capacitance
    .end_of_life: Number optional
    .kept: Capacitance
    .kept == .capacitance
        * (if board(Environment).life == Life::End then (.end_of_life else 1) else 1)
    order (.mpn, .capacitance, .end_of_life) from "ecap"
}

board T {
    .env: Industrial { LIFE }
    .s: Rail { .voltage &= 3.3V }
    .c: 1..8 x Ecap
    .s.pos ~> .c ~> .s.neg
    sum(c in .c: c.kept) >= 30uF
}
"#;

/// The bank's count and its first capacitor's `.kept`, for `.life` stated as `life`.
fn bank(life: &str, csv: &str) -> (u32, Iv) {
    bank_of(&BANK.replace("LIFE", life), csv)
}

/// [`bank`] of the board `src`.
fn bank_of(src: &str, csv: &str) -> (u32, Iv) {
    let checked = with_ecap(src, csv);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = resolve(&project(&checked), def(&checked, "fx::t", "T"));
    assert_eq!(
        mine(&done, &["08-no-row", "07-no-order-code", "08-search-stopped"]),
        vec![]
    );
    let count = done.counts.values().copied().next().expect("one count");
    (count, value(&checked.program, &done, ".c[0].kept"))
}

#[test]
fn a_bank_is_judged_new_and_at_the_end_of_life_when_the_board_leaves_life() {
    let csv = "mpn,capacitance,end_of_life,source\nE1,10uF,0.5,invented\n";
    // New: three of 10uF. At the end of life each keeps 5uF: six. Unstated: both, so six,
    // and each keeps 5uF..10uF.
    let (n, kept) = bank(".life &= Life::New", csv);
    assert_eq!(n, 3);
    assert!(close(kept, 10e-6, 10e-6), "{kept:?}");
    let (n, kept) = bank(".life &= Life::End", csv);
    assert_eq!(n, 6);
    assert!(close(kept, 5e-6, 5e-6), "{kept:?}");
    let (n, kept) = bank("", csv);
    assert_eq!(n, 6);
    assert!(close(kept, 5e-6, 10e-6), "{kept:?}");
}

#[test]
fn an_empty_cell_of_an_optional_member_with_no_default_is_not_given() {
    // E2 gives no end-of-life figure: `.end_of_life else 1` is 1 for its row, so it keeps
    // 10uF at the end of life too, and three are enough (it read as any value before, and no
    // count held the sum).
    let csv = "mpn,capacitance,end_of_life,source\nE2,10uF,,invented\n";
    for life in [".life &= Life::End", ""] {
        let (n, kept) = bank(life, csv);
        assert_eq!(n, 3, "{life:?}");
        assert!(close(kept, 10e-6, 10e-6), "{life:?}: {kept:?}");
    }
}

#[test]
fn a_row_with_an_empty_cell_is_not_refused_before_its_pick() {
    // Before the pick the hull of the rows that give the figure is 0.5; E2, which gives none,
    // keeps all of its 10uF. At most three fit, so only E2 holds the sum at the end of life:
    // its empty cell must not be judged as E1's 0.5 while the rows are still open.
    let csv = "mpn,capacitance,end_of_life,source\nE1,10uF,0.5,invented\nE2,10uF,,invented\n";
    let src = BANK.replace("LIFE", "").replace("1..8 x Ecap", "1..3 x Ecap");
    let (n, kept) = bank_of(&src, csv);
    assert_eq!(n, 3);
    assert!(close(kept, 10e-6, 10e-6), "{kept:?}");
}
