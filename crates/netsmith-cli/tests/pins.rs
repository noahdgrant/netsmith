//! The pin assignment (ADR 0101), end to end: `build` and `fab` keep it when a run picks a pin,
//! a second run leaves its bytes alone, `--locked` refuses a change, and a locked pin survives a
//! change of the design. On the reset road (switch plan, track H), with `--reset` on each run:
//! the pin assignment is the lock's `[Board.pins]`, as page 13 folds the pin file into the lock.

use std::fs;

use netsmith_testkit::TempDir;

const PART: &str = r#"
/// Zmcu4, an invented microcontroller.
part Zmcu4 {
    pins {
        .nc1 no_connect    "NC"    "1"
        .nc2 no_connect    "NC"    "2"
        .p00 bidirectional "P0.00" "3" in Gpio
        .p01 bidirectional "P0.01" "4" in Gpio
        .p02 bidirectional "P0.02" "5" in Gpio, Analog
        .p03 bidirectional "P0.03" "6" in Gpio, Analog
    }

    offer .gpio: Pin bidirectional on Gpio
    offer .adc: Pin bidirectional on Analog
    offer .uarte0: Uart { .role &= UartRole::Dte } on Gpio

    order (.mpn, .package) {
        "ZMCU4" "SOT-23-6"  source "invented for netsmith's tests"
    }
}
"#;

fn source(requests: &str) -> String {
    format!(
        "import std::bus::{{Uart, UartRole}}\nimport std::parts::passive::Resistor\n{PART}\nboard Sensors {{\n    .u: Zmcu4\n    .load: Resistor\n{requests}\n}}\n"
    )
}

fn build(dir: &TempDir, locked: bool) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .current_dir(dir.path())
        .args(["board", "build", "--reset", "main.nsm"])
        .args(locked.then_some("--locked"))
        .output()
        .unwrap()
}

#[test]
fn the_binary_with_locked_stops_on_a_pin_assignment_that_would_change_before_it_writes_anything() {
    let dir = TempDir::new("pins-binary");
    let text = source("    .status: .u.gpio\n    .status ~ .load.a\n");
    fs::write(dir.path().join("main.nsm"), &text).unwrap();
    // The first run picks the pin and keeps it in the lock.
    let first = build(&dir, false);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let lock = fs::read_to_string(dir.path().join("main.lock.toml")).unwrap();
    assert!(lock.contains("\n[Sensors.pins]\nstatus = \"u.p00\"\n"), "{lock}");
    fs::remove_dir_all(dir.path().join("out")).unwrap();

    // The design now asks the pin to move, which the lock does not allow.
    let moved = source("    .status: .u.gpio\n    .status ~ .load.a\n    .status.pin &= .u.p02\n");
    fs::write(dir.path().join("main.nsm"), &moved).unwrap();
    let out = build(&dir, true);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    // The reset road's words: the lock holds the pins, so its message names the lock's pin.
    assert!(
        err.contains("the lock's pin `.u.p00` for `.status` is no longer allowed; put it on `.u.p02`"),
        "{err}"
    );
    // Nothing was written: the lock is as it was, and there is no output folder.
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["main.lock.toml", "main.nsm"]);
    assert_eq!(
        fs::read_to_string(dir.path().join("main.lock.toml")).unwrap(),
        lock
    );
}
