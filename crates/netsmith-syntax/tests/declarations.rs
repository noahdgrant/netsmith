//! Declarations and their types (pages 01, 02, 03, 04, 05, 07, 07b, 11) and relations
//! (page 04).

use crate::common::{errors, stmt};

#[test]
fn a_declaration_is_a_name_and_a_type() {
    assert_eq!(stmt(".supply: Rail"), "(decl .supply: Rail)");
    assert_eq!(stmt(".vin: Voltage"), "(decl .vin: Voltage)");
    assert_eq!(stmt(".color: Color"), "(decl .color: Color)");
    assert_eq!(stmt(".fitted: Bool"), "(decl .fitted: Bool)");
    assert_eq!(stmt(".'1': Pin"), "(decl .'1': Pin)");
}

#[test]
fn a_declaration_may_have_a_block() {
    assert_eq!(
        stmt(".bypass: Capacitor { .capacitance &= 100nF +/- 10% }"),
        "(decl .bypass: Capacitor { (&= .capacitance (+/- 100nF 10%)) })"
    );
    assert_eq!(
        stmt(".input: Rail {\n    .voltage &= 12V +/- 10%\n    .pos.net &= \"VIN\"\n}"),
        "(decl .input: Rail { (&= .voltage (+/- 12V 10%)); (&= .pos.net \"VIN\") })"
    );
}

#[test]
fn unit_expressions_are_types() {
    assert_eq!(stmt(".slew: V/s"), "(decl .slew: V/s)");
    assert_eq!(stmt(".theta: K/W"), "(decl .theta: K/W)");
    assert_eq!(stmt(".area: m^2"), "(decl .area: m^2)");
    assert_eq!(stmt(".tau: ohm*F"), "(decl .tau: ohm*F)");
    assert_eq!(stmt(".tc: ppm/K"), "(decl .tc: ppm/K)");
    assert_eq!(stmt(".k: V/m^2*s^-1"), "(decl .k: V/m^2*s^-1)");
}

#[test]
fn pins_have_kinds_and_limits() {
    assert_eq!(stmt(".enable: Pin"), "(decl .enable: Pin)");
    assert_eq!(stmt(".signal: Pin passive"), "(decl .signal: (Pin passive))");
    assert_eq!(stmt(".sw: Pin output"), "(decl .sw: (Pin output))");
    assert_eq!(
        stmt(".en: Pin input optional"),
        "(decl .en: (optional (Pin input)))"
    );
    assert_eq!(
        stmt(".x: Pin open_drain"),
        "(decl .x: (Pin open_drain))"
    );
    assert_eq!(
        stmt(".vin: Pin power abs_max 6V from .gnd"),
        "(decl .vin: (Pin power (abs_max 6V) (from .gnd)))"
    );
    assert_eq!(
        stmt(".io: Pin bidirectional abs_min -0.3V abs_max 3.6V from .vss may_float"),
        "(decl .io: (Pin bidirectional (abs_min -0.3V) (abs_max 3.6V) (from .vss) may_float))"
    );
}

#[test]
fn own_and_optional_follow_the_type() {
    assert_eq!(stmt(".current: Current own"), "(decl .current: (own Current))");
    assert_eq!(stmt(".levels: Levels own"), "(decl .levels: (own Levels))");
    assert_eq!(
        stmt(".burst: Time own optional"),
        "(decl .burst: (optional (own Time)))"
    );
    assert_eq!(
        stmt(".role: I2cRole own optional"),
        "(decl .role: (optional (own I2cRole)))"
    );
    assert_eq!(
        stmt(".max_dcr: Resistance optional"),
        "(decl .max_dcr: (optional Resistance))"
    );
    assert_eq!(
        errors(".x: Current own own"),
        ["`own` is written once"]
    );
}

#[test]
fn groups_have_a_count() {
    assert_eq!(
        stmt(".decoupling: 4 x Capacitor { .capacitance &= 100nF +/- 10% }"),
        "(decl .decoupling: (x 4 Capacitor) { (&= .capacitance (+/- 100nF 10%)) })"
    );
    assert_eq!(
        stmt(".bulk: 1..8 x Capacitor"),
        "(decl .bulk: (x (.. 1 8) Capacitor))"
    );
    assert_eq!(stmt(".lines: .width x Pin"), "(decl .lines: (x .width Pin))");
    assert_eq!(stmt(".bulk: 1.. x Capacitor"), "(decl .bulk: (x (.. 1 _) Capacitor))");
    assert_eq!(
        stmt(".contacts: .n x Pin"),
        "(decl .contacts: (x .n Pin))"
    );
    assert_eq!(
        stmt(".serial: 2 x Uart { .role &= UartRole::Dte }"),
        "(decl .serial: (x 2 Uart) { (&= .role UartRole::Dte) })"
    );
    assert_eq!(
        errors(".g: 4 Capacitor"),
        ["expected `x` and the type of the group's members (`4 x Capacitor`), found `Capacitor`"]
    );
}

#[test]
fn curves_sets_definitions_and_offers_are_types() {
    assert_eq!(
        stmt(".max_voltage: Voltage over Temperature"),
        "(decl .max_voltage: (over Voltage Temperature))"
    );
    assert_eq!(
        stmt(".esr: Resistance over Temperature optional"),
        "(decl .esr: (optional (over Resistance Temperature)))"
    );
    assert_eq!(stmt(".classes: {SimClass}"), "(decl .classes: {SimClass})");
    assert_eq!(stmt(".reg: Buck<Lt8641>"), "(decl .reg: Buck<Lt8641>)");
    assert_eq!(stmt(".reg: Ldo<Ap2112>"), "(decl .reg: Ldo<Ap2112>)");
    assert_eq!(stmt(".x: Pair<A, B<C>>"), "(decl .x: Pair<A, B<C>>)");
    assert_eq!(stmt(".status: .u.gpio"), "(decl .status: (offer .u.gpio))");
    assert_eq!(stmt(".dbg: .u.serial"), "(decl .dbg: (offer .u.serial))");
}

#[test]
fn a_path_where_a_type_goes_says_to_import_it() {
    assert_eq!(
        errors(".r: std::parts::passive::Resistor"),
        ["import Resistor, then write `.r: Resistor`"]
    );
}

#[test]
fn the_five_relations() {
    assert_eq!(stmt(".voltage &= 3.3V +/- 5%"), "(&= .voltage (+/- 3.3V 5%))");
    assert_eq!(
        stmt(".vcc.current &= 0A .. .max_current"),
        "(&= .vcc.current (.. 0A .max_current))"
    );
    assert_eq!(
        stmt(".drop == .current * .resistance"),
        "(== .drop (* .current .resistance))"
    );
    assert_eq!(
        stmt(".drop * .current <= .max_power"),
        "(<= (* .drop .current) .max_power)"
    );
    assert_eq!(stmt(".current ?= 2mA..3mA"), "(?= .current (.. 2mA 3mA))");
    assert_eq!(
        stmt(".vin.voltage >= .vout.voltage + .dropout"),
        "(>= .vin.voltage (+ .vout.voltage .dropout))"
    );
}

#[test]
fn relations_take_every_kind_of_value() {
    assert_eq!(
        stmt(".c: Capacitor { .dielectric &= Dielectric::{X5R, X7R} }"),
        "(decl .c: Capacitor { (&= .dielectric Dielectric::{X5R, X7R}) })"
    );
    assert_eq!(stmt(".r1.fitted &= false"), "(&= .r1.fitted false)");
    assert_eq!(stmt(".supply.pos.net &= \"VCC\""), "(&= .supply.pos.net \"VCC\")");
    assert_eq!(
        stmt(".max_voltage &= steps { 70degC: 5.5V, 85degC: 4.2V }"),
        "(&= .max_voltage (steps (70degC 5.5V) (85degC 4.2V)))"
    );
    assert_eq!(
        stmt(".dcr <= (.max_dcr else 50mohm)"),
        "(<= .dcr (paren (else .max_dcr 50mohm)))"
    );
    assert_eq!(
        stmt("sum(c in .bulk: c.effective_capacitance) >= .load_capacitance"),
        "(>= (sum c .bulk c.effective_capacitance) .load_capacitance)"
    );
    assert_eq!(
        stmt("-.sw.current <= .max_output_current"),
        "(<= (neg .sw.current) .max_output_current)"
    );
    assert_eq!(
        stmt("min(.a) <= max(.b)"),
        "(<= (call min .a) (call max .b))"
    );
    assert_eq!(
        stmt("c.max_voltage >= max(.vin.peak) * .voltage_margin"),
        "(>= c.max_voltage (* (call max .vin.peak) .voltage_margin))"
    );
}

#[test]
fn there_is_no_equals() {
    assert_eq!(
        errors(".x = 5V"),
        ["there is no '='; to say what .x may be write '&=', to say what it is write '=='"]
    );
}

#[test]
fn a_comparison_is_not_a_statement() {
    assert_eq!(
        crate::common::file_errors("module M { .x < 5V }"),
        ["`<` compares inside an expression; a statement is a relation (`&=`, `==`, `<=`, `>=`, `?=`) or a join (`~`, `~>`)"]
    );
}

#[test]
fn an_expression_alone_is_a_statement_only_in_a_fragment() {
    assert_eq!(stmt("parts_on(.a, Capacitor)"), "(call parts_on .a Capacitor)");
    assert_eq!(stmt("not .a and .b"), "(and (not .a) .b)");
    assert_eq!(stmt(".x in {.a, .b}"), "(in .x {.a, .b})");
    assert_eq!(stmt("..5mm"), "(.. _ 5mm)");
    assert_eq!(
        crate::common::file_errors("module M { .x + 1V }"),
        ["expected a relation (`&=`, `==`, `<=`, `>=`, `?=`) or a join (`~`, `~>`) after this expression, found `}`"]
    );
}

#[test]
fn a_declaration_has_its_doc_comment() {
    assert_eq!(
        stmt("/// The voltage across it.\n.bias: Voltage"),
        "(doc \"The voltage across it.\" (decl .bias: Voltage))"
    );
    assert_eq!(
        stmt("/// Two\n/// lines.\n.bias: Voltage"),
        "(doc \"Two\\nlines.\" (decl .bias: Voltage))"
    );
}
