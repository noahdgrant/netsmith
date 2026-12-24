//! The new std's microcontrollers and radios (`std-next/parts/mcu.nsm` and `radio.nsm`, porting
//! step 9): a test board for each definition, checked, resolved and realized through the
//! reset stages, as `std_next.rs` does for steps 1 to 3. The ATtiny13A's order row is held to
//! today's catalog file and offer word for word.

use std::collections::BTreeMap;

use netsmith_core::Design;
use netsmith_realize::Held;
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::Outcome;
use netsmith_semantics::Severity;

use crate::common::{errors, messages, realize_with_std, resolve_with_std, std_next_dir};

const T: &str = "T";

/// The board `T` of `src` resolved and realized: the messages of what failed (the resolve's
/// errors, then the realize's and the errors it judged), the picks by path, and the design.
fn built(src: &str) -> (Vec<String>, BTreeMap<String, String>, Option<Design>) {
    let done = resolve_with_std(src, T).1;
    let mut failed: Vec<String> = errors(&done).into_iter().map(|(m, _)| m).collect();
    failed.extend(failing_errors(&done));
    let picks = picks(&done);
    let mut design = None;
    if errors(&done).is_empty() {
        match realize_with_std(src, T, &Held::new()) {
            Ok(mut r) => design = Some(r.remove(0).design),
            Err(e) => failed.extend(messages(&e).into_iter().map(|(m, _)| m)),
        }
    }
    (failed, picks, design)
}

/// The messages of the errors the judge found failing.
fn failing_errors(done: &Resolved) -> Vec<String> {
    done.judged
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error && matches!(f.outcome, Outcome::Fails))
        .map(|f| f.message.clone())
        .collect()
}

/// Each picked part number, by the path of its part.
fn picks(done: &Resolved) -> BTreeMap<String, String> {
    let board = &done.elaborated.board;
    let mut out = BTreeMap::new();
    for pick in &done.picks {
        for &inst in &board.orders[pick.order.index()].insts {
            out.insert(board.inst(inst).path.0.clone(), pick.mpn.clone());
        }
    }
    out
}

/// Asserts the board builds with no error, and gives its picks and its design.
fn builds(src: &str) -> (BTreeMap<String, String>, Design) {
    let (failed, picks, design) = built(src);
    assert!(failed.is_empty(), "{failed:#?}");
    (picks, design.expect("a design"))
}

/// Asserts the board fails, one of its errors saying `words`.
fn refused(src: &str, words: &str) {
    let (failed, _, _) = built(src);
    assert!(
        failed.iter().any(|m| m.contains(words)),
        "no error says {words:?}: {failed:#?}"
    );
}

/// The function each pin of the part at `path` carries, by the pin's datasheet name.
fn functions(design: &Design, path: &str) -> Vec<(String, String)> {
    let part = design.parts.iter().find(|p| p.path == path);
    let part = part.unwrap_or_else(|| panic!("no part {path}"));
    part.pins
        .iter()
        .filter_map(|p| Some((p.name.clone(), p.function.clone()?)))
        .collect()
}

/// The names of the nets the pad `pad` of the part at `path` is on, and every pin on it by its
/// part's path and pad.
fn net_of(design: &Design, path: &str, pad: &str) -> (String, Vec<(String, String)>) {
    let refdes = |path: &str| {
        let part = design.parts.iter().find(|p| p.path == path);
        part.unwrap_or_else(|| panic!("no part {path}")).refdes.clone()
    };
    let at = refdes(path);
    let net = design
        .nets
        .iter()
        .find(|n| n.pins.iter().any(|p| p.refdes == at && p.pin == pad))
        .unwrap_or_else(|| panic!("{path} pad {pad} is on no net"));
    let pins = net
        .pins
        .iter()
        .map(|p| {
            let part = design.parts.iter().find(|q| q.refdes == p.refdes).expect("a part");
            (part.path.clone(), p.pin.clone())
        })
        .collect();
    (net.name.clone(), pins)
}

/// A board with an ATtiny13A on a supply of `supply`, and `extra` in its body.
fn tiny(supply: &str, extra: &str) -> String {
    format!(
        r#"
import std::env::Industrial
import std::sources::Rail
import std::bus::{{Spi, SpiRole}}
import std::parts::mcu::Attiny13a
import std::parts::passive::Resistor

/// A programmer's end of the serial programming bus, as a probe on a cable. Invented.
part Programmer {{
    .vref: Rail
    .spi: Spi {{ .role &= SpiRole::Master }}
    .spi.levels.reference ~ .vref
    pins {{
        .vref.pos  power   "VREF"   "2"
        .vref.neg  power   "GND"    "6"
        .spi.sclk  output  "SCK"    "3"
        .spi.mosi  output  "MOSI"   "4"
        .spi.miso  input   "MISO"   "1"
        .reset     output  "RESET"  "5"
    }}
    order (.mpn, .manufacturer, .package) {{
        "PROG-1" "Test" "HDR-6" source "a part of this test"
    }}
}}

board T {{
    .env: Industrial
    .supply: Rail {{ .voltage &= {supply}; .pos.net &= "VCC" }}
    .u: Attiny13a
    .supply ~ .u.vcc
    .u.vcc.current &= 1mA..5mA
    {extra}
}}
"#
    )
}

#[test]
fn the_mcu_and_radio_check_clean() {
    let checked = crate::common::ports();
    assert!(checked.is_ok(), "{}", checked.render());
}

/// `Attiny13a`: its one order row is picked, its supply is on pads 8 and 4, and a board that
/// takes GPIO and an ADC input gets them on pins of their pools.
#[test]
fn an_attiny13a_builds_with_its_offers_on_its_pins() {
    let (picks, design) = builds(&tiny(
        "3.3V +/- 5%",
        ".led: .u.gpio\n    .sense: .u.adc\n    .tick: .u.oc0a",
    ));
    assert_eq!(picks.get("u").map(String::as_str), Some("ATTINY13A-SSU"), "{picks:?}");
    assert_eq!(net_of(&design, "u", "8").0, "VCC");
    let taken = functions(&design, "u");
    let on = |f: &str| {
        taken
            .iter()
            .find(|(_, g)| g == f)
            .map(|(p, _)| p.as_str())
            .unwrap_or_else(|| panic!("no pin carries {f}: {taken:?}"))
    };
    assert_eq!(on("oc0a"), "pb0", "{taken:?}");
    assert!(["pb0", "pb1", "pb2", "pb3", "pb4"].contains(&on("gpio")), "{taken:?}");
    assert!(["pb2", "pb4", "pb3"].contains(&on("adc")), "{taken:?}");
    assert_eq!(taken.len(), 3, "{taken:?}");
}

/// `Attiny13a`: a programmer joins the serial programming pins, SCK to PB2, MOSI to PB0, MISO
/// to PB1 and its reset to RESET, which carry no function then.
#[test]
fn an_attiny13a_is_programmed_through_its_pins() {
    let (_, design) = builds(&tiny(
        "5V +/- 5%",
        ".prog: Programmer\n    .supply ~ .prog.vref\n    .prog.spi.sclk ~ .u.pb2\n    .prog.spi.mosi ~ .u.pb0\n    .prog.spi.miso ~ .u.pb1\n    .prog.reset ~ .u.pb5.line",
    ));
    assert_eq!(functions(&design, "u"), []);
    for (pad, prog) in [("7", "3"), ("5", "4"), ("6", "1"), ("1", "5")] {
        let (_, pins) = net_of(&design, "u", pad);
        assert!(pins.contains(&("prog".to_string(), prog.to_string())), "{pad}: {pins:?}");
    }
}

/// `Attiny13a`: a supply outside the 2.4 V to 5.5 V its levels are stated for is refused.
#[test]
fn an_attiny13a_refuses_a_supply_outside_its_levels_rows() {
    refused(&tiny("2V +/- 5%", ""), "2.4V");
    refused(&tiny("6V +/- 5%", ""), "5.5V");
}

/// `Attiny13a`'s `io_abs_max`, the VCC + 0.5 V of PB0 to PB4 (a row's limit is a constant):
/// a pin joined directly is a bidirectional pin the analysis drives rail to rail, so it holds.
/// Open: an ADC input pulled to 5 V on a 3.3 V supply should fail it, but the DC analysis
/// gives no voltage to a line put on a pin (`docs/research/checker-open-questions.md`, step
/// 9), so the check is not evaluated there.
#[test]
fn an_attiny13a_holds_its_pins_under_its_supply() {
    let outcome = |extra: &str| -> Vec<String> {
        let done = resolve_with_std(&tiny("3.3V +/- 5%", extra), T).1;
        assert!(errors(&done).is_empty(), "{:?}", errors(&done));
        let mut out: Vec<String> = done
            .judged
            .findings
            .iter()
            .filter(|f| f.message.contains(".u.pb3 reaches"))
            .map(|f| match f.outcome {
                Outcome::Fails => "fails".to_string(),
                Outcome::NotEvaluated { .. } => "not evaluated".to_string(),
                _ => "holds".to_string(),
            })
            .collect();
        out.dedup();
        out
    };
    let pull = ".hi: Rail { .voltage &= 5V +/- 5%; .pos.net &= \"5V\" }\n    .hi.neg ~ .supply.neg\n    .r: Resistor { .resistance &= 10kohm +/- 1% }";
    assert!(outcome(&format!("{pull}\n    .hi.pos ~> .r ~> .u.pb3")).is_empty());
    assert_eq!(
        outcome(&format!("{pull}\n    .sense: .u.adc\n    .sense.pin &= .u.pb3\n    .hi.pos ~> .r ~> .sense")),
        ["not evaluated"]
    );
}

/// The ATtiny13A's order row keeps today's source (`data/jlcpcb/catalog/attiny13a.csv`) and its
/// offer (`data/offers/lcsc.csv`) word for word.
#[test]
fn the_attiny13a_row_keeps_todays_source_and_offer() {
    let root = crate::common::manifest_dir().join("../..");
    let row_of = |path: &str| -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(root.join(path)).expect("today's file");
        let mut rows = csv_rows(&text);
        let header = rows.next().expect("a header");
        rows.map(|r| header.iter().cloned().zip(r).collect::<BTreeMap<_, _>>())
            .find(|r| r["mpn"] == "ATTINY13A-SSU")
            .unwrap_or_else(|| panic!("{path} has no ATTINY13A-SSU"))
    };
    let source = row_of("data/jlcpcb/catalog/attiny13a.csv")["source"].clone();
    let offer = row_of("data/offers/lcsc.csv");
    let (sku, class) = (&offer["sku"], offer["class"].to_lowercase());
    let mcu = std::fs::read_to_string(std_next_dir().join("parts/mcu.nsm")).expect("mcu.nsm");
    let row = format!(
        "\"ATTINY13A-SSU\" \"Microchip\" \"SOIC-8\" source \"{source}\" lcsc \"{sku}\" {class}"
    );
    assert!(mcu.contains(&row), "mcu.nsm has no row {row}");
}

/// The rows of a CSV text, its header first, each as its cells, with quoted cells unquoted.
fn csv_rows(text: &str) -> impl Iterator<Item = Vec<String>> + '_ {
    text.lines().map(|line| {
        let mut cells = Vec::new();
        let mut cell = String::new();
        let mut quoted = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    cell.push('"');
                    chars.next();
                }
                '"' => quoted = !quoted,
                ',' if !quoted => cells.push(std::mem::take(&mut cell)),
                _ => cell.push(c),
            }
        }
        cells.push(cell);
        cells
    })
}

/// `Radio`, `RadioBand`, `Antenna` and `AntennaBand`: a radio part and an antenna part state
/// their grant and bands as data, and a board joins the radio's RF pin to the antenna's feed.
#[test]
fn a_radio_and_its_antenna_state_their_grant_and_bands() {
    let src = r#"
import std::sources::Rail
import std::radio::{Antenna, AntennaBand, AntennaType, Radio, RadioBand}

/// A radio module with its RF pin on a pad. Invented.
part Radio1 {
    .vdd: Rail
    .radio: Radio {
        .grant &= "FCC ID 2ABCD-EXAMPLE"
        .antenna_type &= AntennaType::Chip
        .exposure_distance &= 200mm
    }
    .wifi: RadioBand { .band &= 2.4GHz..2.4835GHz; .max_antenna_gain &= 2 }
    pins {
        .vdd.pos    power    "VDD"  "1"
        .vdd.neg    power    "GND"  "2"
        .radio.rf   passive  "RF"   "3"
    }
    order (.mpn, .manufacturer, .package) {
        "RADIO-1" "Test" "LGA-3" source "a part of this test"
    }
}

/// A chip antenna. Invented.
part Chip1 {
    .designator &= "AE"
    .antenna: Antenna { .type &= AntennaType::Chip }
    .wifi: AntennaBand { .band &= 2.4GHz..2.5GHz; .gain &= 1.5 }
    pins {
        .antenna.feed  passive  "FEED"  "1"
    }
    order (.mpn, .manufacturer, .package) {
        "CHIP-1" "Test" "1206" source "a part of this test"
    }
}

board T {
    .supply: Rail { .voltage &= 3.3V; .pos.net &= "3V3" }
    .radio: Radio1
    .ant: Chip1
    .supply ~ .radio.vdd
    .radio.radio.rf ~ .ant.antenna.feed
}
"#;
    let (picks, design) = builds(src);
    assert_eq!(picks.get("ant").map(String::as_str), Some("CHIP-1"), "{picks:?}");
    let (_, pins) = net_of(&design, "radio", "3");
    assert!(pins.contains(&("ant".to_string(), "1".to_string())), "{pins:?}");
}

