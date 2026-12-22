//! Expressions (page 11, 2 and 4.1–4.4; WP4): operators, the built-in functions, `if` and
//! `match` as values, curves and their reads.
//!
//! Awaiting the owner's review (no table row gives these messages): an `if` condition that
//! is not a `Bool`, a `match` on what is not a variant, an arm of another enum or of no
//! variant, a variant covered twice, arms of two types, a call of what is not a curve, curve
//! points of two types, a built-in function's arguments, operands an operator does not take,
//! `==` and `in` of two types, a call of no function, a type where a value belongs, `else`
//! of two types, and `given` of what is not a member.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "11-if-branches",
    "11-match-cover",
    "11-curve-read",
    "11-curve-rise",
    "11-if-condition",
    "11-match-scrutinee",
    "11-match-pattern",
    "11-match-twice",
    "11-match-arms",
    "11-not-a-curve",
    "11-curve-points",
    "11-arguments",
    "11-operand",
    "11-compare",
    "11-unknown-function",
    "11-type-as-value",
    "04-else-types",
    "04-given-member",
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

const DIELECTRIC: &str = "
enum Dielectric {
    C0G
    X5R
    X7R
}
";

fn module(members: &str, stmts: &str) -> String {
    format!("{DIELECTRIC}module M {{\n{members}\n{stmts}\n}}\n")
}

#[test]
fn branches_of_two_types() {
    assert_eq!(
        one(&module(
            "    .c: Bool\n    .e: Voltage",
            "    .e == if .c then 1V else 1A"
        )),
        (
            "the branches of an if have one type: a Voltage and a Current".into(),
            "11-if-branches"
        )
    );
}

#[test]
fn an_if_chain_gives_one_type() {
    clean(&module(
        "    .f: Frequency\n    .t: Time",
        "    .t == if max(.f) <= 100kHz then 1000ns\n        else if max(.f) <= 400kHz then 300ns\n        else 120ns",
    ));
}

#[test]
fn a_match_that_misses_a_variant() {
    assert_eq!(
        one(&module(
            "    .d: Dielectric\n    .x: Number",
            "    .x == match .d { Dielectric::C0G => 0% }"
        )),
        (
            "the match does not cover Dielectric::X5R, Dielectric::X7R".into(),
            "11-match-cover"
        )
    );
}

#[test]
fn a_match_with_a_set_of_variants_covers_them() {
    clean(&module(
        "    .d: Dielectric\n    .x: Number",
        "    .x == match .d {\n        Dielectric::C0G => 0%\n        Dielectric::{X5R, X7R} => 15%\n    }",
    ));
}

#[test]
fn a_variant_covered_twice_and_arms_of_two_types() {
    assert_eq!(
        one(&module(
            "    .d: Dielectric\n    .x: Number",
            "    .x == match .d {\n        Dielectric::{C0G, X5R} => 0%\n        Dielectric::{X5R, X7R} => 15%\n    }",
        )),
        (
            "`Dielectric::X5R` is covered twice; a match covers each variant once".into(),
            "11-match-twice"
        )
    );
    assert_eq!(
        one(&module(
            "    .d: Dielectric\n    .x: Number",
            "    .x == match .d {\n        Dielectric::C0G => 0%\n        Dielectric::{X5R, X7R} => 1V\n    }",
        ))
        .1,
        "11-match-arms"
    );
}

#[test]
fn sqrt_of_an_odd_power() {
    assert_eq!(
        one(&module(
            "    .r: Resistance\n    .t: Time",
            "    .t == sqrt(.r)"
        )),
        (
            "the square root of a Resistance has no unit; `sqrt` takes a square, like `.l * .c`"
                .into(),
            "11-sqrt-odd-power"
        )
    );
    clean(&module(
        "    .l: Inductance\n    .c: Capacitance\n    .t: Time",
        "    .t == sqrt(.l * .c)",
    ));
}

#[test]
fn ln_and_exp_take_a_number() {
    assert_eq!(
        one(&module(
            "    .v: Voltage\n    .x: Number",
            "    .x == ln(.v)"
        )),
        (
            "`ln` takes a Number, and this is a Voltage".into(),
            "11-ln-exp-number"
        )
    );
}

#[test]
fn a_curve_called_with_the_wrong_type() {
    assert_eq!(
        one(&module(
            "    .max_voltage: Voltage over Temperature\n    .bias: Voltage\n    .x: Voltage",
            "    .x == .max_voltage(.bias)"
        )),
        (
            "`.max_voltage` is a Voltage over Temperature; it is read at a Temperature, not a Voltage"
                .into(),
            "11-curve-read"
        )
    );
}

#[test]
fn a_curve_read_is_its_y() {
    clean(&module(
        "    .capacitance: Capacitance\n    .bias: Voltage\n    .bias_ratio: Number over Voltage\n    .effective_capacitance: Capacitance",
        "    .bias_ratio ?= 1\n    .effective_capacitance == .capacitance * .bias_ratio(abs(.bias))",
    ));
}

#[test]
fn points_that_do_not_rise() {
    assert_eq!(
        one(&module(
            "    .max_voltage: Voltage over Temperature",
            "    .max_voltage &= steps { 85degC: 4.2V, 70degC: 5.5V }"
        )),
        (
            "the points of a curve rise: 70degC comes before 85degC".into(),
            "11-curve-rise"
        )
    );
}

#[test]
fn a_curve_whose_points_read_members() {
    clean(&module(
        "    .vdd: Voltage\n    .voh: Voltage over Current",
        "    .voh == steps { 8mA: .vdd - 0.4V }",
    ));
    assert_eq!(
        one(&module(
            "    .vdd: Voltage\n    .voh: Voltage over Current",
            "    .voh == steps { 8mA: .vdd - 0.4V, 16mA: 1A }",
        )),
        (
            "the values of a curve have one type: a Voltage and a Current".into(),
            "11-curve-points"
        )
    );
}

#[test]
fn what_is_not_a_curve() {
    assert_eq!(
        one(&module(
            "    .v: Voltage\n    .x: Voltage",
            "    .x == .v(1A)"
        )),
        (
            "`.v` is a Voltage, not a curve; only a curve is read with ( )".into(),
            "11-not-a-curve"
        )
    );
}

#[test]
fn the_built_in_functions() {
    clean(&module(
        "    .v: Voltage\n    .w: Voltage\n    .t: Temperature",
        "    .w == abs(.v) + nominal(.v) - min(.v) + max(.v)\n    .t ?= min(.t)",
    ));
    assert_eq!(
        one(&module(
            "    .on: Bool\n    .w: Voltage",
            "    .w == min(.on)"
        )),
        (
            "`min` takes a quantity, and this is a Bool".into(),
            "11-arguments"
        )
    );
}

#[test]
fn bool_operators() {
    clean(&module(
        "    .a: Bool\n    .b: Bool\n    .v: Voltage\n    .c: Bool",
        "    .c == (.a and not .b or .v > 3V)",
    ));
    assert_eq!(
        one(&module(
            "    .a: Bool\n    .v: Voltage\n    .c: Bool",
            "    .c == (.a and .v)"
        )),
        (
            "`and` takes a Bool on each side, and this is a Voltage".into(),
            "11-operand"
        )
    );
}

#[test]
fn comparisons_of_two_types() {
    assert_eq!(
        one(&module(
            "    .d: Dielectric\n    .on: Bool\n    .c: Bool",
            "    .c == (.d == .on)"
        )),
        ("cannot compare a Dielectric and a Bool".into(), "11-compare")
    );
}

#[test]
fn else_gives_one_type() {
    clean(&module(
        "    .a: Current optional\n    .b: Current",
        "    .b ?= .a else 10uA..1mA",
    ));
    assert_eq!(
        one(&module(
            "    .a: Current optional\n    .b: Current",
            "    .b ?= .a else 1V"
        )),
        (
            "the two sides of `else` have one type: a Current and a Voltage".into(),
            "04-else-types"
        )
    );
}

#[test]
fn a_call_of_no_function() {
    assert_eq!(
        one(&module("    .x: Number", "    .x == frobnicate(1)")),
        ("there is no function `frobnicate`".into(), "11-unknown-function")
    );
}

#[test]
fn a_condition_that_is_not_a_bool() {
    assert_eq!(
        one(&module(
            "    .v: Voltage\n    .x: Number",
            "    .x == if .v then 1 else 2"
        )),
        (
            "the condition of an if is a Bool, and this is a Voltage".into(),
            "11-if-condition"
        )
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

#[test]
fn a_type_where_a_value_belongs() {
    let src = module(".n: Number", ".n == count(Dielectric)");
    assert_eq!(
        one(&src),
        (
            "`Dielectric` is a type, not a value".to_string(),
            "11-type-as-value"
        )
    );
}

/// A name that is no type is not called one: it is unknown (found by the spec's examples,
/// page 10's `count(S)`).
#[test]
fn a_name_that_is_no_type_where_a_value_belongs() {
    let src = module(".n: Number", ".n == count(Unknown)");
    assert_eq!(
        one(&src),
        ("there is no type `Unknown`".to_string(), "13-unknown-type")
    );
}
