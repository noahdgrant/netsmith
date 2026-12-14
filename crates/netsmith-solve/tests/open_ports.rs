//! A module's port that the board leaves open (ADR 0149): no later stage sees a net there, and
//! the DC analysis still finds a signal the board forgot to wire.

use netsmith_check::{Loader, check};
use netsmith_solve::{Catalogs, Solution, solve};

fn solved(src: &str) -> Solution {
    let c = check("test.nsm", src, &Loader::std());
    assert!(c.is_ok(), "{}", c.render());
    solve(&c.boards[0], &Catalogs::jlcpcb())
}

#[test]
fn a_signal_port_the_board_forgot_to_wire_carries_no_current() {
    let s = solved(
        r#"
import std::parts::passive::{Led, Resistor}
import std::sources::Rail

module Indicator {
    .en: Pin
    .gnd: Pin
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor { .resistance &= 330ohm +/- 1% }
    .en ~> .r1 ~> .led ~> .gnd
}

board B {
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .lamp: Indicator
    .input.neg ~ .lamp.gnd
}
"#,
    );
    let found: Vec<&str> = s.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert!(
        found
            .iter()
            .any(|m| m.contains("`lamp.led.current` is stated 5mA..15mA, but the DC analysis")),
        "{found:?}"
    );
    // The net the message would be about is not one of the board's.
    assert!(
        s.model.nets().iter().all(|n| n.name != "net-lamp.r1.a"),
        "{:?}",
        s.model.nets()
    );
}

#[test]
fn a_function_passed_on_from_an_open_port_is_not_waiting() {
    let s = solved(
        r#"
import std::parts::mcu::Attiny13a
import std::sources::Rail

module Core {
    .supply: Rail
    .u: Attiny13a { .package &= "SOIC-8" }
    .supply ~ .u.vcc
    .p0: Pin
    .p0 ~ .u.pb0
    .u.pb0.function == .p0.function
}

board B {
    .input: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .core: Core
    .input ~ .core.supply
}
"#,
    );
    let waiting: Vec<String> = s
        .deferred
        .iter()
        .map(|&i| s.model.show_expr(&s.model.relations()[i].lhs))
        .filter(|t| t.ends_with(".function"))
        .collect();
    assert_eq!(waiting, Vec::<String>::new());
}
