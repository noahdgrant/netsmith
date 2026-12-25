//! `netsmith board check` on a board whose transceiver has its mode pins strapped to the supply
//! and to ground (issue #1304): the pins are judged at the rail's voltage and at 0 V, and no note
//! says their levels were not evaluated or names the passives on the ground. `Transceiver` and
//! `Driver` are invented; neither is a real part. On the reset road (switch plan, track H), with
//! `NETSMITH_RESET=1` on each run: a plain pin has no levels in the reset language, so each mode
//! pin is a `Logic` line with the levels of the part's table; and the parts state their package
//! in their order table, so the package table gives their footprint and the project needs no
//! `kicad.toml`.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const SOURCE: &str = r#"
import std::logic::{Levels, Logic}
import std::parts::passive::Resistor
import std::sources::Rail

/// Invented: a radio transceiver whose mode pins are strapped by the board, one table of
/// levels for its I/O pins, and a power-down input with levels of its own.
part Transceiver {
    .vdd: Rail
    .levels: Levels
    .levels.reference ~ .vdd
    .levels.voh &= .vdd.voltage - 0.4V
    .levels.vol &= 0.4V
    .levels.vih &= 0.7 * .vdd.voltage
    .levels.vil &= 0.3 * .vdd.voltage

    // The I/O pins' levels are the table's: each mode pin is a line with them.
    .mode0: Logic
    .mode0.reference ~ .vdd
    .mode0.vih &= .levels.vih
    .mode0.vil &= .levels.vil
    .mode1: Logic
    .mode1.reference ~ .vdd
    .mode1.vih &= .levels.vih
    .mode1.vil &= .levels.vil

    .pd: Logic
    .pd.reference ~ .vdd
    .pd.vih &= 0.9 * .vdd.voltage

    pins {
        .vdd.pos    power  "VDD"  "1"
        .vdd.neg    power  "GND"  "2"
        .mode0.line input  "M0"   "3"  may_float
        .mode1.line input  "M1"   "4"  may_float
        .pd.line    input  "PD"   "5"  may_float
        .irq        output "IRQ"  "6"
    }

    order (.mpn, .package) {
        "ZTRX" "SOT-23-6"  source "invented for netsmith's tests"
    }
}

/// Invented: drives within 0.1 V of its supply.
part Driver {
    .vdd: Rail
    .out: Logic
    .out.reference ~ .vdd
    .out.voh &= .vdd.voltage - 0.1V
    .out.vol &= 0.1V

    pins {
        .vdd.pos  power  "VDD" "1"
        .vdd.neg  power  "GND" "2"
        .out.line output "OUT" "3"
    }

    order (.mpn, .package) {
        "ZDRV" "SOT-23"  source "invented for netsmith's tests"
    }
}

board Radio {
    .s3: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3"; .neg.net &= "GND" }
    .a: Driver
    .s3 ~ .a.vdd
    .down: Resistor { .resistance &= 10kohm +/- 1% }
    .up: Resistor { .resistance &= 10kohm +/- 1% }
    .a.out.line ~> .down ~> .s3.neg
    .s3.pos ~> .up ~> .a.out.line
    .u: Transceiver
    .s3 ~ .u.vdd
    .u.mode0.line ~ .s3.neg
    .u.mode1.line ~ .s3.pos
    .u.pd.line ~ .s3.pos
}
"#;

/// `netsmith board check --notes all` on a project of one source, and what it printed.
fn check(root: &Path, source: &str) -> std::process::Output {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        format!(
            "[project]\nname = \"radio\"\nnetsmith = \"{}\"\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), source).unwrap();
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["board", "check", "--notes", "all"])
        .current_dir(root)
        .env("KICAD_CLI", "/nonexistent/kicad-cli")
        .env("NETSMITH_RESET", "1")
        .output()
        .unwrap()
}

fn stderr(run: &std::process::Output) -> String {
    String::from_utf8_lossy(&run.stderr).to_string()
}

#[test]
fn strapped_control_inputs_give_no_level_notes() {
    let root = TempDir::new("strapped-levels");
    let run = check(&root, SOURCE);
    let text = stderr(&run);
    assert!(run.status.success(), "{text}");
    // The one note of a check not evaluated is the driver's own `Logic` check, which reads the
    // `vih` and `vil` a driver does not state (std's `Logic`): none is of the transceiver's pins.
    assert!(
        !text
            .lines()
            .any(|l| l.contains("not evaluated") && l.contains(".u.")),
        "{text}"
    );
    assert!(!text.contains("error"), "{text}");
}

#[test]
fn a_mode_pin_strapped_to_a_rail_too_low_for_a_high_is_an_error_with_the_rail() {
    let root = TempDir::new("strapped-levels-low");
    let source = SOURCE
        .replacen(
            "    .a: Driver\n",
            "    .s18: Rail { .voltage &= 1.8V +/- 5%; .pos.net &= \"1V8\" }\n    .s18.neg ~ .s3.neg\n    .a: Driver\n",
            1,
        )
        .replacen(".u.mode1.line ~ .s3.pos", ".u.mode1.line ~ .s18.pos", 1);
    assert_ne!(source, SOURCE);
    let run = check(&root, &source);
    let stderr = stderr(&run);
    assert_eq!(run.status.code(), Some(1), "{stderr}");
    assert!(
        // std's `Logic` check, in its words: the rail's range and the table's `vih`.
        stderr.contains("Radio.u.mode1 settles at 1.71V..1.89V, which it reads as neither low (at most 940.5mV..1.0395V) nor high (at least 2.1945V..2.4255V)")
            && stderr.contains("voltage(.s18.pos, .s3.neg) is 1.71V..1.89V"),
        "{stderr}"
    );
}
