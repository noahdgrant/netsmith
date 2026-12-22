//! The naming case (page 02, 7.2) over every declared name the parser does not already hold
//! to it, and a function named like a built-in (11 4.5.1) (WP1).
//!
//! The messages for a type, variant, function, parameter, bound, check and case name are not
//! in a table: they follow the parser's for a member and await the owner's review.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &["02-name-case", "11-builtin-name"];

fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn messages(src: &str) -> Vec<String> {
    mine(&fragment(src)).into_iter().map(|(m, _)| m).collect()
}

#[test]
fn a_function_named_like_a_built_in() {
    let checked = fragment("fn max(a: Number, b: Number): Number = a\n");
    assert_eq!(
        mine(&checked),
        [(
            "`max` is a built-in function".to_string(),
            "11-builtin-name"
        )]
    );
}

#[test]
fn a_function_named_like_a_question() {
    assert_eq!(
        messages("fn parts_on(a: Number): Number = a\n"),
        ["`parts_on` is a built-in function"]
    );
}

#[test]
fn a_type_name_is_upper_camel_case() {
    assert_eq!(
        messages("module buck_ic {}\ninterface Rail_Pair {}\n"),
        [
            "a type name is UpperCamelCase: `BuckIc`",
            "a type name is UpperCamelCase: `RailPair`",
        ]
    );
}

#[test]
fn an_enum_and_its_variants_are_upper_camel_case() {
    assert_eq!(
        messages("enum color {\n    red\n    Green\n}\n"),
        [
            "a type name is UpperCamelCase: `Color`",
            "a variant name is UpperCamelCase: `Red`",
        ]
    );
}

#[test]
fn a_type_parameter_is_upper_camel_case() {
    assert_eq!(
        messages("module Buck<ic: Bool> {}\n"),
        ["a type name is UpperCamelCase: `Ic`"]
    );
}

#[test]
fn a_function_and_its_parameters_are_lower_snake_case() {
    assert_eq!(
        messages("fn ParallelR(A: Number, bValue: Number): Number = A\n"),
        [
            "a function name is lower_snake_case: `parallel_r`",
            "a parameter name is lower_snake_case: `a`",
            "a parameter name is lower_snake_case: `b_value`",
        ]
    );
}

#[test]
fn bound_check_and_case_names_are_lower_snake_case() {
    let src = "board B {\n    .c: 2 x Bool\n    check NoDcr: all(capX in .c: capX) else warning \"x\"\n    for eachOne in .c {\n        check ok: eachOne else note \"y\"\n    }\n    case Backup {\n    }\n}\n";
    assert_eq!(
        messages(src),
        [
            "a check name is lower_snake_case: `no_dcr`",
            "a bound name is lower_snake_case: `cap_x`",
            "a bound name is lower_snake_case: `each_one`",
            "a case name is lower_snake_case: `backup`",
        ]
    );
}

#[test]
fn names_in_the_right_case_are_quiet() {
    let src = "enum Dielectric {\n    C0G\n    X5R\n}\nmodule I2cPullups<Ic: Bool> {}\nfn parallel(a: Number, b_2: Number): Number = a\n";
    assert!(messages(src).is_empty());
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn a_pin_row_and_a_pool_are_in_their_case() {
    // Review 2, finding 8: a row declares its pin (07 4.1.1), and a pool is UpperCamelCase
    // (07b 2). A pool is named once, at its first row.
    assert_eq!(
        messages(
            "part Q {\n    pins {\n        .PinA bidirectional \"A\" \"1\" in my_pool\n        .pin_b bidirectional \"B\" \"2\" in my_pool\n    }\n    offer .g: Pin input on my_pool\n}\n"
        ),
        [
            "a member name is lower_snake_case: `.pin_a`",
            "a pool name is UpperCamelCase: `MyPool`",
        ]
    );
    assert_eq!(
        messages(
            "interface Rail {\n    .pos: Pin power\n}\npart Q {\n    .vdd: Rail\n    pins {\n        .vdd.pos power \"V\" \"1\" in App\n    }\n    offer .g: Pin input on App\n}\n"
        ),
        Vec::<String>::new()
    );
}
