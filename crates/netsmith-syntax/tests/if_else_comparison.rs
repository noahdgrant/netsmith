//! A value `if` whose `else` branch is a comparison (page 11, 4.3): `else` takes the rest, so
//! `if c then a else b <= x` compares only `b`, which a reader may take for the whole `if`. It
//! is an error unless parentheses say which is meant.

use crate::common::{errors, expr, stmt};

fn message(op: &str) -> String {
    format!(
        "this `{op}` compares only the else branch: write `(if c then a else b) {op} x`, or `else (b {op} x)`"
    )
}

#[test]
fn a_comparison_in_the_else_branch_is_an_error() {
    assert_eq!(errors("if .c then 2 else 1 <= .x"), [message("<=")]);
    assert_eq!(errors(".ok == if .c then 2 else 1 <= .x"), [message("<=")]);
    for op in ["==", "!=", "<=", ">=", "<", ">", "in"] {
        assert_eq!(
            errors(&format!(".ok == if .c then .a else .b {op} .x")),
            [message(op)],
            "{op}"
        );
    }
}

#[test]
fn the_error_is_at_the_operator() {
    let src = ".ok == if .c then 2 else 1 <= .x";
    let (_, diags) = netsmith_syntax::parse_fragment(src);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].span.text(src), "<=");
}

#[test]
fn parentheses_settle_it() {
    assert_eq!(
        stmt("(if .c then 2 else 1) <= .x"),
        "(<= (paren (if .c 2 1)) .x)"
    );
    assert_eq!(
        expr("if .c then .a else (.b <= .x)"),
        "(if .c .a (paren (<= .b .x)))"
    );
}

#[test]
fn a_comparison_elsewhere_is_no_error() {
    assert_eq!(
        expr("if .a <= .b then .c == .d else .e"),
        "(if (<= .a .b) (== .c .d) .e)"
    );
    // A sum is no comparison: the else branch takes it, as it does any expression.
    assert_eq!(expr("if .c then 1 else 2 + .x"), "(if .c 1 (+ 2 .x))");
    // A comparison inside the else branch, under its top, is no error.
    assert_eq!(
        expr("if .c then .a else .b <= .x and .d"),
        "(if .c .a (and (<= .b .x) .d))"
    );
}
