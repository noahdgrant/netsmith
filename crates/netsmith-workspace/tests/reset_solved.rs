//! What the resolve worked out for a part, in its card, on the reset road (switch plan E,
//! #1863), over the port of `two_boards`: the capacitance a capacitor keeps under its bias,
//! the tolerance and the ratings of the row picked, and the row.

use std::fs;
use std::path::Path;

use netsmith_editor::Backend;
use netsmith_editor::api::{BoardDetail, Solved};
use netsmith_fabricate::project::Target;
use netsmith_pipeline::Language;
use netsmith_testkit::TempDir;
use netsmith_workspace::Workspace;

const TWO_BOARDS: &str =
    include_str!("../../netsmith-realize/tests/fixtures/ports/two_boards.nsm");

/// A project of `main` as its one top-level file, and the reset road's editor of it.
fn open(root: &Path, main: &str) -> Workspace {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), main).unwrap();
    Workspace::open_deferred(Target::resolve_from(root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"))
        .with_language(Language::Reset(Box::default()))
}

/// The solved values of the part at `path` of `board`.
fn solved(board: &BoardDetail, path: &str) -> Solved {
    let part = board
        .parts
        .iter()
        .find(|p| p.path == path)
        .unwrap_or_else(|| {
            panic!(
                "no part {path} in {:?}",
                board.parts.iter().map(|p| &p.path).collect::<Vec<_>>()
            )
        });
    part.solved
        .clone()
        .unwrap_or_else(|| panic!("{path} has nothing solved"))
}

fn ratings(solved: &Solved) -> Vec<(&str, &str)> {
    solved
        .ratings
        .iter()
        .flatten()
        .map(|r| (r.name.as_str(), r.range.text.as_str()))
        .collect()
}

#[test]
fn a_capacitor_says_what_it_keeps_under_its_bias_and_what_its_row_is_rated_for() {
    let root = TempDir::new("reset-solved-capacitor");
    let editor = open(&root, TWO_BOARDS);
    let power = editor.board("TwoBoards/power").unwrap();
    let cap = solved(&power, "stage.output_cap");

    // What the stage asks of it, `>= 4.7uF`, bounds it without stating it.
    let effective = cap.effective_capacitance.as_ref().expect("derated");
    assert!(effective.lo >= 4.7e-6 * (1.0 - 1e-9), "{effective:?}");
    // The bias is the 3.3 V rail across it, with its 5 %.
    let bias = cap.bias.as_ref().expect("the bias");
    assert!(
        (bias.lo - 3.135).abs() < 1e-6 && (bias.hi - 3.465).abs() < 1e-6,
        "{bias:?}"
    );
    // The row's tolerance and its voltage rating, which the source does not state.
    assert!(cap.tolerance.as_ref().is_some_and(|t| t.percent > 0.0), "{cap:?}");
    let max_voltage = cap
        .ratings
        .iter()
        .flatten()
        .find(|r| r.name == "max_voltage")
        .unwrap_or_else(|| panic!("no voltage rating in {:?}", ratings(&cap)));
    // At least one and a half times the rail.
    assert!(max_voltage.range.lo >= 3.465 * 1.5, "{max_voltage:?}");
    let row = cap.row.as_ref().expect("a catalog row");
    assert_eq!(row.catalog.as_deref(), Some("capacitor"));
    assert!(row.mpn.is_some() && !row.generic, "{row:?}");
}

#[test]
fn a_resistor_has_its_rows_tolerance_and_a_connector_only_its_row() {
    let root = TempDir::new("reset-solved-resistor");
    let editor = open(&root, TWO_BOARDS);
    let led = editor.board("TwoBoards/led").unwrap();

    let r1 = solved(&led, "r1");
    assert!(r1.effective_capacitance.is_none() && r1.bias.is_none(), "{r1:?}");
    assert!(r1.tolerance.as_ref().is_some_and(|t| t.percent > 0.0), "{r1:?}");
    let row = r1.row.as_ref().expect("r1's row");
    assert_eq!(row.catalog.as_deref(), Some("resistor"));
    assert!(row.mpn.is_some(), "{row:?}");
    // The row's number is also the part's own.
    let part = led.parts.iter().find(|p| p.path == "r1").unwrap();
    assert_eq!(part.sku, row.sku);

    let socket = solved(&led, "power_in");
    assert!(
        socket.effective_capacitance.is_none() && socket.tolerance.is_none(),
        "{socket:?}"
    );
    assert!(socket.row.is_some(), "{socket:?}");
}

#[test]
fn what_the_source_states_is_not_reported_as_solved() {
    // A capacitance the board states (the row the resolve picks anyway) is no solved
    // tolerance; what the resolve derives from it still is.
    let text = TWO_BOARDS.replace(
        ".output_cap: Capacitor { .effective_capacitance >= 4.7uF }",
        ".output_cap: Capacitor { .effective_capacitance >= 4.7uF; .capacitance &= 22uF +/- 20% }",
    );
    assert_ne!(text, TWO_BOARDS);
    let root = TempDir::new("reset-solved-stated");
    let editor = open(&root, &text);
    assert_eq!(editor.analysis().errors, 0, "{:?}", editor.analysis().problems);
    let power = editor.board("TwoBoards/power").unwrap();
    let cap = solved(&power, "stage.output_cap");
    assert!(cap.tolerance.is_none(), "{cap:?}");
    assert!(cap.effective_capacitance.is_some(), "{cap:?}");
}
