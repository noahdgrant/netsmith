//! Where a statement ends (pages 01 and 02): a newline or `;` ends it, a newline is a space
//! inside `( )`, and a line that begins with `else`, `then`, `from` or a binary operator other
//! than `-` continues the statement above it.

use crate::common::{errors, fragment, token_line};

#[test]
fn a_newline_ends_a_statement() {
    assert_eq!(fragment(".a &= 1V\n.b &= 2V"), "(&= .a 1V)\n(&= .b 2V)");
}

#[test]
fn a_semicolon_ends_a_statement() {
    assert_eq!(fragment(".a &= 1V; .b &= 2V"), "(&= .a 1V)\n(&= .b 2V)");
    assert_eq!(
        fragment(".r: Rail { .voltage &= 5V; .pos.net &= \"VIN\" }"),
        "(decl .r: Rail { (&= .voltage 5V); (&= .pos.net \"VIN\") })"
    );
}

#[test]
fn blank_lines_and_comment_lines_are_nothing() {
    assert_eq!(
        fragment("\n\n.a &= 1V\n\n// a comment\n\n.b &= 2V\n\n"),
        "(&= .a 1V)\n(&= .b 2V)"
    );
}

#[test]
fn inside_parentheses_a_newline_is_a_space() {
    assert_eq!(
        fragment(".x == min(.a,\n    .b)\n.y &= (1V\n..\n2V)"),
        "(== .x (call min .a .b))\n(&= .y (paren (.. 1V 2V)))"
    );
    assert_eq!(
        token_line("order (.mpn, .manufacturer,\n       .package) from \"r\""),
        "order ( . mpn , . manufacturer , . package ) from \"r\""
    );
}

#[test]
fn inside_braces_a_newline_separates_statements() {
    assert_eq!(
        fragment(".c: Capacitor {\n    .capacitance &= 100nF\n    .max_voltage >= 6V\n}"),
        "(decl .c: Capacitor { (&= .capacitance 100nF); (>= .max_voltage 6V) })"
    );
}

#[test]
fn a_line_that_begins_with_an_operator_continues() {
    assert_eq!(
        fragment(".e == .capacitance * .ratio\n    * .growth"),
        "(== .e (* (* .capacitance .ratio) .growth))"
    );
    assert_eq!(
        fragment(".ripple == (.vin - .vout) * .vout\n    / (.vin * .l)"),
        "(== .ripple (/ (* (paren (- .vin .vout)) .vout) (paren (* .vin .l))))"
    );
    assert_eq!(
        fragment(".c == sum(e in ends(.bus): e.capacitance)\n    + .trace"),
        "(== .c (+ (sum e (call ends .bus) e.capacitance) .trace))"
    );
    assert_eq!(fragment(".x &= 1V\n    ..2V"), "(&= .x (.. 1V 2V))");
    assert_eq!(fragment(".x &= 3.3V\n    +/- 5%"), "(&= .x (+/- 3.3V 5%))");
    assert_eq!(
        fragment(".ok == .a\n    and .b\n    or .c"),
        "(== .ok (or (and .a .b) .c))"
    );
    assert_eq!(fragment(".ok == .a\n    in .s"), "(== .ok (in .a .s))");
    assert_eq!(fragment(".ok == .a\n    == .b"), "(== .ok (== .a .b))");
    assert_eq!(fragment(".x\n    <= .y"), "(<= .x .y)");
    assert_eq!(fragment(".x\n    &= 1V"), "(&= .x 1V)");
    assert_eq!(
        token_line(".supply.pos\n    ~> .r1\n    ~> .led"),
        ". supply . pos ~> . r1 ~> . led"
    );
    assert_eq!(token_line(".a\n    ~ .b"), ". a ~ . b");
}

#[test]
fn a_line_that_begins_with_minus_starts_a_statement() {
    assert_eq!(
        fragment(".a == .b\n-.sw.current <= .max_output_current"),
        "(== .a .b)\n(<= (neg .sw.current) .max_output_current)"
    );
    assert_eq!(
        fragment(".t &= 25degC\n-40degC <= .t"),
        "(&= .t 25degC)\n(<= -40degC .t)"
    );
}

#[test]
fn a_line_that_begins_with_else_continues() {
    assert_eq!(
        fragment(".max_rise_time == if .f <= 100kHz then 1000ns\n    else if .f <= 400kHz then 300ns\n    else 120ns"),
        "(== .max_rise_time (if (<= .f 100kHz) 1000ns (if (<= .f 400kHz) 300ns 120ns)))"
    );
    assert_eq!(
        fragment(".current ?= .recommended\n    else 10uA..1mA"),
        "(?= .current (else .recommended (.. 10uA 1mA)))"
    );
    // `} else {` across lines is one statement.
    assert_eq!(token_line("if c {\n}\nelse {\n}"), "if c { NL } else { NL }");
}

#[test]
fn a_line_that_begins_with_then_or_from_continues() {
    assert_eq!(
        fragment(".x == if .c\n    then 1V\n    else 2V"),
        "(== .x (if .c 1V 2V))"
    );
    assert_eq!(
        token_line("order (.mpn, .resistance)\n    from \"resistor\""),
        "order ( . mpn , . resistance ) from \"resistor\""
    );
}

#[test]
fn a_line_that_ends_at_dot_dot_leaves_the_range_open() {
    assert_eq!(
        fragment(".x &= 1V..\n.y &= 2V"),
        "(&= .x (.. 1V _))\n(&= .y 2V)"
    );
}

#[test]
fn an_operator_at_the_end_of_a_line_does_not_continue() {
    // Only the next line's first token decides (page 02): `+` at the end of a line leaves the
    // statement without its right side.
    let errs = errors(".a == .b +\n    .c");
    assert!(
        errs.iter().any(|e| e.starts_with("expected an expression")),
        "{errs:?}"
    );
}

#[test]
fn a_comment_between_continued_lines_is_nothing() {
    assert_eq!(
        fragment(".x == .a // first\n    // more\n    + .b"),
        "(== .x (+ .a .b))"
    );
}

#[test]
fn a_member_on_the_next_line_is_a_new_statement() {
    // `.b` begins with a dot, which is not an operator.
    assert_eq!(
        fragment(".a &= 1V\n.b.c &= 2V"),
        "(&= .a 1V)\n(&= .b.c 2V)"
    );
}
