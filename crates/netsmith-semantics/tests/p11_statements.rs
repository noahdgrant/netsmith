//! Statement conditionals (page 11, 4.3.3 to 4.3.6; WP7): lowering a statement `if` and
//! `match`, a statement `match`'s coverage, and conditions known before the solve.
//!
//! Open questions answered by the recommendation (awaiting the owner):
//! - 8: an `if` or a `match` inside a `for` is lowered as anywhere else.
//! - 18: a condition on a join or a declaration may not read a DC operand, an order column, a
//!   pin's `.current`, the left side of an `==`, a member through a generic-typed member, or
//!   `voltage`, `up_at`, `time_at` or `connected`. `given(...)` of such a member counts as a
//!   read of it. A member typed by a type parameter is not generic-typed, and a pin that is a
//!   DC operand is not the solver's (a reading taken with std's step 6).
//!
//! Beyond the table (awaiting the owner's review): the message for a declaration's condition
//! (`a declaration's condition must be known before the solve; ...`), and for a statement
//! `match` that misses several variants (`write `Enable::{A, B} => {}` if they state
//! nothing`).

use netsmith_semantics::ir::{Stmt, Ty};
use netsmith_semantics::{Checked, Program};

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "11-statement-match-cover",
    "11-solver-condition",
    "11-if-condition",
    "11-match-scrutinee",
];

fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule) || d.rule.starts_with("11-match"))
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

fn body<'p>(p: &'p Program, name: &str) -> &'p [Stmt] {
    &p.defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .body
}

const ENABLE: &str = "enum Enable {\n    Tied\n    External\n    Pulled\n}\n";

// ---------------------------------------------------------------------------------------------
// Lowering
// ---------------------------------------------------------------------------------------------

#[test]
fn an_if_with_else_if_lowers_to_nested_ifs() {
    let checked = quiet(
        "part P {\n    .a: Pin\n    .b: Pin\n    .c: Pin\n    .x: Voltage\n    if .x > 1V {\n        .a ~ .b\n    } else if .x > 0.5V {\n        .a ~ .c\n    } else {\n        .x <= 2V\n    }\n}\n",
    );
    let p = &checked.program;
    let [.., Stmt::If {
        cond,
        then,
        otherwise,
        ..
    }] = body(p, "P")
    else {
        panic!("no if: {:?}", body(p, "P"));
    };
    assert_eq!(cond.ty, Ty::Bool);
    assert!(matches!(then.as_slice(), [Stmt::Join(_)]));
    let [Stmt::If {
        then: then2,
        otherwise: else2,
        ..
    }] = otherwise.as_slice()
    else {
        panic!("no else if: {otherwise:?}");
    };
    assert!(matches!(then2.as_slice(), [Stmt::Join(_)]));
    assert!(matches!(else2.as_slice(), [Stmt::Relation(_)]));
}

#[test]
fn a_member_declared_in_an_arm_has_that_arms_branch() {
    let checked = quiet(&format!(
        "{ENABLE}part P {{\n    .en: Pin\n    .enable: Enable\n    match .enable {{\n        Enable::Tied => {{}}\n        Enable::External => {{\n            .control: Pin\n            .en ~ .control\n        }}\n        Enable::Pulled => {{}}\n    }}\n}}\n"
    ));
    let p = &checked.program;
    let d = p.defs.iter().find(|d| d.name == "P").expect("P");
    let [.., Stmt::Match { arms, branch, .. }] = d.body.as_slice() else {
        panic!("no match");
    };
    assert_eq!(arms.len(), 3);
    assert_eq!(arms[1].0.len(), 1);
    let control = d.member(d.member_named("control").expect("control"));
    assert_eq!(control.arms.len(), 1);
    assert_eq!(control.arms[0].branch, *branch);
    assert_eq!(control.arms[0].arm, 1);
}

#[test]
fn the_condition_of_an_if_is_a_bool() {
    assert_eq!(
        one("part P {\n    .x: Voltage\n    if .x {\n        .x <= 1V\n    }\n}\n"),
        (
            "the condition of an if is a Bool, and this is a Voltage".into(),
            "11-if-condition"
        )
    );
}

// ---------------------------------------------------------------------------------------------
// A statement `match` covers every variant (4.3.4)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_statement_match_that_misses_a_variant() {
    let src = "enum Enable {\n    Tied\n    External\n}\npart P {\n    .en: Pin\n    .vin: Pin\n    .enable: Enable\n    match .enable {\n        Enable::Tied => { .en ~ .vin }\n    }\n}\n";
    assert_eq!(
        one(src),
        (
            "the match does not cover Enable::External; write `Enable::External => {}` if it states nothing".into(),
            "11-statement-match-cover"
        )
    );
}

#[test]
fn a_statement_match_that_misses_several_variants() {
    let src = format!(
        "{ENABLE}part P {{\n    .en: Pin\n    .vin: Pin\n    .enable: Enable\n    match .enable {{\n        Enable::Tied => {{ .en ~ .vin }}\n    }}\n}}\n"
    );
    assert_eq!(
        one(&src).0,
        "the match does not cover Enable::External, Enable::Pulled; write `Enable::{External, Pulled} => {}` if they state nothing"
    );
}

#[test]
fn a_match_that_covers_every_variant_with_an_empty_arm() {
    quiet(&format!(
        "{ENABLE}part P {{\n    .en: Pin\n    .vin: Pin\n    .enable: Enable\n    match .enable {{\n        Enable::Tied => {{ .en ~ .vin }}\n        Enable::{{External, Pulled}} => {{}}\n    }}\n}}\n"
    ));
}

#[test]
fn a_variant_covered_twice() {
    let src = format!(
        "{ENABLE}part P {{\n    .enable: Enable\n    match .enable {{\n        Enable::{{Tied, External}} => {{}}\n        Enable::{{External, Pulled}} => {{}}\n    }}\n}}\n"
    );
    assert_eq!(one(&src).1, "11-match-twice");
}

#[test]
fn a_match_on_what_is_not_a_variant() {
    let src = "part P {\n    .x: Voltage\n    match .x {\n    }\n}\n";
    assert_eq!(
        one(src),
        (
            "a match chooses by a variant, and this is a Voltage".into(),
            "11-match-scrutinee"
        )
    );
}

// ---------------------------------------------------------------------------------------------
// A condition the solver decides (4.3.6, open question 18)
// ---------------------------------------------------------------------------------------------

const LED: &str = "part Led {\n    .a: Pin passive\n    .k: Pin passive\n    .current: Current\n    .current == .a.current\n}\n";

#[test]
fn a_circuit_condition_the_solver_decides() {
    let src = format!(
        "{LED}module M {{\n    .led: Led\n    .r: Pin\n    .gnd: Pin\n    if .led.current > 1mA {{ .r ~ .gnd }}\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "a join's condition must be known before the solve; `.led.current` is the solver's"
                .into(),
            "11-solver-condition"
        )
    );
}

#[test]
fn a_declarations_condition_the_solver_decides() {
    let src = format!(
        "{LED}module M {{\n    .led: Led\n    if .led.current > 1mA {{\n        .extra: Pin\n    }}\n}}\n"
    );
    assert_eq!(
        one(&src).0,
        "a declaration's condition must be known before the solve; `.led.current` is the solver's"
    );
}

#[test]
fn a_pins_current_is_the_solvers() {
    let src = format!(
        "{LED}module M {{\n    .led: Led\n    .r: Pin\n    .gnd: Pin\n    if .led.k.current > 1mA {{ .r ~ .gnd }}\n}}\n"
    );
    assert_eq!(
        one(&src).0,
        "a join's condition must be known before the solve; `.led.k.current` is the solver's"
    );
}

const RES: &str = "part Res {\n    .a: Pin passive\n    .b: Pin passive\n    .resistance: Resistance\n    dc resistor(from: .a, to: .b, resistance: .resistance)\n}\n";

#[test]
fn a_dc_operand_is_the_solvers() {
    let src = format!(
        "{RES}module M {{\n    .r: Res\n    .x: Pin\n    .y: Pin\n    if .r.resistance > 1kohm {{ .x ~ .y }}\n}}\n"
    );
    assert_eq!(
        one(&src).0,
        "a join's condition must be known before the solve; `.r.resistance` is the solver's"
    );
}

#[test]
fn an_order_column_is_the_solvers() {
    let src = "part Cap {\n    .a: Pin passive\n    .capacitance: Capacitance\n    order (.mpn, .capacitance) {\n        \"C1\" 100nF source \"datasheet\" lcsc \"C14663\" basic\n    }\n}\nmodule M {\n    .c: Cap\n    .x: Pin\n    .y: Pin\n    if .c.capacitance > 10nF { .x ~ .y }\n}\n";
    assert_eq!(
        one(src).0,
        "a join's condition must be known before the solve; `.c.capacitance` is the solver's"
    );
}

#[test]
fn an_inherited_dc_operand_is_the_solvers() {
    // Review finding 3: `.p.resistance` is the provider's member, inherited from the generic
    // whose DC statement reads it.
    let src = "generic G {\n    .a: Pin passive\n    .b: Pin passive\n    .resistance: Resistance\n    dc resistor(from: .a, to: .b, resistance: .resistance)\n}\npart P provides G { }\nmodule M {\n    .p: P\n    .x: Pin\n    .y: Pin\n    if .p.resistance > 1kohm { .x ~ .y }\n}\n";
    assert_eq!(
        one(src).0,
        "a join's condition must be known before the solve; `.p.resistance` is the solver's"
    );
}

#[test]
fn a_member_through_a_generic_is_the_solvers() {
    let src = "generic Reg {\n    .vin: Pin\n    .fast: Bool\n}\npart Ldo provides Reg {\n    .vin: Pin\n    .fast: Bool\n}\nmodule M {\n    .reg: Reg\n    .a: Pin\n    if .reg.fast {\n        .a ~ .reg.vin\n    }\n}\n";
    assert_eq!(
        one(src).0,
        "a join's condition must be known before the solve; `.reg.fast` is the solver's"
    );
}

/// A type parameter is not a generic member (4.3.6, a reading taken with std's step 6): it is
/// one known part in each instance, so a condition reads through it. `given` of its optional
/// pin, which is a DC operand, is the design's too.
#[test]
fn a_member_through_a_type_parameter_is_the_designs() {
    quiet("generic Reg {\n    .vin: Pin\n    .en: Pin input optional\n    .fast: Bool\n    .vout: Pin\n    .q: Current\n    dc load_switch(input: .vin, output: .vout, enable: .en, on_resistance: .r)\n    .r: Resistance\n}\nmodule Stage<Ic: Reg> {\n    .ic: Ic\n    .a: Pin\n    if given(.ic.en) {\n        .ic.en ~ .a\n    }\n    if .ic.fast {\n        .a ~ .ic.vin\n    }\n}\n");
}

/// Through a type parameter, what the solver gives is still the solver's.
#[test]
fn a_dc_value_through_a_type_parameter_is_the_solvers() {
    let src = "generic G {\n    .a: Pin passive\n    .b: Pin passive\n    .resistance: Resistance\n    dc resistor(from: .a, to: .b, resistance: .resistance)\n}\nmodule M<R: G> {\n    .r: R\n    .x: Pin\n    .y: Pin\n    if .r.resistance > 1kohm { .x ~ .y }\n}\n";
    assert_eq!(
        one(src).0,
        "a join's condition must be known before the solve; `.r.resistance` is the solver's"
    );
}

#[test]
fn the_count_of_a_group_the_solver_sizes_is_the_solvers() {
    // Review 2, finding 5: `1..4 x` leaves the count to the solver.
    let src = format!(
        "{RES}module M {{\n    .c: 1..4 x Res\n    .p: Pin\n    .q: Pin\n    if count(.c) > 2 {{ .p ~ .q }}\n}}\n"
    );
    assert_eq!(
        one(&src).0,
        "a join's condition must be known before the solve; `.c` is the solver's"
    );
    // A fixed count is the design's.
    let fixed = format!(
        "{RES}module M {{\n    .c: 3 x Res\n    .p: Pin\n    .q: Pin\n    if count(.c) > 2 {{ .p ~ .q }}\n}}\n"
    );
    assert_eq!(mine(&fragment(&fixed)), Vec::new());
}

#[test]
fn an_outer_condition_around_a_join_is_checked() {
    let src = format!(
        "{LED}module M {{\n    .led: Led\n    .on: Bool\n    .r: Pin\n    .gnd: Pin\n    if .led.current > 1mA {{\n        if .on {{ .r ~ .gnd }}\n    }}\n}}\n"
    );
    assert_eq!(one(&src).1, "11-solver-condition");
}

#[test]
fn a_condition_on_relations_alone_may_read_the_solvers_values() {
    quiet(&format!(
        "{LED}module M {{\n    .led: Led\n    .limit: Current\n    if .led.current > 1mA {{\n        .limit <= 5mA\n    }}\n}}\n"
    ));
}

#[test]
fn a_condition_on_what_the_design_states_is_known() {
    quiet(&format!(
        "{ENABLE}part P {{\n    .en: Pin\n    .vin: Pin\n    .control: Pin\n    .enable: Enable\n    .enable ?= Enable::Tied\n    .on: Bool\n    if .enable == Enable::External and .on {{\n        .en ~ .control\n    }} else {{\n        .en ~ .vin\n    }}\n}}\n"
    ));
}

// ---------------------------------------------------------------------------------------------
// The proof
// ---------------------------------------------------------------------------------------------

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}
