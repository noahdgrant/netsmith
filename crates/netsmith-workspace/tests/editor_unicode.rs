//! Names with letters outside ASCII, through every part of the editor that turns a span (a byte
//! range) into lines, columns or a slice of the text. A span's end can fall inside a character of
//! two or more bytes; the server must answer, not panic (review of night 3, finding 1).
//!
//! The new language takes ASCII only outside text and comments, so a name in such letters is
//! an error at its place: the tests that read the outline, the hover and a checker's problem of
//! such a name went with them (switch plan 3.9, "Shipped without in 0.13.0").

use std::fs;

use netsmith_workspace::Workspace;
use netsmith_fabricate::project::Target;
use netsmith_editor::Backend;
use netsmith_testkit::TempDir;

/// A project with `text` as its one top-level file.
fn project(name: &str, text: &str) -> (TempDir, Workspace) {
    let root = TempDir::new(&format!("editor-unicode-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), text).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

#[test]
fn a_file_that_ends_in_a_two_byte_letter_does_not_break_the_project_listing() {
    for text in ["interface Pé {}\nboard B {\n    .aux: Pé", "board Bé", "é"] {
        let (_root, editor) = project("tail", text);
        let _ = editor.project();
        let _ = editor.analysis();
    }
}

#[test]
fn a_text_that_stops_inside_a_name_is_a_problem_with_a_place_and_not_a_panic() {
    for text in ["board Bé {\n    .r: é", "board é", "board B {\n    .é"] {
        let (_root, editor) = project("stop", text);
        let analysis = editor.analysis();
        assert!(analysis.errors >= 1, "{text:?}: {:?}", analysis.problems);
        for problem in &analysis.problems {
            if let Some(at) = &problem.at {
                assert!(at.line >= 1 && at.column >= 1, "{at:?}");
            }
        }
    }
}
