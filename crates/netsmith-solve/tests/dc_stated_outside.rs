//! What is drawn from a supply that also leaves the board: stated on a port of the module that
//! holds the connector, and what is said when nothing states it. Every part here is a standard one
//! and every number invented.

use netsmith_check::{Domain, Loader, check};
use netsmith_solve::{Catalogs, Solution, solve};

fn run(body: &str) -> Solution {
    let src = format!(
        r#"import std::parts::connector::Header1x2
import std::parts::diode::Schottky
import std::parts::passive::{{Capacitor, FerriteBead}}
import std::parts::regulator::LinearRegulator
import std::sources::Rail

module Stack {{
    .v: Rail
    .j: Header1x2
    .j.p1 ~ .v.pos
    .j.p2 ~ .v.neg
}}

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
    .stack: Stack
    .input.pos ~> .diode ~> .stack.v.pos
    .input.neg ~ .stack.v.neg
    .stack.v.pos ~> .bead ~> .ldo.vin.pos
    .input.neg ~ .ldo.vin.neg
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

/// A capacitor whose value depends on its bias, so its pick waits on the voltage of the chain.
const CAP: &str = r#"    .cin: Capacitor { .capacitance &= 1uF..10uF; .effective_capacitance >= 0.5uF }
    .ldo.vin.pos ~> .cin ~> .ldo.vin.neg
"#;

/// What the module's port states leaves through its header: the supply is solved. The port's
/// current was not counted, the header pin kept the net open, and nothing behind it had a voltage.
#[test]
fn a_current_stated_on_a_modules_port_is_what_leaves_through_its_connector() {
    let s = run(&format!("    .stack.v.current &= 0A..50mA\n{CAP}"));
    assert_eq!(messages(&s), "");
    let (lo, hi) = range(&s, "ldo.vin.voltage").expect("solved");
    assert!(lo > 4.0 && hi < 5.25, "{lo}..{hi}");
    let (_, diode) = range(&s, "diode.current").expect("solved");
    assert!((diode - 0.15).abs() < 1e-3, "{diode}");
}

/// With nothing stated the pick that waits on the voltage says which rail to state.
#[test]
fn a_supply_that_is_not_solved_names_the_rail_to_state() {
    let s = run(CAP);
    let said = messages(&s);
    assert!(said.contains("`stack.v` on net"), "{said}");
    assert!(said.contains("stack.v.current &= "), "{said}");
}

/// The same for a rail of the board that states nothing, with no connector at all.
#[test]
fn a_bare_rail_of_the_board_is_named() {
    let s = run(&format!(
        "    .stack.v.current &= 0A\n    .spare: Rail\n    .stack.v ~ .spare\n{CAP}"
    ));
    let said = messages(&s);
    assert!(said.contains("spare.current &= "), "{said}");
}

/// A rail that states its voltage is a supply. Where the board's own chain feeds its net, the
/// failed check says that the current flows into it, and what to write instead.
#[test]
fn a_supply_that_takes_current_in_is_named() {
    let s = run(
        "    .stack.v.current &= 0A\n    .spare: Rail { .voltage &= 4V }\n    .ldo.vin ~ .spare\n",
    );
    let said = messages(&s);
    assert!(said.contains("`spare` takes current in"), "{said}");
}
