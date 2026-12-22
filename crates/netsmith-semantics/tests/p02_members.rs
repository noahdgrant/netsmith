//! Members, paths and groups (page 02), a module reaching past its parameter's bound (06
//! 4.5.4), and where `own` is written (05 4.2.2) (WP3).
//!
//! Until relations are lowered (WP4), a path is resolved where this package lowers one: a
//! group's count (`.lines: .r.width x Pin`) and a pin's `from` (`.p: Pin from .r.a`). The
//! rows' examples are put there.
//!
//! Awaiting the owner's review (no table row gives these messages):
//! - `own` outside an interface (open question 22);
//! - an index on what is not a group, and an index that is not a whole number;
//! - a whole group of a range or a member count ("name `[0]`", "name one by its index");
//! - type arguments that do not match the parameters; a function's name as a type; `{X}` of
//!   what is not an enum; a curve over what is not a quantity;
//! - a bare name in a function that is not a parameter.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "02-not-a-member",
    "02-bare-name",
    "02-declared-twice",
    "02-use-adds-member",
    "02-index-past-end",
    "02-index-solver",
    "02-whole-group",
    "02-not-a-group",
    "02-index-whole",
    "02-group-count",
    "06-past-bound",
    "06-type-arguments",
    "13-not-a-type",
    "03-set-not-enum",
    "11-curve-axis",
    "05-own-outside-interface",
];

/// Every diagnostic of the check: its message and rule.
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

const PARTS: &str = "
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
}
";

fn with_parts(src: &str) -> String {
    format!("{PARTS}{src}")
}

#[test]
fn a_name_that_is_not_a_member() {
    let src = with_parts("module M {\n    .r: Resistor\n    .lines: .r.resitance x Pin\n}\n");
    assert_eq!(
        one(&src),
        (
            "`resitance` is not a member of this Resistor; did you mean `.resistance`?".into(),
            "02-not-a-member"
        )
    );
}

#[test]
fn a_bare_name_at_the_top_of_a_definition() {
    let src = with_parts("module M {\n    .r1: Resistor\n    .p: Pin from r1.a\n}\n");
    assert_eq!(
        one(&src),
        (
            "`r1` is not defined in any enclosing block; write `.r1` for a member of this block"
                .into(),
            "02-bare-name"
        )
    );
}

#[test]
fn a_name_declared_twice() {
    let src = with_parts("module M {\n    .r: Resistor\n    .r: Resistor\n}\n");
    let checked = fragment(&src);
    assert_eq!(
        all(&checked),
        [(
            "`r` is already declared in this block".to_string(),
            "02-declared-twice"
        )]
    );
    assert_eq!(checked.diagnostics[0].related[0].1, "first declared at line 12");
}

#[test]
fn a_new_member_in_a_uses_block() {
    let src = with_parts("module M {\n    .r: Resistor { .extra: Voltage }\n}\n");
    assert_eq!(
        one(&src),
        (
            "a use cannot add members to `Resistor`; declare `.extra` in this block, beside `.r`"
                .into(),
            "02-use-adds-member"
        )
    );
}

#[test]
fn a_new_member_in_a_groups_block_names_the_element() {
    let src = with_parts("module M {\n    .bulk: 1..8 x Capacitor { .extra: Voltage }\n}\n");
    assert_eq!(
        one(&src).0,
        "a use cannot add members to `Capacitor`; declare `.extra` in this block, beside `.bulk`"
    );
}

#[test]
fn an_index_past_the_end() {
    let src = with_parts(
        "module M {\n    .decoupling: 4 x Capacitor\n    .p: Pin abs_max 6V from .decoupling[4].a\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "`.decoupling` is a group of 4, `[0]` to `[3]`".into(),
            "02-index-past-end"
        )
    );
}

#[test]
fn an_index_below_the_count_resolves() {
    let src = with_parts(
        "module M {\n    .decoupling: 4 x Capacitor\n    .p: Pin abs_max 6V from .decoupling[3].a\n}\n",
    );
    let checked = fragment(&src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

#[test]
fn an_index_the_solver_may_not_make() {
    let src = with_parts(
        "module M {\n    .bulk: 1..8 x Capacitor\n    .p: Pin abs_max 6V from .bulk[2].a\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "`.bulk` may have only 1 member; name `[0]`, or narrow its count to 3..".into(),
            "02-index-solver"
        )
    );
    let src = with_parts(
        "module M {\n    .bulk: 2..8 x Capacitor\n    .p: Pin abs_max 6V from .bulk[2].a\n}\n",
    );
    assert_eq!(
        one(&src).0,
        "`.bulk` may have only 2 members; name `[0]` to `[1]`, or narrow its count to 3.."
    );
}

#[test]
fn the_whole_group_where_a_member_is_wanted() {
    let src = with_parts(
        "module M {\n    .decoupling: 4 x Capacitor\n    .p: Pin abs_max 6V from .decoupling.a\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "`.decoupling` is a group of 4, not one member: state it in the group's block, or name one of `[0]` to `[3]`".into(),
            "02-whole-group"
        )
    );
    let src = with_parts(
        "module M {\n    .bulk: 1..8 x Capacitor\n    .p: Pin abs_max 6V from .bulk.a\n}\n",
    );
    assert_eq!(
        one(&src).0,
        "`.bulk` is a group of 1..8, not one member: state it in the group's block, or name `[0]`"
    );
}

#[test]
fn a_count_that_is_not_a_whole_number_of_at_least_1() {
    let src = with_parts(
        "module M {\n    .c: 0 x Capacitor\n    .d: 2.5 x Capacitor\n    .e: 3V x Capacitor\n    .f: 0..4 x Capacitor\n}\n",
    );
    let checked = fragment(&src);
    let msg = "a group's count is a whole number of at least 1";
    assert_eq!(
        all(&checked),
        [
            (msg.to_string(), "02-group-count"),
            (msg.to_string(), "02-group-count"),
            (msg.to_string(), "02-group-count"),
            (msg.to_string(), "02-group-count"),
        ]
    );
}

#[test]
fn a_count_that_is_a_member_must_be_a_number() {
    let checked = fragment(
        "interface Lanes {\n    .width: Number\n    .lines: .width x Pin\n    .bad: .lines x Pin\n}\n",
    );
    assert_eq!(
        all(&checked),
        [(
            "a group's count is a whole number of at least 1".to_string(),
            "02-group-count"
        )]
    );
}

#[test]
fn a_module_reaching_past_its_parameters_bound() {
    let src = "
generic BuckIc {
    .vin: Pin
    .fb: Pin
}
module Buck<Ic: BuckIc> {
    .ic: Ic
    .p: Pin abs_max 6V from .ic.en
    .q: Pin abs_max 6V from .ic.fb
}
";
    assert_eq!(
        one(src),
        (
            "`en` is not in BuckIc, the bound of Ic; a module reaches only its bound's members"
                .into(),
            "06-past-bound"
        )
    );
}

#[test]
fn an_index_on_what_is_not_a_group() {
    let src = with_parts("module M {\n    .r: Resistor\n    .p: Pin abs_max 6V from .r[0].a\n}\n");
    assert_eq!(
        one(&src),
        (
            "`.r` is not a group; only a group's members are named with `[ ]`".into(),
            "02-not-a-group"
        )
    );
}

#[test]
fn an_index_that_is_not_a_whole_number() {
    let src = with_parts(
        "module M {\n    .c: 4 x Capacitor\n    .p: Pin abs_max 6V from .c[1.5].a\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "an index is a whole number from 0, and this is 1.5".into(),
            "02-index-whole"
        )
    );
}

#[test]
fn own_outside_an_interface() {
    let src = "module M {\n    .current: Current own\n}\ninterface Rail {\n    .current: Current own\n}\n";
    assert_eq!(
        one(src),
        (
            "only a member of an interface is `own`: a join shares an interface's values, and `.current` is in a module".into(),
            "05-own-outside-interface"
        )
    );
}

#[test]
fn type_arguments_that_do_not_match() {
    let src = "
generic G {}
module Buck<Ic: G> {}
module M {
    .a: Buck
    .b: Voltage<G>
}
";
    let checked = fragment(src);
    assert_eq!(
        all(&checked),
        [
            (
                "`Buck` takes 1 type argument (Ic), and this gives 0".to_string(),
                "06-type-arguments"
            ),
            (
                "`Voltage` takes no type arguments".to_string(),
                "06-type-arguments"
            ),
        ]
    );
}

#[test]
fn types_that_are_not_types() {
    let src = "
fn half(x: Number): Number = x / 2
interface Rail {}
module M {
    .a: half
    .b: {Rail}
    .c: Voltage over Rail
}
";
    let checked = fragment(src);
    assert_eq!(
        all(&checked),
        [
            (
                "`half` is a function, not a type".to_string(),
                "13-not-a-type"
            ),
            (
                "`{Rail}` is a set of variants, and `Rail` is not an enum".to_string(),
                "03-set-not-enum"
            ),
            (
                "a curve is over a quantity, as in `Voltage over Temperature`; `Rail` is not one"
                    .to_string(),
                "11-curve-axis"
            ),
        ]
    );
}

#[test]
fn an_unknown_type_name_is_reported_where_it_is_written() {
    assert_eq!(
        one("module M {\n    .v: Voltge\n}\n"),
        (
            "there is no type `Voltge`; did you mean `Voltage`?".into(),
            "13-unknown-type"
        )
    );
}

#[test]
fn a_unit_expression_that_has_a_name() {
    assert_eq!(
        one("module M {\n    .t: ohm*F\n}\n"),
        ("ohm*F is a Time: write Time".into(), "01-unit-expr-named")
    );
}

#[test]
fn one_name_in_two_arms_of_one_type_is_one_member() {
    let checked = fragment(
        "module M {\n    .on: Bool\n    if .on {\n        .x: Voltage\n    } else {\n        .x: Voltage\n    }\n}\n",
    );
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let m = checked
        .program
        .defs
        .iter()
        .find(|d| d.name == "M")
        .expect("M");
    let x = m.member(m.member_named("x").expect("x"));
    assert_eq!(x.arms.len(), 2);
    assert_eq!(m.branches.len(), 1);
}

#[test]
fn one_name_in_two_arms_of_two_types_is_declared_twice() {
    let checked = fragment(
        "module M {\n    .on: Bool\n    if .on {\n        .x: Voltage\n    } else {\n        .x: Current\n    }\n}\n",
    );
    assert_eq!(
        all(&checked),
        [(
            "`x` is already declared in this block".to_string(),
            "02-declared-twice"
        )]
    );
}

#[test]
fn a_name_in_an_arm_and_outside_it_is_declared_twice() {
    let checked = fragment(
        "module M {\n    .on: Bool\n    .x: Voltage\n    if .on {\n        .x: Voltage\n    }\n}\n",
    );
    assert_eq!(
        all(&checked),
        [(
            "`x` is already declared in this block".to_string(),
            "02-declared-twice"
        )]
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
