//! The editor's backend over a project on disk, and the whole server over a socket.

use netsmith_testkit::TempDir;
use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
    sync::Mutex,
    thread,
    time::Duration,
};

use crate::common;

use common::endpoints::{Fake, Reply, Seen};
use netsmith_workspace::Workspace;
use netsmith_fabricate::project::Target;
use netsmith_editor::{
    Backend, Say,
    api::{
        Budget, DrawnKeepout, Drc, EdgeKind, FileRole, FindingSource, KeepoutOrigin,
        KeepoutPlacement, KicadState, PartPlacement, PcbChange, PcbEdit, PcbScene, PcbSide,
        Severity,
    },
};
use netsmith_pcb::FootprintLibrary;

const TWO_BOARDS: &str = include_str!("../../../examples/two_boards.nsm");
const MODULE: &str = "//! A module.\n\nimport std::sources::Rail\n\n/// A supply.\ninterface Supply {\n    .rail: Rail\n}\n";

/// A project: `two_boards.nsm` as its one top-level file, and a module beside it.
fn project(name: &str) -> (TempDir, Workspace) {
    let root = TempDir::new(&format!("editor-test-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/main.nsm"), TWO_BOARDS).unwrap();
    fs::write(root.join("src/power.nsm"), MODULE).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines().position(|l| l.contains(needle)).unwrap() as u32 + 1
}

#[test]
fn a_project_that_never_built_has_problems_and_no_boards() {
    let root = TempDir::new("editor-test-never");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"demo\"\n").unwrap();
    fs::write(
        root.join("src/main.nsm"),
        TWO_BOARDS.replace(".r1: Resistor {}", ".r1: Resistr {}"),
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let analysis = editor.analysis();
    assert!(analysis.boards.is_empty() && analysis.systems.is_empty());
    assert_eq!(analysis.errors, 1, "{:?}", analysis.problems);
    // Every view says there is nothing to show, rather than failing.
    assert_eq!(editor.schematic("TwoBoards/led").unwrap_err().status, 404);
    assert_eq!(editor.power("TwoBoards").unwrap_err().status, 404);
    // The file can still be read and fixed in the editor.
    assert!(
        editor
            .read_file("src/main.nsm")
            .unwrap()
            .text
            .contains("Resistr")
    );
}

#[test]
fn the_tree_lists_files_by_role_with_their_definitions() {
    let (_root, editor) = project("tree");
    let tree = editor.project();
    assert_eq!(tree.title, "demo");
    assert!(tree.has_manifest);
    // The page is told whether there is a KiCad to run the design rules check.
    assert_eq!(tree.kicad, netsmith_fab::KicadCliExe::locate().is_some());
    let role = |r: FileRole| -> Vec<&str> {
        tree.files
            .iter()
            .filter(|f| f.role == r)
            .map(|f| f.path.as_str())
            .collect()
    };
    assert_eq!(role(FileRole::TopLevel), ["src/main.nsm"]);
    assert_eq!(role(FileRole::Module), ["src/power.nsm"]);
    assert_eq!(role(FileRole::Manifest), ["netsmith.toml"]);
    assert!(role(FileRole::Std).contains(&"std/sources.nsm"));
    let main = &tree.files[0];
    let defs: Vec<(&str, &str)> = main
        .defs
        .iter()
        .map(|d| (d.kind.as_str(), d.name.as_str()))
        .collect();
    assert_eq!(
        defs,
        [
            ("module", "LdoStage"),
            ("board", "PowerBoard"),
            ("board", "LedBoard"),
            ("system", "TwoBoards")
        ]
    );
    assert_eq!(main.defs[3].line, line_of(TWO_BOARDS, "system TwoBoards"));
    assert!(
        tree.files
            .iter()
            .filter(|f| f.role == FileRole::Std)
            .all(|f| f.readonly)
    );
}

#[test]
fn only_the_files_of_the_tree_can_be_read_or_written() {
    let (root, editor) = project("jail");
    fs::write(root.join("secret.txt"), "no").unwrap();
    for path in [
        "../x",
        "/etc/passwd",
        "secret.txt",
        "src/../secret.txt",
        "src/missing.nsm",
    ] {
        let e = editor.read_file(path).unwrap_err();
        assert_eq!(e.status, 404, "{path}");
        assert!(
            e.message.contains("is not a file of this project"),
            "{path}: {}",
            e.message
        );
        assert_eq!(
            editor.write_file(path, "x", "0").unwrap_err().status,
            404,
            "{path}"
        );
    }
    // The library and the manifest are shown and never written.
    for path in ["std/sources.nsm", "netsmith.toml"] {
        let file = editor.read_file(path).unwrap();
        assert!(file.readonly && !file.text.is_empty(), "{path}");
        let e = editor.write_file(path, "x", &file.stamp).unwrap_err();
        assert_eq!(e.status, 403, "{path}");
        assert!(e.message.contains("read-only"), "{}", e.message);
    }
    assert_eq!(fs::read_to_string(root.join("secret.txt")).unwrap(), "no");
}

#[test]
fn a_save_writes_the_file_and_is_refused_if_the_file_changed_meanwhile() {
    let (root, editor) = project("save");
    let file = editor.read_file("src/power.nsm").unwrap();
    assert_eq!(file.text, MODULE);
    let saved = editor
        .write_file("src/power.nsm", "// first\n", &file.stamp)
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.join("src/power.nsm")).unwrap(),
        "// first\n"
    );
    assert_eq!(
        editor.read_file("src/power.nsm").unwrap().stamp,
        saved.stamp
    );
    let names: Vec<String> = fs::read_dir(root.join("src"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names.len(),
        2,
        "no temporary file is left behind: {names:?}"
    );

    // Another program writes; the page's next save carries the stamp it read.
    fs::write(root.join("src/power.nsm"), "// by someone else, longer\n").unwrap();
    let e = editor
        .write_file("src/power.nsm", "// second\n", &saved.stamp)
        .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(e.message.contains("changed on disk"), "{}", e.message);
    assert_eq!(
        fs::read_to_string(root.join("src/power.nsm")).unwrap(),
        "// by someone else, longer\n"
    );
}

#[test]
fn a_check_of_unsaved_text_reports_the_real_message_where_it_is_and_writes_nothing() {
    let (root, editor) = project("check");
    let before = editor.analysis();
    assert_eq!(before.errors, 0, "{:?}", before.problems);
    let text = TWO_BOARDS.replace(".r1: Resistor {}", ".r1: Resistr {}");
    let checked = editor.check("src/main.nsm", &text).unwrap();
    assert_eq!(checked.errors, 1, "{:?}", checked.problems);
    let p = &checked.problems[0];
    assert_eq!(p.severity, Severity::Error);
    assert!(p.message.contains("Resistr"), "{}", p.message);
    let at = p.at.as_ref().unwrap();
    assert_eq!(at.file, "src/main.nsm");
    assert_eq!(at.line, line_of(&text, "Resistr"));
    assert_eq!(
        at.column, 10,
        "the column of the type, as the compiler prints it"
    );
    assert!(
        p.rendered.contains("Resistr") && p.rendered.contains("src/main.nsm"),
        "{}",
        p.rendered
    );
    // Nothing was written, and the build of the disk is as it was.
    assert_eq!(
        fs::read_to_string(root.join("src/main.nsm")).unwrap(),
        TWO_BOARDS
    );
    assert_eq!(editor.analysis().version, before.version);

    // A module's unsaved text is read by the files that import it.
    let module = "//! A module.\n\ninterface Supply {\n    .rail: Nothing\n}\n";
    let checked = editor.check("src/power.nsm", module).unwrap();
    assert_eq!(checked.errors, 1, "{:?}", checked.problems);
    assert_eq!(
        checked.problems[0].at.as_ref().unwrap().file,
        "src/power.nsm"
    );
    assert_eq!(editor.check("std/sources.nsm", "").unwrap_err().status, 400);
}

#[test]
fn a_part_knows_where_it_and_what_contains_it_are_declared() {
    let (_root, editor) = project("detail");
    let power = editor.board("TwoBoards/power").unwrap();
    let regulator = power
        .parts
        .iter()
        .find(|p| p.path == "stage.regulator")
        .unwrap();
    assert_eq!(regulator.kind, "LinearRegulator");
    assert_eq!(
        regulator.decl.as_ref().unwrap().line,
        line_of(TWO_BOARDS, ".regulator:")
    );
    assert_eq!(regulator.scopes.len(), 1);
    assert_eq!(
        regulator.scopes[0].line,
        line_of(TWO_BOARDS, ".stage: LdoStage")
    );
    let header = power.parts.iter().find(|p| p.path == "power_in").unwrap();
    assert!(header.scopes.is_empty() && !header.assembled);
    assert!(power.nets.iter().any(|n| n.name == "3V3" && n.named));
    let missing = editor.board("Nope").unwrap_err();
    assert_eq!(missing.status, 404);
    assert!(missing.message.contains("Nope"));
}

#[test]
fn the_power_tree_is_read_from_the_solved_model() {
    let (_root, editor) = project("power");
    let tree = editor.power("TwoBoards").unwrap();
    let node = |id: &str| {
        tree.nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap_or_else(|| panic!("{id}: {tree:?}"))
    };

    let out = node("power:3V3");
    assert_eq!(out.voltage.as_ref().unwrap().text, "3.135V..3.465V");
    assert_eq!(
        out.demand.as_ref().unwrap().hi,
        0.05,
        "what the board is built to give"
    );
    assert_eq!(
        out.capacity.as_ref().unwrap().hi,
        0.1,
        "the regulator's max_current, once"
    );
    assert!(
        out.capacity_from
            .as_ref()
            .unwrap()
            .contains("stage.regulator")
    );
    assert_eq!(out.budget, Budget::Within);
    assert_eq!(out.supplies[0].who, "stage.vout");
    assert_eq!(out.loads[0].who, "output");
    assert!(out.loads[0].at.as_ref().unwrap().line > 1);

    let vin = node("power:VIN");
    assert_eq!(vin.voltage.as_ref().unwrap().text, "4.75V..5.25V");
    assert_eq!(vin.capacity, None);
    assert_eq!(
        vin.budget,
        Budget::Unlimited,
        "supplied from outside, no limit stated"
    );

    let led = node("led:3V3");
    // What the board really draws: the stated window of the LED's current narrowed to what
    // the resistor it got lets through (ADR 0025), not the window itself.
    assert_eq!(led.demand.as_ref().unwrap().text, "7.277mA..16.82mA");

    let kinds: Vec<(&str, &str, EdgeKind)> = tree
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str(), e.kind))
        .collect();
    assert!(
        kinds.contains(&("power:VIN", "power:3V3", EdgeKind::Converts)),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("power:3V3", "led:3V3", EdgeKind::Join)),
        "{kinds:?}"
    );
    let converts = tree
        .edges
        .iter()
        .find(|e| e.kind == EdgeKind::Converts)
        .unwrap();
    assert_eq!(
        converts.label, "stage (LdoStage)",
        "the stage, not the regulator in it"
    );

    // One board alone has no joins.
    let alone = editor.power("TwoBoards/led").unwrap();
    assert_eq!(alone.nodes.len(), 1);
    assert!(alone.edges.is_empty());
}

#[test]
fn the_system_view_shows_boards_ports_and_joins_or_the_members_of_a_board() {
    let (_root, editor) = project("system");
    let system = editor.system("TwoBoards").unwrap();
    assert_eq!(system.kind, "system");
    let names: Vec<&str> = system.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["power", "led"]);
    let power = &system.nodes[0];
    assert_eq!(power.type_name, "PowerBoard");
    let ports: Vec<&str> = power.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(ports, ["input", "output"], "a process is not a port");
    assert_eq!(power.ports[1].voltage.as_deref(), Some("3.135V..3.465V"));
    assert_eq!(system.edges.len(), 1);
    assert_eq!(
        (system.edges[0].from.as_str(), system.edges[0].to.as_str()),
        ("power", "led")
    );
    assert_eq!(system.edges[0].label, "power.output ~ led.input");

    // The join is the mate's (ADR 0040): the view lists the mated connectors with the role of
    // each contact, and the ground the mate joins.
    assert_eq!(system.mates.len(), 1);
    let mate = &system.mates[0];
    assert_eq!(
        (mate.a.as_str(), mate.b.as_str()),
        ("power.power_out", "led.power_in")
    );
    assert_eq!(
        (mate.a_board.as_str(), mate.b_board.as_str()),
        ("power", "led")
    );
    let contacts: Vec<(u32, &str, &str, Option<&str>)> = mate
        .contacts
        .iter()
        .map(|c| {
            (
                c.number,
                c.a_role.as_str(),
                c.b_role.as_str(),
                c.b_net.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        contacts,
        [
            (1, "power", "power", Some("3V3")),
            (2, "ground", "ground", Some("GND"))
        ]
    );
    assert_eq!(mate.ports, ["power.output ~ led.input"]);
    assert!(mate.reversible.is_none() && mate.at.is_some());
    assert_eq!(system.ground_groups.len(), 1);
    assert_eq!(system.ground_groups[0].nets, ["led.GND", "power.GND"]);
    assert_eq!(
        system.ground_groups[0].contacts,
        ["power.power_out / led.power_in: 1"]
    );

    let board = editor.system("TwoBoards/led").unwrap();
    assert!(board.mates.is_empty() && board.ground_groups.is_empty());
    assert_eq!(board.kind, "board");
    let members: Vec<(&str, &str)> = board
        .nodes
        .iter()
        .map(|n| (n.name.as_str(), n.kind.as_str()))
        .collect();
    assert_eq!(
        members,
        [
            ("input", "port"),
            ("led", "part"),
            ("r1", "part"),
            ("power_in", "part")
        ]
    );
    assert!(
        board.edges.iter().any(|e| e.from == "led" && e.to == "r1"),
        "{:?}",
        board.edges
    );
    // Ground joins everything, so it is not an edge.
    assert!(board.edges.iter().all(|e| e.label != "GND"));
}

#[test]
fn the_schematic_exports_as_the_command_line_writes_it() {
    // Issue #1091: the editor's export is the drawing it shows, written by the writer `netsmith
    // view schematic` and `fab` use, with the project's name in the title blocks.
    let (_root, editor) = project("schematic-export");
    let board = "TwoBoards/led";
    let svg = editor.schematic(board).unwrap();
    let pdf = editor.schematic_export(board, "pdf").unwrap();
    assert_eq!(pdf.name, "TwoBoards-led-schematic.pdf");
    assert_eq!(pdf.content_type, "application/pdf");
    let heading = netsmith_fabricate::schematic::heading(Some("demo"), None);
    assert_eq!(
        pdf.bytes,
        netsmith_fabricate::schematic::export::pdf("TwoBoards/led schematic", &[&svg], &heading)
            .unwrap()
    );
    assert_eq!(editor.schematic_export(board, "svg").unwrap().bytes, svg.as_bytes());
    let png = editor.schematic_export(board, "png").unwrap();
    assert!(png.bytes.starts_with(b"\x89PNG") && png.content_type == "image/png");
    // A system: its own sheet, then each member's (each is one sheet).
    let system = editor.schematic_export("TwoBoards", "pdf").unwrap();
    assert_eq!(system.name, "TwoBoards-schematic.pdf");
    assert_eq!(
        String::from_utf8_lossy(&system.bytes)
            .matches("/Type /Page ")
            .count(),
        3
    );
    assert!(editor.schematic_export(board, "jpeg").is_err());
}

#[test]
fn the_bom_groups_parts_like_the_fab_bom_with_price_and_stock() {
    let (_root, editor) = project("bom");
    let bom = editor.bom("TwoBoards/led").unwrap();
    assert_eq!(bom.lines.len(), 2);
    let led = bom.lines.iter().find(|l| l.kind == "Led").unwrap();
    assert_eq!(led.designators, ["D1"]);
    assert_eq!(led.sku.as_deref(), Some("C2286"));
    assert_eq!(led.library.as_deref(), Some("Basic"));
    // The standard catalogs ship no price, stock or date: unknown, never zero, and no total.
    assert_eq!(
        (led.unit_usd, led.stock, led.date.as_deref()),
        (None, None, None)
    );
    assert_eq!(led.line_usd, None);
    assert_eq!(bom.hand.len(), 1);
    assert_eq!(bom.hand[0].designators, ["J1"]);
    // The socket is soldered by hand and still sourced: the `header` catalog rates its contacts.
    assert!(bom.hand[0].hand_solder);
    assert_eq!(bom.hand[0].sku.as_deref(), Some("C42431841"));
    assert_eq!(bom.total_usd, None);
    assert!(bom.note.contains("feeder fee"));

    // Two capacitors of one value and part share a line with both designators.
    let power = editor.bom("TwoBoards/power").unwrap();
    assert_eq!(power.lines.iter().map(|l| l.quantity).sum::<u32>(), 3);
}

#[test]
fn go_to_definition_follows_imports_types_and_members() {
    let (_root, editor) = project("definition");
    let at = |needle: &str, nth: usize| TWO_BOARDS.match_indices(needle).nth(nth).unwrap().0;
    let find = |offset: usize| {
        editor
            .definition("src/main.nsm", TWO_BOARDS, offset)
            .unwrap()
    };

    // A type used in a declaration, defined in the library.
    let resistor = find(at("Resistor", 1) + 2).expect("a definition");
    assert_eq!(resistor.at.file, "std/parts/passive.nsm");
    let passive = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std/parts/passive.nsm"),
    )
    .unwrap();
    assert_eq!(resistor.at.line, line_of(&passive, "generic Resistor"));

    // The same name in an import.
    let imported = find(at("Resistor", 0) + 1).unwrap();
    assert_eq!(imported.at, resistor.at);

    // The module in an import goes to its file.
    let module = find(at("passive", 0) + 1).unwrap();
    assert_eq!(module.at.file, "std/parts/passive.nsm");

    // A type of this file.
    let ldo = find(at("LdoStage", 1) + 1).unwrap();
    assert_eq!(
        (ldo.at.file.as_str(), ldo.at.line),
        ("src/main.nsm", line_of(TWO_BOARDS, "module LdoStage"))
    );

    // A member of the board, and a member of a member's type.
    let regulator = find(at(".stage.vout", 0) + 2).unwrap();
    assert_eq!(regulator.at.line, line_of(TWO_BOARDS, ".stage: LdoStage"));
    let vout = find(at(".stage.vout", 0) + 8).unwrap();
    assert_eq!(
        (vout.at.file.as_str(), vout.at.line),
        ("src/main.nsm", line_of(TWO_BOARDS, ".vout: Rail"))
    );

    // Nothing to find on a number or a comment.
    assert_eq!(find(at("1.6mm", 0) + 1), None);
    assert_eq!(find(at("Two boards in one", 0) + 3), None);
}

#[test]
fn the_pcb_is_placed_at_once_and_routed_on_demand() {
    if !FootprintLibrary::installed().root().exists() {
        eprintln!(
            "skipped: no KiCad footprint libraries at {}",
            FootprintLibrary::installed().root().display()
        );
        return;
    }
    let (_root, editor) = project("pcb");
    let placed = editor.pcb_scene("TwoBoards/led").unwrap().svg;
    assert!(placed.contains("class=\"l-pads\"") && placed.contains("class=\"l-silk\""));
    let (say, heard) = listener();
    let routed = editor.route("TwoBoards/led", &say).unwrap();
    let heard = heard.lock().unwrap().join("\n");
    assert!(
        heard.contains("placed 3 parts")
            && heard.contains("routing")
            && heard.contains("routed in"),
        "the stages are told: {heard}"
    );
    assert!(
        !routed.stopped,
        "the route stopped short: its work budget, or its hang guard (then it hung)"
    );
    assert!(
        routed.routed && routed.unrouted.is_empty() && routed.placement_problems.is_empty(),
        "{routed:?}"
    );
    assert!(routed.tracks > 0);
    let after = editor.pcb_scene("TwoBoards/led").unwrap().svg;
    assert!(
        after.matches("<line").count() > placed.matches("<line").count(),
        "tracks are drawn"
    );
    assert_eq!(editor.route("Nope", &say).unwrap_err().status, 404);
}

/// A `Say` that keeps what it hears.
fn listener() -> (Say, Arc<Mutex<Vec<String>>>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    let say: Say = Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_string()));
    (say, heard)
}

#[test]
fn the_editor_answers_while_a_board_is_being_routed_and_while_fab_runs() {
    if !FootprintLibrary::installed().root().exists() {
        return;
    }
    let (_root, editor) = project("busy");
    let editor = Arc::new(editor);
    // What the job says is told from inside the job, on its thread: if the job held the lock
    // the editor keeps its state behind, a request made from there would never be answered.
    let answered = Arc::new(Mutex::new(Vec::new()));
    let say: Say = {
        let (editor, answered) = (Arc::clone(&editor), Arc::clone(&answered));
        Arc::new(move |_: &str| {
            let analysis = editor.analysis();
            let drawing = editor.schematic("TwoBoards/led");
            answered
                .lock()
                .unwrap()
                .push((analysis.errors, drawing.is_ok()));
        })
    };
    let report = editor.route("TwoBoards/led", &say).unwrap();
    assert!(report.routed);
    let build = editor.build(&say, &netsmith_editor::Cancel::new()).unwrap();
    assert!(build.ok, "{}", build.output);
    let answered = answered.lock().unwrap();
    assert!(answered.len() >= 4, "{answered:?}");
    assert!(
        answered
            .iter()
            .all(|&(errors, drawing)| errors == 0 && drawing)
    );
}

#[test]
fn a_route_can_be_cancelled_and_keeps_what_it_has() {
    if !FootprintLibrary::installed().root().exists() {
        return;
    }
    let (_root, editor) = project("cancel");
    let (say, _) = listener();
    // The cancel flag is cleared when a route starts, so one before it changes nothing.
    editor.cancel_route();
    let report = editor.route("TwoBoards/led", &say).unwrap();
    assert!(report.routed && !report.stopped, "{report:?}");
}

#[test]
fn build_writes_a_schematic_for_each_board_of_the_system() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let (root, editor) = project("build");
    let (say, heard) = listener();
    let report = editor.build(&say, &netsmith_editor::Cancel::new()).unwrap();
    assert!(
        heard
            .lock()
            .unwrap()
            .iter()
            .any(|m| m.contains("writing the schematic"))
    );
    assert!(report.ok, "{}", report.output);
    assert_eq!(report.written.len(), 2);
    assert!(
        root.join("out/TwoBoards/power/PowerBoard.kicad_sch")
            .is_file()
    );
    assert!(root.join("out/TwoBoards/led/LedBoard.kicad_pro").is_file());
    assert!(report.output.contains("board TwoBoards/led"));
}

#[test]
fn fab_makes_the_package_and_offers_its_files() {
    if !FootprintLibrary::installed().root().exists() {
        return;
    }
    let (root, editor) = project("fab");
    let (say, heard) = listener();
    let report = editor
        .fab(
            "TwoBoards/led",
            false,
            &say,
            &netsmith_editor::Cancel::new(),
        )
        .unwrap();
    // The stages `netsmith board fab` prints are told to the page.
    assert!(
        heard.lock().unwrap().iter().any(|m| m.contains("placing")),
        "{:?}",
        heard.lock().unwrap()
    );
    assert!(report.elapsed_ms > 0);
    assert!(report.ok, "{}", report.output);
    assert_eq!(report.drc, Drc::Passed);
    assert!(
        report.notes.contains("fab-notes for LedBoard"),
        "{}",
        report.notes
    );
    let keys: Vec<&str> = report.downloads.iter().map(|d| d.key.as_str()).collect();
    assert_eq!(keys, ["gerbers", "bom", "cpl", "notes", "pcb"]);
    let zip = editor.download("TwoBoards/led", "gerbers").unwrap();
    assert_eq!(zip.content_type, "application/zip");
    assert_eq!(&zip.bytes[..2], b"PK");
    assert!(root.join("fab/TwoBoards/led").is_dir());
    assert_eq!(
        editor.download("TwoBoards/led", "nope").unwrap_err().status,
        400
    );
    // `fab` makes every board of the file, so the other board's files are there too.
    assert!(editor.download("TwoBoards/power", "bom").is_ok());
    assert_eq!(editor.download("Nope", "bom").unwrap_err().status, 404);
}

/// The same project with an order of the two boards, for the build panel's orders.
fn project_with_order(name: &str, orders: &str) -> (TempDir, Workspace) {
    let (root, _) = project(name);
    let manifest = fs::read_to_string(root.join("netsmith.toml")).unwrap();
    fs::write(root.join("netsmith.toml"), format!("{manifest}{orders}")).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

#[test]
fn the_orders_of_the_manifest_are_listed_with_their_boards_and_quantities() {
    let (_root, editor) = project_with_order(
        "orders-list",
        "[order.devkit.boards]\n\"TwoBoards/led\" = 5\nTwoBoards = 2\n",
    );
    let orders = editor.orders();
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].name, "devkit");
    let boards: Vec<(&str, u32)> = orders[0]
        .boards
        .iter()
        .map(|b| (b.name.as_str(), b.quantity))
        .collect();
    assert_eq!(boards, [("TwoBoards/led", 5), ("TwoBoards", 2)]);
    let (_root, none) = project("orders-none");
    assert!(none.orders().is_empty());

    let (say, _) = listener();
    assert_eq!(
        editor
            .fab_order("nope", false, &say, &netsmith_editor::Cancel::new())
            .unwrap_err()
            .status,
        404
    );
    assert_eq!(
        editor
            .order_download("devkit", "summary")
            .unwrap_err()
            .status,
        404
    );
}

#[test]
fn an_order_with_an_unknown_board_stops_with_the_line_and_the_boards_that_exist() {
    let (root, editor) = project_with_order("orders-bad", "[order.d.boards]\nTwoBoard = 1\n");
    let (say, _) = listener();
    let report = editor
        .fab_order("d", false, &say, &netsmith_editor::Cancel::new())
        .unwrap();
    assert!(!report.ok);
    assert!(
        report
            .output
            .contains("netsmith.toml:5: order `d` names `TwoBoard`")
            && report
                .output
                .contains("the boards and panels are: TwoBoards/power, TwoBoards/led"),
        "{}",
        report.output
    );
    assert!(report.downloads.is_empty());
    assert!(!root.join("fab").exists());
}

#[test]
fn an_order_is_made_and_its_summary_and_bom_are_offered() {
    if !FootprintLibrary::installed().root().exists() {
        return;
    }
    let (root, editor) =
        project_with_order("orders-make", "[order.d.boards]\n\"TwoBoards/led\" = 5\n");
    let (say, heard) = listener();
    let report = editor
        .fab_order("d", false, &say, &netsmith_editor::Cancel::new())
        .unwrap();
    assert!(report.ok, "{}", report.output);
    assert!(
        heard.lock().unwrap().iter().any(|m| m.contains("placing")),
        "{:?}",
        heard.lock().unwrap()
    );
    assert!(
        report
            .summary
            .contains("order d: 1 board design, 5 boards in all"),
        "{}",
        report.summary
    );
    assert!(root.join("fab/orders/d/TwoBoards/led/bom.csv").is_file());
    assert!(!root.join("fab/orders/d/TwoBoards/power").exists());
    let keys: Vec<&str> = report.downloads.iter().map(|d| d.key.as_str()).collect();
    assert_eq!(keys, ["summary", "bom"]);
    let bom = editor.order_download("d", "bom").unwrap();
    assert_eq!(bom.name, "order-bom.csv");
    assert!(
        String::from_utf8(bom.bytes)
            .unwrap()
            .contains(",C2286,5,5 x 1 TwoBoards/led")
    );
    assert_eq!(editor.order_download("d", "nope").unwrap_err().status, 400);
}

// ---- the whole server -------------------------------------------------------------------

pub(crate) fn http(port: u16, method: &str, target: &str, extra: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        s,
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap();
    (
        head.split(' ').nth(1).unwrap().parse().unwrap(),
        body.to_string(),
    )
}

#[test]
fn the_server_serves_the_project_and_tells_the_page_when_a_file_changes() {
    let (root, editor) = project("served");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || netsmith_editor::serve(listener, Arc::new(editor)));

    let (status, body) = http(port, "GET", "/api/analysis", "", "");
    assert_eq!(status, 200);
    assert!(
        body.contains("\"errors\":0") && body.contains("TwoBoards/power"),
        "{body}"
    );
    let (_, svg) = http(
        port,
        "GET",
        "/api/schematic.svg?board=TwoBoards%2Fled",
        "",
        "",
    );
    assert!(
        svg.contains("data-ref=\"R1\"") && svg.contains("data-board=\"LedBoard\""),
        "{}",
        &svg[..200.min(svg.len())]
    );
    // The rails the checker's model has are drawn with power symbols, whatever their names. (The LED board's supply
    // is wired straight from its connector to a series resistor, so it has a name on a stem and no symbol.)
    assert!(
        svg.contains("class=\"power ground\""),
        "no ground symbol in the drawing of a board with rails"
    );
    let (_, power) = http(
        port,
        "GET",
        "/api/schematic.svg?board=TwoBoards%2Fpower",
        "",
        "",
    );
    assert!(
        power.contains("class=\"power supply\"") && power.contains("class=\"power ground\""),
        "no power symbols in the drawing of a board with rails"
    );

    // Every read of the socket gives up after 20 seconds, so a push that never comes fails.
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let (mut socket, _) =
        tungstenite::client(format!("ws://127.0.0.1:{port}/api/events").as_str(), stream).unwrap();
    // The page saves a mistake; the server builds again and pushes the problems.
    let (_, file) = http(port, "GET", "/api/file?path=src/main.nsm", "", "");
    let stamp = file
        .split("\"stamp\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    let broken = TWO_BOARDS.replace(".r1: Resistor {}", ".r1: Resistr {}");
    let (status, _) = http(
        port,
        "PUT",
        "/api/file?path=src/main.nsm",
        &format!("X-Netsmith: 1\r\nX-Stamp: {stamp}\r\n"),
        &broken,
    );
    assert_eq!(status, 200);
    assert_eq!(
        fs::read_to_string(root.join("src/main.nsm")).unwrap(),
        broken
    );
    loop {
        let message = socket
            .read()
            .unwrap_or_else(|e| panic!("no `rebuilt` push arrived within 20 seconds: {e}"));
        if let tungstenite::Message::Text(t) = message {
            let v: serde_json::Value = serde_json::from_str(&t).unwrap();
            if v["type"] == "rebuilt" {
                assert_eq!(v["analysis"]["errors"], 1, "{v}");
                assert!(
                    v["analysis"]["problems"][0]["message"]
                        .as_str()
                        .unwrap()
                        .contains("Resistr")
                );
                // The last good drawing is kept, marked stale.
                assert_eq!(v["analysis"]["boards"][0]["stale"], true);
                break;
            }
        }
    }
}

#[test]
fn the_bom_reads_price_and_stock_from_the_projects_own_catalog_files_too() {
    let root = TempDir::new("editor-test-catalog");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("catalogs")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"own\"\n").unwrap();
    // A resistor only this project has, with a number that is not a real LCSC part.
    netsmith_solve::migrate::write_to(
        &root,
        "catalogs/resistor.csv",
        "lcsc,mpn,resistance,max_power,package,library,price,stock,date,source\n\
         C9999999,ZZR-316,316ohm +/- 1%,250mW,0402,Extended,0.0123,42,2026-10-31,https://example.invalid/zzr\n",
    )
    .unwrap();
    let led = include_str!("../../../examples/led.nsm").replace(
        ".r1: Resistor {}",
        ".r1: Resistor { .resistance &= 316ohm +/- 1% }",
    );
    assert_ne!(led, include_str!("../../../examples/led.nsm"));
    fs::write(root.join("src/main.nsm"), led).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    let bom = editor.bom(&analysis.boards[0].name).unwrap();
    let resistor = bom.lines.iter().find(|l| l.kind == "Resistor").unwrap();
    assert_eq!(resistor.sku.as_deref(), Some("C9999999"));
    assert_eq!(resistor.unit_usd, Some(0.0123));
    assert_eq!(resistor.stock, Some(42));
    assert_eq!(resistor.library.as_deref(), Some("Extended"));
    // The standard row for the LED is still there; it states no price or stock, so only the
    // project's own resistor is in the total.
    assert!(
        bom.lines
            .iter()
            .any(|l| l.kind == "Led" && l.sku.is_some() && l.stock.is_none())
    );
    assert_eq!(bom.total_usd, Some(0.0123));

    // The catalog file is watched: a change to it builds again.
    let before = editor.analysis().version;
    netsmith_solve::migrate::write_to(
        &root,
        "catalogs/resistor.csv",
        "lcsc,mpn,resistance,max_power,package,library,price,stock,date,source\n\
         C9999999,ZZR-316,316ohm +/- 1%,250mW,0402,Extended,0.0456,7,2026-11-01,https://example.invalid/zzr\n",
    )
    .unwrap();
    assert!(editor.analysis().version > before);
    let bom = editor.bom(&editor.analysis().boards[0].name).unwrap();
    let resistor = bom.lines.iter().find(|l| l.kind == "Resistor").unwrap();
    assert_eq!((resistor.unit_usd, resistor.stock), (Some(0.0456), Some(7)));
}

#[test]
fn a_catalog_file_that_appears_or_goes_in_a_catalog_folder_builds_again_without_a_restart() {
    let root = TempDir::new("editor-test-catalog-folder");
    fs::create_dir_all(root.join("src")).unwrap();
    // The default folder, `catalogs/`, does not exist yet.
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"own\"\ncatalog_dirs = [\"catalogs\", \"shared\"]\n",
    )
    .unwrap();
    let led = include_str!("../../../examples/led.nsm").replace(
        ".r1: Resistor {}",
        ".r1: Resistor { .resistance &= 316ohm +/- 1% }",
    );
    fs::write(root.join("src/main.nsm"), led).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let first = editor.analysis();
    // Only a catalog file of the project has a 316 ohm resistor (it is not in E24).
    assert!(first.errors > 0, "{:?}", first.problems);

    let row = "lcsc,mpn,resistance,max_power,package,library,price,stock,date,source\n\
         C9999999,ZZR-316,316ohm +/- 1%,250mW,0402,Extended,0.0123,42,2026-10-31,https://example.invalid/zzr\n";
    // A file appears in the first folder, and then one in the second.
    fs::create_dir_all(root.join("catalogs")).unwrap();
    netsmith_solve::migrate::write_to(&root, "catalogs/resistor.csv", row).unwrap();
    let second = editor.analysis();
    assert!(second.version > first.version);
    assert_eq!(second.errors, 0, "{:?}", second.problems);
    let name = second.boards[0].name.clone();
    let bom = editor.bom(&name).unwrap();
    let resistor = bom.lines.iter().find(|l| l.kind == "Resistor").unwrap();
    assert_eq!(resistor.sku.as_deref(), Some("C9999999"));
    assert_eq!(bom.catalogs, ["catalogs/resistor.csv"]);

    fs::create_dir_all(root.join("shared")).unwrap();
    fs::write(root.join("shared/zz_extra.csv"), "mpn,package\n").unwrap();
    let third = editor.analysis();
    assert!(third.version > second.version);
    assert_eq!(third.errors, 0, "{:?}", third.problems);
    assert_eq!(
        editor.bom(&name).unwrap().catalogs,
        ["catalogs/resistor.csv", "shared/zz_extra.csv"]
    );

    // And one goes: the build is made again and the 316 ohm resistor has no part.
    fs::remove_file(root.join("catalogs/resistor.csv")).unwrap();
    let fourth = editor.analysis();
    assert!(fourth.version > third.version);
    assert!(fourth.errors > 0, "{:?}", fourth.problems);
    assert_eq!(editor.bom(&name).unwrap().catalogs, ["shared/zz_extra.csv"]);
}

/// The LED example with a 316 ohm resistor, which no standard row stands for: a project builds
/// it only with a catalog file of its own listed in `netsmith.toml`.
fn project_wanting_a_316_ohm_resistor(name: &str) -> (TempDir, Workspace) {
    let root = TempDir::new(&format!("editor-test-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"own\"\n").unwrap();
    let led = include_str!("../../../examples/led.nsm").replace(
        ".r1: Resistor {}",
        ".r1: Resistor { .resistance &= 316ohm +/- 1% }",
    );
    fs::write(root.join("src/main.nsm"), led).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    (root, editor)
}

/// The catalog file that has the 316 ohm resistor, in a folder the default `catalog_dirs`
/// (`catalogs/`) does not name: nothing reads it until the manifest says so.
fn write_the_316_ohm_catalog(root: &TempDir) {
    fs::create_dir_all(root.join("parts")).unwrap();
    fs::write(
        root.join("parts/resistor.csv"),
        "mpn,resistance,max_power,package,source\n\
         ACME-R316,316ohm +/- 1%,62.5mW,0402,https://example.invalid/acme-r316.pdf\n",
    )
    .unwrap();
}

const MANIFEST_WITH_THE_CATALOG: &str =
    "[project]\nname = \"own\"\ncatalogs = [\"parts/resistor.csv\"]\n";

#[test]
fn a_catalog_the_manifest_gains_while_the_editor_runs_is_read() {
    let (root, editor) = project_wanting_a_316_ohm_resistor("manifest-catalog");
    let first = editor.analysis();
    assert_eq!(first.errors, 1, "{:?}", first.problems);
    assert!(
        first.problems[0]
            .message
            .contains("`resistor` catalog has nothing for `r1`"),
        "{:?}",
        first.problems
    );

    // The file is written first (nothing lists it yet), then the manifest lists it: the
    // build that `netsmith board build` would make is the editor's too, with no restart.
    write_the_316_ohm_catalog(&root);
    assert_eq!(editor.analysis().errors, 1);
    fs::write(root.join("netsmith.toml"), MANIFEST_WITH_THE_CATALOG).unwrap();
    let after = editor.analysis();
    assert_eq!(after.errors, 0, "{:?}", after.problems);
    assert!(after.version > first.version);
    let bom = editor.bom(&after.boards[0].name).unwrap();
    let resistor = bom.lines.iter().find(|l| l.kind == "Resistor").unwrap();
    assert_eq!(resistor.mpn.as_deref(), Some("ACME-R316"));

    // The manifest taking the catalog away again is as much a change.
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"own\"\n").unwrap();
    assert_eq!(editor.analysis().errors, 1);
}

#[test]
fn a_catalog_folder_the_manifest_gains_while_the_editor_runs_is_read() {
    let (root, editor) = project_wanting_a_316_ohm_resistor("manifest-catalog-dirs");
    assert_eq!(editor.analysis().errors, 1);
    write_the_316_ohm_catalog(&root);
    assert_eq!(editor.analysis().errors, 1);
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"own\"\ncatalog_dirs = [\"parts\"]\n",
    )
    .unwrap();
    let after = editor.analysis();
    assert_eq!(after.errors, 0, "{:?}", after.problems);
}

#[test]
fn a_manifest_that_cannot_be_read_is_the_problem_until_it_is_mended() {
    let (root, editor) = project_wanting_a_316_ohm_resistor("manifest-broken");
    assert_eq!(editor.analysis().errors, 1);
    write_the_316_ohm_catalog(&root);
    fs::write(root.join("netsmith.toml"), MANIFEST_WITH_THE_CATALOG).unwrap();
    let good = editor.analysis();
    assert_eq!(good.errors, 0, "{:?}", good.problems);

    // The manifest's own message, as `netsmith board build` prints it, and nothing else: the page is
    // not told the last good reading is the project's now.
    fs::write(
        root.join("netsmith.toml"),
        format!("{MANIFEST_WITH_THE_CATALOG}colour = \"red\"\n"),
    )
    .unwrap();
    let broken = editor.analysis();
    assert!(broken.version > good.version);
    assert_eq!(broken.errors, 1, "{:?}", broken.problems);
    let message = &broken.problems[0].message;
    assert!(
        message.contains("netsmith.toml") && message.contains("unknown field `colour`"),
        "{message}"
    );
    assert!(broken.boards.is_empty(), "{:?}", broken.boards.len());
    // It is the same on the next look: no new reading, and no panic.
    assert_eq!(editor.analysis().version, broken.version);

    // Mended to what the last good one said, it builds again with the catalog.
    fs::write(root.join("netsmith.toml"), MANIFEST_WITH_THE_CATALOG).unwrap();
    let again = editor.analysis();
    assert!(again.version > broken.version);
    assert_eq!(again.errors, 0, "{:?}", again.problems);
    assert_eq!(again.boards.len(), 1);
}

#[test]
fn a_manifest_that_cannot_be_read_does_not_hide_a_change_made_to_it_again() {
    let (root, editor) = project_wanting_a_316_ohm_resistor("manifest-broken-twice");
    write_the_316_ohm_catalog(&root);
    // Broken from the first edit on: the old target is kept, and the second mistake is told.
    fs::write(root.join("netsmith.toml"), "[project\nname = \"own\"\n").unwrap();
    let first = editor.analysis();
    assert_eq!(first.errors, 1, "{:?}", first.problems);
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"own\"\nflavour = 1\n",
    )
    .unwrap();
    let second = editor.analysis();
    assert!(second.version > first.version);
    assert!(
        second.problems[0]
            .message
            .contains("unknown field `flavour`"),
        "{:?}",
        second.problems
    );
}

#[test]
fn a_change_to_a_comment_of_the_manifest_is_no_change_but_a_line_it_uncomments_is() {
    let (root, editor) = project_wanting_a_316_ohm_resistor("manifest-comment");
    write_the_316_ohm_catalog(&root);
    let commented = "[project]\nname = \"own\"\n# catalogs = [\"parts/resistor.csv\"]\n";
    fs::write(root.join("netsmith.toml"), commented).unwrap();
    let first = editor.analysis();
    assert_eq!(first.errors, 1, "{:?}", first.problems);

    // The manifest reads as it did: nothing is built again.
    fs::write(
        root.join("netsmith.toml"),
        commented.replace(
            "# catalogs",
            "# the catalogs of the board, later\n# catalogs",
        ),
    )
    .unwrap();
    assert_eq!(editor.analysis().version, first.version);

    // The same file with the comment mark taken off is a manifest that says something else.
    fs::write(root.join("netsmith.toml"), MANIFEST_WITH_THE_CATALOG).unwrap();
    let after = editor.analysis();
    assert!(after.version > first.version);
    assert_eq!(after.errors, 0, "{:?}", after.problems);
}

#[test]
fn a_top_level_file_and_the_name_the_manifest_gains_are_the_running_editors() {
    let (root, editor) = project("manifest-top-level");
    assert_eq!(editor.title(), "demo");
    let before = editor.analysis();
    let boards: Vec<String> = before.boards.iter().map(|b| b.name.clone()).collect();
    fs::write(
        root.join("src/second.nsm"),
        include_str!("../../../examples/led.nsm"),
    )
    .unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"renamed\"\ntop_level = [\"src/main.nsm\", \"src/second.nsm\"]\n",
    )
    .unwrap();
    let after = editor.analysis();
    assert_eq!(after.errors, 0, "{:?}", after.problems);
    assert_eq!(after.boards.len(), boards.len() + 1, "{boards:?}");
    assert_eq!(editor.title(), "renamed");
    assert!(
        editor
            .project()
            .files
            .iter()
            .any(|f| f.path == "src/second.nsm" && f.role == FileRole::TopLevel)
    );
}

/// A project whose one catalog file has a part only it has, a day-old row for the LED example,
/// and the part's offers (ADR 0143); the text of its LCSC offers file, which a check writes.
fn project_with_priced_catalog(name: &str) -> (TempDir, String) {
    let root = TempDir::new(&format!("editor-test-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("catalogs")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"own\"\n").unwrap();
    let catalog = "lcsc,mpn,resistance,max_power,package,library,price,stock,date,checked,source\n\
         C9999999,ZZR-316,316ohm +/- 1%,250mW,0402,Extended,0.0123,42,2026-10-31,,https://example.invalid/zzr\n"
        .to_string();
    netsmith_solve::migrate::write_to(&root, "catalogs/resistor.csv", &catalog).unwrap();
    let led = include_str!("../../../examples/led.nsm").replace(
        ".r1: Resistor {}",
        ".r1: Resistor { .resistance &= 316ohm +/- 1% }",
    );
    fs::write(root.join("src/main.nsm"), led).unwrap();
    let offers = fs::read_to_string(root.join("offers/lcsc.csv")).unwrap();
    (root, offers)
}

/// Answers for the invented part only this project has. LCSC lists other numbers than the row:
/// stock 0 and a price of 0.02, neither of which may reach the file.
fn zzr_server() -> Fake {
    Fake::start(|r: &Seen| {
        if r.lcsc() != "C9999999" {
            return Reply::ok(r#"{"code":200,"msg":null,"result":null,"ok":true}"#);
        }
        Reply::ok(
            r#"{"code":200,"msg":null,"ok":true,"result":{"productCode":"C9999999","productModel":"ZZR-316",
            "encapStandard":"0402","stockNumber":0,"productPriceList":[{"ladder":1,"usdPrice":0.02}]}}"#,
        )
    })
}

/// 2026-11-02 12:00 UTC.
const NOW: u64 = 1_793_620_800;

#[test]
fn the_bom_dates_each_price_and_marks_the_old_ones_stale() {
    let (root, _) = project_with_priced_catalog("bom-dates");
    let open = |now: u64| {
        let fake = zzr_server();
        let network = fake.network(None, now);
        Workspace::open(Target::resolve_from(&root, None).unwrap())
            .unwrap()
            .with_network(network)
    };
    let editor = open(NOW);
    let name = editor.analysis().boards[0].name.clone();
    let bom = editor.bom(&name).unwrap();
    assert_eq!(bom.stale_after_days, 90);
    assert_eq!(bom.catalogs, ["catalogs/resistor.csv"]);
    let resistor = bom.lines.iter().find(|l| l.kind == "Resistor").unwrap();
    assert_eq!(resistor.date.as_deref(), Some("2026-10-31"));
    assert_eq!((resistor.age_days, resistor.stale), (Some(2), false));
    // A standard row ships no date and the project has no supply provider, so the price and
    // stock are unknown. Unknown is not stale.
    let led = bom.lines.iter().find(|l| l.kind == "Led").unwrap();
    assert_eq!(
        (led.date.as_deref(), led.age_days, led.stale),
        (None, None, false)
    );
    assert!(
        led.unknown
            .as_deref()
            .is_some_and(|u| u.contains("no supply provider is configured")),
        "{:?}",
        led.unknown
    );
    assert!(bom.note.contains("Check parts against LCSC"));
    assert!(
        bom.note.contains("JLCPCB's numbers, entered by hand")
            && bom.note.contains("never writes a price or stock"),
        "{}",
        bom.note
    );

    // 91 days after 2026-10-31 is 2027-01-30.
    let later = open(NOW + 91 * 86_400);
    let bom = later.bom(&name).unwrap();
    let resistor = bom.lines.iter().find(|l| l.kind == "Resistor").unwrap();
    assert_eq!((resistor.age_days, resistor.stale), (Some(93), true));
    let led = bom.lines.iter().find(|l| l.kind == "Led").unwrap();
    assert_eq!((led.age_days, led.stale), (None, false));
    // A part by hand has a row too (the `header` catalog, which ships no date): unknown.
    assert!(
        bom.hand
            .iter()
            .all(|l| l.date.is_none() && l.age_days.is_none() && !l.stale && l.unknown.is_some()),
        "{:?}",
        bom.hand
    );
}

#[test]
fn the_check_runs_the_command_over_the_projects_catalogs_and_writes_only_checked_so_the_bom_is_unchanged()
 {
    let (root, original) = project_with_priced_catalog("refresh");
    let fake = zzr_server();
    let cache = root.join("cache");
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap()
        .with_network(fake.network(Some(&cache), NOW));
    let name = editor.analysis().boards[0].name.clone();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&heard);
    let say: Say = Arc::new(move |m: &str| sink.lock().unwrap().push(m.to_string()));

    // A preview writes nothing.
    let preview = editor.refresh_catalogs(true, false, &say).unwrap();
    assert_eq!(preview.error, None);
    assert!(preview.dry_run && !preview.files[0].written);
    assert_eq!(
        fs::read_to_string(root.join("offers/lcsc.csv")).unwrap(),
        original
    );
    let rows = fs::read_to_string(root.join("catalogs/resistor.csv")).unwrap();
    assert_eq!(*heard.lock().unwrap(), ["resistor 1/1: C9999999"]);
    // The page is told what is never written and why, in the command's words.
    assert_eq!(preview.notice, netsmith_catalog::refresh::NOTICE);
    assert!(preview.notice.contains("JLCPCB data is not fetched"));
    assert!(
        preview
            .notice
            .contains("Never written: price, stock, price_breaks, library, date.")
    );
    assert_eq!(
        (preview.files[0].looked_up, preview.files[0].verified),
        (1, 1)
    );
    let row = &preview.files[0].rows[0];
    assert_eq!(
        (row.status.as_str(), row.lcsc.as_str()),
        ("VERIFIED", "C9999999")
    );
    // LCSC lists stock 0 where the row has 42: information, with the row's cells as they were.
    assert_eq!(
        row.notes,
        [
            "LCSC lists stock 0 where the row has stock 42: the row is not changed; check JLCPCB's parts page by hand"
        ]
    );
    let changes: Vec<_> = row
        .changes
        .iter()
        .map(|c| (c.column.as_str(), c.from.as_str(), c.to.as_str()))
        .collect();
    assert_eq!(changes, [("checked", "", "2026-11-02")]);

    // The real run rewrites the offers file, never the catalog, and the editor sees the change.
    let before = editor.analysis().version;
    let done = editor.refresh_catalogs(false, false, &say).unwrap();
    assert!(done.files[0].written && done.error.is_none());
    assert!(done.summary.contains("offers/lcsc.csv"), "{}", done.summary);
    let written = fs::read_to_string(root.join("offers/lcsc.csv")).unwrap();
    assert_eq!(
        written,
        original.replacen(
            "https://example.invalid/zzr,,",
            "https://example.invalid/zzr,2026-11-02,",
            1
        )
    );
    assert_ne!(written, original);
    assert_eq!(
        fs::read_to_string(root.join("catalogs/resistor.csv")).unwrap(),
        rows
    );
    assert!(editor.analysis().version > before);
    // Price, stock and their date are the hand-entered ones: LCSC's 0.02 and stock 0 are not
    // in the file, the solver still offers the row, and the line is as old as it was.
    let resistor = editor
        .bom(&name)
        .unwrap()
        .lines
        .into_iter()
        .find(|l| l.kind == "Resistor")
        .unwrap();
    assert_eq!(
        (resistor.unit_usd, resistor.stock),
        (Some(0.0123), Some(42))
    );
    assert_eq!(resistor.date.as_deref(), Some("2026-10-31"));
    assert_eq!(resistor.age_days, Some(2));

    // Only LCSC's product endpoint was asked: no POST, no /api path, nothing for JLCPCB.
    assert!(
        fake.seen()
            .iter()
            .all(|s| s.method == "GET" && s.target == "/lcsc?productCode=C9999999"),
        "{:?}",
        fake.seen()
    );

    // Offline, from what the runs kept.
    let asked = fake.seen().len();
    let offline = editor.refresh_catalogs(false, true, &say).unwrap();
    assert!(offline.offline && offline.error.is_none());
    assert_eq!(fake.seen().len(), asked);
}

#[test]
fn the_check_says_why_it_cannot_and_what_a_blocked_endpoint_did() {
    let say: Say = Arc::new(|_: &str| {});
    // A project that lists no catalogs: the standard ones are built in.
    let (_root, editor) = project("refresh-none");
    let r = editor.refresh_catalogs(false, false, &say).unwrap();
    let why = r.error.unwrap();
    assert!(
        why.contains("has no catalog files") && why.contains("built into netsmith"),
        "{why}"
    );
    assert!(r.files.is_empty());
    assert!(editor.bom("TwoBoards/led").unwrap().catalogs.is_empty());

    // A server that refuses: nothing is written, and the page is told.
    let (root, original) = project_with_priced_catalog("refresh-blocked");
    let blocked = Fake::start(|_: &Seen| Reply::status(403, "no"));
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap()
        .with_network(blocked.network(None, NOW));
    let r = editor.refresh_catalogs(false, false, &say).unwrap();
    let why = r.error.unwrap();
    assert!(why.contains("answered 403"), "{why}");
    assert_eq!(
        fs::read_to_string(root.join("offers/lcsc.csv")).unwrap(),
        original
    );
}

/// A rail with resistors across it in parallel: their currents are not settled, so the solver
/// leaves the relations that need them and says so. A header taps the middle of the two in
/// series, so that nothing bounds their ends (Ohm's law proves the checks of a resistor whose
/// ends have a range): a connector can put any voltage there.
const BANK: &str = "//! A rail with a bank of resistors across it.

import std::parts::connector::Header1x2
import std::parts::passive::Resistor
import std::sources::Rail
import std::mfg::jlcpcb::TwoLayer

module Bank {
    .power: Rail
    .power.current &= 0mA..2mA
    .a: Resistor { .resistance &= 10kohm +/- 1% }
    .b: Resistor { .resistance &= 10kohm +/- 1% }
    .c: Resistor { .resistance &= 4.7kohm +/- 1% }
    .power.pos ~> .a ~> .b ~> .power.neg
    .power.pos ~> .c ~> .power.neg
    .tap: Header1x2
    .a.b ~ .tap.p1
    .tap.p2 ~ .power.neg
}

board Notes {
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
    }
    .supply: Rail {
        .voltage &= 3.3V +/- 5%
        .pos.net &= \"3V3\"
        .neg.net &= \"GND\"
    }
    .bank: Bank
    .power_in: Header1x2
    .supply ~ .bank.power
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
}
";

/// A part with a bus whose levels are judged against the part's supply: it joins the levels'
/// reference rail to the supply and states no current for it.
const LISTENER: &str = "//! A listener on a 3.3 V rail.

import std::bus::Spi
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::Header1x2
import std::sources::Rail

part Zlisten {
    .designator &= \"U\"
    .vdd: Rail
    .spi: Spi
    .spi.levels.reference ~ .vdd
    .spi.levels.vih &= 0.7 * .vdd.voltage
    pins {
        .vdd.pos  power \"VDD\"  \"1\"
        .vdd.neg  power \"VSS\"  \"2\"
        .spi.sclk no_connect \"SCK\"  \"3\"
        .spi.mosi no_connect \"MOSI\" \"4\"
        .spi.miso no_connect \"MISO\" \"5\"
        .spi.cs   no_connect \"CS\"   \"6\"
    }
}

board Bench {
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
    }
    .supply: Rail {
        .voltage &= 3.3V +/- 5%
        .pos.net &= \"3V3\"
        .neg.net &= \"GND\"
    }
    .l: Zlisten
    .power_in: Header1x2
    .supply ~ .l.vdd
    .l.vdd.current &= 1mA..2mA
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
}
";

#[test]
fn a_levels_reference_joined_to_a_supply_is_no_unsettled_load_in_the_power_view() {
    let (root, _) = project("reference-load");
    fs::write(root.join("src/main.nsm"), LISTENER).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let a = editor.analysis();
    assert_eq!(a.errors, 0, "{:?}", a.problems);
    let tree = editor.power("Bench").unwrap();
    let node = tree.nodes.iter().find(|n| n.net == "3V3").expect("3V3");
    // The reference states no current and is not a load the solver cannot settle.
    assert!(
        node.loads.iter().all(|l| l.range.is_some()),
        "{:?}",
        node.loads
    );
    assert_eq!(node.budget, Budget::Unlimited, "{node:?}");
}

#[test]
fn what_the_solver_left_alone_is_a_note_and_not_counted_as_a_warning() {
    let (root, _) = project("notes");
    fs::write(root.join("src/main.nsm"), BANK).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let a = editor.analysis();
    assert_eq!(a.errors, 0, "{:?}", a.problems);
    let notes: Vec<_> = a
        .problems
        .iter()
        .filter(|p| p.severity == Severity::Note)
        .collect();
    assert!(notes.len() >= 5, "{:?}", a.problems);
    assert!(
        notes.iter().all(|p| p.message.contains("not evaluated")
            || p.message.contains("incomplete")
            || p.message.contains("unknown currents")
            || p.message.contains("a lower bound")),
        "{notes:?}"
    );
    // The bank's resistors have no worked-out current (two unknowns on a net), so the nets
    // they sit on are named, with the width their known current needs (ADR 0036), at the first resistor that is unknown.
    let not_sized = notes
        .iter()
        .find(|p| p.message.contains("tracks of net `3V3` are"))
        .expect("a note about 3V3");
    assert_eq!(
        not_sized.at.as_ref().map(|at| at.line),
        Some(line_of(BANK, ".a: Resistor")),
        "{not_sized:?}"
    );
    // The status bar's counts leave notes out.
    assert_eq!(a.notes as usize, notes.len());
    assert_eq!(a.warnings, 0, "{:?}", a.problems);
    // A note about a resistor points at the line that declares it.
    let about_a = notes
        .iter()
        .find(|p| p.message.contains("bank.a.drop"))
        .expect("a note about bank.a");
    let at = about_a.at.as_ref().expect("a note says where it is about");
    assert_eq!(at.file, "src/main.nsm");
    assert_eq!(at.line, line_of(BANK, ".a: Resistor"));
    // Every note has a place.
    assert!(notes.iter().all(|p| p.at.is_some()), "{notes:?}");
}

// ---- the PCB canvas: the scene and edits to the layout file ----

const LED: &str = "TwoBoards/led";

/// Whether the KiCad footprint libraries are here; the tests that place a board need them.
fn footprints_here() -> bool {
    let here = FootprintLibrary::installed().root().exists();
    if !here {
        eprintln!("skipped: no KiCad footprint libraries");
    }
    here
}

/// A copy of one of the repository's example projects, opened.
fn example_project(name: &str, label: &str) -> (TempDir, Workspace) {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().flatten() {
            let (src, dst) = (entry.path(), to.join(entry.file_name()));
            if src.is_dir() {
                copy(&src, &dst);
            } else {
                fs::copy(&src, &dst).unwrap();
            }
        }
    }
    let root = TempDir::new(label);
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(name),
        &root,
    );
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

#[test]
fn the_schematic_bench_has_a_footprint_with_a_pad_for_every_pin_so_its_pcb_view_works() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = example_project("schematic_bench", "editor-bench");
    let scene = editor
        .pcb_scene("SchematicBench")
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(
        scene.parts.iter().any(|p| p.pads.len() == 97),
        "the microcontroller has its 97 pads"
    );
}

#[test]
fn a_part_whose_footprint_lacks_a_pad_is_a_422_that_names_the_part_the_pad_and_the_net() {
    if !footprints_here() {
        return;
    }
    // The example's footprint is the stock QFP-100 again, which has no pad 131.
    let (root, editor) = example_project("schematic_bench", "editor-bench-pads");
    let mapping = fs::read_to_string(root.join("kicad.toml")).unwrap();
    fs::write(
        root.join("kicad.toml"),
        mapping.replace("bench:Mcu97", "Package_QFP:LQFP-100_14x14mm_P0.5mm"),
    )
    .unwrap();
    let editor = {
        drop(editor);
        Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap()
    };
    let e = editor.pcb_scene("SchematicBench").unwrap_err();
    assert_eq!(
        e.status, 422,
        "the project's mistake, not the server's: {e:?}"
    );
    assert!(
        e.message
            .starts_with("SchematicBench: net +3V3 joins pad 131 of U4, but footprint"),
        "{}",
        e.message
    );
    let detail = e.detail.expect("a structured form");
    assert_eq!(detail.code, "footprint_lacks_pad");
    let field = |k: &str| {
        detail
            .fields
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(field("board"), Some("SchematicBench"));
    // The microcontroller, `mcu.mcu`, the last of the four `U` parts by path.
    assert_eq!(field("part"), Some("U4"));
    assert_eq!(field("pad"), Some("131"));
    assert_eq!(field("net"), Some("+3V3"));
    assert_eq!(
        field("footprint"),
        Some("Package_QFP:LQFP-100_14x14mm_P0.5mm")
    );
}

#[test]
fn a_part_with_no_kicad_mapping_is_a_422_with_its_designator_too() {
    // `bus_bench` without its `kicad.toml`: the parts have no symbol or footprint.
    let root = TempDir::new("editor-nomapping");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.nsm"),
        include_str!("../../../scripts/editor-verify-js/fixtures/bus_bench.nsm"),
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let e = editor.pcb_scene("BusBench").unwrap_err();
    assert_eq!(e.status, 422, "{e:?}");
    let detail = e.detail.expect("a structured form");
    assert_eq!(detail.code, "no_kicad_mapping");
    // The first part by path that has no mapping is `aux`, a `Cpu`, which is `U1`: it sorts
    // before `brain.cpu`, `link.radio` and `nvm` (issue #634).
    assert!(
        detail.fields.iter().any(|(k, v)| k == "part" && v == "U1"),
        "{detail:?}"
    );
}

fn layout_file(root: &Path) -> PathBuf {
    root.join("src/main.pcb.toml")
}

fn placement(x: f64, y: f64) -> PartPlacement {
    PartPlacement {
        x,
        y,
        rotation: 0.0,
        side: PcbSide::Top,
        locked: false,
        source: None,
    }
}

/// An edit that moves one part from `before` (what the page saw) to `after`.
fn moves(
    scene: &PcbScene,
    path: &str,
    before: Option<PartPlacement>,
    after: Option<PartPlacement>,
) -> PcbEdit {
    PcbEdit {
        board: LED.into(),
        stamp: scene.layout_stamp.clone(),
        changes: vec![PcbChange::Part {
            path: path.into(),
            before,
            after,
        }],
    }
}

fn part<'a>(scene: &'a PcbScene, refdes: &str) -> &'a netsmith_editor::api::PcbPart {
    scene.parts.iter().find(|p| p.refdes == refdes).unwrap()
}

#[test]
fn the_scene_has_every_part_with_its_pads_nets_and_place() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = project("scene");
    let scene = editor.pcb_scene(LED).unwrap();
    assert_eq!(scene.board, LED);
    assert_eq!(scene.layout_file, "main.pcb.toml");
    assert_eq!(scene.layout_stamp, "none", "no layout file yet");
    assert!(!layout_file(&root).exists());
    assert_eq!(scene.parts.len(), 3);
    assert!(scene.svg.contains("data-path=\"r1\""));
    let r1 = part(&scene, "R1");
    assert_eq!((r1.path.as_str(), r1.kind.as_str()), ("r1", "Resistor"));
    assert_eq!(
        (r1.side, r1.locked, r1.placement.as_str()),
        (PcbSide::Top, false, "derived")
    );
    assert_eq!(r1.pads.len(), 2);
    assert!(r1.pads.iter().all(|p| p.net.is_some()), "{:?}", r1.pads);
    // The courtyard holds the origin, and the outline holds the courtyard.
    let c = r1.courtyard;
    assert!(c.x <= r1.x && r1.x <= c.x + c.width && c.y <= r1.y && r1.y <= c.y + c.height);
    // Its footprint draws one courtyard, which is the only shape.
    assert_eq!(r1.courtyards, vec![c]);
    let o = scene.outline;
    assert!(o.x <= c.x && c.x + c.width <= o.x + o.width + 1e-9);
    assert_eq!((scene.origin_x, scene.origin_y), (o.x, o.y));
    assert_eq!(scene.layers, ["top", "bottom"]);
    assert!(!scene.routed);
    assert!(scene.keepouts.is_empty());
    assert_eq!(editor.pcb_scene("Nope").unwrap_err().status, 404);
}

#[test]
fn a_move_is_written_to_the_layout_file_and_parts_not_touched_stay_derived() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = project("move");
    let scene = editor.pcb_scene(LED).unwrap();
    let others: Vec<_> = scene
        .parts
        .iter()
        .filter(|p| p.refdes != "R1")
        .map(|p| (p.refdes.clone(), p.x, p.y))
        .collect();
    let (ox, oy) = (scene.origin_x, scene.origin_y);

    let moved = editor
        .pcb_edit(&moves(&scene, "r1", None, Some(placement(7.25, 5.5))))
        .unwrap()
        .scene;
    let r1 = part(&moved, "R1");
    assert_eq!((r1.x, r1.y), (ox + 7.25, oy + 5.5));
    assert_eq!(r1.placement, "hand");
    assert_ne!(moved.layout_stamp, "none");
    // Nothing else moved: the file has one entry, in the file's own format.
    let text = fs::read_to_string(layout_file(&root)).unwrap();
    assert_eq!(
        text,
        "version = 2\n\n[LedBoard.parts.r1]\nat = [7.25, 5.5]\n"
    );
    for (refdes, x, y) in &others {
        let p = part(&moved, refdes);
        assert_eq!((p.x, p.y, p.placement.as_str()), (*x, *y, "derived"));
    }
    // A new page reads the same board from the file, the way `apply_layout` puts it.
    let again = editor.pcb_scene(LED).unwrap();
    assert_eq!(again.parts, moved.parts);

    // Undo is the same change with before and after swapped; the part is derived again.
    let undone = editor
        .pcb_edit(&moves(&moved, "r1", Some(placement(7.25, 5.5)), None))
        .unwrap()
        .scene;
    assert_eq!(part(&undone, "R1"), part(&scene, "R1"));
    assert_eq!(
        fs::read_to_string(layout_file(&root)).unwrap(),
        "version = 2\n"
    );
}

/// A project of one board, `Widget`: four resistors across a rail and a header, on a 40 by 30 mm
/// outline, so that a part has room to give way.
fn widget_project(name: &str) -> (TempDir, Workspace) {
    let root = TempDir::new(&format!("editor-test-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("netsmith.toml"), "[project]\nname = \"widget\"\n").unwrap();
    let mut body = String::new();
    for n in 1..=4 {
        body += &format!(
            "    .r{n}: Resistor {{ .resistance &= 15kohm +/- 1% }}\n    .rail.pos ~> .r{n} ~> .rail.neg\n"
        );
    }
    fs::write(
        root.join("src/main.nsm"),
        format!(
            "import std::parts::connector::Header1x2\nimport std::parts::passive::Resistor\nimport std::sources::Rail\nimport std::mfg::jlcpcb::TwoLayer\n\nboard Widget {{\n    .process: TwoLayer {{ .stackup.thickness &= 1.6mm }}\n    .rail: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= \"VCC\"; .neg.net &= \"GND\" }}\n    .power_in: Header1x2\n    .rail.pos ~ .power_in.p1\n    .rail.neg ~ .power_in.p2\n{body}}}\n"
        ),
    )
    .unwrap();
    fs::write(
        root.join("src/main.physical.nsm"),
        "import std::pcb::Outline\n\nphysical for Widget {\n    case {\n        .outline: Outline { .width &= 40mm; .height &= 30mm }\n    }\n}\n",
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

#[test]
fn a_part_dragged_onto_another_moves_that_one_and_the_others_keep_their_poses() {
    if !footprints_here() {
        return;
    }
    // P4 4.2.1: every entry is an obstacle. R1 is dragged onto R2: R2 gives way, and the parts
    // nobody touched stay where they were (the placed-board cache, P5 §4, holds the placement the
    // next run starts from).
    let (root, editor) = widget_project("drag-onto");
    let scene = editor.pcb_scene("Widget").unwrap();
    let (ox, oy) = (scene.origin_x, scene.origin_y);
    let at = |p: &netsmith_editor::api::PcbPart| PartPlacement {
        x: p.x - ox,
        y: p.y - oy,
        rotation: p.rotation,
        side: p.side,
        locked: false,
        source: None,
    };
    let edit = |scene: &PcbScene, before: Option<PartPlacement>, after: PartPlacement| PcbEdit {
        board: "Widget".into(),
        stamp: scene.layout_stamp.clone(),
        changes: vec![PcbChange::Part {
            path: "r1".into(),
            before,
            after: Some(after),
        }],
    };
    let r2 = part(&scene, "R2").clone();
    let moved = editor
        .pcb_edit(&edit(&scene, None, at(&r2)))
        .unwrap()
        .scene;
    let r1 = part(&moved, "R1");
    assert_eq!((r1.x, r1.y, r1.placement.as_str()), (r2.x, r2.y, "hand"));
    let given = part(&moved, "R2");
    assert_eq!(given.placement, "derived");
    let apart = |a: &netsmith_editor::api::PcbBox, b: &netsmith_editor::api::PcbBox| {
        a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y
    };
    assert!(
        apart(&r1.courtyard, &given.courtyard),
        "R2 gave way: {:?} {:?}",
        r1.courtyard,
        given.courtyard
    );
    for p in scene.parts.iter().filter(|p| !["R1", "R2"].contains(&p.refdes.as_str())) {
        let now = part(&moved, &p.refdes);
        assert_eq!((now.x, now.y, now.rotation), (p.x, p.y, p.rotation), "{}", p.refdes);
    }
    assert!(root.join(".netsmith/placed/main.Widget.toml").exists());
    // A new session reads the same board.
    drop(editor);
    let again = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    assert_eq!(again.pcb_scene("Widget").unwrap().parts, moved.parts);
}

#[test]
fn a_move_keeps_the_comments_of_the_layout_file() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = project("move-comments");
    fs::write(
        layout_file(&root),
        "# my layout\nversion = 1\n\n# the resistor\n[LedBoard.parts.r1]\nat = [1.0, 2.0]   # by the edge\nrotation = 0.0\nside = \"top\"\nlock = false\nsource = \"hand\"\n",
    )
    .unwrap();
    let scene = editor.pcb_scene(LED).unwrap();
    let before = Some(placement(1.0, 2.0));
    editor
        .pcb_edit(&moves(&scene, "r1", before, Some(placement(7.25, 5.5))))
        .unwrap();
    assert_eq!(
        fs::read_to_string(layout_file(&root)).unwrap(),
        "# my layout\nversion = 2\n\n# the resistor\n[LedBoard.parts.r1]\nat = [7.25, 5.5]   # by the edge\n"
    );
}

#[test]
fn rotate_flip_and_lock_are_kept_in_the_file() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = project("rotate");
    let scene = editor.pcb_scene(LED).unwrap();
    let r1 = part(&scene, "R1");
    let (x, y) = (r1.x - scene.origin_x, r1.y - scene.origin_y);
    let after = PartPlacement {
        x,
        y,
        rotation: -90.0,
        side: PcbSide::Bottom,
        locked: true,
        source: None,
    };
    let edited = editor
        .pcb_edit(&moves(&scene, "r1", None, Some(after)))
        .unwrap()
        .scene;
    let r1 = part(&edited, "R1");
    assert_eq!(
        (r1.rotation, r1.side, r1.locked),
        (270.0, PcbSide::Bottom, true),
        "an angle is kept in 0..360"
    );
    let text = fs::read_to_string(layout_file(&root)).unwrap();
    assert!(
        text.contains("turn = 270.0")
            && text.contains("side = \"bottom\"")
            && text.contains("lock = true"),
        "{text}"
    );
}

#[test]
fn an_edit_that_is_stale_or_wrong_is_refused_and_writes_nothing() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = project("refused");
    let scene = editor.pcb_scene(LED).unwrap();
    let file = layout_file(&root);

    // A part the board does not have: 400, naming it and what the board has.
    let err = editor
        .pcb_edit(&moves(&scene, "nope.gone", None, Some(placement(1.0, 1.0))))
        .unwrap_err();
    assert_eq!(err.status, 400);
    assert!(
        err.message.contains("has no part `nope.gone`") && err.message.contains("`r1`"),
        "{}",
        err.message
    );
    // A position that is not a number.
    let err = editor
        .pcb_edit(&moves(&scene, "r1", None, Some(placement(f64::NAN, 1.0))))
        .unwrap_err();
    assert_eq!(err.status, 400);
    assert!(err.message.contains("not a number"), "{}", err.message);
    // An entry the page thinks is there and is not: 409, naming the part.
    let err = editor
        .pcb_edit(&moves(&scene, "r1", Some(placement(3.0, 3.0)), None))
        .unwrap_err();
    assert_eq!(err.status, 409);
    assert!(err.message.contains("`r1`"), "{}", err.message);
    assert!(!file.exists(), "nothing was written");

    // A file another program wrote since the page read it.
    fs::write(&file, "version = 1\n").unwrap();
    let err = editor
        .pcb_edit(&moves(&scene, "r1", None, Some(placement(1.0, 1.0))))
        .unwrap_err();
    assert_eq!(err.status, 409);
    assert!(
        err.message.contains("main.pcb.toml changed"),
        "{}",
        err.message
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "version = 1\n");
}

#[test]
fn an_edit_keeps_the_tables_of_the_other_boards_and_a_broken_file_is_reported() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = project("others");
    let file = layout_file(&root);
    let before = editor.analysis().version;
    fs::write(
        &file,
        "version = 1\n\n[PowerBoard.parts.\"stage.regulator\"]\nat = [10.0, 10.0]\nrotation = 90.0\nside = \"top\"\nlock = true\nsource = \"auto\"\n",
    )
    .unwrap();
    // The file changed under the editor: the next scene is of the new file, and the page is
    // told (the version goes up) as it is for a source.
    let scene = editor.pcb_scene(LED).unwrap();
    assert!(editor.analysis().version > before);
    editor
        .pcb_edit(&moves(&scene, "r1", None, Some(placement(4.0, 4.0))))
        .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("[PowerBoard.parts.\"stage.regulator\"]\nat = [10.0, 10.0]\nturn = 90.0\nlock = true\n")
            && text.contains("[LedBoard.parts.r1]"),
        "{text}"
    );
    // The editor's own write is not a change by another program.
    let version = editor.analysis().version;
    assert_eq!(editor.analysis().version, version);

    // A table for a board the source lacks is read past (P4 4.3.3): the board is shown.
    fs::write(&file, "version = 1\n[Old.parts.r1]\nat = [1, 1]\n").unwrap();
    editor.pcb_scene(LED).unwrap();

    // An entry for a part that is gone is read past too (P4 4.3.1), and the next write of the
    // file leaves it out.
    fs::write(
        &file,
        "version = 1\n[LedBoard.parts.\"gone.part\"]\nat = [1, 1]\n",
    )
    .unwrap();
    let fresh = editor.pcb_scene(LED).unwrap();
    // (An edit made from the board as it was before the file changed is refused as stale.)
    let err = editor
        .pcb_edit(&moves(&scene, "r1", None, Some(placement(1.0, 1.0))))
        .unwrap_err();
    assert_eq!(err.status, 409);
    assert!(
        !fs::read_to_string(&file)
            .unwrap()
            .contains("[LedBoard.parts.r1]")
    );
    editor
        .pcb_edit(&moves(&fresh, "r1", None, Some(placement(4.0, 4.0))))
        .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("[LedBoard.parts.r1]") && !text.contains("gone.part"),
        "{text}"
    );
}

#[test]
fn an_edit_takes_the_routed_copper_away() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = project("unroute");
    let (say, _) = listener();
    editor.route(LED, &say).unwrap();
    let routed = editor.pcb_scene(LED).unwrap();
    assert!(routed.routed && routed.svg.contains("<line data-net"));
    let tracks = |s: &PcbScene| {
        s.svg
            .matches("stroke-linecap=\"round\" stroke-opacity=\"0.85\"")
            .count()
    };
    assert!(tracks(&routed) > 0);
    let edited = editor
        .pcb_edit(&moves(&routed, "r1", None, Some(placement(9.0, 9.0))))
        .unwrap()
        .scene;
    assert!(!edited.routed);
    assert_eq!(tracks(&edited), 0, "the copper no longer fits the parts");
}

// ---- keepouts on the canvas ----

const POURS: &str = include_str!("../../../examples/outline_and_pours.nsm");
/// The example's physical file with the antenna keepout's place taken out of it: the layout
/// file below says where it is, which is what these tests move and draw.
fn pours_physical() -> String {
    let physical = include_str!("../../../examples/outline_and_pours.physical.nsm")
        .replace("        .x &= 18mm\n        .y &= 2mm\n", "");
    assert!(!physical.contains(".x &= 18mm"));
    physical
}
const POURS_LAYOUT: &str = "version = 1\n\n[OutlineAndPours.keepouts.antenna]\nat = [18.0, 2.0]\n";
const POURS_BOARD: &str = "OutlineAndPours";

/// The four-layer example with its keepout, cutout and layout file as a project.
fn pours_project(name: &str) -> (TempDir, Workspace) {
    let (root, _) = project(name);
    fs::write(root.join("src/main.nsm"), POURS).unwrap();
    fs::write(root.join("src/main.physical.nsm"), pours_physical()).unwrap();
    fs::write(root.join("src/main.pcb.toml"), POURS_LAYOUT).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

fn keepout_edit(
    scene: &PcbScene,
    name: &str,
    before: Option<KeepoutPlacement>,
    after: Option<KeepoutPlacement>,
) -> PcbEdit {
    PcbEdit {
        board: POURS_BOARD.into(),
        stamp: scene.layout_stamp.clone(),
        changes: vec![PcbChange::Keepout {
            name: name.into(),
            before,
            after,
        }],
    }
}

fn drawn(x: f64, y: f64, w: f64, h: f64) -> KeepoutPlacement {
    KeepoutPlacement {
        x,
        y,
        drawn: Some(DrawnKeepout {
            width: w,
            height: h,
            layers: vec![
                "top".into(),
                "inner1".into(),
                "inner2".into(),
                "bottom".into(),
            ],
            tracks: true,
            vias: true,
            copper: false,
            parts: true,
        }),
    }
}

#[test]
fn the_scene_says_where_each_keepout_comes_from_and_the_outline_has_four_layers() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = pours_project("kscene");
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();
    assert_eq!(scene.layers, ["top", "inner1", "inner2", "bottom"]);
    let antenna = scene.keepouts.iter().find(|k| k.name == "antenna").unwrap();
    assert_eq!(
        antenna.origin,
        KeepoutOrigin::Placed,
        "sized by the source, placed by the file"
    );
    let area = antenna.area.unwrap();
    assert_eq!(
        (area.x - scene.origin_x, area.y - scene.origin_y),
        (18.0, 2.0)
    );
    assert_eq!((antenna.width, antenna.height), (14.0, 5.0));
    assert_eq!(antenna.layers, ["top"]);
    assert!(antenna.tracks && !antenna.vias && antenna.copper && antenna.parts);
    assert_eq!(scene.cutouts.len(), 1);
    assert!(scene.cutouts[0].area.is_some());
    assert!(
        scene.svg.contains("data-keepout=\"antenna\"")
            && scene.svg.contains("data-cutout=\"slot\"")
    );
}

fn physical_file(root: &Path) -> PathBuf {
    root.join("src/main.physical.nsm")
}

#[test]
fn a_keepout_is_drawn_moved_resized_and_deleted_in_the_physical_file() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = pours_project("kdraw");
    let file = layout_file(&root);
    let physical = physical_file(&root);
    let physical_before = fs::read_to_string(&physical).unwrap();
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();

    // Draw one: the physical file gets a `Keepout` member at the end of the unit, every other
    // line of it stays, and the layout file (the antenna's place) is not touched.
    let d = drawn(2.0, 2.0, 10.0, 6.0);
    let scene = editor
        .pcb_edit(&keepout_edit(&scene, "keepout1", None, Some(d.clone())))
        .unwrap()
        .scene;
    let k = scene
        .keepouts
        .iter()
        .find(|k| k.name == "keepout1")
        .unwrap();
    assert_eq!(k.origin, KeepoutOrigin::Drawn);
    let area = k.area.unwrap();
    assert_eq!(
        (
            area.x - scene.origin_x,
            area.y - scene.origin_y,
            area.width,
            area.height
        ),
        (2.0, 2.0, 10.0, 6.0)
    );
    assert!(!k.copper && k.parts && k.layers.len() == 4);
    assert_eq!(fs::read_to_string(&file).unwrap(), POURS_LAYOUT);
    let text = fs::read_to_string(&physical).unwrap();
    let drawn_text = "\n    .keepout1: Keepout {\n        .x &= 2mm\n        .y &= 2mm\n        .width &= 10mm\n        .height &= 6mm\n        .copper &= \"allow\"\n    }\n}\n";
    assert_eq!(
        text,
        format!("{}{drawn_text}", physical_before.strip_suffix("}\n").unwrap()),
    );
    // The file is what the checker reads: a new reading shows the same board.
    assert_eq!(
        editor.pcb_scene(POURS_BOARD).unwrap().keepouts,
        scene.keepouts
    );

    // Move and resize it (one entry changes from the old to the new).
    let bigger = drawn(4.0, 3.0, 12.0, 8.0);
    let scene = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "keepout1",
            Some(d.clone()),
            Some(bigger.clone()),
        ))
        .unwrap()
        .scene;
    let k = scene
        .keepouts
        .iter()
        .find(|k| k.name == "keepout1")
        .unwrap();
    assert_eq!((k.width, k.height), (12.0, 8.0));
    let text = fs::read_to_string(&physical).unwrap();
    assert!(
        text.contains(".x &= 4mm\n        .y &= 3mm\n        .width &= 12mm\n        .height &= 8mm\n"),
        "{text}"
    );
    // A keepout the source sizes is only moved, in the layout file.
    let scene = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "antenna",
            Some(KeepoutPlacement {
                x: 18.0,
                y: 2.0,
                drawn: None,
            }),
            Some(KeepoutPlacement {
                x: 22.0,
                y: 4.5,
                drawn: None,
            }),
        ))
        .unwrap()
        .scene;
    let antenna = scene.keepouts.iter().find(|k| k.name == "antenna").unwrap();
    assert_eq!(antenna.area.unwrap().x - scene.origin_x, 22.0);
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("at = [22.0, 4.5]\n")
    );

    // Delete the drawn one: the entry is gone and the antenna's stays.
    let scene = editor
        .pcb_edit(&keepout_edit(&scene, "keepout1", Some(bigger), None))
        .unwrap()
        .scene;
    assert!(scene.keepouts.iter().all(|k| k.name != "keepout1"));
    assert_eq!(fs::read_to_string(&physical).unwrap(), physical_before);
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains("keepout1") && text.contains("[OutlineAndPours.keepouts.antenna]"),
        "{text}"
    );
}

#[test]
fn a_keepout_drawn_in_the_layout_file_is_refused_with_the_member_to_write_in_the_physical_file() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = pours_project("klegacy");
    fs::write(
        layout_file(&root),
        format!(
            "{POURS_LAYOUT}\n[OutlineAndPours.keepouts.old]\nat = [2.0, 2.0]\nsize = [10.0, 6.0]\ncopper = \"allow\"\n"
        ),
    )
    .unwrap();
    let e = editor.pcb_scene(POURS_BOARD).unwrap_err();
    assert!(
        e.message.contains("the keepout `old` is stated whole here")
            && e.message.contains(
                "write `.old: Keepout { .x &= 2mm; .y &= 2mm; .width &= 10mm; .height &= 6mm; .copper &= \"allow\" }` in `physical for OutlineAndPours { }`"
            ),
        "{}",
        e.message
    );
}

#[test]
fn a_keepout_the_physical_file_states_as_the_editor_writes_one_is_the_editors_to_change() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = pours_project("kstated");
    let physical = physical_file(&root);
    // The example's own antenna keepout, with its place stated in the physical file.
    fs::write(
        &physical,
        include_str!("../../../examples/outline_and_pours.physical.nsm"),
    )
    .unwrap();
    fs::write(layout_file(&root), "version = 1\n").unwrap();
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();
    let antenna = scene.keepouts.iter().find(|k| k.name == "antenna").unwrap();
    assert_eq!(antenna.origin, KeepoutOrigin::Drawn);
    let mut before = drawn(18.0, 2.0, 14.0, 5.0);
    let d = before.drawn.as_mut().unwrap();
    d.layers = vec!["top".into()];
    (d.vias, d.copper) = (false, true);
    let mut after = before.clone();
    after.x = 20.0;
    editor
        .pcb_edit(&keepout_edit(&scene, "antenna", Some(before), Some(after)))
        .unwrap();
    // Changed where it stands, with its `///` line and the case above it.
    let text = fs::read_to_string(&physical).unwrap();
    assert_eq!(
        text,
        include_str!("../../../examples/outline_and_pours.physical.nsm")
            .replace(".x &= 18mm", ".x &= 20mm")
    );
}

/// The change the page's undo sends for `edit`: the same keepout turned round, on `scene`.
fn undo_of(scene: &PcbScene, edit: &PcbEdit) -> PcbEdit {
    let PcbChange::Keepout {
        name,
        before,
        after,
    } = &edit.changes[0]
    else {
        panic!("a keepout edit");
    };
    keepout_edit(scene, name, after.clone(), before.clone())
}

#[test]
fn an_undo_and_a_redo_of_keepout_edits_put_the_physical_file_back_as_it_was() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = pours_project("kundo");
    let physical = physical_file(&root);
    let original = fs::read_to_string(&physical).unwrap();
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();

    let draw = keepout_edit(&scene, "keepout1", None, Some(drawn(2.0, 2.0, 10.0, 6.0)));
    let scene = editor.pcb_edit(&draw).unwrap().scene;
    let drawn_text = fs::read_to_string(&physical).unwrap();
    let grow = keepout_edit(
        &scene,
        "keepout1",
        Some(drawn(2.0, 2.0, 10.0, 6.0)),
        Some(drawn(4.0, 3.0, 12.0, 8.0)),
    );
    let scene = editor.pcb_edit(&grow).unwrap().scene;
    assert!(fs::read_to_string(&physical).unwrap().contains(".width &= 12mm"));

    // Undo both, newest first: each is the edit turned round, with the stamp of the scene the
    // edit before answered with.
    let scene = editor.pcb_edit(&undo_of(&scene, &grow)).unwrap().scene;
    assert_eq!(fs::read_to_string(&physical).unwrap(), drawn_text);
    let scene = editor.pcb_edit(&undo_of(&scene, &draw)).unwrap().scene;
    assert_eq!(fs::read_to_string(&physical).unwrap(), original);
    assert!(scene.keepouts.iter().all(|k| k.name != "keepout1"));

    // Redo the first: the keepout is drawn again, the same text.
    let mut redo = draw.clone();
    redo.stamp = scene.layout_stamp.clone();
    let scene = editor.pcb_edit(&redo).unwrap().scene;
    assert_eq!(fs::read_to_string(&physical).unwrap(), drawn_text);
    assert!(scene.keepouts.iter().any(|k| k.name == "keepout1"));
    assert_eq!(fs::read_to_string(layout_file(&root)).unwrap(), POURS_LAYOUT);
}

#[test]
fn the_stamp_covers_the_physical_file_and_a_stale_one_is_refused() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = pours_project("kstamp");
    let physical = physical_file(&root);
    let first = editor.pcb_scene(POURS_BOARD).unwrap();

    // An edit of the physical file alone moves the stamp: the scene before it is stale.
    let scene = editor
        .pcb_edit(&keepout_edit(
            &first,
            "keepout1",
            None,
            Some(drawn(2.0, 2.0, 10.0, 6.0)),
        ))
        .unwrap()
        .scene;
    assert_ne!(scene.layout_stamp, first.layout_stamp);
    let written = fs::read_to_string(&physical).unwrap();
    let stale = editor
        .pcb_edit(&keepout_edit(
            &first,
            "keepout2",
            None,
            Some(drawn(20.0, 10.0, 4.0, 4.0)),
        ))
        .unwrap_err();
    assert_eq!(stale.status, 409, "{}", stale.message);
    assert!(
        stale.message.contains("main.physical.nsm changed"),
        "{}",
        stale.message
    );
    assert_eq!(fs::read_to_string(&physical).unwrap(), written);

    // Another program changes the physical file (a comment only, so the board is not read
    // again): the page's stamp is stale and nothing is written, as for the layout file.
    let commented = format!("{written}// changed by hand\n");
    fs::write(&physical, &commented).unwrap();
    let refused = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "keepout2",
            None,
            Some(drawn(20.0, 10.0, 4.0, 4.0)),
        ))
        .unwrap_err();
    assert_eq!(refused.status, 409, "{}", refused.message);
    assert_eq!(fs::read_to_string(&physical).unwrap(), commented);
    assert_eq!(fs::read_to_string(layout_file(&root)).unwrap(), POURS_LAYOUT);

    // The board read again has the new stamp, and the same edit on it is written.
    let again = editor.pcb_scene(POURS_BOARD).unwrap();
    assert_ne!(again.layout_stamp, scene.layout_stamp);
    editor
        .pcb_edit(&keepout_edit(
            &again,
            "keepout2",
            None,
            Some(drawn(20.0, 10.0, 4.0, 4.0)),
        ))
        .unwrap();
    let text = fs::read_to_string(&physical).unwrap();
    assert!(
        text.ends_with("}\n// changed by hand\n") && text.contains(".keepout2: Keepout {"),
        "{text}"
    );
}

#[test]
fn a_keepout_the_physical_file_states_in_another_shape_is_moved_and_resized_there() {
    if !footprints_here() {
        return;
    }
    let (root, _) = pours_project("kspan");
    let physical = physical_file(&root);
    // The example's antenna with a height limit, a sum and a length in micrometres: a shape the
    // editor does not write whole, so a move or a resize changes only its numbers.
    let stated = include_str!("../../../examples/outline_and_pours.physical.nsm")
        .replace(".x &= 18mm", ".x &= 10mm + 8mm")
        .replace(
            "        .width &= 14mm\n        .height &= 5mm\n",
            "        // The antenna's own clearance.\n        .width &= 14mm\n        .height &= 5000um\n",
        )
        .replace(".vias &= \"allow\"\n", ".vias &= \"allow\"\n        .max_height &= 4mm\n");
    fs::write(&physical, &stated).unwrap();
    fs::write(layout_file(&root), "version = 1\n").unwrap();
    // Opened again, so that the design is read from these files.
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();
    let antenna = scene.keepouts.iter().find(|k| k.name == "antenna").unwrap();
    assert_eq!(antenna.origin, KeepoutOrigin::Stated);
    assert_eq!(antenna.max_height, Some(4.0));
    let mut before = drawn(18.0, 2.0, 14.0, 5.0);
    let d = before.drawn.as_mut().unwrap();
    d.layers = vec!["top".into()];
    // A keepout that states a height limit forbids only what it says, and this one says
    // nothing but `.vias &= "allow"`.
    (d.tracks, d.vias, d.copper, d.parts) = (false, false, false, false);

    // Moved: only `.x` is written, in millimetres; the sum's place is now a number.
    let mut moved = before.clone();
    moved.x = 20.0;
    let scene = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "antenna",
            Some(before.clone()),
            Some(moved.clone()),
        ))
        .unwrap()
        .scene;
    let text = fs::read_to_string(&physical).unwrap();
    assert_eq!(text, stated.replace(".x &= 10mm + 8mm", ".x &= 20mm"));
    let antenna = scene.keepouts.iter().find(|k| k.name == "antenna").unwrap();
    assert_eq!(antenna.area.unwrap().x - scene.origin_x, 20.0);
    assert_eq!(antenna.max_height, Some(4.0));

    // Resized taller: the height in micrometres becomes millimetres, the rest stays.
    let mut taller = moved.clone();
    taller.drawn.as_mut().unwrap().height = 6.0;
    let scene = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "antenna",
            Some(moved.clone()),
            Some(taller.clone()),
        ))
        .unwrap()
        .scene;
    let text = fs::read_to_string(&physical).unwrap();
    assert_eq!(
        text,
        stated
            .replace(".x &= 10mm + 8mm", ".x &= 20mm")
            .replace(".height &= 5000um", ".height &= 6mm")
    );
    assert_eq!(fs::read_to_string(layout_file(&root)).unwrap(), "version = 1\n");

    // What it forbids, its layers and its removal are the file's: refused, nothing written.
    let refused = |after: Option<KeepoutPlacement>| {
        editor
            .pcb_edit(&keepout_edit(&scene, "antenna", Some(taller.clone()), after))
            .unwrap_err()
    };
    let mut allow = taller.clone();
    allow.drawn.as_mut().unwrap().tracks = true;
    for e in [refused(Some(allow)), refused(None)] {
        assert_eq!(e.status, 400, "{}", e.message);
        assert!(
            e.message.contains("in a shape the editor does not write"),
            "{}",
            e.message
        );
    }
    let mut flat = taller.clone();
    flat.drawn.as_mut().unwrap().width = 0.0;
    let e = refused(Some(flat));
    assert!(e.message.contains("has the size 0 by 6 mm"), "{}", e.message);
    // A page that saw another place.
    let e = editor
        .pcb_edit(&keepout_edit(&scene, "antenna", Some(before), Some(moved)))
        .unwrap_err();
    assert_eq!(e.status, 409, "{}", e.message);
    assert_eq!(fs::read_to_string(&physical).unwrap(), text);
}

#[test]
fn a_keepout_that_is_wrong_is_refused_naming_the_field_and_what_the_board_has() {
    if !footprints_here() {
        return;
    }
    let (root, editor) = pours_project("kwrong");
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();
    let before = fs::read_to_string(layout_file(&root)).unwrap();
    let refuse = |name: &str, after: KeepoutPlacement| {
        // The antenna has the entry that the example's layout file gives it.
        let before = (name == "antenna").then_some(KeepoutPlacement {
            x: 18.0,
            y: 2.0,
            drawn: None,
        });
        editor
            .pcb_edit(&keepout_edit(&scene, name, before, Some(after)))
            .unwrap_err()
    };
    let physical_before = fs::read_to_string(physical_file(&root)).unwrap();
    let e = refuse("antenna", drawn(1.0, 1.0, 3.0, 3.0));
    assert_eq!(e.status, 400);
    assert!(
        e.message
            .contains("a keepout or cutout `antenna` that the editor does not draw"),
        "{}",
        e.message
    );
    let e = refuse("k", drawn(1.0, 1.0, 0.0, 3.0));
    assert!(
        e.message.contains("the keepout `k` has the size 0 by 3 mm"),
        "{}",
        e.message
    );
    let mut wrong = drawn(1.0, 1.0, 3.0, 3.0);
    wrong.drawn.as_mut().unwrap().layers = vec!["inner3".into()];
    let e = refuse("k", wrong);
    assert_eq!(e.status, 400);
    assert!(
        e.message.contains("\"inner3\"")
            && e.message
                .contains("\"top\", \"inner1\", \"inner2\", \"bottom\""),
        "{}",
        e.message
    );
    let mut nothing = drawn(1.0, 1.0, 3.0, 3.0);
    let d = nothing.drawn.as_mut().unwrap();
    (d.tracks, d.vias, d.copper, d.parts) = (false, false, false, false);
    let e = refuse("k", nothing);
    assert!(e.message.contains("forbids nothing"), "{}", e.message);
    // An entry the page thinks is there and is not.
    let e = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "ghost",
            Some(drawn(1.0, 1.0, 3.0, 3.0)),
            None,
        ))
        .unwrap_err();
    assert_eq!(e.status, 409);
    assert!(e.message.contains("`ghost`"), "{}", e.message);
    assert_eq!(
        fs::read_to_string(layout_file(&root)).unwrap(),
        before,
        "nothing was written"
    );
    assert_eq!(
        fs::read_to_string(physical_file(&root)).unwrap(),
        physical_before
    );
    // A name another member of the board has: the checker refuses it, and nothing is written.
    let e = refuse("hole1", drawn(1.0, 1.0, 3.0, 3.0));
    assert_eq!(e.status, 400, "{}", e.message);
    assert!(e.message.contains("nothing was written"), "{}", e.message);
    assert_eq!(
        fs::read_to_string(physical_file(&root)).unwrap(),
        physical_before
    );
}

#[test]
fn a_drawn_keepout_that_forbids_parts_is_a_problem_for_a_part_in_it() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = pours_project("kparts");
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();
    let scene = editor
        .pcb_edit(&keepout_edit(
            &scene,
            "box",
            None,
            Some(drawn(2.0, 20.0, 12.0, 8.0)),
        ))
        .unwrap()
        .scene;
    let c2 = part(&scene, "C2");
    let moved = editor
        .pcb_edit(&PcbEdit {
            board: POURS_BOARD.into(),
            stamp: scene.layout_stamp.clone(),
            changes: vec![PcbChange::Part {
                path: c2.path.clone(),
                before: None,
                after: Some(placement(8.0, 24.0)),
            }],
        })
        .unwrap()
        .scene;
    assert_eq!(part(&moved, "C2").placement, "hand");
    let (say, _) = listener();
    let report = editor.route(POURS_BOARD, &say).unwrap();
    assert!(
        report.placement_problems.iter().any(|p| p
            .contains("`stage.output_cap` (C2) overlaps the keepout `box`, which forbids parts")),
        "{:?}",
        report.placement_problems
    );
}

// ---- findings ----

/// Move R1 of the LED board onto D1, so that their courtyards overlap: D1 is kept where it is
/// with an entry first, since a part with no entry gives way to one (P4 4.2.1).
fn overlapped(editor: &Workspace) -> PcbScene {
    let scene = editor.pcb_scene(LED).unwrap();
    let on = part(&scene, "D1");
    let (x, y) = (on.x - scene.origin_x, on.y - scene.origin_y);
    let mut kept = placement(x, y);
    kept.rotation = on.rotation;
    kept.side = on.side;
    let mut edit = moves(&scene, "r1", None, Some(placement(x + 0.5, y)));
    edit.changes.insert(
        0,
        PcbChange::Part {
            path: "led".into(),
            before: None,
            after: Some(kept),
        },
    );
    editor.pcb_edit(&edit).unwrap().scene
}

#[test]
fn a_placement_problem_is_a_finding_with_the_box_it_is_about() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = project("findings");
    let clean = editor.pcb_findings(LED).unwrap();
    assert_eq!(clean.findings, [], "the placer's own placement is clean");
    assert!(!clean.routed);
    assert_eq!(clean.kicad, KicadState::NotRun);

    let scene = overlapped(&editor);
    let found = editor.pcb_findings(LED).unwrap();
    let overlap = found
        .findings
        .iter()
        .find(|f| f.rule == "overlap")
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(overlap.source, FindingSource::Placement);
    assert_eq!(overlap.severity, netsmith_editor::api::Severity::Error);
    assert!(
        overlap
            .message
            .contains("the courtyards of `led` (D1) and `r1` (R1) overlap")
            || overlap
                .message
                .contains("the courtyards of `r1` (R1) and `led` (D1) overlap"),
        "{}",
        overlap.message
    );
    let mut parts = overlap.parts.clone();
    parts.sort();
    assert_eq!(parts, ["D1", "R1"]);
    // The point is where the two meet: inside both courtyards.
    for refdes in ["D1", "R1"] {
        let c = part(&scene, refdes).courtyard;
        assert!(
            c.x <= overlap.x
                && overlap.x <= c.x + c.width
                && c.y <= overlap.y
                && overlap.y <= c.y + c.height,
            "({}, {}) is in the courtyard of {refdes}",
            overlap.x,
            overlap.y
        );
    }
    assert!(
        overlap.area.width >= 3.0 && overlap.area.height >= 3.0,
        "a box to zoom to"
    );
    // The same finding has the same id the next time.
    assert_eq!(
        editor.pcb_findings(LED).unwrap().findings[0].id,
        found.findings[0].id
    );

    // A part off the board is a finding of its own, at the part.
    let off = editor
        .pcb_edit(&moves(
            &scene,
            "power_in",
            None,
            Some(placement(300.0, 5.0)),
        ))
        .unwrap()
        .scene;
    let found = editor.pcb_findings(LED).unwrap();
    let outside = found
        .findings
        .iter()
        .find(|f| f.rule == "outside_outline")
        .unwrap();
    assert_eq!(outside.parts, ["J1"]);
    let c = part(&off, "J1").courtyard;
    assert!((outside.x - (c.x + c.width / 2.0)).abs() < 1.0);

    // Put them back: nothing left.
    editor
        .pcb_edit(&moves(&off, "power_in", Some(placement(300.0, 5.0)), None))
        .unwrap();
    let back = editor.pcb_scene(LED).unwrap();
    editor
        .pcb_edit(&moves(
            &back,
            "r1",
            Some(placement(
                back.parts
                    .iter()
                    .find(|p| p.refdes == "D1")
                    .map(|d| d.x - back.origin_x + 0.5)
                    .unwrap(),
                part(&back, "D1").y - back.origin_y,
            )),
            None,
        ))
        .unwrap();
    assert_eq!(editor.pcb_findings(LED).unwrap().findings, []);
}

#[test]
fn what_the_router_left_is_a_finding_between_its_pads_once_the_board_is_routed() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = project("unrouted");
    let (say, _) = listener();
    editor.route(LED, &say).unwrap();
    let found = editor.pcb_findings(LED).unwrap();
    assert!(found.routed);
    assert_eq!(
        found
            .findings
            .iter()
            .filter(|f| f.source == FindingSource::Unrouted)
            .count(),
        0,
        "a routed board has nothing left"
    );
}

#[test]
fn kicads_check_is_run_on_demand_and_its_findings_have_places() {
    if !footprints_here() {
        return;
    }
    let (_root, editor) = project("kicad");
    let scene = overlapped(&editor);
    let (say, heard) = listener();
    let found = editor.pcb_drc(LED, &say).unwrap();
    if found.kicad == KicadState::Unavailable {
        eprintln!("skipped: {}", found.kicad_note);
        assert!(
            found
                .kicad_note
                .starts_with("KiCad not found: set KICAD_CLI or install KiCad")
                || found.kicad_note.starts_with("KiCad is switched off:"),
            "{}",
            found.kicad_note
        );
        return;
    }
    assert_eq!(found.kicad, KicadState::Ran, "{}", found.kicad_note);
    assert!(
        heard
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("KiCad's design rules check"))
    );
    let kicad: Vec<_> = found
        .findings
        .iter()
        .filter(|f| f.source == FindingSource::Kicad)
        .collect();
    eprintln!("{kicad:#?}");
    assert!(!kicad.is_empty(), "KiCad sees the overlap: {found:?}");
    let d1 = part(&scene, "D1").courtyard;
    assert!(
        kicad.iter().any(|f| f.parts.contains(&"D1".to_string())
            && f.parts.contains(&"R1".to_string())
            && (f.x - (d1.x + d1.width / 2.0)).abs() < 5.0),
        "a KiCad finding names both parts, near them: {kicad:?}"
    );
    // The result is kept for the next reading, and an edit forgets it.
    assert_eq!(editor.pcb_findings(LED).unwrap().kicad, KicadState::Ran);
    // D1 has the entry `overlapped` gave it.
    let led = part(&scene, "D1");
    let mut was = placement(led.x - scene.origin_x, led.y - scene.origin_y);
    was.rotation = led.rotation;
    was.side = led.side;
    let moved = editor
        .pcb_edit(&moves(&scene, "led", Some(was), Some(placement(1.0, 1.0))))
        .unwrap()
        .scene;
    assert_eq!(moved.parts.len(), 3);
    let after = editor.pcb_findings(LED).unwrap();
    assert_eq!(after.kicad, KicadState::NotRun);
    assert!(
        after
            .findings
            .iter()
            .all(|f| f.source != FindingSource::Kicad)
    );
}

const PANEL: &str = include_str!("../../../examples/led_panel.nsm");
const PANEL_PHYSICAL: &str = include_str!("../../../examples/led_panel.physical.nsm");

#[test]
fn a_panel_is_listed_and_drawn_from_its_boards_placed_size() {
    let root = TempDir::new("editor-test-panel");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/panel.nsm\"]\n",
    )
    .unwrap();
    fs::write(root.join("src/panel.nsm"), PANEL).unwrap();
    fs::write(root.join("src/panel.physical.nsm"), PANEL_PHYSICAL).unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap()).unwrap();
    let analysis = editor.analysis();
    assert_eq!(analysis.errors, 0, "{:?}", analysis.problems);
    assert_eq!(analysis.panels.len(), 1);
    let p = &analysis.panels[0];
    assert_eq!(
        (p.name.as_str(), p.board.as_str(), p.columns, p.rows),
        ("LedPanel", "LedTile", 3, 2)
    );
    // The tree lists the definition with its kind.
    let tree = editor.project();
    let kinds: Vec<_> = tree.files[0]
        .defs
        .iter()
        .map(|d| (d.kind.as_str(), d.name.as_str()))
        .collect();
    assert!(kinds.contains(&("panel", "LedPanel")), "{kinds:?}");

    let view = editor.panel("LedPanel").unwrap();
    assert_eq!((view.width, view.height), (130.0, 70.0));
    assert_eq!((view.cell_width, view.cell_height), (40.0, 30.0));
    // Only advice: copper is as near the edge as JLCPCB allows and less than it recommends.
    assert!(
        view.findings.iter().all(|f| !f.error),
        "{:?}",
        view.findings
    );
    assert!(view.svg.contains("LedTile 6") && view.svg.contains("stroke-dasharray"));
    assert_eq!(editor.panel("Nope").unwrap_err().status, 404);

    // A panel the board house would refuse says so in the preview too.
    fs::write(
        root.join("src/panel.nsm"),
        PANEL.replace(".rows &= 2", ".rows &= 1"),
    )
    .unwrap();
    let view = editor.panel("LedPanel").unwrap();
    assert!(
        view.findings.iter().any(|f| f.error
            && f.message
                .contains("the panel is 40 mm high and a V-cut panel is at least 70 mm each way")),
        "{:?}",
        view.findings
    );
}

/// A project of the LED example, with a physical file that pins `r1` inside a keepout that
/// forbids parts.
fn pinned_in_keepout_project(name: &str) -> (TempDir, Workspace) {
    let (root, _) = project(name);
    fs::write(
        root.join("src/main.nsm"),
        include_str!("../../../examples/led.nsm"),
    )
    .unwrap();
    fs::write(
        root.join("src/main.physical.nsm"),
        "import std::pcb::{Keepout, Outline}

physical for LedExample {
    case {
        .outline: Outline {
            .width &= 40mm
            .height &= 30mm
        }
    }
    .r1.place.x &= 20mm
    .r1.place.y &= 10mm
    .blocked: Keepout {
        .x &= 15mm
        .y &= 5mm
        .width &= 10mm
        .height &= 10mm
    }
}
",
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

/// A project of the LED example, with a physical file that pins `r1`, 9 mm tall, under a lid
/// that allows 3 mm on the top face, and `r2`, with no stated height, under it too.
fn under_a_lid_project(name: &str) -> (TempDir, Workspace) {
    let (root, _) = project(name);
    fs::write(
        root.join("src/main.nsm"),
        include_str!("../../../examples/led.nsm"),
    )
    .unwrap();
    fs::write(
        root.join("src/main.physical.nsm"),
        "import std::pcb::{Keepout, Outline}

physical for LedExample {
    case {
        .outline: Outline {
            .width &= 40mm
            .height &= 30mm
        }
    }
    .r1.place.x &= 10mm
    .r1.place.y &= 10mm
    .r1.height &= 9mm
    .lid: Keepout {
        .x &= 0mm
        .y &= 0mm
        .width &= 25mm
        .height &= 30mm
        .layers &= \"top\"
        .max_height &= 3mm
    }
}
",
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    (root, editor)
}

#[test]
fn the_scene_and_the_findings_carry_the_heights_and_the_limit_for_the_page() {
    // ADR 0045 section 11, the editor (issue 28): the page needs a part's body and stated
    // height and a keepout's limit for the hover and the drag limit, and the keepout a finding
    // is about to light it when the finding is picked.
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let (_root, editor) = under_a_lid_project("under-a-lid");
    let scene = editor.pcb_scene("LedExample").unwrap();
    let r1 = part(&scene, "R1");
    assert_eq!(r1.height, Some(9.0));
    let (body, court) = (r1.body, r1.courtyard);
    assert!(
        body.width > 0.0
            && body.x >= court.x - 1e-6
            && body.x + body.width <= court.x + court.width + 1e-6,
        "the body {body:?} is inside the courtyard {court:?} or is it"
    );
    let lid = scene.keepouts.iter().find(|k| k.name == "lid").unwrap();
    assert_eq!(lid.max_height, Some(3.0));
    assert_eq!(lid.layers, ["top"]);
    assert!(!lid.parts && !lid.tracks);
    let found = editor.pcb_findings("LedExample").unwrap();
    // The pin header J1 is 8.9 mm tall by its catalog row (ADR 0094), so it is too tall under
    // the lid as well; R1 is the part this test states a height for.
    let tall = found
        .findings
        .iter()
        .find(|f| f.rule == "too_tall" && f.parts == ["R1"])
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(tall.keepout.as_deref(), Some("lid"));
    assert!(
        found
            .findings
            .iter()
            .any(|f| f.rule == "too_tall" && f.parts == ["J1"]),
        "{found:?}"
    );
    assert!(
        tall.message.contains("the keepout `lid` allows 3.00 mm"),
        "{}",
        tall.message
    );
    let unchecked: Vec<_> = found
        .findings
        .iter()
        .filter(|f| f.rule == "height_unchecked")
        .collect();
    assert!(
        unchecked
            .iter()
            .all(|f| f.keepout.as_deref() == Some("lid")),
        "{unchecked:?}"
    );
}

#[test]
fn lines_that_cannot_hold_are_a_constraint_finding_before_any_placing() {
    // The editor shows the proof of ADR 0045 section 14 while editing: no board is placed,
    // and the finding names the lines.
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let (_root, editor) = pinned_in_keepout_project("precheck-findings");
    let found = editor.pcb_findings("LedExample").unwrap();
    assert_eq!(found.findings.len(), 1, "{found:?}");
    let f = &found.findings[0];
    assert_eq!(f.rule, "constraint");
    assert_eq!(f.severity, Severity::Error);
    assert_eq!(f.source, FindingSource::Placement);
    assert!(f.id.starts_with("constraint:precheck:"), "{}", f.id);
    for want in [
        "these lines cannot both hold: src/main.physical.nsm:10 `.r1.place.x &= 20mm`",
        "the keepout `blocked`",
        "which forbids parts",
    ] {
        assert!(f.message.contains(want), "{want:?} is not in {}", f.message);
    }
    assert!(!found.routed);
}

#[test]
fn a_lock_that_breaks_a_requirement_shows_the_layout_with_its_findings_and_not_a_422() {
    // A part dragged out of the window its requirements give it is locked there by the layout
    // file: the placer refuses that lock, and the view shows the board with the part where the
    // file locks it and the refusal and the requirement it breaks as errors (issue #779).
    let (root, _) = project("refused-lock");
    fs::write(
        root.join("src/main.nsm"),
        include_str!("../../../examples/led.nsm"),
    )
    .unwrap();
    fs::write(
        root.join("src/main.physical.nsm"),
        "import std::pcb::Outline

physical for LedExample {
    case {
        .outline: Outline {
            .width &= 40mm
            .height &= 30mm
        }
    }
    .r1.place.x &= 20mm
    .r1.place.y &= 10mm
}
",
    )
    .unwrap();
    fs::write(
        layout_file(&root),
        "version = 1\n\n[LedExample.parts.r1]\nat = [5.0, 5.0]\nlock = true\n",
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    let found = editor
        .pcb_findings("LedExample")
        .unwrap_or_else(|e| panic!("{e:?}"));
    let refused = found
        .findings
        .iter()
        .find(|f| f.rule == "placement_refused")
        .unwrap_or_else(|| panic!("{found:?}"));
    assert_eq!(refused.severity, Severity::Error);
    assert!(
        refused
            .message
            .contains("is locked in the layout file at (5, 5) mm, and that breaks a requirement"),
        "{}",
        refused.message
    );
    // The requirement the lock breaks, measured where the part stands.
    assert!(
        found
            .findings
            .iter()
            .any(|f| f.rule == "constraint" && f.parts == ["R1"]),
        "{found:?}"
    );
    let scene = editor
        .pcb_scene("LedExample")
        .unwrap_or_else(|e| panic!("{e:?}"));
    let r1 = scene.parts.iter().find(|p| p.refdes == "R1").unwrap();
    assert!(
        (r1.x - scene.origin_x - 5.0).abs() < 1e-6 && (r1.y - scene.origin_y - 5.0).abs() < 1e-6,
        "{} {}",
        r1.x - scene.origin_x,
        r1.y - scene.origin_y
    );
}

/// The files of a `pcb_kicad` zip: `(name, text)`, in the order the zip has them.
fn unzipped(bytes: &[u8]) -> Vec<(String, String)> {
    use std::io::Read as _;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut text = String::new();
            if !file.is_dir() {
                file.read_to_string(&mut text).unwrap();
            }
            (file.name().to_string(), text)
        })
        .collect()
}

#[test]
fn the_placed_board_is_a_kicad_download_also_while_the_placement_has_findings() {
    // Issue #1001: the board the view shows, unrouted, as the files `layout export` writes,
    // with the findings of its placement, where `fab` would stop.
    let (root, _) = project("kicad-download-refused");
    fs::write(
        root.join("src/main.nsm"),
        include_str!("../../../examples/led.nsm"),
    )
    .unwrap();
    fs::write(
        root.join("src/main.physical.nsm"),
        "import std::pcb::Outline

physical for LedExample {
    case {
        .outline: Outline {
            .width &= 40mm
            .height &= 30mm
        }
    }
    .r1.place.x &= 20mm
    .r1.place.y &= 10mm
}
",
    )
    .unwrap();
    fs::write(
        layout_file(&root),
        "version = 1\n\n[LedExample.parts.r1]\nat = [5.0, 5.0]\nlock = true\n",
    )
    .unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    let download = editor
        .pcb_kicad("LedExample")
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(download.name, "LedExample.placed-kicad.zip");
    assert_eq!(download.content_type, "application/zip");
    let files = unzipped(&download.bytes);
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "LedExample.placed/",
            "LedExample.placed/LedExample.placed.kicad_pcb",
            "LedExample.placed/LedExample.placed.kicad_pro",
            "LedExample.placed/LedExample.placed.findings.txt",
        ]
    );
    let pcb = &files[1].1;
    assert!(pcb.contains("(comment 1 \"NOT FOR FABRICATION"), "{pcb}");
    assert!(!pcb.contains("(segment") && !pcb.contains("(via"), "copper on a placed board");
    let findings = &files[3].1;
    assert!(
        findings.contains("refused: ") && findings.contains("is locked in the layout file at (5, 5) mm"),
        "{findings}"
    );
    // The part is where the layout file locks it, as the view draws it.
    let at = netsmith_fabricate::layout_kicad::footprints(pcb).unwrap();
    assert!(at.iter().any(|f| f.path.as_deref() == Some("r1")), "{at:?}");
}

#[test]
fn the_kicad_download_of_a_board_with_no_findings_says_so_and_of_no_board_is_not_found() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let (_root, editor) = project("kicad-download");
    let board = editor.analysis().boards[0].name.clone();
    let download = editor
        .pcb_kicad(&board)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let files = unzipped(&download.bytes);
    assert!(
        files[3].1.contains(".placed.kicad_pcb (0):"),
        "{}",
        files[3].1
    );
    assert!(files[2].0.ends_with(".kicad_pro"), "{:?}", files[2].0);
    assert_eq!(editor.pcb_kicad("Nothing").unwrap_err().status, 404);
}

// ---- the physical file (ADR 0048) --------------------------------------------------------

#[test]
fn the_tree_lists_a_physical_file_and_a_mistake_in_it_is_a_problem_at_its_line() {
    use netsmith_editor::api::FileRole;
    let (root, editor) = pours_project("physical-tree");
    let tree = editor.project();
    let physical: Vec<_> = tree
        .files
        .iter()
        .filter(|f| f.role == FileRole::Physical)
        .map(|f| f.path.as_str())
        .collect();
    assert_eq!(physical, ["src/main.physical.nsm"]);
    // It reads like a source file, and its board builds with it.
    let content = editor.read_file("src/main.physical.nsm").unwrap();
    assert!(content.text.contains("physical for OutlineAndPours"));
    assert_eq!(
        editor.analysis().errors,
        0,
        "{:?}",
        editor.analysis().problems
    );

    // An unsaved change to it is checked with the board, and the problem is at its line.
    let text = content.text.replace(
        ".corner_radius &= 3mm",
        ".corner_radius &= 3mm\n            .nope &= 1mm\n       ",
    );
    assert_ne!(text, content.text);
    let checked = editor.check("src/main.physical.nsm", &text).unwrap();
    assert_eq!(checked.errors, 1, "{:?}", checked.problems);
    let at = checked.problems[0].at.as_ref().unwrap();
    assert_eq!(at.file, "src/main.physical.nsm");
    assert_eq!(at.line, line_of(&text, ".nope"));
    assert!(checked.problems[0].message.contains("nope"));
    // Nothing was written.
    assert_eq!(
        fs::read_to_string(root.join("src/main.physical.nsm")).unwrap(),
        content.text
    );
}

#[test]
fn the_pcb_view_draws_the_outline_and_the_keepout_the_physical_file_states() {
    if netsmith_kicad::skip_without_kicad_libraries() {
        return;
    }
    let (root, _) = pours_project("physical-scene");
    // The example as it is: the physical file states the antenna's place, the layout file none.
    fs::write(
        root.join("src/main.physical.nsm"),
        include_str!("../../../examples/outline_and_pours.physical.nsm"),
    )
    .unwrap();
    fs::write(root.join("src/main.pcb.toml"), "version = 1\n").unwrap();
    let editor = Workspace::open(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"));
    let scene = editor.pcb_scene(POURS_BOARD).unwrap();
    let antenna = scene
        .keepouts
        .iter()
        .find(|k| k.name == "antenna")
        .expect("the antenna keepout");
    // Sized and placed by the physical file in the shape the editor writes (issue #809), so the
    // editor moves, resizes and deletes it there.
    assert_eq!(antenna.origin, KeepoutOrigin::Drawn);
    let area = antenna.area.unwrap();
    assert_eq!(
        (area.x - scene.origin_x, area.y - scene.origin_y),
        (18.0, 2.0)
    );
    assert_eq!((antenna.width, antenna.height), (14.0, 5.0));
}
