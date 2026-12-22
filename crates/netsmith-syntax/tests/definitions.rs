//! Items: definitions (page 06), enums (page 03), functions (page 11), imports and doc
//! comments (page 13).

use crate::common::{file, file_errors, fragment};

#[test]
fn every_kind_of_definition() {
    for kind in ["part", "interface", "generic", "module", "board", "system"] {
        assert_eq!(
            file(&format!("{kind} Name {{\n    .x: Voltage\n}}\n")),
            format!("({kind} Name {{ (decl .x: Voltage) }})")
        );
    }
    assert_eq!(file("module Empty {}"), "(module Empty {})");
}

#[test]
fn definitions_take_type_parameters_and_provide_generics() {
    assert_eq!(
        file("module Buck<Ic: BuckIc> provides BuckConverter {\n    .ic: Ic\n}"),
        "(module Buck <Ic: BuckIc> provides (BuckConverter) { (decl .ic: Ic) })"
    );
    assert_eq!(
        file("part AcmeCoax provides CoaxReceptacle, RfConnector { }"),
        "(part AcmeCoax provides (CoaxReceptacle RfConnector) {})"
    );
    assert_eq!(
        file("module Pair<A: Ga, B: Gb> { }"),
        "(module Pair <A: Ga, B: Gb> {})"
    );
    assert_eq!(
        file("interface JlcTwoLayer1oz provides TwoLayer { }"),
        "(interface JlcTwoLayer1oz provides (TwoLayer) {})"
    );
    assert_eq!(
        file_errors("module Buck<Ic> { }"),
        ["expected `:` and the generic the parameter provides (`<Ic: BuckIc>`), found `>`"]
    );
}

#[test]
fn page_06_example() {
    let src = r#"
/// A power rail: what is joined, not bought.
interface Rail {
    .pos: Pin
    .neg: Pin
    .voltage: Voltage
    .current: Current own
}

board Supply {
    .process: TwoLayer                     // a generic: the solver picks a fabricator's process
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }   // an interface: a bundle
    .reg: BuckConverter { .vout.voltage &= 3.3V +/- 3% }          // a generic: the solver picks a provider
    .header: Header1x2                     // a part: that part
}
"#;
    assert_eq!(
        file(src),
        "(doc \"A power rail: what is joined, not bought.\" (interface Rail { (decl .pos: Pin); (decl .neg: Pin); (decl .voltage: Voltage); (decl .current: (own Current)) }))\n\
         (board Supply { (decl .process: TwoLayer); (decl .input: Rail { (&= .voltage (+/- 12V 10%)); (&= .pos.net \"VIN\") }); (decl .reg: BuckConverter { (&= .vout.voltage (+/- 3.3V 3%)) }); (decl .header: Header1x2) })"
    );
}

#[test]
fn a_plain_enum() {
    assert_eq!(
        file("/// An LED's colour.\nenum Color {\n    Red\n    Green\n    /// A doc on a variant.\n    Blue\n}"),
        "(doc \"An LED's colour.\" (enum Color Red Green (doc \"A doc on a variant.\" Blue)))"
    );
    assert_eq!(
        file("enum PinKind {\n    Power; Input; Output\n}"),
        "(enum PinKind Power Input Output)"
    );
    // Page 11's example separates variants with commas.
    assert_eq!(
        file("enum Enable { Tied, External }"),
        "(enum Enable Tied External)"
    );
}

#[test]
fn an_enum_with_fields_and_variant_blocks() {
    let src = "enum Dielectric {
    .temp_min: Temperature
    .temp_max: Temperature

    /// Murata C03E (2019-11-22) p.2.
    C0G { .temp_min &= -55degC; .temp_max &= 125degC }
    /// Yageo X7R datasheet V.26 (2024-11-19) p.14.
    X7R { .temp_min &= -55degC; .temp_max &= 125degC }
}";
    assert_eq!(
        file(src),
        "(enum Dielectric (decl .temp_min: Temperature) (decl .temp_max: Temperature) \
         (doc \"Murata C03E (2019-11-22) p.2.\" (variant C0G { (&= .temp_min -55degC); (&= .temp_max 125degC) })) \
         (doc \"Yageo X7R datasheet V.26 (2024-11-19) p.14.\" (variant X7R { (&= .temp_min -55degC); (&= .temp_max 125degC) })))"
    );
}

#[test]
fn functions() {
    assert_eq!(
        file("/// Two resistances in parallel.\nfn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)"),
        "(doc \"Two resistances in parallel.\" (fn parallel (a: Resistance, b: Resistance) Resistance (/ (* a b) (paren (+ a b)))))"
    );
    assert_eq!(
        file("fn tau(r: Resistance, c: Capacitance): Time = r * c"),
        "(fn tau (r: Resistance, c: Capacitance) Time (* r c))"
    );
    assert_eq!(
        file("fn total(cs: 1..8 x Capacitor): Capacitance = sum(c in cs: c.capacitance)"),
        "(fn total (cs: (x (.. 1 8) Capacitor)) Capacitance (sum c cs c.capacitance))"
    );
    assert_eq!(file("fn one(): Number = 1"), "(fn one () Number 1)");
}

#[test]
fn imports() {
    assert_eq!(
        file("import std::parts::passive::Capacitor\nimport std::parts::passive::{Resistor, Led}\nimport src::power::Bypassed"),
        "(import std::parts::passive Capacitor)\n(import std::parts::passive {Resistor Led})\n(import src::power Bypassed)"
    );
    assert_eq!(
        file("import a::b::{\n    C,\n    D,\n}"),
        "(import a::b {C D})"
    );
    assert_eq!(
        file_errors("import Rail"),
        ["an import names a module and one or more of its names: `import std::parts::passive::Capacitor`"]
    );
}

#[test]
fn the_file_doc_comes_first() {
    assert_eq!(
        file("//! Power stages.\n//! Two lines.\n\nmodule M {}"),
        "(file-doc \"Power stages.\\nTwo lines.\")\n(module M {})"
    );
    assert_eq!(
        file_errors("module M {}\n//! Late.\nmodule N {}"),
        ["a file's doc comment (`//!`) comes first in the file, before anything else"]
    );
}

#[test]
fn a_doc_comment_documents_the_line_after_it() {
    assert_eq!(
        file_errors("/// Nothing here.\n\nmodule M {}"),
        ["a doc comment goes on the line before what it documents"]
    );
    assert_eq!(
        file_errors("module M {\n    .x: Voltage\n    /// At the end.\n}"),
        ["a doc comment goes on the line before what it documents"]
    );
    assert_eq!(
        file("module M {\n    /// The x.\n    .x: Voltage\n}"),
        "(module M { (doc \"The x.\" (decl .x: Voltage)) })"
    );
}

#[test]
fn a_fragment_holds_items_and_statements() {
    assert_eq!(
        fragment("enum Color { Red }\n.led: Led { .color &= Color::Red }\nmodule M {}"),
        "(enum Color Red)\n(decl .led: Led { (&= .color Color::Red) })\n(module M {})"
    );
}

#[test]
fn a_statement_is_not_an_item() {
    assert_eq!(
        file_errors(".x: Voltage\nmodule M {}"),
        ["expected a definition (part, interface, generic, module, board or system), an enum, a function or an import, found `.`"]
    );
}

#[test]
fn every_item_has_its_span() {
    let src = "module A {}\n\nenum B { X }\n";
    let (f, _) = netsmith_syntax::parse_file(src);
    let texts: Vec<&str> = f.items.iter().map(|i| i.span.text(src)).collect();
    assert_eq!(texts, ["module A {}", "enum B { X }"]);
}
