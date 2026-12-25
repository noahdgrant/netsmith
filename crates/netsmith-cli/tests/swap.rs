//! `netsmith board swap` (issue #1094) is the editor's swap (issue #800) on the command line:
//! the alternatives it lists are the editor's for the same part, and applying one writes the
//! lock the editor's `POST /api/swap` writes. On the new road (switch plan E, #1893) the swap is
//! offered for a part the build picked a row for: the rows near the pick, and `--apply` holds the
//! row in the pick lock beside the source and leaves the source as it is.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use netsmith_editor::Backend;
use netsmith_editor::api::{Swap, SwapApply};
use netsmith_fabricate::project::Target;
use netsmith_testkit::TempDir;
use netsmith_workspace::Workspace;

/// A resistor in series with an LED on 5 V, and its pick lock.
const LED: &str = include_str!("../../../examples/led.nsm");
const LED_LOCK: &str = include_str!("../../../examples/led.lock.toml");

/// A project of the LED example and its lock, with `edit` applied to the source: `(old, new)`,
/// whose old text must be there.
fn project(label: &str, edit: Option<(&str, &str)>) -> TempDir {
    let root = TempDir::new(label);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"own\"\n").unwrap();
    let source = match edit {
        Some((old, new)) => netsmith_testkit::replaced(LED, old, new),
        None => LED.to_string(),
    };
    fs::write(root.join("src/main.nsm"), source).unwrap();
    fs::write(root.join("src/main.lock.toml"), LED_LOCK).unwrap();
    root
}

fn swap(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_netsmith"))
        .args(["board", "swap"])
        .args(args)
        .current_dir(cwd)
        .env("NETSMITH_NO_KICAD", "1")
        .output()
        .unwrap()
}

fn said(run: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    )
}

/// The editor's backend on the project, its one board and the designator of `r1`.
fn editor(root: &Path) -> (Workspace, String, String) {
    let editor = Workspace::open(Target::resolve_from(root, None).unwrap()).unwrap();
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    let board = analysis.boards[0].name.clone();
    let refdes = editor
        .board(&board)
        .unwrap()
        .parts
        .iter()
        .find(|p| p.path == "r1")
        .unwrap()
        .refdes
        .clone();
    (editor, board, refdes)
}

/// The source and the lock of the project at `root`, to say that nothing was written.
fn files(root: &Path) -> (String, String) {
    (
        fs::read_to_string(root.join("src/main.nsm")).unwrap(),
        fs::read_to_string(root.join("src/main.lock.toml")).unwrap(),
    )
}

#[test]
fn the_alternatives_are_the_editors_for_the_same_part() {
    let root = project("cli-swap-list", None);
    let before = files(&root);
    let (editor, board, refdes) = editor(&root);
    let expected = editor.swap(&board, &refdes).unwrap();
    assert!(expected.alternatives.len() > 1, "{expected:?}");
    // By path and by designator, the JSON is the editor's answer.
    for part in ["r1", refdes.as_str()] {
        let run = swap(&root, &[part, "--format", "json"]);
        assert!(run.status.success(), "{}", said(&run));
        let got: Swap = serde_json::from_slice(&run.stdout).unwrap();
        assert_eq!(got, expected);
    }
    // The text lists each alternative's line, check and edit: the lock's line of the part,
    // held.
    let run = swap(&root, &["r1"]);
    assert!(run.status.success(), "{}", said(&run));
    let text = String::from_utf8_lossy(&run.stdout);
    for (i, alt) in expected.alternatives.iter().enumerate() {
        assert!(text.contains(&format!("  {}. {}: ", i + 1, alt.line)), "{text}");
    }
    assert!(text.contains("passes every check"), "{text}");
    assert!(
        text.contains("writes src/main.lock.toml:")
            && text.contains("`r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF3300TCE\" }` -> `r1 = { held = \"chosen with the swap\""),
        "{text}"
    );
    assert!(text.contains("Hold one in the pick lock with `netsmith board swap r1 --apply "), "{text}");
    // Nothing was written.
    assert_eq!(files(&root), before);
}

#[test]
fn applying_one_writes_what_the_editors_post_writes() {
    let by_editor = project("cli-swap-editor", None);
    let by_cli = project("cli-swap-cli", None);
    let before = files(&by_cli);
    let (editor, board, refdes) = editor(&by_editor);
    let listed = editor.swap(&board, &refdes).unwrap();
    // Not the first, so that the choice by LCSC number is seen to choose.
    let alternative = &listed.alternatives[1];
    assert!(alternative.edit.is_some(), "{listed:?}");
    let posted = editor
        .swap_apply(&SwapApply {
            board,
            refdes,
            alternative: alternative.name.clone(),
        })
        .unwrap();
    let lcsc = alternative.sku.as_deref().unwrap();
    let run = swap(&by_cli, &["r1", "--apply", lcsc, "--format", "json"]);
    assert!(run.status.success(), "{}", said(&run));
    let answer: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(answer["file"], posted.file.as_str(), "{answer}");
    assert_eq!(answer["file"], "src/main.lock.toml", "{answer}");
    assert_eq!(answer["lock"], serde_json::Value::Null, "{answer}");
    assert_eq!(answer["alternative"]["name"], alternative.name.as_str());
    // The lock is the editor's, the row held in it; the source is as it was.
    let (source, lock) = files(&by_cli);
    assert_eq!(lock, files(&by_editor).1);
    assert_ne!(lock, before.1);
    assert!(
        lock.contains(&format!("mpn = \"{}\"", alternative.name))
            && lock.contains("held = \"chosen with the swap\""),
        "{lock}"
    );
    assert_eq!(source, before.0);
}

#[test]
fn a_part_with_nothing_to_swap_or_a_name_that_matches_nothing_fails() {
    let root = project(
        "cli-swap-none",
        Some((
            "    .r1: Resistor\n",
            "    .r1: Resistor\n    .hole: MountingHole\n",
        )),
    );
    let source = fs::read_to_string(root.join("src/main.nsm")).unwrap();
    fs::write(
        root.join("src/main.nsm"),
        netsmith_testkit::replaced(
            &source,
            "import std::sources::Rail\n",
            "import std::sources::Rail\nimport std::parts::mechanical::MountingHole\n",
        ),
    )
    .unwrap();
    // No row is picked for a mounting hole: what the command checked, exit 1.
    let run = swap(&root, &["hole"]);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    assert!(said(&run).contains("nothing to swap"), "{}", said(&run));
    // No such part: a mistake, exit 2.
    let run = swap(&root, &["r99"]);
    assert_eq!(run.status.code(), Some(2), "{}", said(&run));
    let root = project("cli-swap-unknown", None);
    let before = files(&root);
    let run = swap(&root, &["r1", "--apply", "C0"]);
    assert_eq!(run.status.code(), Some(2), "{}", said(&run));
    assert!(said(&run).contains("is not an alternative"), "{}", said(&run));
    assert_eq!(files(&root), before);
}
