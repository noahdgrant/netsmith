//! Pin functions (page 07b, 4.1–4.3; page 10, 4.4) (WP12).
//!
//! Each test asserts the diagnostics of this package's rules only, so a message another
//! area gives for the same source does not make it fail.
//!
//! Open question 10: 07b's row "`.spi1.sclk` may go on .pa5, and not on .p00" and page 10's
//! last row are one error. It takes page 10's wording, which lists the allowed pins, and
//! [`a_line_put_on_a_pin_it_is_not_offered_on`] covers both rows.
//!
//! Awaiting the owner's review (no table row gives these messages; open question 22):
//! - a pool that rows name and no offer uses (the table's row gives only the other half);
//! - a line of an offer's block that is not a pin of the offered type, and a pin there that
//!   is not a plain pin of the part's pin table;
//! - an offer of `Pin` with no kind, or of what is neither `Pin` nor an interface (07b 2,
//!   4.1.2);
//! - a line that may go on a `no_connect` pin (07b 4.1.4).

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "07b-pool",
    "07b-line-no-pin",
    "07b-not-offered",
    "07b-line-joined",
    "07b-fixed-offer",
    "07b-line-place",
    "07b-offer-type",
    "07b-no-connect-line",
    "07b-offer-outside-part",
];

/// The diagnostics of this package's rules: message and rule.
fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(src);
    let found = mine(&checked);
    assert_eq!(found.len(), 1, "{}", checked.render());
    found.into_iter().next().expect("one")
}

fn none(src: &str) {
    let checked = fragment(src);
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

/// The interfaces the part offers.
const BUSES: &str = r#"
enum SpiRole { Master; Slave }
enum UartRole { Dte; Dce }
interface Spi {
    .sclk: Pin passive
    .mosi: Pin passive
    .miso: Pin passive
    .role: SpiRole own optional
}
interface Uart {
    .tx: Pin passive
    .rx: Pin passive
    .role: UartRole own optional
}
"#;

/// Page 07b's `Zmcu`, with page 10's `.uart1`, and `offers` put after its pin table.
fn mcu(offers: &str) -> String {
    format!(
        r#"{BUSES}
part Zmcu {{
    pins "QFN-32" {{
        .p00 bidirectional "P0.00" "2"  in App
        .p01 bidirectional "P0.01" "3"  in App
        .p02 bidirectional "P0.02" "4"  in App, Analog "AIN0"
        .p03 bidirectional "P0.03" "5"  in App, Analog "AIN1"
        .pa0 bidirectional "PA0"   "10"
        .pa2 bidirectional "PA2"   "14"
        .pa5 bidirectional "PA5"   "11"
        .pa6 bidirectional "PA6"   "12"
        .pa7 bidirectional "PA7"   "13"
        .pb6 bidirectional "PB6"   "15"
        .pb7 bidirectional "PB7"   "16"
    }}
    {offers}
}}
"#
    )
}

const OFFERS: &str = r#"
    offer .gpio: Pin bidirectional on App
    offer .adc: Pin input on Analog
    offer .uart0: Uart { .role &= UartRole::Dte } on App
    offer .serial: 2 x Uart { .role &= UartRole::Dte } on App
    offer .uart1: Uart { .role &= UartRole::Dte } {
        .tx on .pa2, .pb6
        .rx on .pb7
    }
    offer .spi1: Spi { .role &= SpiRole::Master } {
        .sclk on .pa5
        .miso on .pa6
        .mosi on .pa7
    }
"#;

/// The part with every offer, and a board whose body is `body`.
fn board(body: &str) -> String {
    format!("{}\nboard B {{\n    .u: Zmcu\n    {body}\n}}\n", mcu(OFFERS))
}

/// Only a part offers pins (owner, 2026-12-22; 07b's row is to come).
#[test]
fn an_offer_in_a_module() {
    let src = format!(
        "{BUSES}\nmodule M {{\n    offer .uart0: Uart {{ .role &= UartRole::Dte }} on App\n}}\n"
    );
    assert_eq!(
        one(&src),
        ("only a part offers pins".to_string(), "07b-offer-outside-part")
    );
}

#[test]
fn an_offer_of_a_pool_no_row_names() {
    let src = mcu(&OFFERS.replace("on Analog", "on Analgo"));
    assert_eq!(
        one(&src),
        (
            "no row of Zmcu is in a pool Analgo; did you mean Analog?".to_string(),
            "07b-pool"
        )
    );
}

#[test]
fn a_pool_no_offer_uses() {
    // Awaiting the owner's review: the table's row gives no message for this half.
    let src = mcu(&OFFERS.replace("offer .adc: Pin input on Analog", ""));
    assert_eq!(
        one(&src),
        (
            "no offer of Zmcu is on the pool Analog; offer one `on Analog`, or take the pool off its rows"
                .to_string(),
            "07b-pool"
        )
    );
}

/// An `own` pin of an offered interface is no line (open question 1 of elaboration's design,
/// for a pin as for an interface): a whole join leaves it out, so the offer needs no pin for
/// it. Page 07b's `Logger` joins the flash's SPI chip select to a GPIO of its own.
#[test]
fn an_own_pin_of_an_offer_is_no_line() {
    let src = mcu(OFFERS).replace(
        "    .role: SpiRole own optional\n",
        "    .role: SpiRole own optional\n    .cs: Pin passive own\n",
    );
    none(&src);
}

#[test]
fn a_line_with_no_pin() {
    let src = mcu(&OFFERS.replace("        .miso on .pa6\n", ""));
    assert_eq!(
        one(&src),
        (
            "the Spi of `.spi1` has a line `.miso` that no pin is offered for".to_string(),
            "07b-line-no-pin"
        )
    );
}

#[test]
fn a_line_of_a_group_offer_with_no_pin() {
    let src = mcu(&format!(
        "{OFFERS}\n    offer .units: 2 x Uart {{\n        .tx on .p00\n    }}\n"
    ));
    assert_eq!(
        one(&src),
        (
            "the Uart of `.units` has a line `.rx` that no pin is offered for".to_string(),
            "07b-line-no-pin"
        )
    );
}

#[test]
fn a_line_that_is_a_group_with_no_pin() {
    // Review finding 10.
    let qspi = "interface Qspi {\n    .clk: Pin passive\n    .data: 4 x Pin passive\n}\n";
    let src = mcu(&format!(
        "{OFFERS}\n    offer .qspi: Qspi {{\n        .clk on .pb7\n    }}\n"
    ));
    assert_eq!(
        one(&format!("{qspi}{src}")),
        (
            "the Qspi of `.qspi` has a line `.data` that no pin is offered for".to_string(),
            "07b-line-no-pin"
        )
    );
    let given = src.replace(".clk on .pb7", ".clk on .pb7\n        .data on .pa0, .pa2, .pa5, .pa6");
    none(&format!("{qspi}{given}"));
}

/// 07b's row "`.spi1.sclk` may go on .pa5, and not on .p00" is this error, in page 10's
/// wording (open question 10).
#[test]
fn a_line_put_on_a_pin_it_is_not_offered_on() {
    assert_eq!(
        one(&board(".u.uart1.tx.pin &= .u.pa0")),
        (
            "`.u.pa0` does not offer uart1.tx; it is offered on `.u.pa2` and `.u.pb6`".to_string(),
            "07b-not-offered"
        )
    );
    // 07b's example.
    assert_eq!(
        one(&board(".u.spi1.sclk.pin &= .u.p00")),
        (
            "`.u.p00` does not offer spi1.sclk; it is offered on `.u.pa5`".to_string(),
            "07b-not-offered"
        )
    );
}

#[test]
fn a_set_of_pins_names_one_that_is_not_offered() {
    assert_eq!(
        one(&board(".u.uart0.tx.pin &= {.u.p00, .u.pa5}")),
        (
            "`.u.pa5` does not offer uart0.tx; it is offered on `.u.p00`, `.u.p01`, `.u.p02` and `.u.p03`"
                .to_string(),
            "07b-not-offered"
        )
    );
}

#[test]
fn a_pin_of_another_part_is_not_offered() {
    let (message, rule) = one(&board(".v: Zmcu\n    .u.uart1.tx.pin &= .v.pa2"));
    assert_eq!(
        (message.as_str(), rule),
        (
            "`.v.pa2` does not offer uart1.tx; it is offered on `.u.pa2` and `.u.pb6`",
            "07b-not-offered"
        )
    );
}

#[test]
fn a_line_joined_to_its_own_parts_pin() {
    assert_eq!(
        one(&board(".u.spi1.sclk ~ .u.pa5")),
        (
            "a line is put on a pin by narrowing its `.pin`: `.u.spi1.sclk.pin &= .u.pa5`"
                .to_string(),
            "07b-line-joined"
        )
    );
    // Written the other way round.
    assert_eq!(
        one(&board(".u.pa5 ~ .u.spi1.sclk")),
        (
            "a line is put on a pin by narrowing its `.pin`: `.u.spi1.sclk.pin &= .u.pa5`"
                .to_string(),
            "07b-line-joined"
        )
    );
}

#[test]
fn a_declaration_that_takes_a_fixed_offer() {
    assert_eq!(
        one(&board(".dbg: .u.uart0")),
        (
            "`.uart0` is one Uart: join it (`.u.uart0 ~ ...`)".to_string(),
            "07b-fixed-offer"
        )
    );
}

/// A member that takes an offer, joined to a pin of its own part, is a line joined so
/// (owner, 2026-12-22).
#[test]
fn a_declaration_that_takes_an_offer_joined_to_its_part_s_pin() {
    assert_eq!(
        one(&board(".status: .u.gpio\n    .status ~ .u.pa0")),
        (
            "a line is put on a pin by narrowing its `.pin`: `.status.pin &= .u.pa0`".to_string(),
            "07b-line-joined"
        )
    );
    // Joined to another part's pin, it is a wire.
    none(&board(".status: .u.gpio\n    .v: Zmcu\n    .status ~ .v.pa0"));
}

#[test]
fn a_declaration_that_takes_an_offer_narrows_its_pin() {
    // `.status` takes one instance of `.u.gpio`, so its `.pin` is a pin of Zmcu (07b 2).
    let checked = fragment(&board(".status: .u.gpio\n    .status.pin &= {.u.p00, .u.p03}"));
    let rules: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|d| d.rule)
        .filter(|r| *r != "07-package-unset")
        .collect();
    assert!(rules.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let b = p.defs.iter().position(|d| d.name == "B").expect("B");
    let printed = netsmith_semantics::print::def(p, netsmith_semantics::ids::DefId::new(b));
    assert!(printed.contains("(member .status Pin"), "{printed}");
    assert!(printed.contains("(takes .u.gpio)"), "{printed}");
    // Its narrowings are held to the offer's pins, as a line's are.
    assert_eq!(
        one(&board(".status: .u.gpio\n    .status.pin &= .u.pa0")),
        (
            "`.u.pa0` does not offer gpio; it is offered on `.u.p00`, `.u.p01`, `.u.p02` and `.u.p03`"
                .to_string(),
            "07b-not-offered"
        )
    );
    // And a line of an interface taken from a group offer.
    assert_eq!(
        one(&board(".dbg: .u.serial\n    .dbg.tx.pin &= .u.pa0")).1,
        "07b-not-offered"
    );
}

#[test]
fn a_line_that_is_not_a_pin_of_the_offered_type() {
    // Awaiting the owner's review.
    let src = mcu(&OFFERS.replace(".sclk on .pa5", ".sclk on .pa5\n        .role on .pa0"));
    assert_eq!(
        one(&src),
        (
            "`.role` is not a line of the Spi of `.spi1`; a line is a pin".to_string(),
            "07b-line-place"
        )
    );
}

#[test]
fn a_line_on_what_is_not_a_plain_pin() {
    // Awaiting the owner's review.
    let src = mcu(&OFFERS.replace(".sclk on .pa5", ".sclk on .pa5, .gpio"));
    assert_eq!(
        one(&src),
        (
            "a line goes on a pin of Zmcu's pin table, and `.gpio` is not one".to_string(),
            "07b-line-place"
        )
    );
}

/// Every use of page 07b: joins, declarations that take from a pool or a group, narrowings
/// of `.pin` to one pin and to a set, and `.pin` read in a check.
#[test]
fn offers_used_as_the_spec_writes_them() {
    none(&board(
        r#".flash: Spi
    .console: Uart
    .u.spi1 ~ .flash
    .u.uart0 ~ .console
    .u.spi1.sclk.pin &= .u.pa5
    .u.uart1.tx.pin &= {.u.pa2, .u.pb6}
    .u.uart0.tx.pin &= .u.p01
    .u.gpio.pin &= .u.p03
    .status: .u.gpio
    .dbg: .u.serial
    .battery: .u.adc
    .status.pin &= .u.p00"#,
    ));
}

/// A literal index on the left narrows one element of a group offer (the owner,
/// 2026-12-22); its pin is still held to the offer's.
#[test]
fn one_element_of_a_group_offer_is_narrowed() {
    let checked = fragment(&board(".u.serial[0].tx.pin &= .u.p01\n    .u.serial[1].tx.pin &= .u.p02"));
    let rules: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|d| d.rule)
        .filter(|r| *r != "07-package-unset")
        .collect();
    assert!(rules.is_empty(), "{}", checked.render());
    assert_eq!(
        one(&board(".u.serial[0].tx.pin &= .u.pa0")),
        (
            "`.u.pa0` does not offer serial[0].tx; it is offered on `.u.p00`, `.u.p01`, `.u.p02` and `.u.p03`"
                .to_string(),
            "07b-not-offered"
        )
    );
}

#[test]
fn a_part_narrows_its_own_lines() {
    none(&mcu(&format!("{OFFERS}\n    .spi1.sclk.pin &= .pa5\n")));
    assert_eq!(
        one(&mcu(&format!("{OFFERS}\n    .spi1.sclk.pin &= .pa6\n"))),
        (
            "`.pa6` does not offer spi1.sclk; it is offered on `.pa5`".to_string(),
            "07b-not-offered"
        )
    );
}

#[test]
fn a_line_pin_is_a_pin_of_its_part() {
    let checked = fragment(&board(".u.spi1.sclk.pin &= .u.pa5"));
    assert!(
        !checked
            .diagnostics
            .iter()
            .any(|d| d.rule == "04-not-a-value"),
        "{}",
        checked.render()
    );
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

// ---------------------------------------------------------------------------------------------
// Review 2
// ---------------------------------------------------------------------------------------------

#[test]
fn an_offer_is_of_a_pin_with_a_kind_or_an_interface() {
    // Finding 9 (07b 4.1.2: a `Pin` offer states its kind; 07b 2: the type is `Pin` with a
    // kind, or an interface).
    let checked = fragment(&mcu(
        "offer .gpio: Pin on App\n    offer .h: Voltage on App\n    offer .n: 2 x Pin on Analog",
    ));
    assert_eq!(
        mine(&checked),
        [
            (
                "a `Pin` offer states its kind: `offer .gpio: Pin bidirectional on ...`".to_string(),
                "07b-offer-type"
            ),
            (
                "an offer is of `Pin` with a kind, or of an interface, and `Voltage` is neither"
                    .to_string(),
                "07b-offer-type"
            ),
            (
                "a `Pin` offer states its kind: `offer .n: Pin bidirectional on ...`".to_string(),
                "07b-offer-type"
            ),
        ]
    );
    none(&mcu(OFFERS));
}

#[test]
fn no_line_goes_on_a_no_connect_pin() {
    // Finding 20 (07b 4.1.4 with 07 2: a no-connect pin must stay open).
    let src = format!(
        "{BUSES}\npart Q {{\n    pins {{\n        .a no_connect \"A\" \"1\" in App\n        .b bidirectional \"B\" \"2\" in App\n        .c no_connect \"C\" \"3\"\n        .d bidirectional \"D\" \"4\"\n    }}\n    offer .g: Pin output on App\n    offer .u: Uart {{\n        .tx on .c\n        .rx on .d\n    }}\n}}\n"
    );
    assert_eq!(
        mine(&fragment(&src)),
        [
            (
                "`.a` is a no-connect pin and must stay open, and `.g` is offered on its pool App; take it out of the pool".to_string(),
                "07b-no-connect-line"
            ),
            (
                "`.c` is a no-connect pin and must stay open; `.u.tx` may not go on it".to_string(),
                "07b-no-connect-line"
            ),
        ]
    );
}

#[test]
fn a_line_the_parser_refused_is_not_missing_too() {
    // Finding 21: `.tx output on .a` is the parser's error, and its line is not also
    // reported as having no pin.
    let src = format!(
        "{BUSES}\npart Q {{\n    pins {{\n        .a bidirectional \"A\" \"1\"\n        .b bidirectional \"B\" \"2\"\n    }}\n    offer .s: Uart {{\n        .tx output on .a\n        .rx on .b\n    }}\n}}\n"
    );
    let checked = fragment(&src);
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
    assert!(
        checked
            .diagnostics
            .iter()
            .any(|d| d.message == "a line's kind is the interface's; drop 'output'"),
        "{}",
        checked.render()
    );
}
