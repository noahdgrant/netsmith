//! A default (`?=`) that an interface offers gives way to a statement on a value that a join
//! holds equal to it (ADR 0148): the port of an outer module that states nothing does not
//! narrow what the module inside it states.

use netsmith_check::{Domain, Loader, check};
use netsmith_solve::{Catalogs, Solution, solve};

const HEADER: &str = "\
import std::bus::{Can, Usb2}
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::Header1x4
";

fn solved(src: &str) -> Solution {
    let c = check("test.nsm", &format!("{HEADER}{src}"), &Loader::std());
    assert!(c.is_ok(), "{}", c.render());
    let s = solve(&c.boards[0], &Catalogs::jlcpcb());
    let messages: Vec<&str> = s.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert!(messages.is_empty(), "{messages:?}");
    s
}

fn range(s: &Solution, path: &str) -> (f64, f64) {
    match s.model.domain_at(path) {
        Some(Domain::Quantity(q)) => (q.lo(), q.hi()),
        other => panic!("`{path}` is {other:?}"),
    }
}

/// Every path has this range.
fn all(s: &Solution, paths: &[&str], want: (f64, f64)) {
    for path in paths {
        let got = range(s, path);
        assert!(
            (got.0 - want.0).abs() < 1e-12 && (got.1 - want.1).abs() < 1e-12,
            "`{path}` is {got:?}, not {want:?}"
        );
    }
}

/// `Inner` states `inner` of its port; `Outer` forwards it and states `outer`; the board
/// states `board`.
fn wrapped(inner: &str, outer: &str, board: &str) -> String {
    format!(
        "
module Inner {{
    .can: Can
    .j: Header1x4
    .j.p1 ~ .can.canh
    .j.p2 ~ .can.canl
{inner}}}

module Outer {{
    .can: Can
    .inner: Inner
    .can ~ .inner.can
{outer}}}

board B {{
    .process: TwoLayer {{ .stackup.thickness &= 1.6mm }}
    .port: Outer
    .host: Header1x4
    .host.p1 ~ .port.can.canh
    .host.p2 ~ .port.can.canl
{board}}}
"
    )
}

const SKEWS: [&str; 2] = ["port.can.skew", "port.inner.can.skew"];

#[test]
fn an_outer_ports_default_does_not_narrow_what_the_inner_one_states() {
    let s = solved(&wrapped("    .can.skew &= 0mm..10mm\n", "", ""));
    all(&s, &SKEWS, (0.0, 10e-3));
}

#[test]
fn the_default_holds_when_nothing_states_the_value() {
    let s = solved(&wrapped("", "", ""));
    all(&s, &SKEWS, (0.0, 2.5e-3));
    all(&s, &["port.can.impedance"], (120.0, 120.0));
}

#[test]
fn a_statement_on_the_outer_port_replaces_the_inner_default() {
    let s = solved(&wrapped("", "    .can.skew &= 0mm..10mm\n", ""));
    all(&s, &SKEWS, (0.0, 10e-3));
    let s = solved(&wrapped("", "", "    .port.can.skew &= 0mm..10mm\n"));
    all(&s, &SKEWS, (0.0, 10e-3));
}

#[test]
fn a_tighter_statement_still_tightens() {
    let s = solved(&wrapped("    .can.skew &= 0mm..0.5mm\n", "", ""));
    all(&s, &SKEWS, (0.0, 0.5e-3));
    let s = solved(&wrapped(
        "    .can.skew &= 0mm..10mm\n",
        "",
        "    .port.can.skew &= 0mm..1mm\n",
    ));
    all(&s, &SKEWS, (0.0, 1e-3));
}

#[test]
fn a_stated_value_outside_the_default_is_no_contradiction() {
    let s = solved(&wrapped("    .can.impedance &= 100ohm\n", "", ""));
    all(
        &s,
        &["port.can.impedance", "port.inner.can.impedance"],
        (100.0, 100.0),
    );
}

#[test]
fn a_statement_reaches_through_three_modules() {
    let s = solved(
        "
module Inner {
    .can: Can
    .j: Header1x4
    .j.p1 ~ .can.canh
    .j.p2 ~ .can.canl
    .can.skew &= 0mm..10mm
}
module Middle {
    .can: Can
    .inner: Inner
    .can ~ .inner.can
}
module Outer {
    .can: Can
    .middle: Middle
    .can ~ .middle.can
}
board B {
    .port: Outer
    .other: Can
    .other ~ .port.can
}
",
    );
    all(
        &s,
        &[
            "other.skew",
            "port.can.skew",
            "port.middle.can.skew",
            "port.middle.inner.can.skew",
        ],
        (0.0, 10e-3),
    );
}

#[test]
fn a_port_that_is_not_joined_keeps_its_default() {
    let s = solved(
        "
board B {
    .a: Can
    .b: Can
    .a.skew &= 0mm..10mm
}
",
    );
    all(&s, &["a.skew"], (0.0, 10e-3));
    all(&s, &["b.skew"], (0.0, 2.5e-3));
}

#[test]
fn parts_wired_pin_by_pin_are_one_bus() {
    let s = solved(
        "
part Transceiver {
    .can: Can
}
board B {
    .a: Transceiver
    .b: Transceiver
    .a.can.skew &= 0mm..10mm
    .a.can.canh ~ .b.can.canh
    .a.can.canl ~ .b.can.canl
}
",
    );
    all(&s, &["a.can.skew", "b.can.skew"], (0.0, 10e-3));
}

#[test]
fn an_interface_inside_an_interface_is_reached_too() {
    let s = solved(
        "
interface Line {
    .p: Pin
    .delay: Time
    .delay ?= 1ns..2ns
}
interface Link {
    .line: Line
}
module Inner {
    .link: Link
    .link.line.delay &= 0ns..50ns
}
module Outer {
    .link: Link
    .inner: Inner
    .link ~ .inner.link
}
board B {
    .port: Outer
}
",
    );
    all(
        &s,
        &["port.link.line.delay", "port.inner.link.line.delay"],
        (0.0, 50e-9),
    );
}

#[test]
fn a_default_read_from_a_member_gives_way_too() {
    let s = solved(
        "
interface Feed {
    .p: Pin
    .nominal: Voltage
    .top: Voltage
    .top ?= .nominal
}
module Inner {
    .feed: Feed
    .feed.nominal &= 5V
    .feed.top &= 6V
}
module Outer {
    .feed: Feed
    .inner: Inner
    .feed ~ .inner.feed
}
board B {
    .port: Outer
}
",
    );
    all(&s, &["port.feed.top", "port.inner.feed.top"], (6.0, 6.0));
    all(&s, &["port.feed.nominal"], (5.0, 5.0));
}

#[test]
fn a_usb_pairs_skew_behaves_the_same() {
    let s = solved(
        "
module Inner {
    .usb: Usb2
    .usb.skew &= 0mm..1mm
}
module Outer {
    .usb: Usb2
    .inner: Inner
    .usb ~ .inner.usb
}
board B {
    .port: Outer
}
",
    );
    all(&s, &["port.usb.skew", "port.inner.usb.skew"], (0.0, 1e-3));
}

const BOARDS: &str = "\
import std::bus::Can
import std::parts::connector::{Header1x2, Socket1x2}

board One {
    .can: Can
    .j: Header1x2
    .j.p1 ~ .can.canh
    .j.p2 ~ .can.canl
    .can.skew &= 0mm..10mm
}
board Two {
    .can: Can
    .j: Socket1x2
    .j.p1 ~ .can.canh
    .j.p2 ~ .can.canl
}
";

#[test]
fn a_port_of_another_board_of_a_system_does_not_narrow_this_one() {
    for join in [".one.can ~ .two.can", ".one.j.mating ~ .two.j.mating"] {
        let src = format!(
            "{BOARDS}system S {{\n    .one: One\n    .two: Two\n    {join}\n}}\n"
        );
        let c = check("test.nsm", &src, &Loader::std());
        assert!(c.is_ok(), "{}", c.render());
        let s = netsmith_solve::solve_system(&c.systems[0], &Catalogs::jlcpcb());
        assert!(s.diagnostics.is_empty(), "{join}: {:?}", s.diagnostics);
        all(&s, &["one.can.skew", "two.can.skew"], (0.0, 10e-3));
    }
}

/// The default of a module is its own offer and is judged against what a join brings, as
/// ADR 0051 says; only the default of the interface itself, which both ends offer, gives way.
#[test]
fn a_default_a_module_wrote_is_still_judged_against_the_join() {
    let c = check(
        "test.nsm",
        "\
import std::sources::Rail

module Sensor {
    .supply: Rail
    .supply.voltage ?= 3.3V +/- 5%
}
board B {
    .input: Rail { .voltage &= 5V +/- 5% }
    .sensor: Sensor
    .input ~ .sensor.supply
}
",
        &Loader::std(),
    );
    assert!(c.is_ok(), "{}", c.render());
    let s = solve(&c.boards[0], &Catalogs::jlcpcb());
    assert!(
        s.diagnostics
            .iter()
            .any(|d| d.message.contains("input.voltage")),
        "{:#?}",
        s.diagnostics
    );
}
