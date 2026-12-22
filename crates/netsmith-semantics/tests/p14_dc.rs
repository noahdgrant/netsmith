//! The DC operands of page 14 (section 2) (WP8): a source's `on` and `rise`, and a
//! regulator's or a load switch's `enable`, `enable_threshold`, `enable_delay`, `soft_start`,
//! `reverse_drop` and `reverse_max_current`, each a member of its quantity.
//!
//! The operands are open question 3's table; an optional member may be given to an operand
//! (open question 6), as the proof's `BuckIc` gives `.en` and `.reverse_drop`.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "14-reverse-max-current",
    "07-dc-quantity",
    "07-dc-not-a-member",
    "07-dc-operand",
    "07-dc-missing",
];

fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

const REGULATOR: &str = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
    .current: Current own
}
part Reg {
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .threshold: Voltage
    .delay: Time
    .soft_start: Time optional
    .reverse_drop: Voltage optional
    .reverse_max: Current
    .on: Bool
    pins {
        .vin.pos power \"IN\" \"1\"
        .vin.neg power \"GND\" \"2\"
        .vout.pos power \"OUT\" \"3\"
        .en input \"EN\" \"4\"
    }
    DC
}
";

fn regulator(dc: &str) -> Checked {
    fragment(&REGULATOR.replace("DC", dc))
}

#[test]
fn the_timing_operands_are_quiet() {
    let checked = regulator(
        "dc linear_regulator(input: .vin, output: .vout, enable: .en, enable_threshold: .threshold,
        enable_delay: .delay, soft_start: .soft_start, reverse_drop: .reverse_drop,
        reverse_max_current: .reverse_max)",
    );
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

#[test]
fn a_reverse_max_current_with_no_reverse_drop() {
    let checked = regulator(
        "dc linear_regulator(input: .vin, output: .vout, reverse_max_current: .reverse_max)",
    );
    assert_eq!(
        mine(&checked),
        vec![(
            "a part that blocks reverse current passes none; give reverse_drop, or leave both out"
                .to_string(),
            "14-reverse-max-current"
        )],
        "{}",
        checked.render()
    );
}

#[test]
fn each_timing_operand_has_its_quantity() {
    let cases = [
        (
            "enable_threshold: .delay",
            "the linear_regulator's enable_threshold is a Voltage, and `.delay` is a Time",
        ),
        (
            "enable_delay: .threshold",
            "the linear_regulator's enable_delay is a Time, and `.threshold` is a Voltage",
        ),
        (
            "enable: .threshold",
            "the linear_regulator's enable is a pin, and `.threshold` is a Voltage",
        ),
        (
            "reverse_drop: .reverse_max",
            "the linear_regulator's reverse_drop is a Voltage, and `.reverse_max` is a Current",
        ),
    ];
    for (operand, message) in cases {
        let checked = regulator(&format!(
            "dc linear_regulator(input: .vin, output: .vout, {operand})"
        ));
        assert_eq!(
            mine(&checked),
            vec![(message.to_string(), "07-dc-quantity")],
            "{operand}: {}",
            checked.render()
        );
    }
}

#[test]
fn a_source_s_on_and_rise() {
    let src = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
}
part Cell {
    .rail: Rail
    .on: Bool
    .rise: Time
    .volts: Voltage
    pins {
        .rail.pos power \"+\" \"1\"
        .rail.neg power \"-\" \"2\"
    }
    DC
}
";
    let quiet = fragment(&src.replace("DC", "dc source(rail: .rail, on: .on, rise: .rise)"));
    assert_eq!(mine(&quiet), Vec::new(), "{}", quiet.render());
    let checked = fragment(&src.replace("DC", "dc source(rail: .rail, on: .volts, rise: .on)"));
    assert_eq!(
        mine(&checked),
        vec![
            (
                "the source's on is a Bool, and `.volts` is a Voltage".to_string(),
                "07-dc-quantity"
            ),
            (
                "the source's rise is a Time, and `.on` is a Bool".to_string(),
                "07-dc-quantity"
            ),
        ],
        "{}",
        checked.render()
    );
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

#[test]
fn raw_dc_terminals_come_through_every_generic_in_any_order() {
    // Review finding 4: `R` is written before `Sub`, and the `dc` is two generics up.
    let checked = fragment(
        "part R provides Sub { }\ngeneric Sub provides Two { }\ngeneric Two {\n    .a: Pin passive\n    .b: Pin passive\n    .resistance: Resistance\n    dc resistor(from: .a, to: .b, resistance: .resistance)\n}\n",
    );
    let p = &checked.program;
    let r = p.defs.iter().position(|d| d.name == "R").expect("R");
    let printed = netsmith_semantics::print::def(p, netsmith_semantics::ids::DefId::new(r));
    assert!(
        printed.contains("(dc-terminals Two Resistor .a .b)"),
        "{printed}"
    );
}
