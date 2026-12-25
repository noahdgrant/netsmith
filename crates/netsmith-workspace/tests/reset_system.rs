//! The system view, the board view and the panel on the reset road (switch plan E, #1862), over
//! the ports of `two_boards` and `led_panel`: the system's boards, the mate between them with its
//! contacts and the ground it joins, a board's members and the nets they share, and the systems
//! and panels of the analysis.

use std::fs;
use std::path::Path;

use netsmith_editor::Backend;
use netsmith_editor::api::{EdgeKind, SystemNode, SystemView};
use netsmith_fabricate::project::Target;
use netsmith_pipeline::Language;
use netsmith_testkit::TempDir;
use netsmith_workspace::Workspace;

const TWO_BOARDS: &str =
    include_str!("../../netsmith-realize/tests/fixtures/ports/two_boards.nsm");
const PANEL: &str = include_str!("../../netsmith-realize/tests/fixtures/ports/led_panel.nsm");
const PANEL_PHYSICAL: &str =
    include_str!("../../netsmith-realize/tests/fixtures/ports/led_panel.physical.nsm");

/// A project of `main` as its one top-level file, with `extra` files beside it, and the reset
/// road's editor of it.
fn open(root: &Path, main: &str, extra: &[(&str, &str)]) -> Workspace {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), main).unwrap();
    for (name, text) in extra {
        fs::write(root.join("src").join(name), text).unwrap();
    }
    Workspace::open_deferred(Target::resolve_from(root, None).unwrap().with_offline(true))
        .unwrap_or_else(|e| panic!("{e}"))
        .with_language(Language::Reset(Box::default()))
}

/// A contact of a mate: its number, the two roles and the two nets.
type Contact<'m> = (u32, &'m str, &'m str, Option<&'m str>, Option<&'m str>);

fn node<'v>(view: &'v SystemView, id: &str) -> &'v SystemNode {
    view.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| {
        panic!(
            "no member {id} in {:?}",
            view.nodes.iter().map(|n| &n.id).collect::<Vec<_>>()
        )
    })
}

#[test]
fn the_system_has_its_two_boards_and_the_mate_between_them() {
    let root = TempDir::new("reset-system");
    let editor = open(&root, TWO_BOARDS, &[]);
    let view = editor.system("TwoBoards").unwrap();
    assert_eq!(view.kind, "system");
    let names: Vec<(&str, &str, &str)> = view
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.type_name.as_str(), n.kind.as_str()))
        .collect();
    assert_eq!(
        names,
        [("power", "PowerBoard", "board"), ("led", "LedBoard", "board")]
    );
    // A board's ports are its rails, with what the resolve settled: the voltage, and the current
    // where it enters the board by the rail (the power board's input), not by the mate.
    let port = |board: &str, name: &str| {
        let ports = &node(&view, board).ports;
        ports
            .iter()
            .find(|p| p.name == name)
            .map(|p| (p.voltage.as_deref(), p.current.as_deref()))
            .unwrap_or_else(|| panic!("no port {name} on {board}: {ports:?}"))
    };
    assert_eq!(port("led", "input"), (Some("3.135V..3.465V"), None));
    assert_eq!(
        port("power", "input"),
        (Some("4.75V..5.25V"), Some("-16.82mA..-7.277mA"))
    );
    assert_eq!(view.mates.len(), 1, "{:?}", view.mates);
    let mate = &view.mates[0];
    assert_eq!((mate.a.as_str(), mate.b.as_str()), ("power.power_out", "led.power_in"));
    assert_eq!((mate.a_board.as_str(), mate.b_board.as_str()), ("power", "led"));
    let contacts: Vec<Contact<'_>> = mate
        .contacts
        .iter()
        .map(|c| {
            (
                c.number,
                c.a_role.as_str(),
                c.b_role.as_str(),
                c.a_net.as_deref(),
                c.b_net.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        contacts,
        [
            (1, "power", "power", Some("3V3"), Some("3V3")),
            (2, "ground", "ground", Some("GND"), Some("GND")),
        ]
    );
    assert!(mate.at.as_ref().is_some_and(|at| at.file == "src/main.nsm"));
    // The mate carries the power board's output rail to the LED board's input.
    assert_eq!(mate.ports, ["power.output ~ led.input"]);
    assert!(
        view.edges.iter().any(|e| e.from == "power"
            && e.to == "led"
            && e.kind == EdgeKind::Join
            && e.label == "power.output ~ led.input"),
        "{:?}",
        view.edges
    );
    assert_eq!(view.ground_groups.len(), 1, "{:?}", view.ground_groups);
    assert_eq!(view.ground_groups[0].nets, ["led.GND", "power.GND"]);
    assert_eq!(
        view.ground_groups[0].contacts,
        ["power.power_out / led.power_in: 1"]
    );
}

#[test]
fn a_board_of_the_system_has_its_stage_and_its_ports() {
    let root = TempDir::new("reset-system-board");
    let editor = open(&root, TWO_BOARDS, &[]);
    let view = editor.system("TwoBoards/power").unwrap();
    assert_eq!((view.name.as_str(), view.kind.as_str()), ("TwoBoards/power", "board"));
    let names: Vec<(&str, &str, &str)> = view
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.type_name.as_str(), n.kind.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("input", "Rail", "port"),
            ("stage", "LdoStage", "module"),
            ("output", "Rail", "port"),
            ("power_in", "Header1x2", "part"),
            ("power_out", "Header1x2", "part"),
        ]
    );
    let stage = node(&view, "stage");
    let ports: Vec<(&str, Option<&str>)> = stage
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.voltage.as_deref()))
        .collect();
    assert_eq!(
        ports,
        [("vin", Some("4.75V..5.25V")), ("vout", Some("3.135V..3.465V"))]
    );
    assert!(stage.at.as_ref().is_some_and(|at| at.file == "src/main.nsm"));
    // The nets the members share, with the ground left out.
    let mut nets: Vec<(&str, &str, &str)> = view
        .edges
        .iter()
        .map(|e| {
            assert_eq!(e.kind, EdgeKind::Net);
            (e.from.as_str(), e.to.as_str(), e.label.as_str())
        })
        .collect();
    nets.sort();
    assert_eq!(
        nets,
        [
            ("input", "power_in", "VIN"),
            ("input", "stage", "VIN"),
            ("stage", "output", "3V3"),
            ("stage", "power_out", "3V3"),
        ]
    );
}

#[test]
fn the_analysis_lists_the_system_and_its_boards() {
    let root = TempDir::new("reset-system-analysis");
    let editor = open(&root, TWO_BOARDS, &[]);
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    assert_eq!(analysis.systems.len(), 1, "{:?}", analysis.systems);
    let system = &analysis.systems[0];
    assert_eq!((system.name.as_str(), system.file.as_str()), ("TwoBoards", "src/main.nsm"));
    assert_eq!(system.boards, ["TwoBoards/power", "TwoBoards/led"]);
}

#[test]
fn the_panel_of_the_physical_file_is_in_the_analysis_and_its_view() {
    let root = TempDir::new("reset-panel");
    let editor = open(&root, PANEL, &[("main.physical.nsm", PANEL_PHYSICAL)]);
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    let panels: Vec<(&str, &str, u32, u32)> = analysis
        .panels
        .iter()
        .map(|p| (p.name.as_str(), p.board.as_str(), p.columns, p.rows))
        .collect();
    assert_eq!(panels, [("LedPanel", "LedTile", 3, 2)]);
    let view = editor.panel("LedPanel").unwrap();
    assert_eq!((view.columns, view.rows), (3, 2));
    assert!(view.svg.contains("<svg"), "{}", view.svg);
}
