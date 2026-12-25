//! The swap on the reset road (switch plan E, #1864), over the port of `led` and its lock: the
//! rows near the resistor's pick, each judged with every other choice kept, the change to the
//! lock each makes, and the next build holding the one written.

use std::fs;
use std::path::Path;

use netsmith_editor::Backend;
use netsmith_editor::api::{SwapApply, SwapCheck};
use netsmith_fabricate::project::Target;
use netsmith_fabricate::refresh::Network;
use netsmith_pipeline::Language;
use netsmith_testkit::TempDir;
use netsmith_workspace::Workspace;

const LED: &str = include_str!("../../netsmith-realize/tests/fixtures/ports/led.nsm");
const LED_LOCK: &str = include_str!("../../netsmith-realize/tests/fixtures/ports/led.lock.toml");

/// A project of `main` as its one top-level file, with `lock` beside it when given.
fn project(root: &Path, main: &str, lock: Option<&str>) {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), main).unwrap();
    if let Some(lock) = lock {
        fs::write(root.join("src/main.lock.toml"), lock).unwrap();
    }
}

/// The reset road's editor of the project at `root`, offline.
fn open(root: &Path) -> Workspace {
    let editor = Workspace::open_deferred(Target::resolve_from(root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"))
        .with_language(Language::Reset(Box::default()))
        .with_network(Network {
            now: Some(1_793_620_800),
            offline: true,
            cache_dir: None,
            ..Network::default()
        });
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    editor
}

/// The manufacturer's part number of the part at `path` of the board.
fn mpn_of(editor: &Workspace, path: &str) -> String {
    let bom = editor.bom("LedExample").unwrap();
    let part = editor
        .board("LedExample")
        .unwrap()
        .parts
        .into_iter()
        .find(|p| p.path == path)
        .unwrap();
    bom.lines
        .iter()
        .find(|l| l.designators.contains(&part.refdes))
        .and_then(|l| l.mpn.clone())
        .unwrap_or_else(|| panic!("no line of {path}"))
}

#[test]
fn the_swap_lists_the_rows_near_the_pick_each_judged_with_the_change_to_the_lock() {
    let root = TempDir::new("reset-swap-list");
    project(&root, LED, Some(LED_LOCK));
    let editor = open(&root);
    assert_eq!(mpn_of(&editor, "r1"), "0402WGF3300TCE");
    // The BOM offers the swap on the resistor and the LED, whose catalogs have other rows.
    let bom = editor.bom("LedExample").unwrap();
    assert!(bom.swaps.contains(&"R1".to_string()), "{:?}", bom.swaps);

    let swap = editor.swap("LedExample", "R1").unwrap();
    assert_eq!(swap.path, "r1");
    assert!(swap.refused.is_none(), "{:?}", swap.refused);
    assert!(swap.message.starts_with("R1 is 0402WGF3300TCE (UNI-ROYAL)"), "{}", swap.message);
    assert!(swap.stated.as_ref().is_some_and(|s| s.file == "src/main.nsm"));
    assert_eq!(swap.alternatives.len(), 3, "{:?}", swap.alternatives);
    for alt in &swap.alternatives {
        assert_ne!(alt.mpn.as_deref(), Some("0402WGF3300TCE"));
        // The nearest rows of 330 ohm are its neighbours in value, in the same package: each
        // still holds the LED's current.
        assert_eq!(alt.check, SwapCheck::Passes, "{alt:?}");
        assert!(alt.line.contains("resistance"), "{}", alt.line);
        assert!(!alt.line.contains("package"), "{}", alt.line);
        assert!(alt.sku.as_deref().is_some_and(|s| s.starts_with('C')), "{alt:?}");
        let edit = alt.edit.as_ref().expect("an edit of the lock");
        assert_eq!(edit.at.file, "src/main.lock.toml");
        assert_eq!(
            edit.old,
            "r1 = { manufacturer = \"UNI-ROYAL\", mpn = \"0402WGF3300TCE\" }"
        );
        assert!(
            edit.new.contains(&format!("mpn = \"{}\"", alt.name)) && edit.new.contains("held"),
            "{}",
            edit.new
        );
    }
}

#[test]
fn a_swap_holds_the_row_in_the_lock_and_the_next_build_picks_it() {
    let root = TempDir::new("reset-swap-apply");
    project(&root, LED, Some(LED_LOCK));
    let editor = open(&root);
    let swap = editor.swap("LedExample", "R1").unwrap();
    let chosen = swap.alternatives[0].name.clone();
    let swapped = editor
        .swap_apply(&SwapApply {
            board: "LedExample".into(),
            refdes: "R1".into(),
            alternative: chosen.clone(),
        })
        .unwrap();
    assert_eq!(swapped.file, "src/main.lock.toml");
    // The source is as it was; the lock holds the row, and keeps the other parts' entries.
    assert_eq!(fs::read_to_string(root.join("src/main.nsm")).unwrap(), LED);
    let lock = fs::read_to_string(root.join("src/main.lock.toml")).unwrap();
    assert!(
        lock.contains(&format!("mpn = \"{chosen}\"")) && lock.contains("held = \"chosen with the swap\""),
        "{lock}"
    );
    assert!(lock.contains("mpn = \"KT-0603R\"") && lock.contains("r1 = \"R1\""), "{lock}");
    // A new analysis reads the lock: the part is the row chosen, and nothing else moved.
    let again = open(&root);
    assert_eq!(mpn_of(&again, "r1"), chosen);
    assert_eq!(mpn_of(&again, "led"), "KT-0603R");
}

#[test]
fn with_no_lock_the_swap_writes_the_lock_the_build_records() {
    let root = TempDir::new("reset-swap-no-lock");
    project(&root, LED, None);
    let editor = open(&root);
    let swap = editor.swap("LedExample", "R1").unwrap();
    let alt = &swap.alternatives[0];
    let edit = alt.edit.as_ref().unwrap();
    assert_eq!(edit.old, "", "nothing there to replace");
    editor
        .swap_apply(&SwapApply {
            board: "LedExample".into(),
            refdes: "R1".into(),
            alternative: alt.name.clone(),
        })
        .unwrap();
    let lock = fs::read_to_string(root.join("src/main.lock.toml")).unwrap();
    assert!(lock.contains("[LedExample.picks]") && lock.contains("led = {"), "{lock}");
    assert_eq!(mpn_of(&open(&root), "r1"), alt.name);
}

#[test]
fn a_row_that_breaks_a_relation_fails_and_is_not_written() {
    // A current held to a band the 330 ohm row just meets (7.76mA..11.6mA with its tolerances):
    // its neighbours in value give the LED too much or too little.
    let text = LED.replace(".current &= 5mA..15mA", ".current &= 7.5mA..12mA");
    assert_ne!(text, LED);
    let root = TempDir::new("reset-swap-fails");
    project(&root, &text, None);
    let editor = open(&root);
    let swap = editor.swap("LedExample", "R1").unwrap();
    let failing = swap
        .alternatives
        .iter()
        .find(|a| a.check == SwapCheck::Fails)
        .unwrap_or_else(|| panic!("no row fails: {:?}", swap.alternatives));
    assert!(failing.why.as_deref().is_some_and(|w| !w.is_empty()), "{failing:?}");
    let refused = editor
        .swap_apply(&SwapApply {
            board: "LedExample".into(),
            refdes: "R1".into(),
            alternative: failing.name.clone(),
        })
        .unwrap_err();
    assert_eq!(refused.status, 422, "{}", refused.message);
    assert!(!root.join("src/main.lock.toml").exists());
}

#[test]
fn a_lock_of_the_old_format_is_refused_with_the_command_that_converts_it() {
    let root = TempDir::new("reset-swap-old-lock");
    project(&root, LED, None);
    let editor = open(&root);
    fs::write(
        root.join("src/main.lock.toml"),
        "version = 2\n\n[LedExample.r1]\nlcsc = \"C25104\"\n",
    )
    .unwrap();
    // The analysis is kept: only the swap reads the lock again.
    let swap = editor.swap("LedExample", "R1").unwrap();
    assert!(
        swap.refused
            .as_deref()
            .is_some_and(|r| r.contains("project lock --update")),
        "{:?}",
        swap.refused
    );
    assert!(swap.alternatives.iter().all(|a| a.edit.is_none()));
}
