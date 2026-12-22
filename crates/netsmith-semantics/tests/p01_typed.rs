//! The rows of page 01 that need a member's type (WP4): a value of the wrong dimension for
//! its member, a difference stored as a temperature, a tolerance on a member. Also the
//! types the arithmetic gives an equation, and page 01's example.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &["01-member-type", "01-temperature-kind", "01-tolerance-member"];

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

#[test]
fn a_value_of_the_wrong_dimension_for_its_member() {
    assert_eq!(
        one("module M {\n    .resistance: Resistance\n    .resistance &= 5mA\n}\n"),
        (
            ".resistance holds ohm, but this value is A".into(),
            "01-member-type"
        )
    );
}

#[test]
fn an_equation_of_the_wrong_dimension() {
    assert_eq!(
        one(
            "module M {\n    .v: Voltage\n    .i: Current\n    .r: Resistance\n    .v == .i / .r\n}\n"
        ),
        (".v holds V, but this value is A/ohm".into(), "01-member-type")
    );
    clean("module M {\n    .v: Voltage\n    .i: Current\n    .r: Resistance\n    .v == .i * .r\n}\n");
}

#[test]
fn a_difference_stored_as_a_temperature() {
    assert_eq!(
        one("module M {\n    .temp_max: Temperature\n    .temp_max &= 10K\n}\n"),
        (
            ".temp_max holds a Temperature, but this value is a TemperatureDifference".into(),
            "01-temperature-kind"
        )
    );
}

#[test]
fn a_temperature_stored_as_a_difference() {
    assert_eq!(
        one("module M {\n    .rise: TemperatureDifference\n    .rise &= 25degC\n}\n"),
        (
            ".rise holds a TemperatureDifference, but this value is a Temperature".into(),
            "01-temperature-kind"
        )
    );
    clean("module M {\n    .rise: TemperatureDifference\n    .rise &= 10K\n}\n");
}

#[test]
fn a_temperature_minus_a_temperature_is_a_difference() {
    clean(
        "module M {\n    .hot: Temperature\n    .cold: Temperature\n    .rise: TemperatureDifference\n    .rise == .hot - .cold\n}\n",
    );
}

#[test]
fn a_tolerance_on_a_member() {
    assert_eq!(
        one("module M {\n    .x: Voltage\n    .y: Voltage\n    .y &= .x +/- 1%\n}\n"),
        (
            "a tolerance needs numbers; to bound a member, write a relation".into(),
            "01-tolerance-member"
        )
    );
}

#[test]
fn a_range_with_a_member_at_its_end() {
    clean(
        "module M {\n    .current: Current\n    .max_current: Current\n    .current &= 0A .. .max_current\n}\n",
    );
    assert_eq!(
        one(
            "module M {\n    .current: Current\n    .max_voltage: Voltage\n    .current &= 0A .. .max_voltage\n}\n"
        ),
        (
            "the ends of a range have one type: a Current and a Voltage".into(),
            "01-range-ends"
        )
    );
}

#[test]
fn the_pages_example() {
    clean(
        "module Divider {
    .vin: Voltage
    .vout: Voltage
    .rtop: Resistance
    .rbottom: Resistance

    .vin &= 12V +/- 5%
    .rtop &= 100kohm +/- 1%
    .rbottom &= 22kohm +/- 1%
    .vout == .vin * .rbottom / (.rtop + .rbottom)
    .vout <= 3.3V
}
",
    );
}

#[test]
fn a_constant_folds_in_the_program() {
    let checked = fragment("module M {\n    .v: Voltage\n    .v &= 3.3V +/- 5%\n}\n");
    let p = &checked.program;
    let m = p
        .defs
        .iter()
        .position(|d| d.name == "M")
        .map(netsmith_semantics::ids::DefId::new)
        .expect("M");
    let d = p.def(m);
    let printed: Vec<String> = d
        .body
        .iter()
        .map(|s| netsmith_semantics::print::stmt(p, d, s))
        .collect();
    assert_eq!(printed.len(), 2, "{printed:?}");
    assert!(
        printed[1].starts_with("(&= .v 3.13"),
        "a folded range: {printed:?}"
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
