//! A passive connector pin on a supply net: a header to probe a rail, or to take it off the
//! board. The DC analysis treats a connector pin as one that the outside may draw from or drive,
//! and must neither lose the supply network for it where the board states what is drawn there,
//! nor put a series element's current in place of the element that feeds a node. Every part here
//! is a standard one and every number invented.

use netsmith_check::{Domain, Loader, check};
use netsmith_solve::{Catalogs, Solution, solve};

fn run(body: &str) -> Solution {
    let src = format!(
        r#"import std::parts::connector::Header1x2
import std::parts::diode::Schottky
import std::parts::passive::FerriteBead
import std::parts::regulator::LinearRegulator
import std::sources::Rail

board Probe {{
    .input: Rail {{
        .voltage &= 5V +/- 5%
        .pos.net &= "VIN"
        .neg.net &= "GND"
    }}
    .ldo: LinearRegulator {{ .vout.voltage &= 3.3V +/- 5% }}
    .load: Rail {{ .current &= 0A..100mA }}
    .ldo.vout ~ .load
{body}}}
"#
    );
    let checked = check("test.nsm", &src, &Loader::std());
    assert!(checked.is_ok(), "{}", checked.render());
    let board = checked.standalone_boards().next().expect("one board");
    solve(board, &Catalogs::jlcpcb())
}

fn messages(s: &Solution) -> Vec<String> {
    s.diagnostics.iter().map(|d| d.message.clone()).collect()
}

fn range(s: &Solution, path: &str) -> Option<(f64, f64)> {
    match s.model.domain_at(path) {
        Some(Domain::Quantity(q)) => Some((q.lo(), q.hi())),
        _ => None,
    }
}

const BEAD: &str = "FerriteBead { .impedance &= 600ohm +/- 25%; .impedance_frequency &= 100MHz }";

/// A series diode, then a bead to the regulator, with the rails between them stated.
fn chain(header: &str) -> String {
    format!(
        r#"    .protected: Rail {{ .pos.net &= "VP"; .neg.net &= "GND"; .current &= 0A }}
    .filtered: Rail {{ .pos.net &= "VF"; .neg.net &= "GND"; .current &= 0A }}
    .diode: Schottky
    .bead: {BEAD}
    .input.pos ~> .diode ~> .protected.pos
    .protected.pos ~> .bead ~> .filtered.pos
    .filtered ~ .ldo.vin
{header}"#
    )
}

/// One header pin on the rail between the diode and the bead. The board's rail on that net says
/// what is drawn there, so the network is solved as it is without the header. The regulator's
/// input came out at `-100000GV..0V`.
#[test]
fn a_header_on_a_stated_rail_changes_nothing() {
    let without = run(&chain(""));
    let with = run(&chain("    .j: Header1x2\n    .j.p1 ~ .protected.pos\n"));
    assert!(messages(&without).is_empty(), "{:?}", messages(&without));
    assert!(messages(&with).is_empty(), "{:?}", messages(&with));
    for path in ["ldo.vin.voltage", "bead.current", "diode.current"] {
        let expected = range(&without, path);
        assert!(expected.is_some(), "{path} has no value");
        assert_eq!(range(&with, path), expected, "{path}");
    }
}

/// With no rail on the header's net the analysis does not know what is drawn there, and leaves
/// the network alone. It must not solve what is past the second bead with that bead's current in
/// place of the bead: the regulator's input then had no supply, and came out at `-100000GV..0V`.
#[test]
fn a_bead_that_feeds_a_node_is_not_a_load_of_it() {
    let s = run(&format!(
        r#"    .first: {BEAD}
    .second: {BEAD}
    .second.current &= 0A..100mA
    .input.pos ~> .first ~> .second ~> .ldo.vin.pos
    .input.neg ~ .ldo.vin.neg
    .j: Header1x2
    .j.p1 ~ .first.b
"#
    ));
    assert!(messages(&s).is_empty(), "{:?}", messages(&s));
    assert_eq!(range(&s, "ldo.vin.voltage"), None);
}

/// The same where a diode feeds the node too: the bead's current only ever enters it, so it is
/// no load there either. As a current source into the node it had no way out when the regulator
/// drew less, and the node rose by megavolts.
#[test]
fn a_bead_that_feeds_a_node_beside_a_diode_is_not_a_load_of_it() {
    let s = run(&format!(
        r#"    .first: {BEAD}
    .second: {BEAD}
    .second.current &= 0A..100mA
    .diode: Schottky
    .input.pos ~> .first ~> .second ~> .ldo.vin.pos
    .input.pos ~> .diode ~> .ldo.vin.pos
    .input.neg ~ .ldo.vin.neg
    .j: Header1x2
    .j.p1 ~ .first.b
"#
    ));
    assert!(messages(&s).is_empty(), "{:?}", messages(&s));
}

/// And where the bead's current may run either way, only that nothing else supplies the node
/// says that the bead is not a load of it.
#[test]
fn a_bead_that_alone_feeds_a_node_stays_an_element_whichever_way_its_current_runs() {
    let s = run(&format!(
        r#"    .first: {BEAD}
    .second: {BEAD}
    .second.current &= -100mA..100mA
    .input.pos ~> .first ~> .second ~> .ldo.vin.pos
    .input.neg ~ .ldo.vin.neg
    .j: Header1x2
    .j.p1 ~ .first.b
"#
    ));
    assert!(messages(&s).is_empty(), "{:?}", messages(&s));
    assert_eq!(range(&s, "ldo.vin.voltage"), None);
}
