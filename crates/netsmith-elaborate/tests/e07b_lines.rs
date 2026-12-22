//! Offers and lines (EP5; 07b 4.1–4.3; design 3.5): whether an offer is used, a line's
//! candidate pins less those joined directly, a line's `.pin` narrowing, and two lines left
//! on one pin (row 7 of design 1.2).

use netsmith_elaborate::{Choices, Elaborated, print};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, board, board_with, mine};

/// EP5's rule codes of lines.
const RULES: &[&str] = &["07b-two-lines"];

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for (module, name) in BOARDS {
        let (_, done) = board(module, name, &Choices::none());
        assert_eq!(mine(&done, RULES), [], "{name}");
    }
}

/// The printed board's lines that start with `what`.
fn lines(checked: &Checked, done: &Elaborated, what: &str) -> Vec<String> {
    print::board(&checked.program, &done.board)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(what))
        .map(|l| {
            // The last line carries the board's closing paren.
            let open = l.matches('(').count();
            let close = l.matches(')').count();
            l[..l.len() - close.saturating_sub(open)].to_string()
        })
        .collect()
}

/// Row 7: page 07b's two narrowings onto `.pa5`, on lines 12 and 14. The board comes first so
/// that its lines are the row's.
const TWO_ON_ONE: &str = r#"import proof::sources::Rail

board Logger {
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .u: Zmcu2
    .supply ~ .u.vdd

    // The SPI's clock and the UART's transmit line both want PA5,
    // which carries one line.


    .u.spi1.sclk.pin &= .u.pa5

    .u.uart0.tx.pin &= .u.pa5
}

/// An SPI with its clock only.
interface Spi {
    .sclk: Pin output
}

/// A UART with its transmit line only.
interface Uart {
    .tx: Pin output
}

/// A microcontroller whose SPI clock and UART transmit line may both go on PA5. Invented.
part Zmcu2 {
    .vdd: Rail

    pins "QFN-16" {
        .vdd.pos  power          "VDD"  "1"
        .vdd.neg  power          "VSS"  "2"
        .pa5      bidirectional  "PA5"  "3"
        .pa9      bidirectional  "PA9"  "4"
    }

    offer .spi1: Spi {
        .sclk on .pa5
    }
    offer .uart0: Uart {
        .tx on .pa5, .pa9
    }

    order (.mpn, .package) {
        "ZMCU2-QFN16" "QFN-16"  source "invented for netsmith's elaboration tests"
    }
}
"#;

#[test]
fn two_lines_on_one_pin() {
    let (checked, done) = board_with(TWO_ON_ONE, "Logger", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            r#".pa5 carries `.spi1.sclk` (line 12) and `.uart0.tx` (line 14); a pin carries one line"#
                .to_string(),
            "07b-two-lines"
        )]
    );
    assert_eq!(
        lines(&checked, &done, "(line "),
        [
            "(line 0 .u.spi1.sclk (pin .u.spi1.sclk.pin) (candidates .u.pa5) (narrowed .u.pa5))",
            "(line 1 .u.uart0.tx (pin .u.uart0.tx.pin) (candidates .u.pa5 .u.pa9) (narrowed .u.pa5))",
        ]
    );
}

/// Narrowings that leave two lines different pins, or one a choice, are not row 7.
#[test]
fn lines_on_different_pins_are_quiet() {
    let src = TWO_ON_ONE.replace(
        ".u.uart0.tx.pin &= .u.pa5",
        ".u.uart0.tx.pin &= {.u.pa5, .u.pa9}",
    );
    let (checked, done) = board_with(&src, "Logger", &Choices::none());
    assert_eq!(mine(&done, RULES), []);
    assert_eq!(
        lines(&checked, &done, "(line 1"),
        ["(line 1 .u.uart0.tx (pin .u.uart0.tx.pin) (candidates .u.pa5 .u.pa9) (narrowed .u.pa5 .u.pa9))"]
    );
}

/// On the sensor node, `.status: .mcu.gpio` takes from the pool App, so the offer is used, and
/// its line may go on any pin of App; `.twim0` is joined and `.twim1` and `.adc` are not.
#[test]
fn the_sensor_nodes_offers() {
    let (checked, done) = board("src::boards::sensor_node", "SensorNode", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(offer"),
        [
            "(offer .mcu.gpio used (lines 0 6))",
            "(offer .mcu.adc unused (lines 1))",
            "(offer .mcu.twim0 used (lines 2 3))",
            "(offer .mcu.twim1 unused (lines 4 5))",
        ]
    );
    assert_eq!(
        lines(&checked, &done, "(line 6"),
        ["(line 6 .status (pin .status.pin) (candidates .mcu.p00 .mcu.p01 .mcu.p02 .mcu.p03 .mcu.p04 .mcu.p05))"]
    );
    assert_eq!(
        lines(&checked, &done, "(line 1"),
        ["(line 1 .mcu.adc (pin .mcu.adc.pin) (candidates .mcu.p02 .mcu.p03))"]
    );
}

/// A pin the board joins directly carries no line (07b 4.2.3), so it leaves every line's
/// candidates; a `Pin` pool offer joined directly is used, as a declaration that takes from it
/// is (open question 15).
#[test]
fn a_pin_joined_directly_is_no_candidate() {
    let src = r#"import proof::sources::Rail
import proof::passive::Resistor
import src::parts::Zmcu

board Taken {
    .supply: Rail { .voltage &= 3.3V }
    .mcu: Zmcu
    .supply ~ .mcu.vdd
    .r: Resistor
    .mcu.p01 ~ .r.a
    .r.b ~ .supply.neg
    .status: .mcu.gpio
    .sense: Resistor
    .sense.a ~ .mcu.adc
    .sense.b ~ .supply.neg
}
"#;
    let (checked, done) = board_with(src, "Taken", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(line 6"),
        ["(line 6 .status (pin .status.pin) (candidates .mcu.p00 .mcu.p02 .mcu.p03 .mcu.p04 .mcu.p05))"]
    );
    assert_eq!(
        lines(&checked, &done, "(offer .mcu.adc"),
        ["(offer .mcu.adc used (lines 1))"]
    );
}

/// Each direct join of a `Pin` pool offer takes one instance of it, as a declaration would
/// (open question 15): two joins of `.mcu.gpio` are two lines on two nets, not one net that
/// shorts `.a.a` to `.b.a`. A third pin joined to one of them is on that one's net only.
#[test]
fn two_joins_of_a_pin_offer_take_two_instances() {
    let src = r#"import proof::sources::Rail
import proof::passive::Resistor
import src::parts::Zmcu

board Twice {
    .supply: Rail { .voltage &= 3.3V }
    .mcu: Zmcu
    .supply ~ .mcu.vdd
    .a: Resistor
    .b: Resistor
    .a.a ~ .mcu.gpio
    .b.a ~ .mcu.gpio
    .a.b ~ .supply.neg
    .b.b ~ .supply.neg
}
"#;
    let (checked, done) = board_with(src, "Twice", &Choices::none());
    let b = &done.board;
    let net = |path: &str| {
        let p = (0..b.pins.len())
            .map(netsmith_elaborate::model::PinId::new)
            .find(|&p| netsmith_elaborate::messages::pin_path(&checked.program, b, p) == path)
            .unwrap_or_else(|| panic!("no pin {path}"));
        b.pin(p).net
    };
    assert_ne!(net(".a.a"), net(".b.a"));
    let gpio = b
        .offers
        .iter()
        .find(|o| netsmith_elaborate::messages::member_path(&checked.program, b, o.part, o.member) == ".mcu.gpio")
        .expect("the offer .mcu.gpio");
    assert_eq!(gpio.lines.len(), 2);
    let nets: Vec<_> = gpio.lines.iter().map(|l| b.pin(b.lines[l.index()].node).net).collect();
    assert_eq!(nets, [net(".a.a"), net(".b.a")]);
    assert!(gpio.used);
}

/// A literal index on the left narrows one element of a group offer (the owner, 2026-12-22):
/// `.u.serial[0].tx.pin` takes the narrowing, `.u.serial[1].tx.pin` keeps its candidates.
#[test]
fn one_element_of_a_group_offer_is_narrowed() {
    let src = r#"import proof::sources::Rail

board Pair {
    .supply: Rail { .voltage &= 3.3V; .pos.net &= "3V3" }
    .u: Zmcu3
    .supply ~ .u.vdd
    .u.serial[0].tx.pin &= .u.pa9
}

/// A UART with its transmit line only.
interface Uart {
    .tx: Pin output
}

/// A microcontroller with two identical UARTs on one pool. Invented.
part Zmcu3 {
    .vdd: Rail

    pins "QFN-16" {
        .vdd.pos  power          "VDD"  "1"
        .vdd.neg  power          "VSS"  "2"
        .pa5      bidirectional  "PA5"  "3"  in App
        .pa9      bidirectional  "PA9"  "4"  in App
    }

    offer .serial: 2 x Uart on App

    order (.mpn, .package) {
        "ZMCU3-QFN16" "QFN-16"  source "invented for netsmith's elaboration tests"
    }
}
"#;
    let (checked, done) = board_with(src, "Pair", &Choices::none());
    assert_eq!(done.diagnostics, [], "{:?}", done.diagnostics);
    assert_eq!(
        lines(&checked, &done, "(line "),
        [
            "(line 0 .u.serial[0].tx (pin .u.serial[0].tx.pin) (candidates .u.pa5 .u.pa9) (narrowed .u.pa9))",
            "(line 1 .u.serial[1].tx (pin .u.serial[1].tx.pin) (candidates .u.pa5 .u.pa9))",
        ]
    );
}
