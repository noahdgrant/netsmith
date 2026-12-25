//! The design's nets (design 4.3, W2): each net with the pads of its part pins, a tail's copies,
//! a line on its pin, the names, and the errors of a name a tail makes several and of two nets
//! of one name. A net's pins are written as their parts' paths and pins' names (`r1.b`).

use netsmith_core::{Design, PinRef};
use netsmith_realize::{Held, Realized, realize};
use netsmith_resolve::Resolved;
use netsmith_semantics::{Checked, Diagnostic};

use crate::common::{errors, messages, ports, resolve_port, resolve_with, resolve_with_std};


/// The one design of a resolved board, which must resolve and realize with no error.
pub fn realized(checked: &Checked, done: &Resolved) -> Realized {
    let mut r = realized_or_not(checked, done).unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(r.len(), 1);
    r.remove(0)
}

/// The designs of a resolved board, which must resolve with no error, or the stage's errors.
pub fn realized_or_not(
    checked: &Checked,
    done: &Resolved,
) -> Result<Vec<Realized>, Vec<Diagnostic>> {
    assert!(done.is_ok(), "{:?}", errors(done));
    realize(checked, done, &Held::new(), None)
}

/// A net's pin as the part's path and the pin's name (`r1.b`): the part pin that has its pad.
pub fn pin_name(d: &Design, pin: &PinRef) -> String {
    let part = d
        .parts
        .iter()
        .find(|p| p.refdes == pin.refdes)
        .expect("a net's part is a part");
    let on = part
        .pins
        .iter()
        .find(|p| p.pads.contains(&pin.pin))
        .expect("a net's pad is a pin's");
    format!("{}.{}", part.path, on.name)
}

/// Each net as its name and its pins, `path.pin`.
pub fn net_list(d: &Design) -> Vec<(String, Vec<String>)> {
    d.nets
        .iter()
        .map(|n| {
            (
                n.name.clone(),
                n.pins.iter().map(|p| pin_name(d, p)).collect(),
            )
        })
        .collect()
}

/// A capacitor with one row, for the inline boards. Invented.
pub const CAP: &str = r#"
import proof::sources::Rail

/// A capacitor with one row. Invented.
part Zcap {
    .designator ?= "C"
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    dc open(a: .a, b: .b)
    .capacitance: Capacitance
    order (.mpn, .capacitance) {
        "ZCAP-1" 1uF  source "invented for netsmith's design-stage tests"
    }
}
"#;

#[test]
fn the_led_ports_nets_have_their_pads_and_names() {
    let done = resolve_port("ports::led", "LedExample", "led");
    let r = realized(ports(), &done);
    let g = &r.design;
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        net_list(g),
        vec![
            ("GND".to_string(), s(&["led.cathode", "power_in.p2"])),
            ("VCC".to_string(), s(&["power_in.p1", "r1.a"])),
            ("net-led.anode".to_string(), s(&["led.anode", "r1.b"])),
        ]
    );
    assert_eq!(r.work.nets, 3);
    assert_eq!(r.work.copies, 0);
}

/// A net nobody names on a system's board is named after its first pin's path on that board,
/// once: `net-led.anode` on the board `.led`, whose part is `.led` too (elaborate's
/// `system::rename` gives the board's path, and the design keeps it).
#[test]
fn a_derived_net_on_a_systems_board_is_named_from_that_board_once() {
    let src = r#"
import std::sources::Rail
import std::parts::passive::{Led, Resistor}

board Lamp {
    .s: Rail { .voltage &= 3.3V +/- 5% }
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .s.pos ~> .r1 ~> .led ~> .s.neg
}

system S {
    .led: Lamp
}
"#;
    let (checked, done) = resolve_with_std(src, "S");
    let r = realized(&checked, &done);
    let names: Vec<String> = r.design.nets.iter().map(|n| n.name.clone()).collect();
    assert!(names.contains(&"net-led.anode".to_string()), "{names:?}");
}

#[test]
fn a_tail_of_three_capacitors_is_one_net_with_three_pads() {
    let src = format!(
        "{CAP}
board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .caps: 1..8 x Zcap
    .s.pos ~> .caps ~> .s.neg
    sum(c in .caps: c.capacitance) >= 2.5uF
}}
"
    );
    let (checked, done) = resolve_with(&src, "T");
    let r = realized(&checked, &done);
    let g = &r.design;
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        net_list(g),
        vec![
            (
                "GND".to_string(),
                s(&["caps[0].b", "caps[1].b", "caps[2].b"])
            ),
            (
                "net-caps[0].a".to_string(),
                s(&["caps[0].a", "caps[1].a", "caps[2].a"])
            ),
        ]
    );
    // Two nets, neither a copy of a tail net: the tail's pins are on the rail's nets. The
    // copies are the tail's two parts.
    assert_eq!((r.work.nets, r.work.copies), (2, 2));
}

/// A stage of two capacitors in series between two ports, three to five of them, with the
/// net named at `NAME`.
fn stages(name: &str) -> String {
    format!(
        "{CAP}
/// Two capacitors in series. Invented.
module Zstage {{
    .p: Pin
    .q: Pin
    .c1: Zcap
    .c2: Zcap
    .p ~> .c1 ~> .c2 ~> .q
}}

board T {{
    .stages: 1..8 x Zstage
    sum(s in .stages: s.c1.capacitance) >= 2.5uF
    {name}
}}
"
    )
}

#[test]
fn a_tail_net_is_one_net_per_copy_named_by_its_path() {
    let (checked, done) = resolve_with(&stages(""), "T");
    let r = realized(&checked, &done);
    let g = &r.design;
    let names: Vec<String> = g.nets.iter().map(|n| n.name.clone()).collect();
    // Each stage's two ends are joined to nothing else, so each is one pin on no net: the nets
    // are the stages' middles.
    assert_eq!(
        names,
        [
            "net-stages[0].c1.b",
            "net-stages[1].c1.b",
            "net-stages[2].c1.b",
        ]
    );
    let mid = &g.nets[2];
    assert_eq!(
        mid.pins
            .iter()
            .map(|p| pin_name(g, p))
            .collect::<Vec<_>>(),
        ["stages[2].c1.b", "stages[2].c2.a"]
    );
    // The two nets of the tail's two stages are copies, and so are its four parts.
    assert_eq!((r.work.nets, r.work.copies), (3, 6));
}

/// A group of stages, each a capacitor across a rail of its own, which `Rail` names `GND` by
/// default (`.neg.net ?= "GND"`), so a tail of them names several nets alike; the first stage's
/// rail is the board's, `0V`, and there are as many as hold `sum` of capacitance.
fn rails(sum: &str) -> String {
    format!(
        "{CAP}
/// A capacitor across a rail of its own. Invented.
module Zrailed {{
    .r: Rail
    .c: Zcap
    .r.pos ~> .c ~> .r.neg
}}

board T {{
    .main: Rail {{ .voltage &= 3.3V; .neg.net &= \"0V\" }}
    .stages: 1..8 x Zrailed
    .stages[0].r ~ .main
    sum(s in .stages: s.c.capacitance) >= {sum}
}}
"
    )
}

#[test]
fn a_default_name_on_a_net_a_tail_makes_several_is_an_error() {
    let (checked, done) = resolve_with(&rails("2.5uF"), "T");
    let e = realized_or_not(&checked, &done).expect_err("an error");
    assert_eq!(
        messages(&e),
        vec![(
            "`.stages[1..].r.neg.net` names 2 nets \"GND\"; name it outside the group, or name \
             each member"
                .to_string(),
            netsmith_realize::messages::NET_TAIL_NAME
        )]
    );
}

#[test]
fn a_default_name_on_a_tail_of_one_is_its_net() {
    let (checked, done) = resolve_with(&rails("1.5uF"), "T");
    let r = realized(&checked, &done);
    let g = &r.design;
    let gnd = g.nets.iter().find(|n| n.name == "GND").expect("the tail's ground");
    assert_eq!(
        gnd.pins
            .iter()
            .map(|p| pin_name(g, p))
            .collect::<Vec<_>>(),
        ["stages[1].c.b"]
    );
}

/// Two capacitors in series on a rail, with `name` added.
fn series(name: &str) -> String {
    format!(
        "{CAP}
board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .c1: Zcap
    .c2: Zcap
    .s.pos ~> .c1 ~> .c2 ~> .s.neg
    {name}
}}
"
    )
}

#[test]
fn two_nets_of_one_name_are_an_error() {
    // The rail's net is given the name the net between the capacitors is called after.
    let (checked, done) = resolve_with(&series(".s.pos.net &= \"net-c1.b\""), "T");
    let e = realized_or_not(&checked, &done).expect_err("an error");
    assert_eq!(
        messages(&e),
        vec![(
            "two nets are named \"net-c1.b\", the net of `.c1.a` and the net of `.c1.b`; a name \
             is one net: name one of them otherwise"
                .to_string(),
            netsmith_realize::messages::DUPLICATE_NET
        )]
    );
}

#[test]
fn nets_of_their_own_names_are_no_error() {
    let (checked, done) = resolve_with(&series(".s.pos.net &= \"VCC\""), "T");
    let r = realized(&checked, &done);
    let g = &r.design;
    let names: Vec<&str> = g.nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["GND", "VCC", "net-c1.b"]);
}

#[test]
fn a_line_is_on_the_net_of_the_pin_it_is_put_on() {
    let src = format!(
        "{CAP}
import fx::parts::Zfour

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .u: Zfour
    .u.vdd ~ .s
    .status: .u.gpio
    .c: Zcap
    .status ~> .c ~> .s.neg
}}
"
    );
    let (checked, done) = resolve_with(&src, "T");
    let r = realized(&checked, &done);
    let g = &r.design;
    let on = |pad: &str| {
        g.nets
            .iter()
            .find(|n| n.pins.iter().any(|p| pin_name(g, p) == pad))
            .map(|n| n.name.clone())
    };
    let line_net = on("c.a").expect("the capacitor is on a net");
    let pin = done.pins.values().next().expect("the line is put on a pin");
    let pin_name = &checked
        .program
        .member(
            done.elaborated.board.inst(done.elaborated.board.pin(*pin).owner).def,
            done.elaborated.board.pin(*pin).member,
        )
        .name;
    assert_eq!(on(&format!("u.{pin_name}")), Some(line_net));
}

/// A part pin that nothing joins to another is on no net, as on the old path: a header's
/// contacts that only its `.mating` holds, and a pin left open. A net of one pin that a source
/// names is a net.
#[test]
fn a_pin_joined_to_no_other_is_on_no_net_unless_it_is_named() {
    let src = |name: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::connector::Header1x4
import std::parts::passive::Resistor

board T {{
    .s: Rail {{ .voltage &= 3.3V +/- 5%; .pos.net &= "VCC" }}
    .j: Header1x4
    .s.pos ~ .j.p1
    .s.neg ~ .j.p2
    .r: Resistor {{ .resistance &= 10kohm +/- 1% }}
    .s.pos ~> .r ~> .s.neg
    {name}
}}
"#
        )
    };
    let (checked, done) = resolve_with_std(&src(""), "T");
    let r = realized(&checked, &done);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        net_list(&r.design),
        vec![
            ("GND".to_string(), s(&["j.p2", "r.b"])),
            ("VCC".to_string(), s(&["j.p1", "r.a"])),
        ]
    );
    let (checked, done) = resolve_with_std(&src(".j.p3.net &= \"SPARE\""), "T");
    let r = realized(&checked, &done);
    let names: Vec<&str> = r.design.nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["GND", "SPARE", "VCC"]);
}
