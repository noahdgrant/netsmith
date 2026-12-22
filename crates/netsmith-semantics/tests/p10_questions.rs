//! Questions about the circuit, sets and aggregates (page 10, 4.1–4.3; WP11).
//!
//! Awaiting the owner's review (no table row gives these messages): a name that is not an
//! aggregate, `sum`, `min` or `max` of what is not a quantity, a `where` that is not a
//! `Bool`, an aggregate other than `count` with no bound name, a statement other than a
//! declaration, a join or a chain in a `for`, a question with the wrong number of arguments,
//! `connected`, `voltage` or `parts_on` of what is not a pin, `used` of what is not an offer,
//! a value type as a question's type, and a part that provides a generic whose rules ask
//! `chain_start` with no DC statement of its own (open question 11).

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "10-set-types",
    "10-not-a-set",
    "10-not-a-bool",
    "10-bound-twice",
    "10-for-body",
    "10-unknown-aggregate",
    "10-not-a-quantity",
    "10-filter",
    "10-aggregate-form",
    "10-voltage-one",
    "10-question-type",
    "10-ends",
    "10-chain-start",
    "10-arguments",
    "10-pin",
    "10-used",
];

/// The diagnostics of `rules`, as (message, rule).
fn of(checked: &Checked, rules: &[&str]) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| rules.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn mine(src: &str) -> Vec<(String, &'static str)> {
    of(&fragment(&format!("{PARTS}{src}")), RULES)
}

fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(&format!("{PARTS}{src}"));
    let all = of(&checked, RULES);
    assert_eq!(all.len(), 1, "{}", checked.render());
    all.into_iter().next().expect("one")
}

/// No diagnostic at all: what is typed here types, and no other area objects.
fn clean(src: &str) {
    let checked = fragment(&format!("{PARTS}{src}"));
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

const PARTS: &str = "
generic Passive {
    .a: Pin passive
    .b: Pin passive
}
part Resistor provides Passive {
    .resistance: Resistance
}
part Capacitor provides Passive {
    .capacitance: Capacitance
    .max_voltage: Voltage
}
interface Rail {
    .pos: Pin
    .neg: Pin
    .peak: Voltage
}
interface I2c {
    .scl: Pin
    .sda: Pin
    .capacitance: Capacitance own
}
";

#[test]
fn a_set_of_two_types() {
    // Here the two parts provide no generic but `Part`, which does not count.
    let src = "part Resistor {\n    .resistance: Resistance\n}\npart Capacitor {\n    .capacitance: Capacitance\n}\n.r1: Resistor\n.c1: Capacitor\n.n: Number\n.n == count({.r1, .c1})\n";
    let checked = fragment(src);
    assert_eq!(
        of(&checked, RULES),
        vec![(
            "a set holds one type: `.r1` is a Resistor and `.c1` a Capacitor".to_string(),
            "10-set-types"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn a_set_of_types_that_provide_one_generic_is_a_set_of_it() {
    clean(".r1: Resistor\n.c1: Capacitor\n.n: Number\n.n == count(p in {.r1, .c1}: connected(p.a, p.b))\n");
}

#[test]
fn an_aggregate_over_a_value_that_is_not_a_set() {
    assert_eq!(
        one(".r1: Resistor\n.x: Resistance\n.x == sum(c in .r1: c.resistance)\n"),
        (
            "`.r1` is one Resistor, not a set; an aggregate runs over a group, a set or a question's answer"
                .into(),
            "10-not-a-set"
        )
    );
}

#[test]
fn a_sum_of_two_quantities() {
    let checked = fragment(&format!(
        "{PARTS}.caps: 2 x Capacitor\n.x: Capacitance\n.x == sum(c in .caps: c.capacitance + c.max_voltage)\n"
    ));
    assert_eq!(
        of(&checked, &["01-add-dimensions"]),
        vec![(
            "a Capacitance and a Voltage cannot be added".to_string(),
            "01-add-dimensions"
        )],
        "{}",
        checked.render()
    );
    assert!(of(&checked, RULES).is_empty(), "{}", checked.render());
}

#[test]
fn any_over_a_value_that_is_not_a_bool() {
    assert_eq!(
        one(".caps: 2 x Capacitor\n.ok: Bool\n.ok == any(c in .caps: c.capacitance)\n"),
        (
            "any asks a question of each member; c.capacitance is a Capacitance".into(),
            "10-not-a-bool"
        )
    );
}

#[test]
fn a_name_bound_twice() {
    // The spec's line: the `for` is on line 8 of this source.
    let src = "part Capacitor {
    .capacitance: Capacitance
}
module M {
    .caps: 2 x Capacitor
    .bulk: 2 x Capacitor
    .ok: Bool
    for c in .caps {
        .ok == all(c in .bulk: c.capacitance > 1uF)
    }
}
";
    let checked = fragment(src);
    assert_eq!(
        of(&checked, RULES),
        vec![(
            "`c` is already bound by the `for` on line 8".to_string(),
            "10-bound-twice"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn a_name_bound_twice_by_aggregates() {
    assert_eq!(
        one(".caps: 2 x Capacitor\n.ok: Bool\n.ok == any(c in .caps: all(c in .caps: c.capacitance > 1uF))\n"),
        (
            "`c` is already bound by the aggregate on line 25".into(),
            "10-bound-twice"
        )
    );
}

#[test]
fn a_name_bound_twice_by_a_parameter() {
    // The binder's kind is stored: a parameter is named as one, not as an aggregate.
    let checked = fragment("fn total(c: Number): Number = c + sum(c in {1, 2}: c)\n");
    assert_eq!(
        of(&checked, RULES),
        vec![(
            "`c` is already bound by the parameter on line 1".to_string(),
            "10-bound-twice"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn a_join_in_a_for() {
    assert_eq!(
        one(".caps: 2 x Capacitor\n.gnd: Pin\nfor c in .caps {\n    c.a ~ .gnd\n}\n"),
        (
            "a for states rules for each member; join a group with a chain instead (page 05)"
                .into(),
            "10-for-body"
        )
    );
}

#[test]
fn a_declaration_in_an_if_in_a_for() {
    assert_eq!(
        one(".caps: 2 x Capacitor\n.c: Bool\nfor c in .caps {\n    if .c {\n        .r: Resistor\n    }\n}\n"),
        (
            "a for states rules for each member; join a group with a chain instead (page 05)"
                .into(),
            "10-for-body"
        )
    );
}

#[test]
fn what_a_for_refuses_in_an_if_is_not_lowered() {
    // Review finding 6: one error, and no join in the lowered `for`.
    let src = format!("{PARTS}.caps: 2 x Capacitor\n.gnd: Pin\nfor c in .caps {{\n    if true {{\n        c.a ~ .gnd\n    }}\n}}\n");
    let checked = fragment(&src);
    assert_eq!(
        checked.diagnostics.iter().map(|d| d.rule).collect::<Vec<_>>(),
        ["10-for-body"],
        "{}",
        checked.render()
    );
    let p = &checked.program;
    let i = p.defs.iter().position(|d| d.name == "Example").expect("Example");
    let printed = netsmith_semantics::print::def(p, netsmith_semantics::ids::DefId::new(i));
    assert!(!printed.contains("(~ "), "{printed}");
    let case = format!("{PARTS}.caps: 2 x Capacitor\n.on: Bool\nfor c in .caps {{\n    if .on {{\n        case low {{\n            .on &= false\n        }}\n    }}\n}}\n");
    let checked = fragment(&case);
    assert_eq!(
        checked.diagnostics.iter().map(|d| d.rule).collect::<Vec<_>>(),
        ["10-for-body"],
        "{}",
        checked.render()
    );
}

#[test]
fn a_for_holds_relations_and_ifs_around_them() {
    // Open question 8: `if` and `match` around relations and checks.
    clean(".caps: 2 x Capacitor\n.v: Voltage\n.c: Bool\nfor c in .caps {\n    c.max_voltage >= .v\n    if .c {\n        c.capacitance >= 1uF\n    }\n}\n");
}

#[test]
fn a_for_over_a_value_that_is_not_a_set() {
    assert_eq!(
        one(".r1: Resistor\nfor c in .r1 {\n    c.resistance >= 1ohm\n}\n"),
        (
            "`.r1` is one Resistor, not a set; a for runs over a group, a set or a question's answer"
                .into(),
            "10-not-a-set"
        )
    );
}

#[test]
fn a_question_s_type_that_is_not_a_type() {
    assert_eq!(
        one(".a: Pin passive\n.r1: Resistor\nparts_on(.a, .r1)\n"),
        (
            "parts_on looks for a type; `.r1` is a member".into(),
            "10-question-type"
        )
    );
}

#[test]
fn a_value_type_is_not_a_question_s_type() {
    assert_eq!(
        one(".a: Pin passive\nparts_on(.a, Voltage)\n"),
        (
            "parts_on looks for the type of a part, a module or an interface; `Voltage` is a value type"
                .into(),
            "10-question-type"
        )
    );
}

#[test]
fn ends_of_a_member_that_is_not_an_interface() {
    assert_eq!(
        one(".r1: Resistor\nends(.r1)\n"),
        (
            "ends asks what is joined to an interface; `.r1` is a part".into(),
            "10-ends"
        )
    );
}

#[test]
fn voltage_with_one_pin() {
    assert_eq!(
        one(".a: Pin passive\nvoltage(.a)\n"),
        (
            "give the pin the voltage is measured against: voltage(.a, .b)".into(),
            "10-voltage-one"
        )
    );
}

#[test]
fn chain_start_in_a_part_with_no_dc_statement() {
    assert_eq!(
        one("part Mcu {\n    .v: Voltage\n    .v <= chain_start(Rail).peak\n}\n"),
        (
            "`Mcu` has no DC statement, so it is in no chain".into(),
            "10-chain-start"
        )
    );
}

#[test]
fn chain_start_in_a_generic_asks_a_dc_statement_of_each_part_that_provides_it() {
    // Open question 11: no error in the generic; each part that provides it needs one.
    assert_eq!(
        mine("generic Tvs {\n    .max_clamp_voltage: Voltage\n    .max_clamp_voltage >= chain_start(Rail).peak\n}\npart Smbj provides Tvs {\n    .a: Pin passive\n}\n"),
        vec![(
            "`Smbj` has no DC statement, so it is in no chain; the rules of Tvs, which it provides, ask chain_start"
                .to_string(),
            "10-chain-start"
        )]
    );
}

#[test]
fn a_part_in_no_chain_is_reported_once_however_many_questions_ask() {
    assert_eq!(
        mine("generic Tvs {\n    .max_clamp_voltage: Voltage\n    .max_clamp_voltage >= chain_start(Rail).peak\n    .max_clamp_voltage <= upstream(Rail).peak\n}\npart Smbj provides Tvs {\n    .a: Pin passive\n}\n").len(),
        1
    );
}

#[test]
fn the_answers_have_their_types() {
    clean(
        ".a: Pin passive
.b: Pin passive
.bus: I2c
.supply: Rail
.caps: 3 x Capacitor
.on: Bool
.v: Voltage
.total: Capacitance
.n: Number
.on == connected(.a, .b)
.v == voltage(.a, .b)
.n == count(parts_on(.a, Capacitor))
.total == sum(e in ends(.bus): e.capacitance)
.total == sum(c in parts_on(.a, Capacitor) where c.max_voltage >= .v: c.capacitance)
.total <= max(c in .caps: c.capacitance)
.n == count(.caps)
.n == count(c in .caps: c.capacitance > 1uF)
.on == all(c in .caps: c.max_voltage >= .v)
.v <= board(Rail).peak
",
    );
}

#[test]
fn the_set_and_the_question_are_lowered() {
    let checked = fragment(&format!(
        "{PARTS}.caps: 2 x Capacitor\n.v: Voltage\nfor c in .caps {{\n    c.max_voltage >= .v\n}}\n"
    ));
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let def = p.defs.iter().find(|d| d.name == "Example").expect("Example");
    assert!(
        def.body
            .iter()
            .any(|s| matches!(s, netsmith_semantics::ir::Stmt::For { body, .. } if body.len() == 1)),
        "{:?}",
        def.body
    );
    assert_eq!(def.binders.len(), 1);
    assert_eq!(def.binders[0].name, "c");
}

#[test]
fn sum_written_as_a_call() {
    assert_eq!(
        one(".caps: 2 x Capacitor\n.x: Capacitance\n.x == sum(.caps)\n"),
        ("sum is written sum(x in S: EXPR)".into(), "10-aggregate-form")
    );
}

#[test]
fn a_sum_of_bools() {
    assert_eq!(
        one(".caps: 2 x Capacitor\n.x: Capacitance\n.x == sum(c in .caps: c.capacitance > 1uF)\n"),
        (
            "sum takes a quantity of each member; c.capacitance > 1uF is a Bool".into(),
            "10-not-a-quantity"
        )
    );
}

#[test]
fn connected_of_a_part() {
    assert_eq!(
        one(".a: Pin passive\n.r1: Resistor\nconnected(.a, .r1)\n"),
        (
            "connected asks about a pin's net; `.r1` is a part: write `.r1.a`".into(),
            "10-pin"
        )
    );
}

/// A part whose `.s1` offers `.tx` on `.pa5` and `.pa6` (10 4.4).
const LINES: &str = "
interface Ser {
    .tx: Pin output
    .rx: Pin input
}
part Z {
    pins {
        .pa5 bidirectional \"PA5\" \"11\"
        .pa6 bidirectional \"PA6\" \"12\"
        .pa7 bidirectional \"PA7\" \"13\"
    }
    offer .s1: Ser {
        .tx on .pa5, .pa6
        .rx on .pa7
    }
}
";

#[test]
fn a_line_s_pin_is_compared_like_a_variant() {
    // 10 4.4.2: `.pin == .u.pb6` and `.pin in {.u.pa2, .u.pb6}`.
    for check in [
        "check .u.s1.tx.pin == .u.pa5 else error \"x\"",
        "check .u.s1.tx.pin != .u.pa6 else error \"x\"",
        "check .u.s1.tx.pin in {.u.pa5, .u.pa6} else error \"x\"",
    ] {
        let checked = fragment(&format!("{LINES}module M {{\n    .u: Z\n    {check}\n}}\n"));
        assert!(checked.diagnostics.is_empty(), "{check}: {}", checked.render());
    }
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(of(&checked, RULES).is_empty(), "{}", checked.render());
}

#[test]
fn chain_start_where_nothing_is_in_a_chain() {
    // Review 2, finding 14: only a part is in a chain (05 4.4.1).
    assert_eq!(
        one("module M {\n    .v: Voltage\n    .v == chain_start(Rail).peak\n}\n"),
        (
            "`M` is a module, and only a part is in a chain; chain_start asks about the chain this part is in".to_string(),
            "10-chain-start"
        )
    );
    assert_eq!(
        one("interface Bus {\n    .v: Voltage\n    .v <= upstream(Rail).peak\n}\n").0,
        "`Bus` is an interface, and only a part is in a chain; upstream asks about the chain this part is in"
    );
}
