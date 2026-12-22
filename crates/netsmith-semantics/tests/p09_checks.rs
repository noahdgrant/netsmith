//! Checks, messages and labels (page 09; 12 4.1.5; WP10): a check's condition, its typed
//! message, unique check names, and `accept`.
//!
//! Open question answered by the recommendation (awaiting the owner):
//! - 21: `accept` through a generic-typed member names a check of the generic (or of a
//!   generic it provides) only.
//!
//! Beyond the table (awaiting the owner's review): the messages for `accept` outside a board
//! or a module, for an `accept` path with no instance, for an instance that has no checks
//! (`` `.p` is a Pin, which has no checks to accept ``), and the tail of "has no check named"
//! when no name is near (`it has `a`, `b``, `it has no named check`). A brace's path is
//! quoted as written (`` `.supply.volatge` is not a member; did you mean `.supply.voltage`? ``).
//! A provider's check named as one of its generic's names the generic (`` the part already
//! has a check named `margin`, from G (line 3) ``), and two generics it provides with one
//! check name name both (`` the part has two checks named `margin`, from G (line 3) and from
//! H (line 7); an instance has one check of a name ``).

use netsmith_semantics::diag::Severity;
use netsmith_semantics::ir::{Stmt, TemplatePiece, Ty};
use netsmith_semantics::{Checked, Program};

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "09-condition",
    "09-duplicate-name",
    "09-no-such-check",
    "09-accept-error",
    "09-accept-place",
    "09-accept-target",
    "09-brace-not-a-member",
];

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

fn quiet(src: &str) -> Checked {
    let checked = fragment(src);
    assert!(mine(&checked).is_empty(), "{}", checked.render());
    checked
}

fn def<'p>(p: &'p Program, name: &str) -> &'p netsmith_semantics::ir::Def {
    p.defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

const BUCK: &str = "part Buck {\n    .max_dcr: Resistance optional\n    .margin: Voltage\n    check no_dcr_limit: given(.max_dcr)\n        else note \"{self}: the datasheet gives no DC resistance limit for the inductor; check it by hand\"\n    check solder_temp: .margin >= 1V\n        else error \"{self} needs a margin\"\n}\n";

// ---------------------------------------------------------------------------------------------
// Lowering
// ---------------------------------------------------------------------------------------------

#[test]
fn a_check_is_placed_as_a_stmt_with_its_decl() {
    let checked = quiet(
        "part P {\n    .a: Voltage\n    .b: Voltage\n    check margin: .a <= .b\n        else warning \"{self}: {.a} is above {.b}\"\n}\n",
    );
    let p = def(&checked.program, "P");
    assert!(matches!(p.body.as_slice(), [.., Stmt::Check(0)]));
    let c = &p.checks[0];
    assert_eq!(c.name.as_deref(), Some("margin"));
    assert_eq!(c.severity, Severity::Warning);
    assert_eq!(c.cond.ty, Ty::Bool);
    let kinds: Vec<&str> = c
        .message
        .pieces
        .iter()
        .map(|p| match p {
            TemplatePiece::Text(_) => "text",
            TemplatePiece::Expr(_) => "expr",
            TemplatePiece::SelfRef => "self",
        })
        .collect();
    assert_eq!(kinds, ["self", "text", "expr", "text", "expr"]);
}

#[test]
fn checks_in_an_if_and_a_for_go_through_def_checks() {
    let checked = quiet(
        "part Q {\n    .v: Voltage\n}\npart P {\n    .a: Voltage\n    .q: 2 x Q\n    if .a > 1V {\n        check .a <= 5V else error \"too high\"\n    }\n    for q in .q {\n        check q.v <= .a else warning \"{q.v} above {.a}\"\n    }\n}\n",
    );
    let p = def(&checked.program, "P");
    assert_eq!(p.checks.len(), 2);
    let Some(Stmt::If { then, .. }) = p.body.iter().find(|s| matches!(s, Stmt::If { .. })) else {
        panic!("no if: {:?}", p.body);
    };
    assert!(matches!(then.as_slice(), [Stmt::Check(0)]));
    let Some(Stmt::For { body, .. }) = p.body.iter().find(|s| matches!(s, Stmt::For { .. }))
    else {
        panic!("no for: {:?}", p.body);
    };
    assert!(matches!(body.as_slice(), [Stmt::Check(1)]));
}

#[test]
fn text_inside_braces_is_an_expression() {
    quiet(
        "part P {\n    .q: Text optional\n    check given(.q) else note \"{self} is {.q else \"not stated\"}\"\n}\n",
    );
}

#[test]
fn a_check_on_an_optional_bool_is_allowed() {
    quiet("part P {\n    .a: Bool optional\n    check .a else note \"no\"\n}\n");
}

// ---------------------------------------------------------------------------------------------
// The rules table of page 09
// ---------------------------------------------------------------------------------------------

#[test]
fn a_condition_that_is_not_a_bool() {
    assert_eq!(
        one("part P {\n    .voltage: Voltage\n    check .voltage else error \"...\"\n}\n"),
        (
            "a check's condition is true or false; .voltage is a Voltage".to_string(),
            "09-condition"
        )
    );
}

#[test]
fn a_name_in_braces_that_is_not_a_member() {
    assert_eq!(
        one(
            "part P {\n    .voltage: Voltage\n    check .voltage <= 5V else error \"{.volatge}\"\n}\n"
        ),
        (
            "`.volatge` is not a member; did you mean `.voltage`?".to_string(),
            "09-brace-not-a-member"
        )
    );
}

#[test]
fn a_name_in_braces_down_a_path_is_quoted_as_written() {
    assert_eq!(
        one(
            "interface Rail {\n    .voltage: Voltage\n}\npart P {\n    .supply: Rail\n    check .supply.voltage <= 5V else error \"{.supply.volatge * 2}\"\n}\n"
        ),
        (
            "`.supply.volatge` is not a member; did you mean `.supply.voltage`?".to_string(),
            "09-brace-not-a-member"
        )
    );
}

#[test]
fn two_checks_with_one_name() {
    // The first `margin` is on line 12, as in the table.
    let src = format!(
        "part P {{\n    .a: Voltage\n{}    check margin: .a <= 5V else warning \"a\"\n    check margin: .a >= 1V else warning \"b\"\n}}\n",
        "    .a <= 10V\n".repeat(9)
    );
    assert_eq!(
        one(&src),
        (
            "the part already has a check named `margin` (line 12)".to_string(),
            "09-duplicate-name"
        )
    );
}

#[test]
fn a_check_named_as_one_of_the_generic_the_part_provides() {
    // Review 2, finding 17: an instance of P has both checks, so `accept .p.margin` names two.
    let src = "generic G {\n    .f: Frequency\n    check margin: .f <= 1Hz else warning \"x\"\n}\npart P provides G {\n    .a: Pin passive\n    check margin: .f <= 2Hz else warning \"y\"\n}\n";
    assert_eq!(
        one(src),
        (
            "the part already has a check named `margin`, from G (line 3)".to_string(),
            "09-duplicate-name"
        )
    );
}

/// Two checks with one name from two generics a part provides are an error on the part (the
/// owner, 2026-12-22; the message awaits review).
#[test]
fn two_generics_with_a_check_of_one_name() {
    let src = "generic G {\n    .f: Frequency\n    check margin: .f <= 1Hz else warning \"x\"\n}\ngeneric H {\n    .g: Frequency\n    check margin: .g <= 1Hz else warning \"y\"\n}\npart P provides G, H {\n    .a: Pin passive\n}\n";
    let checked = fragment(src);
    assert_eq!(
        one(src),
        (
            "the part has two checks named `margin`, from G (line 3) and from H (line 7); an instance has one check of a name"
                .to_string(),
            "09-duplicate-name"
        )
    );
    let d = checked.diagnostics.iter().find(|d| d.rule == "09-duplicate-name").expect("one");
    assert_eq!(netsmith_semantics::diag::line_of(&checked.sources, d.at), 9);
}

#[test]
fn accepting_a_check_that_does_not_exist() {
    let src = format!("{BUCK}board Sensor {{\n    .reg: Buck\n    accept .reg.no_dcr \"x\"\n}}\n");
    assert_eq!(
        one(&src),
        (
            "`.reg` (Buck) has no check named `no_dcr`; it has `no_dcr_limit`".to_string(),
            "09-no-such-check"
        )
    );
}

#[test]
fn accepting_an_error() {
    let src = format!("{BUCK}board Alarm {{\n    .reg: Buck\n    accept .reg.solder_temp \"x\"\n}}\n");
    assert_eq!(
        one(&src),
        (
            "`solder_temp` is an error, which cannot be accepted; change the design".to_string(),
            "09-accept-error"
        )
    );
}

#[test]
fn accepting_a_note_is_quiet_and_lowered() {
    let src = format!(
        "{BUCK}board Sensor {{\n    .reg: Buck\n    accept .reg.no_dcr_limit \"checked by hand against the 30 mohm in the app note\"\n}}\n"
    );
    let checked = quiet(&src);
    let b = def(&checked.program, "Sensor");
    let Some(Stmt::Accept(a)) = b.body.iter().find(|s| matches!(s, Stmt::Accept(_))) else {
        panic!("no accept: {:?}", b.body);
    };
    assert_eq!(a.check, "no_dcr_limit");
    assert_eq!(
        a.reason,
        "checked by hand against the 30 mohm in the app note"
    );
}

#[test]
fn accepting_a_check_of_the_generic_a_part_provides() {
    let src = "generic Reg {\n    .a: Voltage\n    check low: .a <= 5V else warning \"high\"\n}\npart Ldo provides Reg {\n}\nmodule M {\n    .r: Ldo\n    .g: Reg\n    accept .r.low \"fine\"\n    accept .g.low \"fine\"\n}\n";
    quiet(src);
}

#[test]
fn accepting_in_a_part_is_refused() {
    let src = format!("{BUCK}part Other {{\n    .reg: Buck\n    accept .reg.no_dcr_limit \"x\"\n}}\n");
    let (m, rule) = one(&src);
    assert_eq!(rule, "09-accept-place");
    assert!(m.starts_with("accept is a statement of a board or a module"), "{m}");
}

#[test]
fn accepting_a_check_of_a_pin_is_refused() {
    let (m, rule) = one("module M {\n    .p: Pin\n    accept .p.x \"r\"\n}\n");
    assert_eq!(rule, "09-accept-target");
    assert_eq!(m, "`.p` is a Pin, which has no checks to accept");
}

// ---------------------------------------------------------------------------------------------
// The label row of page 12
// ---------------------------------------------------------------------------------------------

#[test]
fn a_brace_in_a_label_that_is_not_a_member() {
    assert_eq!(
        one("part C {\n    .capacitance: Capacitance\n    .label ?= \"{.capacitence}\"\n}\n"),
        (
            "`.capacitence` is not a member; did you mean `.capacitance`?".to_string(),
            "09-brace-not-a-member"
        )
    );
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}
