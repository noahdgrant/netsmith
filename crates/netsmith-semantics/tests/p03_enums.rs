//! Enums (page 03; WP4): variants, fields, the values of an enum member, and page 12's
//! wrong kind of value.
//!
//! Two of the spec's messages are not matched word for word, for the owner to settle:
//! - Page 03 lists AssemblyMode's variants as "Fab, Hand, None and Consigned", but page 12
//!   declares them `Fab`, `Consigned`, `Hand`, `None`. The message lists them in the order the
//!   enum declares them. The spec's message, on one line:
//!
//! AssemblyMode has no variant `Hnad`; its variants are Fab, Hand, None and Consigned; did you mean `Hand`?
//!
//! - Page 12 writes the wrong kind of value without backticks around the variant
//!   (`` `.kind` holds a PartKind; write PartKind::Capacitor ``), and page 03 with them
//!   (`` `.assembly` holds an AssemblyMode; write `AssemblyMode::Hand` ``). The two are one
//!   rule, so both take page 03's spelling.
//!
//! Awaiting the owner's review (no table row gives these messages): a variant's block that
//! states something other than a field, a field given twice, a variant written twice, a name
//! before `::` that is not an enum, and one variant where a set member is stated.

use netsmith_semantics::Checked;
use netsmith_semantics::ir::Value;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "03-no-variant",
    "03-bare-variant",
    "03-enum-value",
    "03-wrong-enum",
    "03-variant-order",
    "03-missing-field",
    "03-field-constant",
    "03-field-value",
    "03-not-a-field",
    "03-field-twice",
    "03-variant-twice",
    "03-not-an-enum",
    "03-set-value",
];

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

fn clean(src: &str) {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

const COLOR: &str = "
enum Color {
    Red
    Green
    Blue
    White
}
";

const DIELECTRIC: &str = "
enum Dielectric {
    .temp_min: Temperature
    .temp_max: Temperature

    C0G { .temp_min &= -55degC; .temp_max &= 125degC }
    X5R { .temp_min &= -55degC; .temp_max &= 85degC }
    X7R { .temp_min &= -55degC; .temp_max &= 125degC }
}
";

fn with(enums: &[&str], src: &str) -> String {
    format!("{}{src}", enums.concat())
}

#[test]
fn a_variant_the_enum_lacks() {
    assert_eq!(
        one("part P {\n    .assembly &= AssemblyMode::Hnad\n}\n"),
        (
            "AssemblyMode has no variant `Hnad`; its variants are Fab, Consigned, Hand and None; did you mean `Hand`?"
                .into(),
            "03-no-variant"
        )
    );
}

#[test]
fn a_bare_variant() {
    let src = with(&[COLOR], "module M {\n    .color: Color\n    .color &= Red\n}\n");
    assert_eq!(
        one(&src),
        (
            "`Red` is not a member here; a variant of Color is written `Color::Red`".into(),
            "03-bare-variant"
        )
    );
}

#[test]
fn text_where_a_variant_belongs() {
    assert_eq!(
        one("part P {\n    .assembly &= \"hand\"\n}\n"),
        (
            "`.assembly` holds an AssemblyMode; write `AssemblyMode::Hand`".into(),
            "03-enum-value"
        )
    );
}

/// Page 12's row: the same rule as page 03's text where a variant belongs.
#[test]
fn the_wrong_kind_of_value() {
    assert_eq!(
        one("part P {\n    .kind &= \"capacitor\"\n}\n"),
        (
            "`.kind` holds a PartKind; write `PartKind::Capacitor`".into(),
            "03-enum-value"
        )
    );
}

#[test]
fn a_variant_of_the_wrong_enum() {
    let src = with(
        &[COLOR, DIELECTRIC],
        "module M {\n    .color: Color\n    .color &= Dielectric::X7R\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "`.color` holds a Color, but `Dielectric::X7R` is a Dielectric".into(),
            "03-wrong-enum"
        )
    );
}

#[test]
fn an_order_on_variants() {
    let src = with(&[COLOR], "module M {\n    .color: Color\n    .color <= Color::Red\n}\n");
    assert_eq!(
        one(&src),
        (
            "variants have no order; compare them with == or in".into(),
            "03-variant-order"
        )
    );
}

#[test]
fn a_variant_that_misses_a_field() {
    let src = "enum Dielectric {
    .temp_min: Temperature
    .temp_max: Temperature
    X5R { .temp_min &= -55degC }
}
";
    assert_eq!(
        one(src),
        (
            "`Dielectric::X5R` gives no `.temp_max`; every variant gives every field".into(),
            "03-missing-field"
        )
    );
}

#[test]
fn a_field_that_is_not_a_constant() {
    let src = "enum Dielectric {
    .temp_min: Temperature
    .temp_max: Temperature
    X5R { .temp_min &= -55degC; .temp_max &= .other }
}
";
    assert_eq!(
        one(src),
        ("a variant's field is a constant".into(), "03-field-constant")
    );
}

#[test]
fn a_field_that_is_not_a_value() {
    let src = "enum Bad {\n    .pin: Pin\n    A\n}\n";
    assert_eq!(
        one(src),
        (
            "an enum's field is a value, not a pin or a part".into(),
            "03-field-value"
        )
    );
}

#[test]
fn a_field_of_the_wrong_type() {
    let src = "enum SimClass {\n    .supply: Voltage\n    A { .supply &= 4.5A..5.5A }\n}\n";
    assert_eq!(
        one(src),
        (
            ".supply holds V, but this value is A".into(),
            "01-member-type"
        )
    );
}

#[test]
fn a_variant_narrows_only_its_fields_once() {
    let src = "enum SimClass {\n    .supply: Voltage\n    A { .supply &= 4.5V..5.5V; .other &= 1V }\n}\n";
    assert_eq!(
        one(src),
        (
            "`SimClass::A` states `.other`, which is not a field; a variant gives only its enum's fields, with &="
                .into(),
            "03-not-a-field"
        )
    );
    let src = "enum SimClass {\n    .supply: Voltage\n    A { .supply &= 4.5V..5.5V; .supply &= 5V }\n}\n";
    assert_eq!(
        one(src),
        (
            "`SimClass::A` gives `.supply` twice; a variant gives each field once".into(),
            "03-field-twice"
        )
    );
    let src = "enum SimClass {\n    .supply: Voltage\n    A { .supply ?= 5V }\n}\n";
    assert_eq!(one(src).1, "03-not-a-field");
    let src = "enum E {\n    A\n    A\n}\n";
    assert_eq!(
        one(src),
        (
            "`A` is already a variant of E".into(),
            "03-variant-twice"
        )
    );
}

#[test]
fn the_fields_are_in_the_program() {
    let checked = fragment(DIELECTRIC);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let d = p
        .enums
        .iter()
        .find(|e| e.name == "Dielectric")
        .expect("Dielectric");
    let fields: Vec<&str> = d.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(fields, ["temp_min", "temp_max"]);
    let x5r = &d.variants[1];
    assert_eq!(x5r.name, "X5R");
    let Some(Value::Range(max)) = &x5r.values[1] else {
        panic!("a range: {:?}", x5r.values);
    };
    assert!((max.lo.expect("an end") - 358.15).abs() < 1e-9, "{max:?}");
}

#[test]
fn reading_a_field_and_narrowing_to_a_set() {
    clean(&with(
        &[DIELECTRIC],
        "part Capacitor {
    .dielectric: Dielectric
    .lowest: Temperature
    .lowest ?= .dielectric.temp_min
}
module M {
    .c: Capacitor { .dielectric &= Dielectric::{X5R, X7R} }
    .ok: Bool
    .ok == (.c.dielectric in Dielectric::{X5R, X7R})
    .same: Bool
    .same == (.c.dielectric == Dielectric::X7R)
}
",
    ));
}

#[test]
fn a_set_member_is_stated_with_a_set() {
    let sim = "enum SimClass {\n    .supply: Voltage\n    A { .supply &= 4.5V..5.5V }\n    B { .supply &= 2.7V..3.3V }\n    C { .supply &= 1.62V..1.98V }\n}\n";
    clean(&format!(
        "{sim}module M {{\n    .classes: {{SimClass}}\n    .classes &= SimClass::{{B, C}}\n    .b: Bool\n    .b == (SimClass::B in .classes)\n}}\n"
    ));
    assert_eq!(
        one(&format!(
            "{sim}module M {{\n    .classes: {{SimClass}}\n    .classes &= SimClass::B\n}}\n"
        )),
        (
            "`.classes` holds a set of SimClass variants, and `SimClass::B` is one variant; write the set, `SimClass::{B}`"
                .into(),
            "03-set-value"
        )
    );
}

#[test]
fn a_name_before_the_colons_that_is_not_an_enum() {
    assert_eq!(
        one("interface Rail {}\nmodule M {\n    .on: Bool\n    .on == (Rail::Pos == .on)\n}\n").1,
        "03-not-an-enum"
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

#[test]
fn a_variant_block_holds_constant_fields_only() {
    // Page 03 rule 5: a variant gives its fields constants, so an aggregate, a check or an
    // accept there is refused once, and binds nothing.
    let agg = "enum E {\n    .n: Number\n    A { .n &= count(x in {1, 2}: x > 1) }\n}\n";
    let checked = fragment(agg);
    assert_eq!(
        checked.diagnostics.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(),
        ["a variant's field is a constant"],
        "{}",
        checked.render()
    );
    let check = "enum E {\n    .n: Number\n    A {\n        .n &= 1\n        check .n > 0 else error \"no\"\n    }\n}\n";
    let checked = fragment(check);
    assert_eq!(
        checked.diagnostics.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(),
        ["`E::A` states something other than a field; a variant gives only its enum's fields, with &="],
        "{}",
        checked.render()
    );
}
