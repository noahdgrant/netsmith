//! The notes (design 4.6): the doc comments of the board's members and definitions, and its
//! `==` relations with their results; std's own writing is not the design's.

use netsmith_core::{Note, NoteKind};
use netsmith_realize::{Held, Realized};

use crate::common::{messages, realize_port, realize_with_std};

fn port(module: &str, name: &str, stem: &str) -> Realized {
    let (_, realized) = realize_port(module, name, stem);
    let mut realized = realized.unwrap_or_else(|e| panic!("{name}: {:?}", messages(&e)));
    assert_eq!(realized.len(), 1);
    realized.remove(0)
}

fn inline(src: &str, name: &str) -> Realized {
    let mut realized = realize_with_std(src, name, &Held::new())
        .unwrap_or_else(|e| panic!("{name}: {:?}", messages(&e)));
    realized.remove(0)
}

/// A note as `(kind, path, text, file:line, anchors, result)`.
type Shown<'a> = (NoteKind, &'a str, &'a str, String, Vec<&'a str>, Option<&'a str>);

/// Each note as [`Shown`].
fn shown(notes: &[Note]) -> Vec<Shown<'_>> {
    notes
        .iter()
        .map(|n| {
            let at = n.at.as_ref().expect("every note has its place");
            (
                n.kind,
                n.path.as_str(),
                n.text.as_str(),
                format!("{}:{}", at.file, at.line),
                n.anchors.iter().map(String::as_str).collect(),
                n.result.as_deref(),
            )
        })
        .collect()
}

#[test]
fn a_part_declarations_doc_is_anchored_to_the_part() {
    let r = port("ports::led", "LedExample", "led");
    assert_eq!(
        shown(&r.design.notes),
        [(
            NoteKind::Doc,
            "power_in",
            "The supply comes in through this header.",
            "ports/led.nsm:16".to_string(),
            vec!["power_in"],
            None,
        )]
    );
    assert!(r.design.notes.iter().all(|n| !n.derived), "a chain writes no relation");
}

#[test]
fn a_module_an_interface_and_a_relation() {
    let r = port(
        "ports::linear_regulator",
        "RegulatorExample",
        "linear_regulator",
    );
    assert_eq!(
        shown(&r.design.notes),
        [
            // An interface whose nets have more parts than a note names (ground has them all).
            (
                NoteKind::Doc,
                "input",
                "The input rail is supplied from outside the board.",
                "ports/linear_regulator.nsm:33".to_string(),
                vec![],
                None,
            ),
            // A module's doc is its definition's, at the definition's line.
            (
                NoteKind::Doc,
                "stage",
                "A linear regulator with a capacitor on its input and on its output.",
                "ports/linear_regulator.nsm:10".to_string(),
                vec![],
                None,
            ),
            // The doc of a narrowing documents no member: it is no note.
            (
                NoteKind::Relation,
                "",
                ".power_out.p2.current == -.power_out.p1.current",
                "ports/linear_regulator.nsm:54".to_string(),
                vec!["power_out"],
                Some("power_out.p2.current = -50mA..0A"),
            ),
        ]
    );
}

#[test]
fn a_module_declared_inside_the_board_and_a_boards_interface() {
    let r = port(
        "ports::status_indicator",
        "IndicatorExample",
        "status_indicator",
    );
    assert_eq!(
        shown(&r.design.notes),
        [
            (
                NoteKind::Doc,
                "power_3v3",
                "The board runs from a 3.3 V rail and exposes one logic input.",
                "ports/status_indicator.nsm:29".to_string(),
                vec![],
                None,
            ),
            (
                NoteKind::Doc,
                "power_in",
                "The rail comes in through one header, and the enable signal through another.",
                "ports/status_indicator.nsm:34".to_string(),
                vec!["power_in"],
                None,
            ),
            (
                NoteKind::Doc,
                "status_indicator",
                "A reusable status light indicator with a logic input and local power filtering.",
                "ports/status_indicator.nsm:10".to_string(),
                vec![],
                None,
            ),
        ]
    );
}

const MODULES: &str = r#"
import std::parts::connector::Header1x2

/// Two headers.
///
/// Side by side.
module Pair {
    /// The first.
    .a: Header1x2
    .b: Header1x2
    .a.p1 ~ .b.p1
    .a.p2 ~ .b.p2
}

/// Holds nothing.
module Empty {
}

/// The board.
board T {
    /// Both pairs.
    .pairs: 2 x Pair
    .nothing: Empty
}
"#;

#[test]
fn each_member_of_a_group_has_its_note_and_an_empty_module_none() {
    let r = inline(MODULES, "T");
    assert_eq!(
        shown(&r.design.notes),
        [
            (
                NoteKind::Doc,
                "",
                "The board.",
                "ports/t.nsm:20".to_string(),
                vec![],
                None,
            ),
            (
                NoteKind::Doc,
                "pairs[0]",
                "Two headers.\nSide by side.\nBoth pairs.",
                "ports/t.nsm:22".to_string(),
                vec![],
                None,
            ),
            (
                NoteKind::Doc,
                "pairs[0].a",
                "The first.",
                "ports/t.nsm:9".to_string(),
                vec!["pairs[0].a"],
                None,
            ),
            (
                NoteKind::Doc,
                "pairs[1]",
                "Two headers.\nSide by side.\nBoth pairs.",
                "ports/t.nsm:22".to_string(),
                vec![],
                None,
            ),
            (
                NoteKind::Doc,
                "pairs[1].a",
                "The first.",
                "ports/t.nsm:9".to_string(),
                vec!["pairs[1].a"],
                None,
            ),
        ]
    );
}

const RAILS: &str = r#"
import std::sources::Rail
import std::parts::connector::Header1x2

board T {
    .supply: Rail { .voltage &= 5V +/- 5% }
    .out: Rail
    .out.voltage == .supply.voltage
    .supply ~ .out
    .j: Header1x2
    .supply.pos ~ .j.p1
    .supply.neg ~ .j.p2
}
"#;

#[test]
fn a_relation_of_rails_is_about_the_parts_on_their_nets() {
    let r = inline(RAILS, "T");
    assert_eq!(
        shown(&r.design.notes),
        [(
            NoteKind::Relation,
            "",
            ".out.voltage == .supply.voltage",
            "ports/t.nsm:8".to_string(),
            vec!["j"],
            Some("out.voltage = 4.75V..5.25V"),
        )]
    );
}

#[test]
fn what_std_writes_is_no_note() {
    // `Buck` is std's module (the proof's, in these tests): its doc comment, its members'
    // and its `==` relations are std's, and the board writes none of its own.
    let (_, realized) = crate::common::realize_board("fx::boards::buck_tps", "BuckTps");
    let realized = realized.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(shown(&realized[0].design.notes), []);
}

/// The built-ins written in the language are no project's: a board that states its process
/// gets no note of the `==` relations of the built-in `Process` and its stackup (P9), as it
/// gets none of std's.
#[test]
fn the_built_in_process_writes_no_note() {
    let r = inline(
        r#"
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::Header1x2
import std::sources::Rail

board T {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .s: Rail { .voltage &= 5V +/- 5% }
    .j: Header1x2
    .s.pos ~ .j.p1
    .s.neg ~ .j.p2
}
"#,
        "T",
    );
    assert_eq!(shown(&r.design.notes), []);
}

/// An interface's doc is anchored to the parts on the nets of its pins, and a part whose
/// offer's line is on one of them is on it: the line and the physical pin it is put on are one
/// net (07b 4.2.2). Invented parts.
#[test]
fn an_interface_on_an_offers_lines_is_anchored_to_the_part_that_offers_them() {
    let src = r#"
import std::bus::{Uart, UartRole}

/// A part that offers a UART on two pins. Invented.
part Zmcu {
    pins {
        .p1  bidirectional  "P1"  "1"
        .p2  bidirectional  "P2"  "2"
    }
    offer .usart: Uart { .role &= UartRole::Dte } {
        .tx on .p1
        .rx on .p2
    }
    order (.mpn) {
        "ZMCU-1" source "invented for netsmith's tests"
    }
}

/// A part with the other end's two lines. Invented.
part Zlink {
    pins {
        .tx  passive  "TX"  "1"
        .rx  passive  "RX"  "2"
    }
    order (.mpn) {
        "ZLINK-1" source "invented for netsmith's tests"
    }
}

board Serial {
    .mcu: Zmcu
    .j: Zlink
    /// The serial link.
    .link: Uart
    .mcu.usart ~ .link
    .link.tx ~ .j.tx
    .link.rx ~ .j.rx
}
"#;
    let r = inline(src, "Serial");
    let note = r
        .design
        .notes
        .iter()
        .find(|n| n.path == "link")
        .unwrap_or_else(|| panic!("a note on the link: {:?}", r.design.notes));
    assert_eq!(note.anchors, ["j", "mcu"]);
}
