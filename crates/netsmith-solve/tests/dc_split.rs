//! A network with a net the DC analysis cannot solve: what is coupled to it only by a current,
//! or through the series resistor of a diode that feeds it, is solved all the same. Every part
//! here is a standard one and every number invented.

use netsmith_check::{Domain, Loader, check};
use netsmith_solve::{Catalogs, Solution, solve};

fn run(body: &str) -> Solution {
    let src = format!(
        r#"import std::parts::connector::Header1x2
import std::parts::diode::Schottky
import std::parts::passive::{{Capacitor, Color, FerriteBead, Led, Resistor}}
import std::parts::regulator::LinearRegulator
import std::sources::Rail

board Probe {{
    .input: Rail {{
        .voltage &= 5V +/- 5%
        .pos.net &= "VIN"
        .neg.net &= "GND"
    }}
    .diode: Schottky
    .bead: FerriteBead {{ .impedance &= 600ohm +/- 25%; .impedance_frequency &= 100MHz }}
    .ldo: LinearRegulator {{ .vout.voltage &= 3.3V +/- 5% }}
    .load: Rail {{ .current &= 0A..100mA }}
    .ldo.vout ~ .load
    .input.pos ~> .diode ~> .bead ~> .ldo.vin.pos
    .input.neg ~ .ldo.vin.neg
    .cin: Capacitor {{ .capacitance &= 1uF..10uF; .effective_capacitance >= 0.5uF }}
    .ldo.vin.pos ~> .cin ~> .ldo.vin.neg
    .j: Header1x2
    .led: Led {{ .color &= Color::Red }}
    .series: Resistor {{ .resistance &= 1kohm +/- 1% }}
{body}}}
"#
    );
    let checked = check("test.nsm", &src, &Loader::std());
    assert!(checked.is_ok(), "{}", checked.render());
    let board = checked.standalone_boards().next().expect("one board");
    solve(board, &Catalogs::jlcpcb())
}

fn messages(s: &Solution) -> String {
    let all: Vec<&str> = s.diagnostics.iter().map(|d| d.message.as_str()).collect();
    all.join("\n")
}

fn range(s: &Solution, path: &str) -> Option<(f64, f64)> {
    match s.model.domain_at(path) {
        Some(Domain::Quantity(q)) => Some((q.lo(), q.hi())),
        _ => None,
    }
}

fn solved(s: &Solution) {
    assert_eq!(messages(s), "");
    let (lo, hi) = range(s, "ldo.vin.voltage").expect("solved");
    assert!(lo > 4.0 && hi < 5.25, "{lo}..{hi}");
}

/// An LED from the supply to a header pin that states nothing: what the header's net does is not
/// known, but the LED draws no more than its resistor lets through. The pin left the whole
/// network unsolved, and the capacitor's bias unknown.
#[test]
fn an_led_into_an_unsolved_net_is_a_load_of_its_supply() {
    solved(&run(
        "    .diode.cathode ~ .series.a\n    .series.b ~ .led.anode\n    .led.cathode ~ .j.p1\n",
    ));
}

/// The same where the cathodes of two LEDs meet, and it is the other one's supply that is not
/// solved.
#[test]
fn leds_that_share_their_return_do_not_carry_an_unsolved_net_to_each_others_supply() {
    solved(&run(
        r#"    .diode.cathode ~ .series.a
    .series.b ~ .led.anode
    .other: Led { .color &= Color::Red }
    .other_series: Resistor { .resistance &= 1kohm +/- 1% }
    .feed: Resistor { .resistance &= 10ohm +/- 1% }
    .input.pos ~> .feed ~> .j.p1
    .j.p1 ~ .other_series.a
    .other_series.b ~ .other.anode
    .ret: Resistor { .resistance &= 10ohm +/- 1% }
    .led.cathode ~ .ret.a
    .other.cathode ~ .ret.a
    .ret.b ~ .input.neg
"#,
    ));
}

/// A current the design states, from the supply to a net that is not solved, is a load whatever
/// that net does.
#[test]
fn a_current_into_an_unsolved_net_does_not_carry_it_to_its_supply() {
    solved(&run(
        r#"    .led.current &= 0A
    .tap: Rail { .current &= 0A..10mA; .neg.net &= "FAR" }
    .tap.pos ~ .diode.cathode
    .tap.neg ~ .j.p1
"#,
    ));
}

/// A rail that only a current feeds has no voltage the network gives it. Its LED's return is the
/// supply's LED's too, and the supply is solved without it.
#[test]
fn a_rail_that_no_source_reaches_is_not_carried_to_the_supply() {
    solved(&run(
        r#"    .diode.cathode ~ .series.a
    .series.b ~ .led.anode
    .meter: Rail { .current &= 0A..10mA; .pos.net &= "M" }
    .meter.neg ~ .input.neg
    .other: Led { .color &= Color::Red }
    .other_series: Resistor { .resistance &= 1kohm +/- 1% }
    .meter.pos ~ .other_series.a
    .other_series.b ~ .other.anode
    .ret: Resistor { .resistance &= 10ohm +/- 1% }
    .led.cathode ~ .ret.a
    .other.cathode ~ .ret.a
    .ret.b ~ .input.neg
    .third: Led { .color &= Color::Red }
    .third_series: Resistor { .resistance &= 1kohm +/- 1% }
    .diode.cathode ~ .third_series.a
    .third_series.b ~ .third.anode
    .third.cathode ~ .j.p1
"#,
    ));
}
