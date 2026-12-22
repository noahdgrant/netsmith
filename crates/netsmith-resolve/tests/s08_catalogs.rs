//! P8: picks from a family catalog (08 4.3–4.4; row S6). A row is picked whose values hold
//! for the whole design, in the order of preference; when none fits, `no row of led fits
//! .led: the nearest, KT-0603R, fails because .led.current ...` names the nearest rows, each
//! with the message of the constraint it breaks.
//!
//! Awaiting the owner's review: every word of S6 after its prefix (`; X fails because ...`).

use netsmith_resolve::messages::NO_ROW;

use crate::common::{mine, resolve_board, resolve_with};

/// Row S6 of 08, as the rules table writes it.
const S6_ROW: &str =
    r#"no row of led fits .led: the nearest, KT-0603R, fails because .led.current ..."#;

/// Page 08's `Indicator` on a supply of `supply`.
fn indicator(supply: &str) -> String {
    format!(
        r#"
import proof::sources::Rail
import proof::passive::Resistor
import fx::parts::{{Color, Led}}

board Indicator {{
    .supply: Rail {{ .voltage &= {supply}; .pos.net &= "3V3" }}
    .led: Led {{ .current &= 5mA..15mA; .color &= Color::Red }}
    .r1: Resistor
    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}}
"#
    )
}

fn mpns(done: &netsmith_resolve::Resolved) -> Vec<&str> {
    done.picks.iter().map(|p| p.mpn.as_str()).collect()
}

#[test]
fn the_indicator_picks_its_led_and_resistor_by_preference() {
    let (_, done) = resolve_board("fx::boards::indicator_led", "Indicator");
    assert_eq!(mine(&done, &[NO_ROW]), vec![]);
    // KT-0603R is the red LED of the `basic` class; 120 ohm is the first resistor whose
    // current stays in 5mA..15mA over the supply's and the LED's ranges.
    assert_eq!(mpns(&done), ["KT-0603R", "0603WAF1200T5E"]);
    // One trial for each: the LED holds against every resistor's envelope, and the first
    // resistor holds.
    assert_eq!(done.work.trials, 2);
}

#[test]
fn no_row_fits_a_supply_below_the_leds_forward_voltage() {
    let (_, done) = resolve_with(&indicator("1.8V +/- 5%"), "Indicator");
    let found = mine(&done, &[NO_ROW]);
    assert_eq!(found.len(), 1, "{found:#?}");
    let prefix = S6_ROW.trim_end_matches("...");
    assert!(found[0].0.starts_with(prefix), "{found:#?}");
    // The other red LEDs follow, nearest first; the green one is refused by `.color`, which
    // is further.
    assert!(
        found[0]
            .0
            .contains("; XL-1005SURC fails because .led.current works out to"),
        "{found:#?}"
    );
    assert!(done.picks.is_empty(), "{:?}", done.picks);
}
