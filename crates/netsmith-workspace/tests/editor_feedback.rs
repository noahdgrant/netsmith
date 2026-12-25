//! What the editor tells the page about the analysis: the stage, board and instance of each
//! problem, the places that power nodes and stages point at, and the events an analysis of the
//! files on disk reports while it runs (ADR 0019, "Editor API additions").

use std::{
    fs,
    sync::{Arc, Mutex},
};

use netsmith_fabricate::project::Target;
use netsmith_workspace::Workspace;
use netsmith_editor::{
    AnalysisEvent, Backend,
    api::ProblemStage,
};
use netsmith_testkit::TempDir;

const TWO_BOARDS: &str = include_str!("../../../examples/two_boards.nsm");
const LED: &str = include_str!("../../../examples/led.nsm");

/// A project with `main` as its one top-level file and a module beside it.
fn project(name: &str, main: &str) -> TempDir {
    let root = TempDir::new(&format!("editor-feedback-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), main).unwrap();
    fs::write(
        root.join("src/power.nsm"),
        "//! A module.\n\nimport std::sources::Rail\n\n/// A supply.\ninterface Supply {\n    .rail: Rail\n}\n",
    )
    .unwrap();
    root
}

fn open(root: &TempDir) -> Workspace {
    Workspace::open(Target::resolve_from(root, None).unwrap()).unwrap()
}

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines().position(|l| l.contains(needle)).unwrap() as u32 + 1
}

#[test]
fn a_checker_error_in_a_module_or_a_system_belongs_to_no_one_board() {
    // `LdoStage` is a module that two boards could share: a mistake in it is nobody's.
    let bad = TWO_BOARDS.replace(
        "    .vin ~ .regulator.vin\n",
        "    .vin ~ .regulator.vin\n    .vin ~ .nowhere\n",
    );
    let root = project("stage-check-module", &bad);
    let analysis = open(&root).analysis();
    let p = analysis
        .problems
        .iter()
        .find(|p| p.message.contains("nowhere"))
        .unwrap_or_else(|| panic!("{:?}", analysis.problems));
    assert_eq!(
        (p.stage, p.board.as_deref(), p.path.as_deref()),
        (Some(ProblemStage::Check), None, None)
    );
}

#[test]
fn the_power_tree_points_a_node_at_its_supply_and_a_stage_at_its_converter() {
    let root = project("power-at", TWO_BOARDS);
    let editor = open(&root);
    let tree = editor.power("TwoBoards").unwrap();
    let node = |id: &str| tree.nodes.iter().find(|n| n.id == id).unwrap();
    // The 3.3 V net: where the regulator that gives its capacity is declared.
    let at = node("power:3V3").at.as_ref().expect("the supply's place");
    assert_eq!(at.file, "src/main.nsm");
    // The ported example's regulator is the generic `LdoIc`.
    assert_eq!(at.line, line_of(TWO_BOARDS, ".regulator: LdoIc"));
    // A net nothing limits is still somewhere: at what draws from it.
    let vin = node("power:VIN");
    assert_eq!(vin.capacity, None);
    assert_eq!(
        vin.at,
        vin.supplies
            .iter()
            .chain(&vin.loads)
            .find_map(|d| d.at.clone())
    );
    assert!(vin.at.is_some());
    // Every node that has a current has a place.
    assert!(
        tree.nodes
            .iter()
            .filter(|n| !n.loads.is_empty() || !n.supplies.is_empty())
            .all(|n| n.at.is_some()),
        "{:?}",
        tree.nodes
    );
    // The converter's declaration is the edge's.
    let edge = tree
        .edges
        .iter()
        .find(|e| e.label == "stage (LdoStage)")
        .unwrap();
    let stage = tree.stages.iter().find(|s| s.label == edge.label).unwrap();
    assert_eq!(stage.at, edge.at);
    assert_eq!(
        stage.at.as_ref().unwrap().line,
        line_of(TWO_BOARDS, ".stage: LdoStage")
    );
}

/// What the observer is told, in order.
fn recording(editor: &Workspace) -> Arc<Mutex<Vec<AnalysisEvent>>> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    editor.observe(Arc::new(move |e| sink.lock().unwrap().push(e)));
    heard
}

/// The stages of the progress events, each once, in the order they first came.
fn stages(events: &[AnalysisEvent]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for e in events {
        if let AnalysisEvent::Progress { stage, .. } = e
            && !seen.contains(stage)
        {
            seen.push(stage.clone());
        }
    }
    seen
}

#[test]
fn a_workspace_opened_deferred_is_pending_until_its_first_analysis_which_reports_its_steps() {
    let root = project("deferred", TWO_BOARDS);
    let editor = Workspace::open_deferred(Target::resolve_from(&root, None).unwrap()).unwrap();
    let heard = recording(&editor);
    assert!(editor.pending().is_some(), "nothing was analysed yet");
    // The tree and the files do not need the analysis.
    assert_eq!(editor.project().title, "demo");
    assert!(
        editor
            .read_file("src/main.nsm")
            .unwrap()
            .text
            .contains("LdoStage")
    );
    assert!(editor.pending().is_some());
    assert!(heard.lock().unwrap().is_empty());

    let analysis = editor.analysis();
    assert!(editor.pending().is_none());
    assert_eq!(analysis.version, 1);
    assert!(analysis.elapsed_ms.is_some());
    assert_eq!(analysis.boards.len(), 2);

    let events = heard.lock().unwrap().clone();
    assert!(
        matches!(events.first(), Some(AnalysisEvent::Started { since }) if *since > 1_700_000_000_000),
        "{events:?}"
    );
    assert_eq!(events.last(), Some(&AnalysisEvent::Finished), "{events:?}");
    assert_eq!(
        stages(&events),
        // No "modules": on the new road a module is checked with the file that imports it.
        ["check", "solve", "design", "draw"],
        "{events:?}"
    );
    // The system is one thing to solve and design (the file has no stand-alone board), and each
    // of its boards is drawn.
    let counts = |wanted: &str| -> Vec<(u32, u32)> {
        events
            .iter()
            .filter_map(|e| match e {
                // The step's own lines; what the solver counts inside a step is `work` (ADR 0062).
                AnalysisEvent::Progress {
                    stage,
                    done,
                    total,
                    work: None,
                    ..
                } if stage == wanted => Some((*done, *total)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(counts("check"), [(0, 1)]);
    assert_eq!(counts("solve"), [(0, 1)]);
    assert_eq!(counts("design"), [(0, 1)]);
    assert_eq!(counts("draw"), [(0, 2), (1, 2)]);
    // No module step on the new road (switch plan 3.9, #1922).
    // The old solver said what it counted inside the solve step (`parts chosen`); the new
    // resolve reports no count yet (switch plan 3.9, #1923).
    let message = events
        .iter()
        .find_map(|e| match e {
            AnalysisEvent::Progress { stage, message, .. } if stage == "solve" => Some(message),
            _ => None,
        })
        .unwrap();
    assert_eq!(message, "solving TwoBoards (1 of 1)");
}

#[test]
fn a_change_on_disk_is_analysed_again_and_announced_but_a_check_of_typed_text_is_not() {
    let root = project("again", LED);
    let editor = Workspace::open_deferred(Target::resolve_from(&root, None).unwrap()).unwrap();
    let heard = recording(&editor);
    let first = editor.analysis();
    let after_first = heard.lock().unwrap().len();
    // Typing is checked, not announced; the check says how long it took.
    let checked = editor
        .check(
            "src/main.nsm",
            &LED.replace(".r1: Resistor\n", ".r1: Resistr\n"),
        )
        .unwrap();
    assert!(checked.elapsed_ms.is_some());
    assert_eq!(heard.lock().unwrap().len(), after_first);
    // Nothing changed on disk: no analysis.
    editor.analysis();
    assert_eq!(heard.lock().unwrap().len(), after_first);
    // Another program writes the file: the next look analyses it, and says so.
    fs::write(
        root.join("src/main.nsm"),
        format!("{LED}\n// edited elsewhere\n"),
    )
    .unwrap();
    let second = editor.analysis();
    assert_eq!(second.version, first.version + 1);
    let events = heard.lock().unwrap()[after_first..].to_vec();
    assert!(
        matches!(events.first(), Some(AnalysisEvent::Started { .. }))
            && events.last() == Some(&AnalysisEvent::Finished),
        "{events:?}"
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, AnalysisEvent::Started { .. }))
            .count(),
        1
    );
}

#[test]
fn a_workspace_opened_as_before_is_never_pending() {
    let root = project("eager", LED);
    let editor = open(&root);
    assert!(editor.pending().is_none());
    assert_eq!(editor.analysis().version, 1);
}

