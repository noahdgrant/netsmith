//! The statement kinds of `src/parse/tables.rs` that are not parsed yet: each reports one
//! error and the parser goes on after it. Replace a case with real tests when its kind is
//! parsed.

use crate::common::file_errors;
use netsmith_syntax::{parse_file, print};

fn stub(statement: &str, kind: &str) {
    let src = format!("part P {{\n    {statement}\n    .after: Voltage\n}}\npart Q {{}}");
    assert_eq!(file_errors(&src), [format!("not parsed yet: {kind}")], "{statement}");
    let printed = print::file(&parse_file(&src).0);
    assert_eq!(
        printed,
        "(part P { <error>; (decl .after: Voltage) })\n(part Q {})",
        "{statement}"
    );
}

#[test]
fn pin_tables() {
    stub(
        "pins \"SOT-23-5\" \"SOT-353\" {\n        .vin.pos power \"IN\" \"1\" abs_max 6V from .vin.neg\n        .p02 bidirectional \"P0.02\" \"4\" in App, Analog \"AIN0\"\n    }",
        "pins",
    );
    stub("pins { .a passive \"A\" \"1\"; .b passive \"B\" \"2\" }", "pins");
}

#[test]
fn order_codes() {
    stub(
        "order (.mpn, .package, .vout.voltage, .dropout) {\n        \"LDO9-33-DFN\" \"DFN-8-EP\" 3.3V +/- 2% ..250mV  source \"rev. C, p.3\" lcsc \"C25804\" basic\n    }",
        "order",
    );
    stub(
        "order (.mpn, .manufacturer,\n           .resistance)\n        from \"resistor\"",
        "order",
    );
}

#[test]
fn offers_dc_and_support() {
    stub("offer .gpio: Pin bidirectional on App", "offer");
    stub(
        "offer .spi1: Spi { .role &= SpiRole::Master } {\n        .sclk on .pa5, .pb3\n    }",
        "offer",
    );
    stub(
        "dc switching_regulator(input: .vin, output: .sw,\n        efficiency: .efficiency)",
        "dc",
    );
    stub("support {\n        .boot: Capacitor\n    }", "support");
}
