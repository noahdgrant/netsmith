//! The numbering both design stages share (`netsmith_core::designators`).

use std::cmp::Ordering::{Equal, Greater, Less};
use std::collections::BTreeMap;

use netsmith_core::designators::{
    held_designators, letters_error, natural_path_order as order, number, split_designator,
};

fn held(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(p, d)| (p.to_string(), d.to_string()))
        .collect()
}

#[test]
fn natural_order_compares_segments_in_turn_and_is_total() {
    assert_eq!(order("pads.tp2", "pads.tp10"), Less);
    assert_eq!(order("pads.tp10", "pads.tp9"), Greater);
    assert_eq!(order("a10.x", "a2.y"), Greater);
    assert_eq!(order("a", "a.b"), Less);
    assert_eq!(order("a", "a1"), Less);
    assert_eq!(order("pads.tp2", "pads.tp2"), Equal);
    // Two spellings of one number are still ordered, so the numbering is deterministic.
    assert_eq!(order("tp02", "tp2"), Greater);
    assert_eq!(order("tp2", "tp02"), Less);
    // Text compares as before.
    assert_eq!(order("led", "r1"), Less);
    assert_eq!(order("b1", "a9"), Greater);
}

#[test]
fn natural_order_reads_a_group_index_as_a_number() {
    assert_eq!(order("decoupling[2]", "decoupling[10]"), Less);
    assert_eq!(order("decoupling[10].a", "decoupling[9].a"), Greater);
    assert_eq!(order("decoupling", "decoupling[0]"), Less);
    assert_eq!(order("m.caps[1]", "m.caps[01]"), Less);
}

#[test]
fn a_designator_splits_into_letters_and_a_number_from_one() {
    assert_eq!(split_designator("R12"), Some(("R", 12)));
    assert_eq!(split_designator("FID3"), Some(("FID", 3)));
    assert_eq!(split_designator("R0"), None);
    assert_eq!(split_designator("R01"), None);
    assert_eq!(split_designator("R"), None);
    assert_eq!(split_designator("12"), None);
    assert_eq!(split_designator("R1a"), None);
    assert_eq!(split_designator("r1"), None);
}

#[test]
fn letters_that_are_not_capitals_are_an_error_and_capitals_are_not() {
    assert_eq!(letters_error("led", "D"), None);
    assert_eq!(letters_error("codec", "IC"), None);
    assert_eq!(
        letters_error("led", "d").as_deref(),
        Some(
            "`led` has `.designator` \"d\", which is not one or more capital letters such as \"R\" or \"IC\""
        )
    );
    assert!(letters_error("led", "").is_some());
    assert!(letters_error("led", "R1").is_some());
}

#[test]
fn with_nothing_held_parts_are_numbered_in_order_from_one_within_their_letters() {
    let mut errors = Vec::new();
    let got = number(
        &[("c1", "C"), ("led", "D"), ("r1", "R"), ("r2", "R"), ("r10", "R")],
        &BTreeMap::new(),
        &mut errors,
    );
    assert_eq!(got, ["C1", "D1", "R1", "R2", "R3"]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_held_designator_is_kept_and_a_new_part_takes_the_number_after_the_highest() {
    let mut errors = Vec::new();
    // `gone` is no longer on the board, but its R7 is not taken again.
    let held = held(&[("r2", "R5"), ("gone", "R7")]);
    let got = number(&[("r1", "R"), ("r2", "R"), ("r3", "R")], &held, &mut errors);
    assert_eq!(got, ["R8", "R5", "R9"]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_held_designator_with_other_letters_is_not_kept() {
    let mut errors = Vec::new();
    let held = held(&[("u1", "IC1")]);
    let got = number(&[("u1", "U")], &held, &mut errors);
    assert_eq!(got, ["U1"]);
}

#[test]
fn two_parts_held_with_one_designator_are_an_error_that_names_both() {
    let mut errors = Vec::new();
    let held = held(&[("a", "R1"), ("b", "R1")]);
    let highest = held_designators(&held, &mut errors);
    assert_eq!(highest.get("R"), Some(&1));
    assert_eq!(
        errors,
        [
            "the pick lock gives `a` and `b` the same designator R1, and a designator names one part: give one of them another in the lock's `designators` table, or renumber with `netsmith project lock --update --renumber`"
        ]
    );
}
