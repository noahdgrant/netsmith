//! The physical files on the reset road (switch plan, track C): the warning on a physical file
//! the road does not read (C0).

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_check::Loader;
use netsmith_pipeline::reset;
use netsmith_pipeline::{Language, Outcome, outcome_in, render_problems};
use netsmith_solve::Catalogs;
use netsmith_testkit::TempDir;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The LED port, which states its process.
fn led_port() -> String {
    fs::read_to_string(root().join("crates/netsmith-realize/tests/fixtures/ports/led.nsm"))
        .expect("the port reads")
}

/// The file at `path` on the reset road, with no lock and no KiCad library.
fn built(path: &Path) -> Result<Outcome, String> {
    let text = fs::read_to_string(path).expect("the source reads");
    let name = path.display().to_string();
    outcome_in(
        &Language::Reset(Box::default()),
        &name,
        &text,
        &Loader::std(),
        &Catalogs::default(),
        None,
        &|_| {},
    )
    .map_err(|problems| render_problems(&problems))
}

// C0. The guard.

/// A board with no physical file has no note about one.
#[test]
fn a_board_with_no_physical_file_is_not_warned() {
    let dir = TempDir::new("reset-physical-none");
    let source = dir.path().join("led.nsm");
    fs::write(&source, led_port()).unwrap();
    let outcome = built(&source).unwrap_or_else(|e| panic!("{e}"));
    let notes = &outcome.boards[0].notes;
    assert!(!notes.iter().any(|n| n.contains(".physical.nsm")), "{notes:?}");
}

/// A physical file beside the board, which the road does not read yet, is a warning on each
/// board: a build that lacks the outline and the requirements does not look right.
#[test]
fn a_physical_file_the_road_does_not_read_is_a_warning() {
    let dir = TempDir::new("reset-physical-unread");
    let source = dir.path().join("led.nsm");
    fs::write(&source, led_port()).unwrap();
    fs::write(
        dir.path().join("led.physical.nsm"),
        "import std::pcb::Outline\n\nphysical for LedExample {\n    case {\n        .outline: Outline { .width &= 20mm; .height &= 10mm }\n    }\n}\n",
    )
    .unwrap();
    let outcome = built(&source).unwrap_or_else(|e| panic!("{e}"));
    let board = &outcome.boards[0];
    let note = board
        .notes
        .iter()
        .find(|n| n.contains("led.physical.nsm"))
        .unwrap_or_else(|| panic!("{:?}", board.notes));
    assert!(note.starts_with("warning: ") && note.contains("is not read on the reset road"));
    assert_eq!(board.notes.len(), board.note_causes.len());
    assert_eq!(*note, reset::unread_physical(&format!("{}", dir.path().join("led.physical.nsm").display())));
}
