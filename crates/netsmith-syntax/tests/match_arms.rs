//! A match's arms (page 11, 4.3) are one per line or separated by `;`, as a block's statements
//! are, never by a comma: in the value form and in the statement form.

use crate::common::{errors, expr, stmt};

const COMMA: &str = "arms are separated by a new line or `;`, not `,`";

#[test]
fn arms_are_separated_by_new_lines_or_semicolons() {
    assert_eq!(
        expr("match .d {\n    A => 1\n    B => 2\n}"),
        "(match .d (=> A 1) (=> B 2))"
    );
    assert_eq!(expr("match .d { A => 1; B => 2; }"), "(match .d (=> A 1) (=> B 2))");
    assert_eq!(
        stmt("match .d { A => { .x &= 1 }; B => {} }"),
        "(match .d (=> A { (&= .x 1) }) (=> B {}))"
    );
}

#[test]
fn a_comma_between_value_arms_is_an_error() {
    assert_eq!(errors(".e == match .d { A => 1, B => 2 }"), [COMMA]);
    assert_eq!(
        errors(".e == match .d {\n    A => 1,\n    B => 2,\n}"),
        [COMMA, COMMA]
    );
}

#[test]
fn a_comma_between_statement_arms_is_an_error() {
    assert_eq!(errors("match .d { A => {}, B => {} }"), [COMMA]);
    assert_eq!(
        errors("match .d {\n    A => { .x &= 1 },\n    B => {}\n}"),
        [COMMA]
    );
}

#[test]
fn a_set_in_a_pattern_keeps_its_commas() {
    assert_eq!(
        expr("match .d {\n    Dielectric::C0G => 0%\n    Dielectric::{X5R, X7R} => 15%\n}"),
        "(match .d (=> Dielectric::C0G 0%) (=> Dielectric::{X5R, X7R} 15%))"
    );
}

#[test]
fn something_else_after_an_arm_is_an_error() {
    assert_eq!(
        errors(".e == match .d { A => 1 B => 2 }"),
        ["expected a new line, `;` or `}` after the arm, found `B`"]
    );
}
