//! `netsmith project lint` (issue #1104): the findings of a project, the `[lint]` table of its
//! manifest, `--strict`, `--format json` and the exit codes. The rules are tested in
//! `crates/netsmith-lint/tests`.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;
use serde_json::Value;

/// A board with one unused import and a module no board reaches. (The old road's second
/// finding was a board name against the guide; the new language makes a name's case a rule of
/// the language, page 02, and the linter's `naming` rule is cut.)
const SOURCE: &str = r#"import std::parts::passive::{Resistor, Capacitor}
import std::sources::Rail

board PullBoard {
    .supply: Rail {
        .voltage &= 3.3V +/- 5%
        .pos.net &= "3V3"
    }
    .r: Resistor { .resistance &= 10kohm +/- 5% }
    .supply.pos ~> .r ~> .supply.neg
}

module Spare {
    .r: Resistor
}
"#;

/// A project of `SOURCE` with `table` after the `[project]` table of its manifest.
fn project(label: &str, table: &str, source: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        format!("[project]\nname = \"pull\"\n\n{table}"),
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), source).unwrap();
    root
}

fn lint(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["project", "lint"])
        .args(args)
        .current_dir(cwd)
        .env("KICAD_CLI", "/nonexistent/kicad-cli")
        .output()
        .unwrap();
    (
        run.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

#[test]
fn findings_are_warnings_and_strict_makes_them_errors() {
    let root = project("lint-warn", "", SOURCE);
    let (code, _, err) = lint(&root, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains("warning: src/main.nsm:1:40: lint.unused_import: `Capacitor` is imported"),
        "{err}"
    );
    assert!(
        err.contains("warning: src/main.nsm:13:8: lint.unused_definition: the module `Spare` is never used"),
        "{err}"
    );
    assert!(err.contains("lint: 2 findings in 1 file"), "{err}");
    let (code, _, err) = lint(&root, &["--strict"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("error: src/main.nsm:1:40: lint.unused_import"), "{err}");
}

#[test]
fn json_has_the_fields_of_check() {
    let root = project("lint-json", "", SOURCE);
    let (code, out, err) = lint(&root, &["--format", "json"]);
    assert_eq!(code, 0, "{err}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["command"], "project lint");
    assert_eq!(report["ok"], true);
    let first = &report["findings"][0];
    assert_eq!(first["severity"], "warning");
    assert_eq!(first["code"], "lint.unused_import");
    assert_eq!(first["file"], "src/main.nsm");
    assert_eq!(first["line"], 1);
    assert_eq!(first["column"], 40);
    assert!(first["message"].as_str().unwrap().contains("`Capacitor`"));
}

#[test]
fn the_manifest_turns_a_rule_off_and_makes_findings_errors() {
    let root = project(
        "lint-table",
        "[lint]\noff = [\"unused_import\"]\nfindings = \"error\"\n",
        SOURCE,
    );
    let (code, _, err) = lint(&root, &[]);
    assert_eq!(code, 1, "{err}");
    assert!(!err.contains("lint.unused_import"), "{err}");
    assert!(err.contains("error: src/main.nsm:13:8: lint.unused_definition"), "{err}");
    let clean = SOURCE.replace("module Spare {\n    .r: Resistor\n}\n", "");
    assert_ne!(clean, SOURCE);
    let root = project("lint-clean", "[lint]\noff = [\"unused_import\"]\nfindings = \"error\"\n", &clean);
    let (code, _, err) = lint(&root, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("lint: no findings"), "{err}");
}

#[test]
fn a_rule_that_does_not_exist_and_a_source_that_does_not_check_cannot_run() {
    let root = project("lint-unknown", "[lint]\noff = [\"namign\"]\n", SOURCE);
    let (code, _, err) = lint(&root, &[]);
    assert_eq!(code, 2, "{err}");
    // The new linter's words.
    assert!(err.contains("[lint] off: `namign` names no rule of the linter"), "{err}");
    let root = project(
        "lint-broken",
        "",
        &SOURCE.replacen(".r: Resistor", ".r: Resistr", 1),
    );
    let (code, _, err) = lint(&root, &[]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("src/main.nsm does not check (1 error)"), "{err}");
}

#[test]
fn the_linter_writes_nothing() {
    let root = project("lint-writes", "", SOURCE);
    let before: Vec<_> = fs::read_dir(&*root).unwrap().map(|e| e.unwrap().path()).collect();
    let (code, _, err) = lint(&root, &["--strict"]);
    assert_eq!(code, 1, "{err}");
    let after: Vec<_> = fs::read_dir(&*root).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(before.len(), after.len());
    assert_eq!(fs::read_to_string(root.join("src/main.nsm")).unwrap(), SOURCE);
}

/// A board of the new language (`docs/spec`) with one unused import.
const RESET_SOURCE: &str = r#"import std::sources::Rail
import std::parts::passive::{Capacitor, Led, Resistor}
import std::parts::connector::Header1x2

board Probe {
    .supply: Rail { .voltage &= 5V +/- 5% }
    .r: Resistor
    .led: Led { .current &= 5mA..15mA }
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
    .supply.pos ~> .r ~> .led ~> .supply.neg
}
"#;

#[test]
fn reset_lints_the_new_language_and_refuses_a_cut_rule() {
    let root = project("lint-reset", "", RESET_SOURCE);
    let (code, _, err) = lint(&root, &[]);
    assert_eq!(code, 0, "{err}");
    assert!(
        err.contains("warning: src/main.nsm:2:30: lint.unused_import: `Capacitor` is imported"),
        "{err}"
    );
    assert!(err.contains("lint: 1 finding in 1 file"), "{err}");
    let (code, _, err) = lint(&root, &["--strict", "src/main.nsm"]);
    assert_eq!(code, 1, "{err}");

    let cut = project("lint-reset-cut", "[lint]\noff = [\"naming\"]\n", RESET_SOURCE);
    let (code, _, err) = lint(&cut, &[]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("rule of the language (page 02)"), "{err}");
}
