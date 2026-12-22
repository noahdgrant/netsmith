//! A part's tables: pin tables (pages 07, 07b), order codes (pages 07, 08), offers (page 07b),
//! the DC statement (pages 07, 14) and the support section (page 06).

use crate::common::{errors, file, file_errors, stmt};
use netsmith_syntax::{parse_file, print};

/// The errors of `statement` in a part, which a declaration follows; and the part printed,
/// which shows what was kept and that the declaration after it was read.
fn in_part(statement: &str) -> (Vec<String>, String) {
    let src = format!("part P {{\n    {statement}\n    .after: Voltage\n}}\npart Q {{}}");
    let printed = print::file(&parse_file(&src).0);
    (file_errors(&src), printed)
}

// ---------------------------------------------------------------------------------------------
// Pin tables
// ---------------------------------------------------------------------------------------------

#[test]
fn a_pin_table_names_its_packages() {
    assert_eq!(
        stmt(
            "pins \"SOT-23-5\" \"SOT-353\" {\n    //  pin  kind  name  pads\n    .vin.pos power \"IN\" \"1\"\n    .vin.neg power \"GND\" \"2\"\n}"
        ),
        "(pins (\"SOT-23-5\" \"SOT-353\") (row .vin.pos power \"IN\" \"1\") (row .vin.neg power \"GND\" \"2\"))"
    );
}

#[test]
fn a_pin_table_with_no_package_holds_for_every_package() {
    assert_eq!(
        stmt("pins { .a passive \"A\" \"1\"; .b passive \"B\" \"2\" }"),
        "(pins () (row .a passive \"A\" \"1\") (row .b passive \"B\" \"2\"))"
    );
    assert_eq!(stmt("pins {}"), "(pins () )");
}

#[test]
fn every_pin_kind_is_read() {
    for kind in [
        "power",
        "input",
        "output",
        "bidirectional",
        "tri_state",
        "open_drain",
        "passive",
        "no_connect",
    ] {
        assert_eq!(
            stmt(&format!("pins {{ .p {kind} \"P\" \"1\" }}")),
            format!("(pins () (row .p {kind} \"P\" \"1\"))")
        );
    }
}

#[test]
fn a_pin_may_have_several_pads() {
    assert_eq!(
        stmt("pins { .vin.neg power \"GND\" \"4\" \"9\" \"EP\" }"),
        "(pins () (row .vin.neg power \"GND\" \"4\" \"9\" \"EP\"))"
    );
}

#[test]
fn the_words_after_the_pads() {
    assert_eq!(
        stmt(
            "pins \"SOT-23-5\" {\n    .en input \"EN\" \"3\" may_float\n    .ep passive \"EP\" \"9\" must_join\n    .vout.pos power \"OUT\" \"5\" abs_max 6V from .vin.neg\n    .io bidirectional \"IO\" \"6\" abs_min -0.3V abs_max 3.6V from .vss may_float\n}"
        ),
        "(pins (\"SOT-23-5\") (row .en input \"EN\" \"3\" may_float) (row .ep passive \"EP\" \"9\" must_join) (row .vout.pos power \"OUT\" \"5\" (abs_max 6V) (from .vin.neg)) (row .io bidirectional \"IO\" \"6\" (abs_min -0.3V) (abs_max 3.6V) (from .vss) may_float))"
    );
}

#[test]
fn a_row_puts_its_pin_in_pools() {
    assert_eq!(
        stmt(
            "pins \"QFN-32\" {\n    .p00 bidirectional \"P0.00\" \"1\"   in App, Net\n    .p02 bidirectional \"P0.02\" \"3\"   in App, Analog \"AIN0\"\n    .pa5 bidirectional \"PA5\"   \"11\"\n}"
        ),
        "(pins (\"QFN-32\") (row .p00 bidirectional \"P0.00\" \"1\" (in App, Net)) (row .p02 bidirectional \"P0.02\" \"3\" (in App, Analog \"AIN0\")) (row .pa5 bidirectional \"PA5\" \"11\"))"
    );
    // Pools and the other words, in either order.
    assert_eq!(
        stmt("pins { .p01 bidirectional \"P0.01\" \"2\" in App abs_max 3.6V from .vss }"),
        "(pins () (row .p01 bidirectional \"P0.01\" \"2\" (abs_max 3.6V) (from .vss) (in App)))"
    );
}

#[test]
fn the_spec_example_part_parses() {
    let src = r#"
/// A fixed-output LDO in two packages. Invented.
part Ldo9 {
    .designator &= "U"
    .vin: Rail
    .vout: Rail
    dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)

    pins "DFN-8-EP" {
        .vout.pos power      "OUT"   "1" "2"
        .vin.pos  power      "IN"    "7" "8"   abs_max 6V from .vin.neg
    }

    order (.mpn, .package, .vout.voltage, .dropout, .quiescent_current) {
        "LDO9-33-DFN" "DFN-8-EP" 3.3V +/- 2% ..250mV 1uA..5uA  source "Acme LDO9 rev. C, p.3"
        "LDO9-33-SOT" "SOT-23-5" 3.3V +/- 2% ..250mV 1uA..5uA  source "Acme LDO9 rev. C, p.3"
    }
}
"#;
    let printed = file(src);
    assert!(
        printed.contains("(dc linear_regulator input: .vin, output: .vout, quiescent: .quiescent_current)"),
        "{printed}"
    );
    assert!(
        printed.contains("(pins (\"DFN-8-EP\") (row .vout.pos power \"OUT\" \"1\" \"2\") (row .vin.pos power \"IN\" \"7\" \"8\" (abs_max 6V) (from .vin.neg)))"),
        "{printed}"
    );
    assert!(
        printed.contains("(order (.mpn .package .vout.voltage .dropout .quiescent_current) (row \"LDO9-33-DFN\" \"DFN-8-EP\" (+/- 3.3V 2%) (.. _ 250mV) (.. 1uA 5uA) (source \"Acme LDO9 rev. C, p.3\")) (row \"LDO9-33-SOT\""),
        "{printed}"
    );
}

#[test]
fn errors_of_a_pin_row() {
    let cases = [
        (
            "pins { .p inout \"P\" \"1\" }",
            "`inout` is not a pin kind; a pin is power, input, output, bidirectional, tri_state, open_drain, passive or no_connect",
        ),
        (
            "pins { .p \"P\" \"1\" }",
            "expected the pin's kind (power, input, output, bidirectional, tri_state, open_drain, passive or no_connect), found text",
        ),
        (
            "pins { .p input 3 }",
            "expected the name the datasheet prints for the pin (`\"EN\"`), found `3`",
        ),
        (
            "pins { .p input \"P\" }",
            "expected the pin's pads after its name (`.en input \"EN\" \"3\"`), found `}`",
        ),
        (
            "pins { p input \"P\" \"1\" }",
            "expected the pin's path (`.en`) to begin the row, found `p`",
        ),
        (
            "pins { .p input \"P\" \"1\" optional }",
            "write `may_float`: `optional` is for values (page 04)",
        ),
        (
            "pins { .p input \"P\" \"1\" required }",
            "write `must_join`",
        ),
        (
            "pins { .p input \"P\" \"1\" fn GPIO }",
            "a pin's functions are the pools it is in: `in App, Analog \"AIN0\"`",
        ),
        (
            "pins { .p input \"P\" \"1\" may_float \"2\" }",
            "a pin's pads come right after its name, before the words of the row",
        ),
        (
            "pins { .p input \"P\" \"1\" abs_max 3V wobbly }",
            "expected the end of the row, or one of may_float, must_join, abs_min, abs_max, from or in, found `wobbly`",
        ),
        (
            "pins { .p input \"P\" \"1\" in App in Net }",
            "a pin's pools follow one `in`: `in App, Analog \"AIN0\"`",
        ),
        (
            "pins { .p input \"P\" \"1\" in }",
            "expected a pool's name (`in App`), found `}`",
        ),
        (
            "pins { .p input \"P\" \"1\" abs_max 3V from }",
            "`from` names the pin the limits are against: `from .vin.neg`",
        ),
        (
            "pins SOT23 { .p input \"P\" \"1\" }",
            "expected a package (`\"SOT-23-5\"`) or `{` and the pin table's rows, found `SOT23`",
        ),
    ];
    for (src, message) in cases {
        assert_eq!(errors(src), [message], "{src}");
    }
}

#[test]
fn a_bad_row_is_skipped_and_the_table_goes_on() {
    let (errs, printed) = in_part(
        "pins \"SOT-23-5\" {\n        .a passive \"A\" \"1\"\n        .b wobble \"B\" \"2\"\n        .c passive \"C\" \"3\" may_float\n    }",
    );
    assert_eq!(
        errs,
        ["`wobble` is not a pin kind; a pin is power, input, output, bidirectional, tri_state, open_drain, passive or no_connect"]
    );
    assert_eq!(
        printed,
        "(part P { (pins (\"SOT-23-5\") (row .a passive \"A\" \"1\") (row .c passive \"C\" \"3\" may_float)); (decl .after: Voltage) })\n(part Q {})"
    );
}

#[test]
fn a_table_that_is_not_closed() {
    let errs = errors("pins { .a passive \"A\" \"1\"");
    assert_eq!(errs, ["this `{` is not closed"]);
}

#[test]
fn a_bad_header_skips_the_statement() {
    let (errs, printed) = in_part("pins 5 { .a passive \"A\" \"1\" }");
    assert_eq!(
        errs,
        ["expected a package (`\"SOT-23-5\"`) or `{` and the pin table's rows, found `5`"]
    );
    assert_eq!(
        printed,
        "(part P { <error>; (decl .after: Voltage) })\n(part Q {})"
    );
}

// ---------------------------------------------------------------------------------------------
// Order codes
// ---------------------------------------------------------------------------------------------

#[test]
fn order_rows_give_cells_and_a_source() {
    assert_eq!(
        stmt(
            "order (.mpn, .manufacturer, .package, .vout.voltage, .gnss) {\n    \"LDO9-33-DFN\"   \"Acme\"  \"DFN-8-EP\"  3.3V +/- 2%  false   source \"rev. C, p.3\"\n    \"LDO9-50-SOT\"   \"Acme\"  \"SOT-23-5\"  5V +/- 2%    true    source \"rev. C, p.3\"\n}"
        ),
        "(order (.mpn .manufacturer .package .vout.voltage .gnss) (row \"LDO9-33-DFN\" \"Acme\" \"DFN-8-EP\" (+/- 3.3V 2%) false (source \"rev. C, p.3\")) (row \"LDO9-50-SOT\" \"Acme\" \"SOT-23-5\" (+/- 5V 2%) true (source \"rev. C, p.3\")))"
    );
}

#[test]
fn a_cell_is_any_value_of_page_01() {
    assert_eq!(
        stmt(
            "order (.mpn, .a, .b, .c, .d, .e, .f) {\n    \"X\" ..250mV 1uA..5uA 1.8V.. -40degC Dielectric::X7R linear { 0V: 1, 5V: 0.5 } source \"s\"\n}"
        ),
        "(order (.mpn .a .b .c .d .e .f) (row \"X\" (.. _ 250mV) (.. 1uA 5uA) (.. 1.8V _) -40degC Dielectric::X7R (linear (0V 1) (5V 0.5)) (source \"s\")))"
    );
}

#[test]
fn a_row_may_end_with_supplier_codes() {
    assert_eq!(
        stmt(
            "order (.mpn, .package) {\n    \"LDO9-33-DFN\" \"DFN-8-EP\" source \"rev. C, p.3\" lcsc \"C25804\" basic\n    \"LDO9-33-SOT\" \"SOT-23-5\" source \"rev. C, p.3\" lcsc \"C25805\" digikey \"LDO9-ND\" mouser \"123-LDO9\"\n    \"LDO9-50-SOT\" \"SOT-23-5\" source \"rev. C, p.3\" lcsc \"C25806\" extended mouser \"124-LDO9\"\n}"
        ),
        "(order (.mpn .package) (row \"LDO9-33-DFN\" \"DFN-8-EP\" (source \"rev. C, p.3\") (lcsc \"C25804\" basic)) (row \"LDO9-33-SOT\" \"SOT-23-5\" (source \"rev. C, p.3\") (lcsc \"C25805\") (digikey \"LDO9-ND\") (mouser \"123-LDO9\")) (row \"LDO9-50-SOT\" \"SOT-23-5\" (source \"rev. C, p.3\") (lcsc \"C25806\" extended) (mouser \"124-LDO9\")))"
    );
    assert_eq!(
        stmt("order (.mpn) { \"X\" source \"s\" lcsc \"C1\" preferred }"),
        "(order (.mpn) (row \"X\" (source \"s\") (lcsc \"C1\" preferred)))"
    );
}

#[test]
fn the_header_may_break_across_lines() {
    assert_eq!(
        stmt("order (.mpn, .manufacturer,\n       .resistance)\n    from \"resistor\""),
        "(order (.mpn .manufacturer .resistance) from \"resistor\")"
    );
    assert_eq!(
        stmt(
            "order (.mpn, .manufacturer, .capacitance, .bias_ratio, .max_voltage, .package, .dielectric,\n       .esr, .capacitance_at_end_of_life, .esr_growth) from \"capacitor\""
        ),
        "(order (.mpn .manufacturer .capacitance .bias_ratio .max_voltage .package .dielectric .esr .capacitance_at_end_of_life .esr_growth) from \"capacitor\")"
    );
    assert_eq!(
        stmt("order (\n    .mpn,\n    .package,\n) { \"X\" \"0402\" source \"s\" }"),
        "(order (.mpn .package) (row \"X\" \"0402\" (source \"s\")))"
    );
}

#[test]
fn errors_of_an_order_table() {
    let cases = [
        (
            "order .mpn from \"r\"",
            "expected `(` and the members the rows give (`order (.mpn, .package)`), found `.`",
        ),
        (
            "order () from \"r\"",
            "an order table names the members its rows give: `order (.mpn, .package)`",
        ),
        (
            "order (mpn) from \"r\"",
            "expected a member of the part (`.mpn`) as a column, found `mpn`",
        ),
        (
            "order (.mpn .package) from \"r\"",
            "expected `,` or `)`, found `.`",
        ),
        (
            "order (.mpn) from resistor",
            "expected the name of a catalog file (`from \"resistor\"`), found `resistor`",
        ),
        (
            "order (.mpn) from",
            "`from` names a catalog file: `from \"resistor\"`",
        ),
        (
            "order (.mpn) \"resistor\"",
            "expected `{` and the rows, or `from` and a catalog file (`from \"resistor\"`), found text",
        ),
        (
            "order (.mpn) { \"X\" \"Y\" }",
            "every order code states its source",
        ),
        (
            "order (.mpn) { \"X\" lcsc \"C1\" }",
            "every order code states its source",
        ),
        (
            "order (.mpn) { \"X\" source }",
            "`source` names where the row was read: `source \"Acme LDO9 datasheet rev. C, p.3\"`",
        ),
        (
            "order (.mpn) { \"X\" source 5 }",
            "expected the row's source as text (`source \"... p.3\"`), found `5`",
        ),
        (
            "order (.mpn) { \"X\" source \"a\" source \"b\" }",
            "a row states one source; put every reference in its text",
        ),
        (
            "order (.mpn) { \"X\" source \"a\" farnell \"F1\" }",
            "`farnell` is not a supplier; a row's supplier codes are lcsc, digikey or mouser: `lcsc \"C25804\" basic`",
        ),
        (
            "order (.mpn) { \"X\" source \"a\" lcsc }",
            "expected the part's number at lcsc as text (`lcsc \"C25804\"`), found `}`",
        ),
        (
            "order (.mpn) { \"X\" source \"a\" lcsc \"C1\" cheap }",
            "`cheap` is not a supplier's class; it is basic, preferred or extended",
        ),
        (
            "order (.mpn) { \"X\" source \"a\" 5 }",
            "expected the end of the row, or a supplier's code (`lcsc \"C25804\"`), found `5`",
        ),
    ];
    for (src, message) in cases {
        assert_eq!(errors(src), [message], "{src}");
    }
}

#[test]
fn a_row_with_no_source_is_reported_on_the_row_and_the_rest_are_kept() {
    let src = "part P {\n    order (.mpn) {\n        \"A\" source \"s\"\n        \"B\"\n        \"C\" source \"s\"\n    }\n    .after: Voltage\n}";
    let (f, diags) = parse_file(src);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].message, "every order code states its source");
    assert_eq!(&src[diags[0].span.start..diags[0].span.end], "\"B\"");
    assert_eq!(
        print::file(&f),
        "(part P { (order (.mpn) (row \"A\" (source \"s\")) (row \"C\" (source \"s\"))); (decl .after: Voltage) })"
    );
}

#[test]
fn a_bad_cell_is_reported_and_the_table_goes_on() {
    let (errs, printed) = in_part(
        "order (.mpn, .d) {\n        \"A\" Dielectric::5 source \"s\"\n        \"B\" Dielectric::X7R source \"s\"\n    }",
    );
    assert_eq!(errs, ["expected a variant after `::`, found `5`"]);
    assert!(
        printed.contains("(order (.mpn .d) (row \"B\" Dielectric::X7R (source \"s\"))); (decl .after: Voltage)"),
        "{printed}"
    );
}

#[test]
fn a_lexer_error_in_a_cell_keeps_the_row() {
    // `3.3 V` is page 01's error, and the lexer reads it as `3.3V`.
    let (errs, printed) = in_part("order (.mpn, .v) {\n        \"A\" 3.3 V source \"s\"\n    }");
    assert_eq!(errs, ["write the unit right after the number: 3.3V"]);
    assert!(
        printed.contains("(order (.mpn .v) (row \"A\" 3.3V (source \"s\")))"),
        "{printed}"
    );
}

#[test]
fn a_bad_header_skips_the_order_statement() {
    let (errs, printed) = in_part("order (.mpn, 5) {\n        \"A\" source \"s\"\n    }");
    assert_eq!(
        errs,
        ["expected a member of the part (`.mpn`) as a column, found `5`"]
    );
    assert_eq!(
        printed,
        "(part P { <error>; (decl .after: Voltage) })\n(part Q {})"
    );
}

// ---------------------------------------------------------------------------------------------
// Offers
// ---------------------------------------------------------------------------------------------

#[test]
fn an_offer_on_a_pool() {
    assert_eq!(
        stmt("offer .gpio: Pin bidirectional on App"),
        "(offer .gpio: (Pin bidirectional) on App)"
    );
    assert_eq!(
        stmt("offer .adc: Pin input on Analog"),
        "(offer .adc: (Pin input) on Analog)"
    );
    assert_eq!(
        stmt("offer .uart0: Uart { .role &= UartRole::Dte } on App"),
        "(offer .uart0: Uart { (&= .role UartRole::Dte) } on App)"
    );
    assert_eq!(stmt("offer .uart1: Uart on App"), "(offer .uart1: Uart on App)");
}

#[test]
fn an_offer_of_a_group() {
    assert_eq!(
        stmt("offer .serial: 2 x Uart { .role &= UartRole::Dte } on App"),
        "(offer .serial: (x 2 Uart) { (&= .role UartRole::Dte) } on App)"
    );
}

#[test]
fn an_offer_with_its_lines_pins() {
    assert_eq!(
        stmt(
            "offer .spi1: Spi { .role &= SpiRole::Master } {\n    .sclk on .pa5, .pb3\n    .mosi on .pa7, .pb5\n    .miso on .pa6\n}"
        ),
        "(offer .spi1: Spi { (&= .role SpiRole::Master) } (lines (.sclk on .pa5 .pb3) (.mosi on .pa7 .pb5) (.miso on .pa6)))"
    );
    assert_eq!(
        stmt("offer .uart1: Uart { .tx on .pa2, .pb6; .rx on .pa3 }"),
        "(offer .uart1: Uart (lines (.tx on .pa2 .pb6) (.rx on .pa3)))"
    );
    assert_eq!(
        stmt("offer .uart1: Uart {\n    .tx on .pa2\n}"),
        "(offer .uart1: Uart (lines (.tx on .pa2)))"
    );
}

#[test]
fn errors_of_an_offer() {
    let cases = [
        (
            "offer gpio: Pin on App",
            "expected the offer's name (`offer .uart0: Uart on App`), found `gpio`",
        ),
        (
            "offer .gpio Pin on App",
            "expected `:` and the offered type, found `Pin`",
        ),
        (
            "offer .gpio: Pin input",
            "an offer says where its lines go: `on App`, or a block of `.line on .pin, ...`; found the end of the file",
        ),
        (
            "offer .gpio: Pin input on",
            "expected the pool the offer's lines go on (`on App`), found the end of the file",
        ),
        (
            "offer .u: Uart { .role &= UartRole::Dte }",
            "an offer says where its lines go: `on App`, or a block of `.line on .pin, ...`; found the end of the file",
        ),
        (
            "offer .uart0: Uart { .tx output on .pa2 }",
            "a line's kind is the interface's; drop 'output'",
        ),
        (
            "offer .u: Uart { .r &= 1 } { .tx .pa2 }",
            "expected `on` and the pins the line may go on (`.sclk on .pa5, .pb3`), found `.`",
        ),
        (
            "offer .u: Uart { .r &= 1 } { .tx on pa2 }",
            "expected a pin of the part (`.pa5`), found `pa2`",
        ),
        (
            "offer .u: Uart { .r &= 1 } { tx on .pa2 }",
            "expected a line of the offer and its pins (`.sclk on .pa5`), found `tx`",
        ),
    ];
    for (src, message) in cases {
        assert_eq!(errors(src), [message], "{src}");
    }
}

#[test]
fn a_bad_line_is_skipped_and_the_offer_goes_on() {
    let (errs, printed) = in_part(
        "offer .spi1: Spi {\n        .sclk on .pa5\n        .miso output on .pa6\n        .mosi on .pa7\n    }",
    );
    assert_eq!(errs, ["a line's kind is the interface's; drop 'output'"]);
    assert_eq!(
        printed,
        "(part P { (offer .spi1: Spi (lines (.sclk on .pa5) (.mosi on .pa7))); (decl .after: Voltage) })\n(part Q {})"
    );
}

#[test]
fn a_bad_offer_is_skipped() {
    let (errs, printed) = in_part("offer .gpio: Pin input at App");
    assert_eq!(
        errs,
        ["an offer says where its lines go: `on App`, or a block of `.line on .pin, ...`; found `at`"]
    );
    assert_eq!(
        printed,
        "(part P { <error>; (decl .after: Voltage) })\n(part Q {})"
    );
}

// ---------------------------------------------------------------------------------------------
// The DC statement
// ---------------------------------------------------------------------------------------------

#[test]
fn the_nine_elements() {
    let cases = [
        (
            "dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)",
            "(dc resistor from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)",
        ),
        (
            "dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage, current: .current)",
            "(dc diode anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage, current: .current)",
        ),
        (
            "dc nmos(gate: .g, drain: .d, source: .s, threshold: .gate_threshold, on_resistance: .on_resistance)",
            "(dc nmos gate: .g, drain: .d, source: .s, threshold: .gate_threshold, on_resistance: .on_resistance)",
        ),
        ("dc pmos(gate: .g, drain: .d, source: .s)", "(dc pmos gate: .g, drain: .d, source: .s)"),
        (
            "dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)",
            "(dc linear_regulator input: .vin, output: .vout, quiescent: .quiescent_current)",
        ),
        (
            "dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency)",
            "(dc switching_regulator input: .vin, output: .sw, efficiency: .efficiency)",
        ),
        ("dc source(rail: .vbatt)", "(dc source rail: .vbatt)"),
        ("dc open(a: .a, b: .b)", "(dc open a: .a, b: .b)"),
        (
            "dc load_switch(input: .in, output: .out, enable: .en, on_resistance: .on_resistance)",
            "(dc load_switch input: .in, output: .out, enable: .en, on_resistance: .on_resistance)",
        ),
    ];
    for (src, printed) in cases {
        assert_eq!(stmt(src), printed, "{src}");
    }
}

#[test]
fn page_14s_operands_and_newlines_inside_the_parentheses() {
    assert_eq!(
        stmt(
            "dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency,\n                       enable: .en, enable_threshold: .enable_threshold,\n                       enable_delay: .enable_delay, soft_start: .soft_start_time,\n                       reverse_drop: .reverse_drop)"
        ),
        "(dc switching_regulator input: .vin, output: .sw, efficiency: .efficiency, enable: .en, enable_threshold: .enable_threshold, enable_delay: .enable_delay, soft_start: .soft_start_time, reverse_drop: .reverse_drop)"
    );
    assert_eq!(
        stmt("dc source(rail: .vbus, on: .on, rise: .rise)"),
        "(dc source rail: .vbus, on: .on, rise: .rise)"
    );
    // A trailing comma, and an operand that is not a bare member.
    assert_eq!(
        stmt("dc source(\n    rail: .vbus,\n    on: true,\n)"),
        "(dc source rail: .vbus, on: true)"
    );
    assert_eq!(stmt("dc open()"), "(dc open )");
}

#[test]
fn errors_of_the_dc_statement() {
    let cases = [
        (
            "dc capacitor(a: .a, b: .b)",
            "`capacitor` is not a DC element; the elements are resistor, diode, nmos, pmos, linear_regulator, switching_regulator, source, load_switch and open",
        ),
        (
            "dc (a: .a)",
            "expected the DC element (`dc resistor(...)`), found `(`",
        ),
        (
            "dc resistor .a .b .resistance",
            "expected `(` and the element's operands (`dc resistor(from: .a, to: .b, ...)`), found `.`",
        ),
        (
            "dc resistor(.a, .b)",
            "a DC operand is given by name: `input: .vin` (page 07 lists each element's)",
        ),
        (
            "dc resistor(from .a, to: .b)",
            "a DC operand is given by name: `from: .member`",
        ),
        (
            "dc resistor(from: .a, from: .b)",
            "the operand `from` is given twice (first on line 1); give each operand once",
        ),
        (
            "dc resistor(from: .a to: .b)",
            "expected `,` or `)`, found `to`",
        ),
        (
            "dc resistor(from: .a, 5)",
            "expected an operand's name (`input: .vin`), found `5`",
        ),
    ];
    for (src, message) in cases {
        assert_eq!(errors(src), [message], "{src}");
    }
}

#[test]
fn an_unknown_element_is_still_read() {
    let (errs, printed) = in_part("dc capacitor(a: .a, b: .b)");
    assert_eq!(errs.len(), 1);
    assert_eq!(
        printed,
        "(part P { (dc capacitor a: .a, b: .b); (decl .after: Voltage) })\n(part Q {})"
    );
}

#[test]
fn a_repeated_operand_is_dropped() {
    let src = "part P {\n    dc resistor(from: .a,\n        to: .b,\n        from: .c)\n}";
    let (f, diags) = parse_file(src);
    assert_eq!(
        diags.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(),
        ["the operand `from` is given twice (first on line 2); give each operand once"]
    );
    assert_eq!(&src[diags[0].span.start..diags[0].span.end], "from");
    assert_eq!(diags[0].span.start, src.rfind("from").unwrap());
    assert_eq!(print::file(&f), "(part P { (dc resistor from: .a, to: .b) })");
}

#[test]
fn a_bad_operand_skips_to_the_parenthesis_and_the_part_goes_on() {
    let (errs, printed) = in_part("dc resistor(from: .a, .b, to: .c)\n    .x: Pin");
    assert_eq!(
        errs,
        ["a DC operand is given by name: `input: .vin` (page 07 lists each element's)"]
    );
    assert_eq!(
        printed,
        "(part P { (dc resistor from: .a); (decl .x: Pin); (decl .after: Voltage) })\n(part Q {})"
    );
}

// ---------------------------------------------------------------------------------------------
// The support section
// ---------------------------------------------------------------------------------------------

#[test]
fn a_support_section_holds_statements() {
    assert_eq!(
        stmt(
            "support {\n    .boot: Capacitor { .capacitance &= 100nF +/- 10% }\n    .rt: Resistor\n    .rt.resistance &= 10kohm\n}"
        ),
        "(support { (decl .boot: Capacitor { (&= .capacitance (+/- 100nF 10%)) }); (decl .rt: Resistor); (&= .rt.resistance 10kohm) })"
    );
    assert_eq!(stmt("support {}"), "(support {})");
}

#[test]
fn errors_of_a_support_section() {
    let (errs, printed) = in_part("support .boot: Capacitor");
    assert_eq!(
        errs,
        ["expected `{` and the parts of the support section, found `.`"]
    );
    assert_eq!(
        printed,
        "(part P { <error>; (decl .after: Voltage) })\n(part Q {})"
    );
    // An error inside the section is the block's, and the part goes on after it.
    let (errs, printed) = in_part("support {\n        .boot = 5V\n        .rt: Resistor\n    }");
    assert_eq!(
        errs,
        ["there is no '='; to say what .boot may be write '&=', to say what it is write '=='"]
    );
    assert_eq!(
        printed,
        "(part P { (support { <error>; (decl .rt: Resistor) }); (decl .after: Voltage) })\n(part Q {})"
    );
}

// ---------------------------------------------------------------------------------------------
// Recovery across a file
// ---------------------------------------------------------------------------------------------

#[test]
fn every_table_error_of_a_file_is_reported() {
    let src = r#"
part Mcu {
    pins "QFN-32" {
        .p00 bidirectional "P0.00" "2" in App
        .p01 sideways "P0.01" "3" in App
    }
    offer .gpio: Pin bidirectional on App
    offer .spi1: Spi { .sclk output on .p00 }
    dc regulator(input: .vin)
    order (.mpn) {
        "MCU-1"
        "MCU-2" source "rev. A"
    }
}

part Next {
    support { .c: Capacitor }
}
"#;
    let (f, diags) = parse_file(src);
    assert_eq!(
        diags.iter().map(|d| d.message.as_str()).collect::<Vec<_>>(),
        [
            "`sideways` is not a pin kind; a pin is power, input, output, bidirectional, tri_state, open_drain, passive or no_connect",
            "a line's kind is the interface's; drop 'output'",
            "`regulator` is not a DC element; the elements are resistor, diode, nmos, pmos, linear_regulator, switching_regulator, source, load_switch and open",
            "every order code states its source",
        ]
    );
    assert_eq!(
        print::file(&f),
        "(part Mcu { (pins (\"QFN-32\") (row .p00 bidirectional \"P0.00\" \"2\" (in App))); (offer .gpio: (Pin bidirectional) on App); (offer .spi1: Spi (lines )); (dc regulator input: .vin); (order (.mpn) (row \"MCU-2\" (source \"rev. A\"))) })\n(part Next { (support { (decl .c: Capacitor) }) })"
    );
}
