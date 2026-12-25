//! The pin map for the firmware author: `fab` writes `<board>.pins.h` and `<board>.pins.json`
//! into the board's `fab/` folder, from the pins the board was routed with, when it has pin
//! requests (ADR 0101), naming each signal by its request. `build` writes none: its pins are
//! provisional (owner decision of 2026-11-11).

use std::fs;

use netsmith_fabricate::pin_export::{PinMap, render};
use netsmith_check::Loader;
use netsmith_testkit::TempDir;

const PART: &str = r#"
/// Zmcu4, an invented microcontroller: the datasheet names of its pins differ in how they end.
part Zmcu4 {
    peripheral UARTE0 on GPIO { UARTE0_TX:output UARTE0_RX:input }
    pins {
        .p00 bidirectional "GPIO7" "1" fn GPIO
        .p01 bidirectional "P0.13" "2" fn GPIO
        .p02 bidirectional "P0.02" "3" fn GPIO ANALOG
        .p03 bidirectional "P0.03" "4" fn GPIO ANALOG
    }
}
"#;

fn source(requests: &str) -> String {
    format!(
        "import std::parts::passive::Resistor\n{PART}\nboard Sensors {{\n    .u: Zmcu4\n    .load: Resistor\n{requests}\n}}\n"
    )
}

const REQUESTS: &str = "    .status: .u.GPIO\n    .sense: .u.ANALOG\n    .status ~ .load.a\n";

/// The pin map of the first board of `text`, with `pin_file` as the pin file beside it.
fn map_of(text: &str, pin_file: Option<&str>) -> Result<Option<PinMap>, String> {
    let dir = TempDir::new("pin-export");
    let path = dir.path().join("main.nsm");
    let mut loader = Loader::std();
    if let Some(file) = pin_file {
        fs::write(path.with_extension("pins.toml"), file).unwrap();
        netsmith_fabricate::pins::attach(&mut loader, "main.nsm", &path, &Default::default()).unwrap();
    }
    let outcome = netsmith_pipeline::outcome_with(
        "main.nsm",
        text,
        &loader,
        &netsmith_solve::Catalogs::jlcpcb(),
        None,
    )
    .map_err(|p| netsmith_pipeline::render_problems(&p))?;
    let b = &outcome.boards[0];
    let spaces = outcome
        .pins
        .spaces
        .get(&b.board)
        .map_or(&[][..], Vec::as_slice);
    render(&b.design, spaces, "main.nsm")
}

#[test]
fn a_board_with_no_request_has_no_pin_map() {
    let text = "import std::parts::passive::Resistor\nboard Plain {\n    .a: Resistor\n    .b: Resistor\n    .a.a ~ .b.a\n}\n";
    assert_eq!(map_of(text, None).unwrap(), None);
}

#[test]
fn the_output_is_the_same_on_two_runs() {
    let text = source(REQUESTS);
    assert_eq!(map_of(&text, None), map_of(&text, None));
}
