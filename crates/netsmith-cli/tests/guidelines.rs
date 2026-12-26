//! Guideline findings (ADR 0036, ADR 0030): a warning by default, an error with
//! `guidelines = "error"` in `netsmith.toml` or `--strict` for one run, shown by the
//! command line, the fab notes and the editor.

use netsmith_testkit::TempDir;
use std::{fs, path::Path, process::Command};

/// A 2 A load on a `5V` / `GND` pair supplied from outside through a header: the load is a
/// second header whose pins draw it (a board's rail is where current enters it, 12 4.2). No
/// width is stated: a rail's own least track width (`Rail.min_track`) is shipped without in
/// 0.13.0 (#1911), and its tests of the IPC-2221 guideline with it.
const BOARD: &str = "import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::Header1x2
import std::sources::Rail

board Heater {
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
    }
    .source: Rail {
        .pos.net &= \"5V\"
        .neg.net &= \"GND\"
        .voltage &= 5V
    }
    .supply: Header1x2
    .out: Header1x2
    .supply.p1 ~ .source.pos
    .supply.p2 ~ .source.neg
    .out.p1 ~ .source.pos
    .out.p2 ~ .source.neg
    .out.p1.current &= 0A..2A
    .out.p2.current &= -2A..0A
}
";

fn dir(name: &str) -> TempDir {
    let dir = TempDir::new(&format!("guidelines-test-{name}"));
    fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

fn netsmith(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(args)
        .current_dir(cwd)
        .env("KICAD_CLI", "/nonexistent/kicad-cli")
        .env("NETSMITH_KICAD_SYMBOLS", netsmith_testkit::sample_symbols())
        .env(
            "NETSMITH_KICAD_FOOTPRINTS",
            netsmith_testkit::sample_footprints(),
        )
        .output()
        .unwrap()
}

// ---- the router sizes every net (issue #4, ADR 0036 amendment) -----------------------

/// The heater, whose width is the router's to work out.
fn unstated_project(name: &str, manifest_line: &str) -> TempDir {
    let root = dir(name);
    fs::write(
        root.join("netsmith.toml"),
        format!("[project]\nname = \"heater\"\n{manifest_line}\n"),
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), BOARD).unwrap();
    root
}

#[test]
fn a_board_that_states_no_width_is_not_warned_and_is_routed_at_the_width_the_current_needs() {
    // Under `--strict` too: there is nothing to refuse.
    let root = unstated_project("sized", "");
    let run = netsmith(&root, &["board", "fab", "--allow-drc-violations", "--strict"]);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{said}");
    // (The line that says the pick lock was written names the project's folder.)
    let findings: Vec<&str> = said.lines().filter(|l| !l.starts_with("wrote ")).collect();
    assert!(!findings.iter().any(|l| l.contains("guideline")), "{said}");
    let notes = fs::read_to_string(root.join("fab/Heater/fab-notes.txt")).unwrap();
    assert!(!notes.contains("IPC-2221"), "{notes}");
    // The board file draws 5V and GND at 0.98 mm (2 A needs 0.7814 mm in 1 oz at 10 K, and
    // 0.9768 mm for the narrowest track JLCPCB's ±20 % tolerance makes of it).
    let pcb = fs::read_to_string(root.join("fab/Heater/Heater.kicad_pcb")).unwrap();
    assert!(
        pcb.contains("(width 0.98)"),
        "no track of 0.98 mm in the board"
    );
    let pro = fs::read_to_string(root.join("fab/Heater/Heater.kicad_pro")).unwrap();
    assert!(pro.contains("Track_0.98mm"), "a net class of 0.98 mm");
}

// ---- a joined bus interface that states no role (ADR 0064, stage 5) ----------------------
