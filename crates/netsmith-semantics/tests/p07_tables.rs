//! Pin tables, the DC statement and order codes (page 07, 4.1–4.3) (WP8).
//!
//! Each test asserts the diagnostics of this package's rules only, so a message another
//! area gives for the same source does not make it fail.
//!
//! Awaiting the owner's review (no table row gives these messages; open question 22):
//! - pin tables: a row naming what is not a pin, a pin with two rows in one table, a table
//!   with no package beside another, a pin whose datasheet name, `may_float`/`must_join` or
//!   absolute limits differ between packages, a table outside a part, tables that name
//!   packages with no `.package` column or, with no order codes, no stated package, an order
//!   code or a stated package with no table, a pin with no row and no alias that is joined;
//! - DC statements: one outside a part or a generic, an element that does not exist, an
//!   operand the element does not have, an operand it needs left out, an
//!   operand that is not a path, a value operand that is not a member, an operand of the
//!   wrong shape (a pin, a rail), a second statement that gives no rail, a provider stating
//!   the DC statement its generic states;
//! - order codes: a table outside a part, a second table (rows and `from` both, or two of
//!   one), a column that is not a value or is named twice, no `.mpn` column, a row with the
//!   wrong number of cells, a cell that is not a constant.
//!
//! - absolute limits: one that is not a voltage, one with no `from`, a `from` that names
//!   what is not a pin (07 2).
//!
//! The DC elements and their operands are open question 3's table; a rail operand is an
//! interface with exactly two pins (open question 4); an optional member may be given to any
//! operand (open question 6).

use netsmith_semantics::{Checked, check_fragment};

use crate::common::{check_proof, fragment, proof, proof_options};

const RULES: &[&str] = &[
    "07-row-declared",
    "07-package-twice",
    "07-pin-differs",
    "07-row-not-pin",
    "07-row-twice",
    "07-tables-mixed",
    "07-pins-outside-part",
    "07-package-unset",
    "07-package-no-table",
    "07-not-alias",
    "07-dc-not-a-member",
    "07-dc-quantity",
    "07-dc-twice",
    "07-dc-equation",
    "07-dc-outside-part",
    "07-dc-element",
    "07-dc-operand",
    "07-dc-missing",
    "07-dc-not-a-path",
    "07-dc-generic-states",
    "07-dc-catch-not-diode",
    "07-dc-catch-tail",
    "07-dc-catch-twice",
    "07-order-cell-type",
    "07-order-mpn-twice",
    "07-order-outside-part",
    "07-order-twice",
    "07-order-column",
    "07-order-no-mpn",
    "07-order-cells",
    "07-order-not-constant",
    "07-limit-voltage",
    "07-limit-from",
    "07-from-not-pin",
    "03-bare-variant",
];

/// The diagnostics of this package's rules: message and rule.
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
    let found = mine(&checked);
    assert_eq!(found.len(), 1, "{}", checked.render());
    found.into_iter().next().expect("one")
}

fn none(src: &str) {
    let checked = fragment(src);
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

fn one_of(src: &str, rule: &str, message: &str) {
    assert_eq!(one(src), (message.to_string(), rule_of(rule)), "{src}");
}

fn rule_of(rule: &str) -> &'static str {
    RULES
        .iter()
        .copied()
        .find(|r| *r == rule)
        .unwrap_or_else(|| panic!("{rule} is not a rule of this file"))
}

const RAIL: &str = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
    .current: Current own
}
";

fn with_rail(src: &str) -> String {
    format!("{RAIL}{src}")
}

// ---------------------------------------------------------------------------------------------
// 4.1 Pin tables
// ---------------------------------------------------------------------------------------------

#[test]
fn a_row_for_a_pin_already_declared() {
    one_of(
        "part P {
    // the pin
    // is declared
    .en: Pin
    pins {
        .en input \"EN\" \"1\"
    }
}
",
        "07-row-declared",
        "`.en` is declared at line 4; a row declares its pin, so drop the declaration",
    );
}

#[test]
fn a_row_names_a_pin_of_an_interface() {
    none(&with_rail(
        "part P {
    .vin: Rail
    pins {
        .vin.pos power \"IN\" \"1\"
        .vin.neg power \"GND\" \"2\"
    }
}
",
    ));
}

#[test]
fn a_row_names_a_pin_not_an_interface_or_a_value() {
    one_of(
        &with_rail(
            "part P {
    .vin: Rail
    pins {
        .vin power \"IN\" \"1\"
    }
}
",
        ),
        "07-row-not-pin",
        "a row names a pin, and `.vin` is a Rail",
    );
    one_of(
        "part P {
    .r: Resistance
    pins {
        .r passive \"R\" \"1\"
    }
}
",
        "07-row-not-pin",
        "a row names a pin, and `.r` is a Resistance",
    );
}

#[test]
fn a_pin_has_one_row_in_a_table() {
    one_of(
        "part P {
    pins {
        .a passive \"A\" \"1\"
        .a passive \"A\" \"2\"
    }
}
",
        "07-row-twice",
        "`.a` has two rows in this table (line 3); a pin has one row in each package",
    );
}

/// Two members of a group are two pins: `.m.contacts[0]` and `.m.contacts[1]` each have a
/// row, and a member named twice still has two.
#[test]
fn each_member_of_a_group_of_pins_has_its_row() {
    none(
        "interface Two {
    .contacts: 2 x Pin passive
}
part P {
    .m: Two
    pins {
        .m.contacts[0] passive \"1\" \"1\"
        .m.contacts[1] passive \"2\" \"2\"
    }
}
",
    );
    one_of(
        "interface Two {
    .contacts: 2 x Pin passive
}
part P {
    .m: Two
    pins {
        .m.contacts[0] passive \"1\" \"1\"
        .m.contacts[0] passive \"2\" \"2\"
    }
}
",
        "07-row-twice",
        "`.m.contacts[0]` has two rows in this table (line 7); a pin has one row in each package",
    );
}

#[test]
fn a_package_in_two_headers() {
    one_of(
        "part P {
    order (.mpn, .package) {
        \"P-1\" \"SOT-23\" source \"the datasheet\"
    }
    //
    //
    //
    //
    //
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
    //
    //
    //
    //
    //
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
}
",
        "07-package-twice",
        "\"SOT-23\" has two tables (lines 10 and 18)",
    );
}

#[test]
fn one_table_with_no_package_or_one_per_package() {
    one_of(
        "part P {
    order (.mpn, .package) { \"P-1\" \"SOT-23\" source \"the datasheet\" }
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
    pins {
        .a passive \"A\" \"1\"
    }
}
",
        "07-tables-mixed",
        "a part has one pin table with no package, or one table for each package; another is at line 3",
    );
}

const TWO_PACKAGES: &str = "part P {
    order (.mpn, .package) {
        \"P-1\" \"DFN-8-EP\" source \"the datasheet\"
        \"P-2\" \"SOT-23-5\" source \"the datasheet\"
    }
    pins \"DFN-8-EP\" {
        .en input \"EN\" \"6\"
    }
    pins \"SOT-23-5\" {
        ROW
    }
}
";

fn two_packages(row: &str) -> String {
    TWO_PACKAGES.replace("ROW", row)
}

#[test]
fn a_pin_has_one_kind_in_every_package() {
    one_of(
        &two_packages(".en bidirectional \"EN\" \"3\""),
        "07-pin-differs",
        "`.en` is input in \"DFN-8-EP\" and bidirectional in \"SOT-23-5\"; a pin has one kind",
    );
}

#[test]
fn a_pin_has_one_name_float_and_limits_in_every_package() {
    one_of(
        &two_packages(".en input \"ENABLE\" \"3\""),
        "07-pin-differs",
        "`.en` is \"EN\" in \"DFN-8-EP\" and \"ENABLE\" in \"SOT-23-5\"; a pin has one datasheet name",
    );
    one_of(
        &two_packages(".en input \"EN\" \"3\" may_float"),
        "07-pin-differs",
        "`.en` is neither may_float nor must_join in \"DFN-8-EP\" and may_float in \"SOT-23-5\"; a pin is the same in every package",
    );
    one_of(
        &two_packages(".en input \"EN\" \"3\" abs_max 6V from .en"),
        "07-pin-differs",
        "`.en` has other absolute limits in \"SOT-23-5\" than in \"DFN-8-EP\"; a pin has one set of absolute limits",
    );
}

#[test]
fn pads_may_differ_between_packages() {
    none(&two_packages(".en input \"EN\" \"3\" \"4\""));
}

#[test]
fn tables_that_name_packages_need_order_codes_that_give_it() {
    one_of(
        "part P {
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
}
",
        "07-package-unset",
        "the pin tables of P name packages, and it has no order codes: state its package (`.package &= \"SOT-23\"`)",
    );
    one_of(
        "part P {
    order (.mpn) { \"P-1\" source \"the datasheet\" }
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
}
",
        "07-package-unset",
        "the pin tables of P name packages, so its order codes give `.package`: add it as a column",
    );
    one_of(
        "part P {
    order (.mpn, .package) {
        \"P-1\" \"SOT-23\" source \"the datasheet\"
        \"P-2\" \"SOT-89\" source \"the datasheet\"
    }
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
}
",
        "07-package-no-table",
        "\"SOT-89\" has no pin table in P",
    );
}

/// A part with no order codes states its package itself, naming one of its tables'
/// (owner, 2026-12-22).
#[test]
fn a_part_with_no_order_codes_states_its_package() {
    none(
        "part P {
    .package &= \"QFN-32\"
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
    pins \"QFN-32\" {
        .a passive \"A\" \"5\"
    }
}
",
    );
    one_of(
        "part P {
    .package &= \"SOT-89\"
    pins \"SOT-23\" {
        .a passive \"A\" \"1\"
    }
}
",
        "07-package-no-table",
        "\"SOT-89\" has no pin table in P",
    );
}

#[test]
fn a_table_is_a_part_s() {
    one_of(
        "module M {
    pins {
        .a passive \"A\" \"1\"
    }
}
",
        "07-pins-outside-part",
        "a module has no pin table: only a part has pads, and its rows give them",
    );
}

const ALIASED: &str = "part P {
    .vin: Rail
    .vout: Rail
    .spare: Pin
    .vin.neg ~ .vout.neg
    pins {
        .vin.pos power \"IN\" \"1\"
        .vin.neg power \"GND\" \"2\"
        .vout.pos power \"OUT\" \"3\"
    }
}
";

#[test]
fn an_alias_needs_no_row() {
    none(&with_rail(&format!(
        "{ALIASED}
board B {{
    .p: P
    .q: P
    .p.vout ~ .q.vin
}}
"
    )));
}

/// A generic's join is its providers' too (06 4.3.1, 4.4.1): `.vout.neg ~ .vin.neg` in the
/// generic makes the provider's `.vout.neg` an alias, so it needs no row.
#[test]
fn a_generics_join_makes_its_providers_alias() {
    none(&with_rail(
        "generic G {
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
}
part P provides G {
    pins {
        .vin.pos   power  \"IN\"   \"1\"
        .vin.neg   power  \"GND\"  \"2\"
        .vout.pos  power  \"OUT\"  \"3\"
    }
}
board B {
    .p: P
    .o: Rail
    .p.vout ~ .o
}
",
    ));
}

#[test]
fn a_pin_with_no_row_and_no_alias_that_is_joined() {
    one_of(
        &with_rail(&format!(
            "{ALIASED}
board B {{
    .p: P
    .q: P
    .p.spare ~ .q.vin.pos
}}
"
        )),
        "07-not-alias",
        "`.p.spare` (`.spare` of P) has no row in a pin table, and is joined inside P to no pin that has one; give it a row, or make it an alias",
    );
    let checked = fragment(
        "part P {
    .x: Pin
    .y: Pin
    .x ~ .y
    pins {
        .a passive \"A\" \"1\"
    }
}
",
    );
    let not_alias = |pin: &str| {
        (
            format!("`{pin}` has no row in a pin table, and is joined inside P to no pin that has one; give it a row, or make it an alias"),
            "07-not-alias",
        )
    };
    assert_eq!(
        mine(&checked),
        vec![not_alias(".x"), not_alias(".y")],
        "{}",
        checked.render()
    );
}

/// An `optional` pin of an interface is one an end may lack (04 4.2.2): a part that gives it
/// no row is joined whole with no finding, and the pin that is not optional still needs one.
#[test]
fn an_optional_pin_of_an_interface_may_have_no_row() {
    let checked = fragment(
        "interface Link {
    .tx: Pin
    .rts: Pin optional
}

part A {
    .link: Link
    pins {
        .link.tx passive \"TX\" \"1\"
        .link.rts passive \"RTS\" \"2\"
    }
}

part B {
    .link: Link
    pins {
        .x passive \"X\" \"1\"
    }
}

board T {
    .a: A
    .b: B
    .a.link ~ .b.link
}
",
    );
    assert_eq!(
        mine(&checked),
        vec![(
            "`.b.link.tx` (`.link.tx` of B) has no row in a pin table, and is joined inside B to no pin that has one; give it a row, or make it an alias".to_string(),
            "07-not-alias"
        )],
        "{}",
        checked.render()
    );
}

// ---------------------------------------------------------------------------------------------
// 4.2 The DC statement
// ---------------------------------------------------------------------------------------------

const RESISTOR: &str = "part R {
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    pins {
        .a passive \"1\" \"1\"
        .b passive \"2\" \"2\"
    }
    DC
}
";

fn resistor(dc: &str) -> String {
    RESISTOR.replace("DC", dc)
}

#[test]
fn a_resistor_s_dc_statement_is_quiet() {
    none(&resistor(
        "dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)",
    ));
}

#[test]
fn a_dc_operand_that_is_not_a_member() {
    one_of(
        &resistor("dc resistor(from: .a, to: .c, resistance: .resistance)"),
        "07-dc-not-a-member",
        "`.c` is not a pin of this part",
    );
    one_of(
        &resistor("dc resistor(from: .a, to: .b, resistance: .ohms)"),
        "07-dc-not-a-member",
        "`.ohms` is not a member of this part",
    );
}

#[test]
fn a_dc_operand_of_the_wrong_quantity() {
    one_of(
        &resistor("dc resistor(from: .a, to: .b, resistance: .current)"),
        "07-dc-quantity",
        "the resistor's resistance is a Resistance, and `.current` is a Current",
    );
    one_of(
        &resistor("dc resistor(from: .a, to: .resistance, resistance: .resistance)"),
        "07-dc-quantity",
        "the resistor's to is a pin, and `.resistance` is a Resistance",
    );
}

#[test]
fn a_rail_operand_is_an_interface_with_two_pins() {
    one_of(
        &with_rail(
            "part L {
    .vin: Rail
    .quiescent: Current
    pins {
        .vin.pos power \"IN\" \"1\"
        .vin.neg power \"GND\" \"2\"
        .en input \"EN\" \"3\"
    }
    dc linear_regulator(input: .vin, output: .en, quiescent: .quiescent)
}
",
        ),
        "07-dc-quantity",
        "the linear_regulator's output is a rail, an interface with two pins, and `.en` is a pin",
    );
}

const LDO: &str = "part L {
    .vin: Rail
    .vout: Rail
    .aux: Rail
    .quiescent: Current
    .vin.neg ~ .vout.neg
    .vin.neg ~ .aux.neg
    pins {
        .vin.pos power \"IN\" \"1\"
        .vin.neg power \"GND\" \"2\"
        .vout.pos power \"OUT\" \"3\"
        .aux.pos power \"AUX\" \"4\"
    }
    DC
}
";

fn ldo(dc: &str) -> String {
    with_rail(&LDO.replace("DC", dc))
}

#[test]
fn one_dc_statement_for_each_rail() {
    none(&ldo(
        "dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent)
    dc linear_regulator(input: .vin, output: .aux)",
    ));
    one_of(
        &ldo("dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent)
    dc linear_regulator(input: .vin, output: .vout)"),
        "07-dc-twice",
        "`.vout` is given twice by DC statements",
    );
}

#[test]
fn a_second_dc_statement_that_gives_no_rail() {
    one_of(
        &resistor(
            "dc resistor(from: .a, to: .b, resistance: .resistance)
    dc open(a: .a, b: .b)",
        ),
        "07-dc-twice",
        "a part has one DC statement, or one for each rail it gives; another is at line 9",
    );
}

#[test]
fn an_equation_the_dc_statement_already_writes() {
    let src = resistor(
        "dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
    .drop == .current * .resistance",
    );
    one_of(
        &src,
        "07-dc-equation",
        "the DC statement already says .drop == .current * .resistance; drop this line",
    );
    // The same equation, written another way round.
    let src = resistor(
        "dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
    .resistance * .current == .drop",
    );
    assert_eq!(one(&src).1, "07-dc-equation");
    // A limit is the part's own (07 4.2.5).
    none(&resistor(
        "dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
    .drop * .current <= 1W",
    ));
}

#[test]
fn a_diode_s_and_a_regulator_s_equations() {
    one_of(
        "part D {
    .vf: Voltage
    .current: Current
    pins {
        .anode passive \"A\" \"1\"
        .cathode passive \"K\" \"2\"
    }
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .vf, current: .current)
    .current >= 0mA
}
",
        "07-dc-equation",
        "the DC statement already says .current >= 0A; drop this line",
    );
    one_of(
        &ldo("dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent)
    .vin.current == .quiescent - .vout.current"),
        "07-dc-equation",
        "the DC statement already says .vin.current == -.vout.current + .quiescent; drop this line",
    );
}

#[test]
fn a_dc_element_and_its_operands() {
    // The parser knows the elements, and says so once (review 2, finding 21).
    let checked = fragment(&resistor(
        "dc resistr(from: .a, to: .b, resistance: .resistance)",
    ));
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
    let syntax: Vec<&str> = checked
        .diagnostics
        .iter()
        .filter(|d| d.rule == "syntax")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        syntax,
        ["`resistr` is not a DC element; the elements are resistor, diode, nmos, pmos, linear_regulator, switching_regulator, source, load_switch and open"]
    );
    one_of(
        &resistor("dc resistor(from: .a, to: .b, resistence: .resistance)"),
        "07-dc-operand",
        "resistor has no operand `resistence`; its operands are from, to, resistance, current, drop; did you mean resistance?",
    );
    one_of(
        &resistor("dc resistor(from: .a, to: .b)"),
        "07-dc-missing",
        "dc resistor needs resistance:",
    );
    one_of(
        &resistor("dc resistor(from: .a, to: .b, resistance: 10ohm)"),
        "07-dc-not-a-path",
        "an operand of a DC statement is a member of the part: give `resistance:` a path, such as `.resistance`",
    );
}

#[test]
fn a_dc_statement_is_a_part_s_or_a_generic_s() {
    one_of(
        "module M {
    .a: Pin
    .b: Pin
    dc open(a: .a, b: .b)
}
",
        "07-dc-outside-part",
        "a module has no DC statement: only a part or a generic states its DC physics",
    );
    none(
        "generic G {
    .a: Pin passive
    .b: Pin passive
    dc open(a: .a, b: .b)
}
part C provides G {
    pins {
        .a passive \"A\" \"1\"
        .b passive \"B\" \"2\"
    }
}
",
    );
}

#[test]
fn a_provider_does_not_state_its_generic_s_dc_statement() {
    one_of(
        "generic G {
    .a: Pin passive
    .b: Pin passive
    dc open(a: .a, b: .b)
}
part C provides G {
    pins {
        .a passive \"A\" \"1\"
        .b passive \"B\" \"2\"
    }
    dc open(a: .a, b: .b)
}
",
        "07-dc-generic-states",
        "C provides G, whose DC statement holds for it; drop this one",
    );
}

// ---------------------------------------------------------------------------------------------
// 4.3 Order codes
// ---------------------------------------------------------------------------------------------

#[test]
fn a_value_of_the_wrong_type_in_a_row() {
    one_of(
        &with_rail(
            "part P {
    .vout: Rail
    order (.mpn, .vout.voltage) {
        \"LDO9-33-SOT\" \"3.3\" source \"Acme LDO9 rev. C, p.3\"
    }
}
",
        ),
        "07-order-cell-type",
        "`.vout.voltage` holds V, but this cell is text",
    );
    one_of(
        "part P {
    .gnss: Bool
    order (.mpn, .gnss) {
        \"M-1\" 3.3V source \"the datasheet\"
    }
}
",
        "07-order-cell-type",
        "`.gnss` holds a Bool, but this cell is V",
    );
}

#[test]
fn cells_of_every_value_type() {
    none(
        "enum Grade {
    A
    B
}
part P {
    .voltage: Voltage
    .current: Current
    .gnss: Bool
    .grade: Grade
    .ratio: Number over Voltage
    order (.mpn, .voltage, .current, .gnss, .grade, .ratio) {
        \"M-1\" 3.3V +/- 2% ..250mA true Grade::A linear { 0V: 1, 5V: 0.5 } source \"the datasheet\" lcsc \"C1\" basic
        \"M-2\" 5V 1uA..5uA false Grade::{A, B} 1 source \"the datasheet\"
    }
}
",
    );
}

#[test]
fn two_rows_with_one_mpn() {
    one_of(
        "part P {
    order (.mpn, .package) {
        \"LDO9-33-SOT\" \"SOT-23-5\" source \"Acme LDO9 rev. C, p.3\"
        \"LDO9-33-SOT\" \"SOT-23-5\" source \"Acme LDO9 rev. C, p.3\"
    }
}
",
        "07-order-mpn-twice",
        "\"LDO9-33-SOT\" is in two rows",
    );
}

#[test]
fn mpn_is_always_a_column() {
    one_of(
        "part P {
    order (.package) { \"SOT-23\" source \"the datasheet\" }
}
",
        "07-order-no-mpn",
        "an order table has `.mpn` as a column: each row is one order code",
    );
}

#[test]
fn rows_or_a_catalog_never_both() {
    one_of(
        "part P {
    order (.mpn) { \"P-1\" source \"the datasheet\" }
    order (.mpn) from \"resistor\"
}
",
        "07-order-twice",
        "a part's order codes are its rows or a family catalog, never both; the other is at line 2",
    );
    one_of(
        "part P {
    order (.mpn) { \"P-1\" source \"the datasheet\" }
    order (.mpn) { \"P-2\" source \"the datasheet\" }
}
",
        "07-order-twice",
        "a part has one order table; the other is at line 2",
    );
}

#[test]
fn the_columns_and_cells_of_an_order_table() {
    one_of(
        &with_rail(
            "part P {
    .vin: Rail
    order (.mpn, .vin) { \"P-1\" \"x\" source \"the datasheet\" }
}
",
        ),
        "07-order-column",
        "a column of an order table is a value, and `.vin` is a Rail",
    );
    one_of(
        "part P {
    order (.mpn, .mpn) { \"P-1\" \"P-1\" source \"the datasheet\" }
}
",
        "07-order-column",
        "`.mpn` is a column twice",
    );
    one_of(
        "part P {
    order (.mpn, .package) { \"P-1\" source \"the datasheet\" }
}
",
        "07-order-cells",
        "this row has 1 values, and the header 2 columns",
    );
    one_of(
        "part P {
    .v: Voltage
    .w: Voltage
    order (.mpn, .v) { \"P-1\" .w source \"the datasheet\" }
}
",
        "07-order-not-constant",
        "a cell of an order table is a constant, and `.w` is not",
    );
    one_of(
        "module M {
    order (.mpn) { \"P-1\" source \"the datasheet\" }
}
",
        "07-order-outside-part",
        "a module has no order codes: only a part is bought, and each of its rows is one code",
    );
}

// ---------------------------------------------------------------------------------------------
// The page's example, and the proof
// ---------------------------------------------------------------------------------------------

const EXAMPLE: &str = "import proof::sources::Rail

/// A fixed-output LDO in two packages. Invented.
part Ldo9 {
    .designator &= \"U\"
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .dropout: Voltage
    .quiescent_current: Current
    .vin.voltage >= .vout.voltage + .dropout

    dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)

    pins \"DFN-8-EP\" {
        .vout.pos power      \"OUT\"   \"1\" \"2\"
        .sense    input      \"SENSE\" \"3\"
        .vin.neg  power      \"GND\"   \"4\" \"9\"
        .nc       no_connect \"NC\"    \"5\"
        .en       input      \"EN\"    \"6\"
        .vin.pos  power      \"IN\"    \"7\" \"8\"   abs_max 6V from .vin.neg
    }
    pins \"SOT-23-5\" {
        .vin.pos  power      \"IN\"  \"1\"   abs_max 6V from .vin.neg
        .vin.neg  power      \"GND\" \"2\"
        .en       input      \"EN\"  \"3\"
        .nc       no_connect \"NC\"  \"4\"
        .vout.pos power      \"OUT\" \"5\"
    }

    order (.mpn, .package, .vout.voltage, .dropout, .quiescent_current) {
        \"LDO9-33-DFN\" \"DFN-8-EP\" 3.3V +/- 2% ..250mV 1uA..5uA  source \"Acme LDO9 rev. C, p.3\"
        \"LDO9-33-SOT\" \"SOT-23-5\" 3.3V +/- 2% ..250mV 1uA..5uA  source \"Acme LDO9 rev. C, p.3\"
    }
}

board Probe {
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= \"VIN\" }
    .u: Ldo9 { .package &= \"DFN-8-EP\" }
    .input ~ .u.vin
    .u.en ~ .u.vin.pos
    .u.sense ~ .u.vout.pos
}
";

fn with_proof(src: &str) -> Checked {
    check_fragment(src, &proof(), &proof_options())
}

#[test]
fn the_page_s_example_is_quiet() {
    let checked = with_proof(EXAMPLE);
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
    let ldo = checked
        .program
        .defs
        .iter()
        .find(|d| d.name == "Ldo9")
        .expect("Ldo9");
    assert_eq!(ldo.pins.len(), 2);
    assert_eq!(ldo.pins[0].packages, ["DFN-8-EP"]);
    assert_eq!(ldo.pins[0].rows[0].pads, ["1", "2"]);
    assert_eq!(ldo.pins[0].rows[1].name, "SENSE");
    assert_eq!(ldo.dc.len(), 1);
    assert_eq!(
        ldo.dc[0].operands.keys().copied().collect::<Vec<_>>(),
        ["input", "output", "quiescent"]
    );
    let order = ldo.order.as_ref().expect("an order table");
    assert_eq!(order.columns.len(), 5);
    let netsmith_semantics::ir::OrderRows::Inline(rows) = &order.rows else {
        panic!("inline rows");
    };
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.cells.iter().all(Option::is_some)));
    assert_eq!(rows[1].source, "Acme LDO9 rev. C, p.3");
}

#[test]
fn pools_collect_their_pins() {
    let checked = fragment(
        "part M {
    pins {
        .pa0 bidirectional \"PA0\" \"1\" in App, Analog \"AIN0\"
        .pa1 bidirectional \"PA1\" \"2\" in App
    }
}
",
    );
    let m = checked
        .program
        .defs
        .iter()
        .find(|d| d.name == "M")
        .expect("M");
    let pools: Vec<(&str, usize)> = m
        .pools
        .iter()
        .map(|p| (p.name.as_str(), p.pins.len()))
        .collect();
    assert_eq!(pools, [("App", 2), ("Analog", 1)]);
    assert_eq!(m.pins[0].rows[0].pools[1].1.as_deref(), Some("AIN0"));
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

// ---------------------------------------------------------------------------------------------
// Review 2
// ---------------------------------------------------------------------------------------------

#[test]
fn an_absolute_limit_is_a_voltage_against_a_pin() {
    // Finding 6 (07 2: "the absolute limits of the pin's voltage, against the pin `from`
    // names. Every limit names one.").
    let checked = fragment(
        "part Q {\n    .x: Voltage\n    pins {\n        .a power \"A\" \"1\" abs_max 6V\n        .b power \"B\" \"2\" abs_max 6mA from .a\n        .c power \"C\" \"3\" abs_max 6V from .x\n        .d power \"D\" \"4\" abs_max \"6\" from .a\n    }\n}\n",
    );
    assert_eq!(
        mine(&checked),
        [
            (
                "an absolute limit is against a pin: write `from .pin` after `abs_max 6V`".into(),
                "07-limit-from"
            ),
            (
                "an absolute limit is a voltage, and `6mA` is a Current".into(),
                "07-limit-voltage"
            ),
            (
                "`from` names the pin a limit is against, and `.x` is a Voltage".into(),
                "07-from-not-pin"
            ),
            (
                "an absolute limit is a voltage, and `\"6\"` is a Text".into(),
                "07-limit-voltage"
            ),
        ]
    );
    // A `Pin` type states the same facts as a row (07 4.1.7).
    assert_eq!(
        one("generic G {\n    .s: Pin passive abs_min -1V\n}\n"),
        (
            "an absolute limit is against a pin: write `from .pin` after `abs_min -1V`".into(),
            "07-limit-from"
        )
    );
    none(
        "part Q {\n    pins {\n        .a power \"A\" \"1\" abs_min -0.3V abs_max 6V from .g\n        .g power \"G\" \"2\"\n    }\n}\n",
    );
}

#[test]
fn a_bare_variant_in_an_order_cell() {
    // Finding 21: a bare variant gets page 03's message.
    let src = "enum Color { Red; Green }\npart P {\n    .c: Color\n    pins {\n        .a passive \"A\" \"1\"\n    }\n    order (.mpn, .c) {\n        \"X\" Red source \"s\"\n    }\n}\n";
    assert_eq!(
        one(src),
        (
            "`Red` is not a member here; a variant of Color is written `Color::Red`".into(),
            "03-bare-variant"
        )
    );
}

#[test]
fn a_part_takes_its_article() {
    // Finding 21: "a interface has no pin table" was printed.
    assert_eq!(
        one("interface I {\n    pins {\n        .a passive \"A\" \"1\"\n    }\n}\n").0,
        "an interface has no pin table: only a part has pads, and its rows give them"
    );
}

// ---------------------------------------------------------------------------------------------
// A switching regulator's `catch:` (4.2.3, 4.2.10)
// ---------------------------------------------------------------------------------------------

/// A dual buck IC with two DC statements, at lines 12 and 15, whose support section holds
/// `SUPPORT`; and a diode and a capacitor part.
const DUAL: &str = "part Dual {
    .vin: Rail
    .o1: Rail
    .o2: Rail
    dc switching_regulator(input: .vin, output: .o1, efficiency: .eff, catch: CATCH1)
    .eff: Number
    .vin.neg ~ .o1.neg
    dc switching_regulator(input: .vin, output: .o2, efficiency: .eff CATCH2)
    .vin.neg ~ .o2.neg
    pins {
        .vin.pos power \"IN\"  \"1\"
        .vin.neg power \"GND\" \"2\"
        .o1.pos  power \"O1\"  \"3\"
        .o2.pos  power \"O2\"  \"4\"
    }
    support {
        SUPPORT
    }
}
part Dio {
    .forward_voltage: Voltage
    pins {
        .anode   passive \"A\" \"2\"
        .cathode passive \"K\" \"1\"
    }
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage)
}
part Capacitor {
    pins {
        .a passive \"1\" \"1\"
        .b passive \"2\" \"2\"
    }
    dc open(a: .a, b: .b)
}
";

fn dual(catch1: &str, catch2: &str, support: &str) -> String {
    with_rail(
        &DUAL
            .replace("CATCH1", catch1)
            .replace("CATCH2", catch2)
            .replace("SUPPORT", support),
    )
}

const ONE_CATCH: &str = ".catch: Dio\n        .boost: Capacitor\n        .c2: Dio";

#[test]
fn a_catch_operand_names_a_diode_of_the_part() {
    none(&dual(".catch", ", catch: .c2", ONE_CATCH));
    // A synchronous rail names none.
    none(&dual(".catch", "", ONE_CATCH));
}

#[test]
fn a_catch_that_names_no_diode() {
    one_of(
        &dual(".boost", "", ONE_CATCH),
        "07-dc-catch-not-diode",
        "`catch:` names `.boost`, a Capacitor; a catch diode is a part with a `dc diode` statement",
    );
    one_of(
        &dual(".eff", "", ONE_CATCH),
        "07-dc-catch-not-diode",
        "`catch:` names `.eff`, a Number; a catch diode is a part with a `dc diode` statement",
    );
}

#[test]
fn a_catch_diode_that_is_a_tail() {
    one_of(
        &dual(".catch", "", ".catch: 1..2 x Dio"),
        "07-dc-catch-tail",
        "`catch:` names `.catch`, a tail of 1..2 parts; a regulator has one catch diode",
    );
}

#[test]
fn one_diode_named_by_two_regulators() {
    let src = dual(".catch", ", catch: .catch", ONE_CATCH);
    one_of(
        &src,
        "07-dc-catch-twice",
        "`.catch` is the catch diode of two switching regulators (lines 12 and 15); give each its own",
    );
}

#[test]
fn only_a_switching_regulator_has_a_catch() {
    let checked = fragment(&ldo(
        "dc linear_regulator(input: .vin, output: .vout, catch: .quiescent)",
    ));
    assert!(
        checked.diagnostics.iter().any(|d| d.rule == "07-dc-operand"),
        "{}",
        checked.render()
    );
}
