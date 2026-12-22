//! The types of a relation's sides (page 04, 2 and 4.2.4; WP4): a default of the wrong type,
//! the left side's shape, bounds of one quantity, curve members that take a value, and an
//! index on the left (02 rule 5; open question 9).
//!
//! Awaiting the owner's review (no table row gives these messages):
//! - a narrowing, default or equation whose left side is not one member (`04-left-member`);
//! - a relation on what is not a value, such as a part (`04-not-a-value`), and `==` in an
//!   expression between what are not values;
//! - a bound on what is not a quantity (`04-bound-value`);
//! - a computed index on the left of a relation (`02-index-computed`).
//!
//! A literal index on the left is allowed into a group of interfaces, pins or lines (the
//! owner, 2026-12-22, reversing open question 9); into a group of parts it is still
//! `02-group-member` (02 rule 5).

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "04-default-type",
    "02-group-member",
    "04-left-member",
    "04-not-a-value",
    "04-bound-value",
    "02-index-computed",
];

fn all(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(src);
    let all = all(&checked);
    assert_eq!(all.len(), 1, "{}", checked.render());
    all.into_iter().next().expect("one")
}

fn clean(src: &str) {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

const CAPACITOR: &str = "
part Capacitor {
    .a: Pin passive
    .b: Pin passive
    .esr: Resistance
}
";

fn with_capacitor(src: &str) -> String {
    format!("{CAPACITOR}{src}")
}

#[test]
fn a_default_of_the_wrong_type() {
    assert_eq!(
        one("module M {\n    .voltage: Voltage\n    .voltage ?= 2mA\n}\n"),
        (
            ".voltage holds V, but this value is A".into(),
            "04-default-type"
        )
    );
}

#[test]
fn different_values_for_one_member_of_a_group() {
    let src = with_capacitor(
        "module M {\n    .decoupling: 4 x Capacitor\n    .decoupling[3].package &= \"0603\"\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "the members of `.decoupling` are one part; declare a member of its own for one that differs"
                .into(),
            "02-group-member"
        )
    );
}

#[test]
fn an_index_on_the_left_of_a_bound_is_refused_too() {
    let src = with_capacitor(
        "module M {\n    .bulk: 1..8 x Capacitor\n    .bulk[0].esr <= 10mohm\n}\n",
    );
    assert_eq!(one(&src).1, "02-group-member");
}

const RAIL: &str = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
}
";

#[test]
fn a_literal_index_on_the_left_into_a_group_of_interfaces() {
    clean(&format!(
        "{RAIL}module M {{\n    .rails: 2 x Rail\n    .rails[1].voltage &= 3.3V\n    .rails[0].voltage <= 5V\n}}\n"
    ));
}

#[test]
fn a_computed_index_on_the_left_is_refused() {
    assert_eq!(
        one(&format!(
            "{RAIL}module M {{\n    .n: Number\n    .rails: 2 x Rail\n    .rails[.n].voltage &= 3.3V\n}}\n"
        )),
        (
            "an index on the left of a relation is a number written out, as in `.rails[0]`; this one is worked out"
                .into(),
            "02-index-computed"
        )
    );
}

#[test]
fn an_index_on_the_right_is_a_read() {
    clean(&with_capacitor(
        "module M {\n    .output_cap: 1..8 x Capacitor\n    .output_esr: Resistance optional\n    .output_esr ?= .output_cap[0].esr\n}\n",
    ));
}

#[test]
fn a_groups_block_speaks_of_every_member() {
    clean(&with_capacitor(
        "module M {\n    .local: 4 x Capacitor { .esr <= 10mohm; .package &= \"0402\" }\n}\n",
    ));
}

#[test]
fn the_left_of_a_narrowing_is_one_member() {
    assert_eq!(
        one("module M {\n    .a: Voltage\n    .b: Number\n    .a * .b &= 5V\n}\n"),
        (
            "the left of a narrowing or a default is one member; to bound an expression, write <= or >="
                .into(),
            "04-left-member"
        )
    );
    assert_eq!(
        one("module M {\n    .a: Voltage\n    .a + 1V == 5V\n}\n"),
        (
            "the left of `==` is one member, the one the equation works out; to bound an expression, write <= or >="
                .into(),
            "04-left-member"
        )
    );
}

#[test]
fn a_relation_on_a_part() {
    let src = with_capacitor("module M {\n    .c: Capacitor\n    .d: Capacitor\n    .c == .d\n}\n");
    assert_eq!(
        one(&src),
        (
            ".c is a Capacitor, not a value; a relation states values".into(),
            "04-not-a-value"
        )
    );
}

#[test]
fn an_equality_in_an_expression_compares_values_only() {
    // 04 4.2.4 and 03 rule 3: `==` is between values, in a check as in a statement.
    let src = with_capacitor(
        "module M {\n    .p: Pin\n    .q: Pin\n    .c: Capacitor\n    .d: Capacitor\n    check .p == .q and .c == .d else error \"x\"\n}\n",
    );
    let checked = fragment(&src);
    assert_eq!(
        all(&checked),
        vec![
            (
                "`.p` is a pin, not a value; `==` compares values".into(),
                "04-not-a-value"
            ),
            (
                "`.c` is a Capacitor, not a value; `==` compares values".into(),
                "04-not-a-value"
            ),
        ],
        "{}",
        checked.render()
    );
}

#[test]
fn a_bound_of_two_dimensions_or_of_no_quantity() {
    assert_eq!(
        one("module M {\n    .v: Voltage\n    .v <= 2A\n}\n"),
        ("cannot compare V and A".into(), "01-compare-dimensions")
    );
    assert_eq!(
        one("module M {\n    .on: Bool\n    .on <= true\n}\n"),
        (
            "a bound compares quantities, and `.on` is a Bool".into(),
            "04-bound-value"
        )
    );
}

#[test]
fn bounds_with_expressions_on_each_side() {
    clean(
        "module M {\n    .drop: Voltage\n    .current: Current\n    .max_power: Power\n    .drop * .current <= .max_power\n    min(.drop) <= max(.drop)\n}\n",
    );
}

#[test]
fn a_curve_member_takes_a_curve_or_one_value() {
    clean(
        "module M {\n    .bias_ratio: Number over Voltage\n    .bias_ratio ?= 1\n    .max_voltage: Voltage over Temperature\n    .max_voltage &= steps { 70degC: 5.5V, 85degC: 4.2V }\n}\n",
    );
    assert_eq!(
        one("module M {\n    .max_voltage: Voltage over Temperature\n    .max_voltage &= 5A\n}\n"),
        (
            ".max_voltage holds V, but this value is A".into(),
            "01-member-type"
        )
    );
    assert_eq!(
        one(
            "module M {\n    .max_voltage: Voltage over Temperature\n    .max_voltage &= linear { 1A: 5V, 2A: 4V }\n}\n"
        ),
        (
            ".max_voltage holds a Voltage over Temperature, but this value is a Voltage over Current"
                .into(),
            "01-member-type"
        )
    );
}

#[test]
fn text_bool_and_labels() {
    clean(
        "part P {\n    .label ?= \"{.mpn}\"\n    .designator ?= \"R\"\n    .fitted &= false\n}\n",
    );
    assert_eq!(
        one("part P {\n    .fitted &= \"yes\"\n}\n"),
        (
            ".fitted holds a Bool, but this value is a Text".into(),
            "01-member-type"
        )
    );
}

#[test]
fn the_pages_relations() {
    clean(
        "module M {
    .voltage: Voltage
    .current: Current
    .max_current: Current
    .resistance: Resistance
    .drop: Voltage
    .max_power: Power
    .max_dcr: Resistance optional
    .dcr: Resistance
    .voltage &= 3.3V +/- 5%
    .current &= 0A .. .max_current
    .drop == .current * .resistance
    .drop * .current <= .max_power
    .current ?= 2mA..3mA
    .dcr <= (.max_dcr else 50mohm)
}
",
    );
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    let mine: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .collect();
    assert!(mine.is_empty(), "{}", checked.render());
}
