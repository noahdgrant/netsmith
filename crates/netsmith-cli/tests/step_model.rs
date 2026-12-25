//! The STEP model of a part on disk (`.model`, ADR 0108), as `check` reports it: a file that is
//! not there is a warning, and a path outside the project stops the file.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../../examples/led.nsm");

/// A project with the LED board in `src/main.nsm` and `physical` as its physical file.
fn project(label: &str, physical: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(root.join("src/main.nsm"), LED).unwrap();
    fs::write(
        root.join("src/main.physical.nsm"),
        format!("physical for LedExample {{\n{physical}\n}}\n"),
    )
    .unwrap();
    root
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

const BLOCKS: &[u8] = include_bytes!("../../netsmith-3d/tests/models/blocks.step");

/// `dev board3d --format json` of `root`'s board, its stderr, and the parsed report.
fn board3d(root: &Path, extra: &[&str]) -> (String, serde_json::Value) {
    let mut args = vec!["dev", "board3d", "src/main.nsm", "--format", "json"];
    args.extend(extra);
    let run = netsmith(root, &args);
    let err = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(run.status.success(), "{err}");
    let report = serde_json::from_slice(&run.stdout).unwrap_or_else(|e| panic!("{e}: {err}"));
    (err, report)
}

fn part<'a>(report: &'a serde_json::Value, path: &str) -> &'a serde_json::Value {
    report["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["path"] == path)
        .unwrap_or_else(|| panic!("no part {path}"))
}

/// A part that states no model is drawn from its footprint's file in the project's models
/// folder (issue #763), and `check` says how many parts the table drew and which have none.
#[test]
fn a_part_with_no_model_is_drawn_from_the_models_folder() {
    let root = project("model-table-folder", "");
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"led\"\n\n[models]\nfolder = \"lib3d\"\n",
    )
    .unwrap();
    // The resistor is one of the standard chip sizes; each is given the one test model.
    let dir = root.join("lib3d/Resistor_SMD.3dshapes");
    fs::create_dir_all(&dir).unwrap();
    for size in ["0402_1005", "0603_1608", "0805_2012"] {
        fs::write(dir.join(format!("R_{size}Metric.step")), BLOCKS).unwrap();
    }
    let run = netsmith(&root, &["board", "check", "src/main.nsm"]);
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{err}");
    assert!(
        err.contains("note: LedExample: the model table (netsmith.toml) draws 1 part from a STEP model; 2 parts have no model"),
        "{err}"
    );
    assert!(err.contains("`power_in` (Connector_PinHeader_2.54mm:"), "{err}");

    let (_, report) = board3d(&root, &[]);
    let model = &part(&report, "r1")["model"];
    assert!(
        model["file"]
            .as_str()
            .is_some_and(|f| f.starts_with("lib3d/Resistor_SMD.3dshapes/R_")),
        "{model}"
    );
    assert!(part(&report, "led")["model"].is_null());
}
