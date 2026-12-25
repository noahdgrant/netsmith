//! A hand pick end to end (ADR 0122, ADR 0143): `.mpn &= "..."` in the source holds a part to that row,
//! before the pick lock, and the lock records it.

use std::{fs, path::Path, process::Command};

use netsmith_testkit::TempDir;

const LED: &str = include_str!("../../../examples/led.nsm");

/// The pick the solver makes for `r1`, and one it does not make that fits as well (as in
/// `pick_lock.rs`), as the new lock names them in its diff (13 4.6: the part number and maker).
const SOLVER_ROW: &str = "0402WGF3300TCE (UNI-ROYAL)";
const OTHER_ROW: &str = "0603WAF3900T5E (UNI-ROYAL)";

fn project(label: &str, source: &str) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(root.join("src/main.nsm"), source).unwrap();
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

fn stderr(run: &std::process::Output) -> String {
    String::from_utf8_lossy(&run.stderr).to_string()
}

fn stdout(run: &std::process::Output) -> String {
    String::from_utf8_lossy(&run.stdout).to_string()
}

fn lock(root: &Path) -> String {
    fs::read_to_string(root.join("src/main.lock.toml")).unwrap()
}

/// The LED board with `r1` held to the row with the manufacturer part number `mpn`.
fn hand_picked(mpn: &str) -> String {
    let source = LED.replace(
        "    .r1: Resistor\n",
        &format!("    .r1: Resistor {{ .mpn &= \"{mpn}\" }}\n"),
    );
    assert_ne!(source, LED, "the example has `.r1: Resistor`");
    source
}

/// The line of the lock's `picks` table for `r1` held to `mpn`.
fn locked(mpn: &str) -> String {
    format!("r1 = {{ manufacturer = \"UNI-ROYAL\", mpn = \"{mpn}\" }}")
}

/// The manufacturer part numbers of the rows of `OTHER_ROW` and of a 2.2 kohm 0402 resistor.
const OTHER_MPN: &str = "0603WAF3900T5E";
const HOT_MPN: &str = "0402WGF2201TCE";

#[test]
fn a_hand_pick_is_the_pick_and_the_lock_records_it() {
    let root = project("hand-pick", &hand_picked(OTHER_MPN));
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(stdout(&run).contains("R_0603"), "{}", stdout(&run));
    assert!(lock(&root).contains(&locked(OTHER_MPN)), "{}", lock(&root));
    // The new road notes every build's checks that are not evaluated; no note is about the lock.
    assert!(!stderr(&run).contains("lock"), "{}", stderr(&run));
}

#[test]
fn a_hand_pick_comes_before_the_lock_and_lock_update_records_it() {
    let root = project("hand-pick-over-lock", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    assert!(lock(&root).contains(&locked("0402WGF3300TCE")));
    fs::write(root.join("src/main.nsm"), hand_picked(OTHER_MPN)).unwrap();
    // The build takes the hand pick and says that the lock differs, which it leaves alone.
    let run = netsmith(&root, &["board", "build"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert!(stdout(&run).contains("R_0603"), "{}", stdout(&run));
    assert!(
        // The new road's note of a locked choice that moved (13 4.6.3), with both part numbers.
        stderr(&run).contains(
            "the lock's 0402WGF3300TCE for `.r1` no longer fits; picked 0603WAF3900T5E"
        ),
        "{}",
        stderr(&run)
    );
    assert!(!netsmith(&root, &["board", "build", "--locked"]).status.success());
    // `project lock --check` says the lock is not current, and `--update` writes the hand-picked row.
    let check = netsmith(&root, &["project", "lock", "--check"]);
    assert_eq!(check.status.code(), Some(1), "{}", stderr(&check));
    let update = netsmith(&root, &["project", "lock", "--update"]);
    assert!(update.status.success(), "{}", stderr(&update));
    assert!(lock(&root).contains(&locked(OTHER_MPN)), "{}", lock(&root));
    assert!(netsmith(&root, &["project", "lock", "--check"]).status.success());
    assert!(netsmith(&root, &["board", "build", "--locked"]).status.success());
}

/// The lines of a run's output about the row of the part at `path` of the LED board (not the
/// line about its footprint).
fn lines_of(said: &str, path: &str) -> Vec<String> {
    // The new lock's diff line of a pick (13 4.6).
    let head = format!("  LedExample: pick `{path}`: ");
    said.lines()
        .filter_map(|l| l.strip_prefix(&head))
        .map(str::to_string)
        .collect()
}

// The new road's lock diff does not say that a row was taken for a hand pick, or where the
// source states it ("; taken for the hand pick in the source: `.mpn &= ...` at ..."), which the
// old road did: taken for the owner's review, #1908. The diff still names the row taken.
#[test]
fn the_lock_diff_takes_the_hand_picked_row_and_the_solvers_when_it_goes() {
    let root = project("hand-pick-diff", LED);
    assert!(netsmith(&root, &["board", "build"]).status.success());
    let source = hand_picked(OTHER_MPN);
    fs::write(root.join("src/main.nsm"), &source).unwrap();
    for (mode, code) in [("--check", 1), ("--update", 0)] {
        let run = netsmith(&root, &["project", "lock", mode]);
        assert_eq!(run.status.code(), Some(code), "{}", stderr(&run));
        let said = stdout(&run);
        let lines = lines_of(&said, "r1");
        assert!(
            lines.len() == 1 && lines[0].starts_with(&format!("{SOLVER_ROW} -> {OTHER_ROW}")),
            "{mode}: {said}"
        );
    }
    // The same line in the JSON document, for a part the lock had no entry for.
    fs::remove_file(root.join("src/main.lock.toml")).unwrap();
    let run = netsmith(&root, &["project", "lock", "--update", "--format", "json"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let document: serde_json::Value = serde_json::from_str(&stdout(&run)).unwrap();
    let changes: Vec<&str> = document["files"][0]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert!(
        changes.contains(&format!("LedExample: pick `r1`: + {OTHER_ROW}").as_str()),
        "{changes:?}"
    );
    // The pick removed, the part takes the solver's row.
    fs::write(root.join("src/main.nsm"), LED).unwrap();
    let run = netsmith(&root, &["project", "lock", "--update"]);
    assert!(run.status.success(), "{}", stderr(&run));
    let said = stdout(&run);
    let lines = lines_of(&said, "r1");
    assert!(
        lines.len() == 1 && lines[0].starts_with(&format!("{OTHER_ROW} -> {SOLVER_ROW}")),
        "{said}"
    );
}

#[test]
fn a_hand_picked_row_that_fails_stops_the_build_at_the_narrowing() {
    // 2.2 kohm leaves the LED below its current: the new road works the LED's current out from
    // its forward voltage (page 07), where the old road failed the resistor's power first.
    let source = hand_picked(HOT_MPN);
    let root = project("hand-pick-fails", &source);
    let run = netsmith(&root, &["board", "build"]);
    assert!(!run.status.success());
    let said = stderr(&run);
    assert!(said.contains(".led.current works out to"), "{said}");
    // The new road gives no second message that points at the narrowing ("`r1` is held by
    // `.mpn &= ...` to one row ..."), which the old road did: taken for the owner's review,
    // #1908.
    // `project lock --check` cannot tell, and says why in the solver's words.
    let check = netsmith(&root, &["project", "lock", "--check"]);
    assert_eq!(check.status.code(), Some(2), "{}", stderr(&check));
    assert!(stderr(&check).contains(".led.current works out to"), "{}", stderr(&check));
}

// A picks file of netsmith 0.12 and before, and a hand pick by `.lcsc` that `project
// migrate-offers` rewrote, are files of the old road: their tests went with the conversion of
// old files (switch plan, PR 1). On the new road `.lcsc` is not a member of a part.
