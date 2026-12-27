//! Optional values and defaults (page 04, 4.4.3 and 4.5; WP7).
//!
//! Open questions answered by the recommendation (awaiting the owner):
//! - 6: an optional value read into an optional target (`.output_esr ?= .output_cap[0].esr_here`)
//!   is not a bare read.
//! - 7: the bare-read error applies only to members declared `optional`; a question's answer
//!   (`board(Environment).life`) is read bare, and `else` and `given` take it.
//!
//! Beyond the table (awaiting the owner's review): an `optional` member is also handled in
//! the `else` arm of `if not given(.x)`, in the `then` of an expression `if given(.x) then`,
//! and in an aggregate whose filter is `given(...)`; two defaults that give the same value, or
//! sit in arms of one `if` that exclude each other, are not two.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "04-two-defaults",
    "04-optional-not-value",
    "04-optional-read-bare",
    "04-not-optional",
];

/// The diagnostics of this file's rules: their messages and rules.
fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(src);
    let all = mine(&checked);
    assert_eq!(all.len(), 1, "{}", checked.render());
    all.into_iter().next().expect("one")
}

/// No diagnostic at all.
fn clean(src: &str) {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

const RAIL: &str = "interface Rail {\n    .voltage: Voltage\n    .pos: Pin\n    .neg: Pin\n}\n";

// ---------------------------------------------------------------------------------------------
// Two defaults (4.4.3)
// ---------------------------------------------------------------------------------------------

#[test]
fn two_defaults() {
    // The defaults are at lines 5 and 10, as the table's message says.
    let src = format!(
        "module M {{\n    .supply: Rail\n    .a: Pin\n    .b: Pin\n    .supply.voltage ?= 3.3V\n    .a ~ .supply.pos\n\n    .b ~ .supply.neg\n\n    .supply.voltage ?= 5V\n}}\n{RAIL}"
    );
    assert_eq!(
        one(&src),
        (
            ".supply.voltage has two defaults, at line 5 and line 10; keep one, and state the other with &=".into(),
            "04-two-defaults"
        )
    );
}

#[test]
fn a_default_in_a_declarations_block_is_on_the_same_member() {
    let src = format!(
        "{RAIL}module M {{\n    .supply: Rail {{ .voltage ?= 3.3V }}\n    .supply.voltage ?= 5V\n}}\n"
    );
    assert_eq!(
        one(&src).0,
        ".supply.voltage has two defaults, at line 7 and line 8; keep one, and state the other with &="
    );
}

#[test]
fn a_default_inside_an_if_and_one_outside_are_two() {
    let src = format!(
        "{RAIL}module M {{\n    .supply: Rail\n    .on: Bool\n    if .on {{\n        .supply.voltage ?= 3.3V\n    }}\n    .supply.voltage ?= 5V\n}}\n"
    );
    assert_eq!(one(&src).1, "04-two-defaults");
}

#[test]
fn defaults_in_arms_that_exclude_each_other_are_one() {
    clean(&format!(
        "{RAIL}module M {{\n    .supply: Rail\n    .on: Bool\n    if .on {{\n        .supply.voltage ?= 3.3V\n    }} else {{\n        .supply.voltage ?= 5V\n    }}\n}}\n"
    ));
}

#[test]
fn a_default_in_a_for_is_on_each_member_of_the_set() {
    // Review 2, finding 11: the group's block and the `for` both default `.c[i].resistance`.
    let src = "part Res {\n    .resistance: Resistance\n}\nmodule M {\n    .c: 2 x Res { .resistance ?= 1kohm }\n    for x in .c { x.resistance ?= 2kohm }\n}\n";
    assert_eq!(
        one(src),
        (
            ".c.resistance has two defaults, at line 5 and line 6; keep one, and state the other with &=".into(),
            "04-two-defaults"
        )
    );
    // Over a set of members, each is defaulted.
    let set = "part Res {\n    .resistance: Resistance\n}\nmodule M {\n    .r1: Res\n    .r2: Res\n    .r2.resistance ?= 1kohm\n    for x in {.r1, .r2} { x.resistance ?= 2kohm }\n}\n";
    assert_eq!(
        one(set).0,
        ".r2.resistance has two defaults, at line 7 and line 8; keep one, and state the other with &="
    );
    // One default in a `for` is one per member.
    clean("part Res {\n    .resistance: Resistance\n}\nmodule M {\n    .c: 2 x Res\n    for x in .c { x.resistance ?= 2kohm }\n}\n");
}

#[test]
fn two_defaults_of_one_value_are_one() {
    clean(&format!(
        "{RAIL}module M {{\n    .supply: Rail\n    .supply.voltage ?= 5V\n    .supply.voltage ?= 5V\n}}\n"
    ));
}

#[test]
fn defaults_on_two_members_are_two_defaults() {
    clean(&format!(
        "{RAIL}module M {{\n    .a: Rail\n    .b: Rail\n    .a.voltage ?= 3.3V\n    .b.voltage ?= 5V\n}}\n"
    ));
}

// ---------------------------------------------------------------------------------------------
// Where `optional` goes (4.5.2)
// ---------------------------------------------------------------------------------------------

#[test]
fn optional_on_a_pin_or_a_part() {
    assert_eq!(
        one("part Ldo {\n    .en: Pin optional\n}\n"),
        (
            "only a value may be optional; a pin that may float says so in its pin table".into(),
            "04-optional-not-value"
        )
    );
}

#[test]
fn optional_on_a_part_member() {
    let src = "part R {\n    .a: Pin\n}\nmodule M {\n    .r: R optional\n}\n";
    assert_eq!(
        one(src),
        (
            "only a value, or a generic's part member, may be optional".into(),
            "04-optional-not-value"
        )
    );
}

/// A generic's part member may be `optional` (06 4.3.1): a provider may have no such part.
#[test]
fn a_generics_part_member_may_be_optional() {
    let checked = fragment(
        "generic D {\n    .a: Pin passive\n}\npart D1 provides D {\n    pins {\n        .a passive \"A\" \"1\"\n    }\n}\ngeneric Ic {\n    .catch: D optional\n}\n",
    );
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn a_pin_of_a_generic_or_an_interface_may_be_optional() {
    let checked = fragment(
        "generic Ic {\n    .en: Pin input optional\n}\ninterface Port {\n    .sig: Pin\n    .cs: Pin optional\n}\n",
    );
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}

#[test]
fn a_value_may_be_optional() {
    clean("part C {\n    .esr: Resistance optional\n    .esr_t: Resistance over Temperature optional\n}\n");
}

// ---------------------------------------------------------------------------------------------
// An optional member read bare (4.5.2)
// ---------------------------------------------------------------------------------------------

const COIL: &str = "part Coil {\n    .dcr: Resistance\n    .max_dcr: Resistance optional\n    .on: Bool\n";

fn coil(body: &str) -> String {
    format!("{COIL}{body}}}\n")
}

#[test]
fn an_optional_member_read_bare() {
    assert_eq!(
        one(&coil("    .dcr <= .max_dcr\n")),
        (
            "this reads .max_dcr, which is optional: say what happens when it is not given (`if given(.max_dcr) { ... }`, `.max_dcr else ...`, or a check)".into(),
            "04-optional-read-bare"
        )
    );
}

#[test]
fn an_optional_member_read_bare_on_the_right_of_a_narrowing() {
    assert_eq!(
        one(&coil("    .dcr &= 0ohm .. .max_dcr\n")).1,
        "04-optional-read-bare"
    );
}

#[test]
fn a_read_from_outside_names_the_path() {
    let src = format!("{}module M {{\n    .l: Coil\n    .l.dcr <= .l.max_dcr\n}}\n", coil(""));
    assert_eq!(
        one(&src).0,
        "this reads .l.max_dcr, which is optional: say what happens when it is not given (`if given(.l.max_dcr) { ... }`, `.l.max_dcr else ...`, or a check)"
    );
}

#[test]
fn a_read_through_an_optional_member_names_it() {
    let src = "enum Class {\n    .t: Temperature\n    A { .t &= 85degC }\n}\npart C {\n    .class: Class optional\n    .t: Temperature\n    .t <= .class.t\n}\n";
    assert_eq!(
        one(src).0,
        "this reads .class, which is optional: say what happens when it is not given (`if given(.class) { ... }`, `.class else ...`, or a check)"
    );
}

#[test]
fn if_given_else_and_a_check_handle_an_optional_member() {
    clean(&coil(
        "    if given(.max_dcr) {\n        .dcr <= .max_dcr\n    }\n    .dcr <= (.max_dcr else 50mohm)\n    if .on and given(.max_dcr) {\n        .dcr <= .max_dcr\n    }\n",
    ));
}

#[test]
fn an_optional_member_read_bare_in_an_if_s_condition() {
    // Review 2, finding 19: the condition decides which relations hold.
    assert_eq!(
        one(&coil("    if .max_dcr > 1ohm {\n        .dcr <= 2ohm\n    }\n")).1,
        "04-optional-read-bare"
    );
    // `given` first, then the read.
    clean(&coil(
        "    if given(.max_dcr) and .max_dcr > 1ohm {\n        .dcr <= 2ohm\n    }\n    if given(.max_dcr) {\n        if .max_dcr > 1ohm {\n            .dcr <= 2ohm\n        }\n    }\n",
    ));
}

#[test]
fn the_else_arm_of_not_given_handles_it() {
    clean(&coil(
        "    if not given(.max_dcr) {\n        .dcr <= 1ohm\n    } else {\n        .dcr <= .max_dcr\n    }\n",
    ));
}

#[test]
fn an_if_expression_on_given_handles_it() {
    clean(&coil(
        "    .dcr <= (if given(.max_dcr) then .max_dcr else 50mohm)\n",
    ));
}

#[test]
fn a_guard_outside_a_declaration_handles_a_read_inside_its_block() {
    // Review finding 2: the guard is keyed from the definition, not from its block.
    clean(
        "part R {\n    .a: Pin\n    .max_voltage: Voltage\n}\nmodule M {\n    .x: Voltage optional\n    if given(.x) {\n        .r: R {\n            .max_voltage &= x\n        }\n    }\n}\n",
    );
    let unguarded = "part R {\n    .a: Pin\n    .max_voltage: Voltage\n}\nmodule M {\n    .x: Voltage optional\n    .y: Voltage optional\n    if given(.y) {\n        .r: R {\n            .max_voltage &= x\n        }\n    }\n}\n";
    assert_eq!(one(unguarded).1, "04-optional-read-bare");
}

#[test]
fn a_guard_on_another_member_does_not_handle_it() {
    let src = "part P {\n    .a: Resistance optional\n    .b: Resistance optional\n    .r: Resistance\n    if given(.a) {\n        .r <= .b\n    }\n}\n";
    assert_eq!(
        one(src).0,
        "this reads .b, which is optional: say what happens when it is not given (`if given(.b) { ... }`, `.b else ...`, or a check)"
    );
}

#[test]
fn an_optional_value_into_an_optional_target_is_not_a_bare_read() {
    // Open question 6: the target is then not given.
    clean(
        "part C {\n    .esr: Resistance optional\n    .esr_copy: Resistance optional\n    .esr_copy ?= .esr\n    .esr_copy == .esr * 2\n}\n",
    );
}

#[test]
fn stating_an_optional_member_is_not_reading_it() {
    clean(&coil(
        "    .max_dcr &= 0ohm..1ohm\n    .max_dcr ?= 100mohm\n",
    ));
}

#[test]
fn a_bound_reads_an_optional_member_on_either_side() {
    assert_eq!(
        one(&coil("    .max_dcr >= .dcr\n")).1,
        "04-optional-read-bare"
    );
}

// ---------------------------------------------------------------------------------------------
// `given` and `else` on a member that is not optional
// ---------------------------------------------------------------------------------------------

#[test]
fn given_or_else_on_a_member_that_is_not_optional() {
    assert_eq!(
        one(&coil("    if given(.dcr) {\n        .dcr <= 1ohm\n    }\n")),
        (
            ".dcr is not optional, so it is always given once stated; declare it `optional` if a datasheet may leave it out".into(),
            "04-not-optional"
        )
    );
}

#[test]
fn else_on_a_member_that_is_not_optional() {
    assert_eq!(
        one(&coil("    .max_dcr ?= .dcr else 1ohm\n")).0,
        ".dcr is not optional, so it is always given once stated; declare it `optional` if a datasheet may leave it out"
    );
}

#[test]
fn else_on_a_member_of_an_optional_member_is_allowed() {
    let src = "enum Class {\n    .t: Temperature\n    A { .t &= 85degC }\n}\npart C {\n    .class: Class optional\n    .t: Temperature\n    .t <= (.class.t else 70degC)\n}\n";
    clean(src);
}

// ---------------------------------------------------------------------------------------------
// The proof
// ---------------------------------------------------------------------------------------------

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}
