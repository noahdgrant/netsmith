//! P9: shared hardware (07b 4.3). A check over `used(...)` reads no atom: it is static, judged
//! once, and when it fails it prints the part's message, row J1, then each offer it names that
//! is used with what it is joined to.
//!
//! Its words beside the part's message await the owner's review: each used offer is listed
//! as a value, ``.u.uart0 is joined to .console.uart``.

use netsmith_resolve::messages::CHECK;
use netsmith_resolve::model::{Origin, Outcome};

use netsmith_resolve::Resolved;
use netsmith_semantics::Severity;

use crate::common::resolve_with;

/// The errors of the checks (every part also has std's note that it states no temperature
/// range).
fn errors(done: &Resolved) -> Vec<(String, &'static str)> {
    done.diagnostics
        .iter()
        .filter(|d| d.rule == CHECK && d.severity == Severity::Error)
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// Row J1 of 07b: the part's own message.
const J1: &str = r#"SERIAL0 runs as a UART or an I2C master, not both"#;

/// `Zmcu` with its UART and its I2C master both joined, or only the I2C master.
fn board(uart: bool) -> String {
    let join = if uart { ".u.uart0 ~ .console.uart" } else { "" };
    format!(
        r#"
import proof::sources::Rail
import fx::bus::Uart
import fx::parts::Zmcu
import src::parts::Zsense

/// A console with a UART. Invented.
part Zconsole {{
    .vdd: Rail
    .uart: Uart
    pins {{
        .vdd.pos  power    "VDD"  "1"
        .vdd.neg  power    "GND"  "2"
        .uart.tx  passive  "TX"   "3"
        .uart.rx  passive  "RX"   "4"
    }}
    order (.mpn) {{
        "ZCONSOLE-1"  source "invented for netsmith's solver tests"
    }}
}}

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .u: Zmcu
    .console: Zconsole
    .t: Zsense
    .s ~ .u.vdd
    .s ~ .console.vdd
    .s ~ .t.vdd
    .t.addr ~ .s.neg
    {join}
    .u.twim0 ~ .t.i2c
}}
"#
    )
}

#[test]
fn j1_a_serial_unit_used_twice_prints_the_parts_message_and_both_joins() {
    let (_, done) = resolve_with(&board(true), "T");
    assert_eq!(errors(&done), vec![(J1.to_string(), CHECK)]);
    let d = done
        .diagnostics
        .iter()
        .find(|d| d.rule == CHECK && d.severity == netsmith_semantics::Severity::Error)
        .unwrap();
    let related: Vec<&str> = d.related.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(
        related,
        [
            ".u.uart0 is joined to .console.uart",
            ".u.twim0 is joined to .t.i2c"
        ]
    );
    let f = done
        .judged
        .findings
        .iter()
        .find(|f| f.message == J1)
        .unwrap();
    assert!(matches!(f.origin, Origin::Check(_)));
    assert_eq!(f.outcome, Outcome::Fails);
    assert_eq!(f.case, None);
    assert!(!done.judged.ok);
}

#[test]
fn one_serial_use_holds() {
    let (_, done) = resolve_with(&board(false), "T");
    assert_eq!(errors(&done), vec![]);
    assert!(!done.judged.findings.iter().any(|f| f.message == J1));
}
