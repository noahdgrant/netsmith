//! P5: lines on pins (07b 4.1–4.3; design 4.3). Each used offer's lines go on pins of their
//! domains, one line a pin, in the least matching in line order with the lock first; a pool
//! too small for its takers is row S5.
//!
//! Messages of this package that await the owner's review (no rules-table row), both
//! `07b-pool-short`:
//! - a set whose pins are a pool's less those the board joins directly: ``the pool App has 3
//!   pins left, and the board takes 4: `.a`, `.b`, `.c`, `.d` ``;
//! - a set whose pins are no pool's: ``the lines `.a`, `.b` may go on 1 pin: .p0; a pin
//!   carries one line``.

use std::collections::BTreeMap;

use netsmith_elaborate::model::Board;
use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::internals::assign_lines;
use netsmith_resolve::messages::{POOL_SHORT, pin_path};
use netsmith_resolve::model::{BoardLock, Pins};
use netsmith_resolve::{Project, Work};
use netsmith_semantics::{Checked, Diagnostic};

use crate::common::{BOARDS, check_fixtures, def, elaborate_board, mine, project, resolve_with, with};

/// This package's rule codes for lines.
const RULES: &[&str] = &[POOL_SHORT];

/// Row S5 of 07b, as the rules table writes it: the test holds the whole message.
const S5_ROW: &str = r#"the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ..."#;

/// Zfour has four pins in App; the board takes five GPIOs from it.
const FIVE: &str = r#"
import fx::parts::Zfour
import proof::sources::Rail

board T {
    .s: Rail { .voltage &= 3.3V }
    .u: Zfour
    .s ~ .u.vdd
    .a: .u.gpio
    .b: .u.gpio
    .c: .u.gpio
    .d: .u.gpio
    .e: .u.gpio
}
"#;

fn inline(src: &str) -> (Checked, Elaborated) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", "T"), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    (checked, done)
}

/// Each line's path and its pin's, as the lock writes them.
fn by_path(checked: &Checked, board: &Board, pins: &Pins) -> Vec<(String, String)> {
    let p = |pin| pin_path(&checked.program, board, pin);
    pins.iter()
        .map(|(l, &pin)| (p(board.lines[l.index()].node), p(pin)))
        .collect()
}

fn assigned(project: &Project<'_>, checked: &Checked, done: &Elaborated) -> (Vec<(String, String)>, Vec<Diagnostic>, Work) {
    let (pins, diagnostics, work) = assign_lines(project, done);
    (by_path(checked, &done.board, &pins), diagnostics, work)
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn five_takers_of_a_pool_of_four_name_the_pool_and_every_taker() {
    assert!(S5_ROW.starts_with("the pool App has 4 pins, and the board takes 5: `.a`, `.b`, "));
    let (_, done) = resolve_with(FIVE, "T");
    assert_eq!(
        mine(&done, RULES),
        vec![(
            "the pool App has 4 pins, and the board takes 5: `.a`, `.b`, `.c`, `.d`, `.e`"
                .to_string(),
            POOL_SHORT
        )]
    );
}

#[test]
fn four_takers_of_a_pool_of_four_take_its_pins_in_order() {
    let src = FIVE.replace("    .e: .u.gpio\n", "");
    let (checked, done) = inline(&src);
    let (pins, diagnostics, work) = assigned(&project(&checked), &checked, &done);
    assert_eq!(diagnostics, vec![]);
    assert_eq!(
        pins,
        pairs(&[(".a", ".u.p0"), (".b", ".u.p1"), (".c", ".u.p2"), (".d", ".u.p3")])
    );
    assert_eq!(work.matchings, 1);
}

#[test]
fn a_pin_the_board_joins_directly_leaves_the_pool_short_of_it() {
    let src = FIVE
        .replace("    .e: .u.gpio\n", "")
        .replace(".s ~ .u.vdd\n", ".s ~ .u.vdd\n    .u.p3 ~ .s.neg\n");
    let (checked, done) = inline(&src);
    let (_, diagnostics, _) = assigned(&project(&checked), &checked, &done);
    let found: Vec<(String, &str)> = diagnostics.iter().map(|d| (d.message.clone(), d.rule)).collect();
    assert_eq!(
        found,
        vec![(
            "the pool App has 3 pins left, and the board takes 4: `.a`, `.b`, `.c`, `.d`"
                .to_string(),
            POOL_SHORT
        )]
    );
}

#[test]
fn two_lines_narrowed_to_one_pin_are_no_pools_set() {
    let src = FIVE
        .replace("    .c: .u.gpio\n    .d: .u.gpio\n    .e: .u.gpio\n", "")
        .replace(".s ~ .u.vdd\n", ".s ~ .u.vdd\n    .a.pin &= {.u.p0, .u.p1}\n    .b.pin &= {.u.p1, .u.p0}\n    .u.p1 ~ .s.neg\n");
    let (checked, done) = inline(&src);
    let (_, diagnostics, _) = assigned(&project(&checked), &checked, &done);
    let found: Vec<(String, &str)> = diagnostics.iter().map(|d| (d.message.clone(), d.rule)).collect();
    assert_eq!(
        found,
        vec![(
            "the lines `.a`, `.b` may go on 1 pin: .p0; a pin carries one line".to_string(),
            POOL_SHORT
        )]
    );
}

#[test]
fn a_narrowing_to_a_set_of_pins_is_honoured() {
    let src = FIVE
        .replace("    .c: .u.gpio\n    .d: .u.gpio\n    .e: .u.gpio\n", "")
        .replace(".s ~ .u.vdd\n", ".s ~ .u.vdd\n    .a.pin &= {.u.p2, .u.p3}\n");
    let (checked, done) = inline(&src);
    let (pins, diagnostics, _) = assigned(&project(&checked), &checked, &done);
    assert_eq!(diagnostics, vec![]);
    assert_eq!(pins, pairs(&[(".a", ".u.p2"), (".b", ".u.p0")]));
}

#[test]
fn the_lock_puts_a_line_on_its_pin_first() {
    let src = FIVE.replace("    .c: .u.gpio\n    .d: .u.gpio\n    .e: .u.gpio\n", "");
    let (checked, done) = inline(&src);
    let lock = BoardLock {
        pins: BTreeMap::from([("a".to_string(), "u.p3".to_string())]),
        ..BoardLock::default()
    };
    let locked = Project {
        lock: Some(&lock),
        ..project(&checked)
    };
    let (pins, diagnostics, _) = assigned(&locked, &checked, &done);
    assert_eq!(diagnostics, vec![]);
    assert_eq!(pins, pairs(&[(".a", ".u.p3"), (".b", ".u.p0")]));
}

#[test]
fn a_line_moves_off_the_least_pin_only_when_another_needs_it() {
    // `.b` can go only on p0, so `.a`, first in line order, takes p1.
    let src = FIVE
        .replace("    .c: .u.gpio\n    .d: .u.gpio\n    .e: .u.gpio\n", "")
        .replace(".s ~ .u.vdd\n", ".s ~ .u.vdd\n    .b.pin &= .u.p0\n");
    let (checked, done) = inline(&src);
    let (pins, diagnostics, _) = assigned(&project(&checked), &checked, &done);
    assert_eq!(diagnostics, vec![]);
    assert_eq!(pins, pairs(&[(".a", ".u.p1"), (".b", ".u.p0")]));
}

#[test]
fn the_sensor_nodes_lines_take_the_least_free_pins_in_line_order() {
    let (checked, done) = elaborate_board("src::boards::sensor_node", "SensorNode");
    let (pins, diagnostics, _) = assigned(&project(&checked), &checked, &done);
    assert_eq!(diagnostics, vec![]);
    // The I2C master's lines come first in line order, then the status pin; the offer
    // `.mcu.gpio` itself takes no pin, and neither do the unused `.adc` and `.twim1`.
    assert_eq!(
        pins,
        pairs(&[
            (".mcu.twim0.sda", ".mcu.p00"),
            (".mcu.twim0.scl", ".mcu.p01"),
            (".status", ".mcu.p02"),
        ])
    );
}

#[test]
fn the_matching_is_the_same_when_run_twice() {
    let (checked, done) = elaborate_board("src::boards::sensor_node", "SensorNode");
    let p = project(&checked);
    let first = assign_lines(&p, &done);
    let second = assign_lines(&p, &done);
    assert_eq!(first, second);
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for (module, name) in BOARDS {
        let done = elaborate(&checked, def(&checked, module, name), &Choices::none());
        let (_, diagnostics, _) = assign_lines(&project(&checked), &done);
        let found: Vec<&Diagnostic> = diagnostics.iter().filter(|d| RULES.contains(&d.rule)).collect();
        assert!(found.is_empty(), "{module}::{name}: {found:?}");
    }
}
