//! Go to definition, the hover card and the outline on the reset road (switch plan E), over
//! the port of `two_boards` in a project with a module of its own, and its compare.

use std::{fs, path::Path};

use netsmith_editor::{Backend, api::FileRole};
use netsmith_fabricate::project::Target;
use netsmith_pipeline::Language;
use netsmith_testkit::TempDir;
use netsmith_workspace::Workspace;

const TWO_BOARDS: &str =
    include_str!("../../netsmith-realize/tests/fixtures/ports/two_boards.nsm");
const MODULE: &str = "//! A module of the project.\n\nimport std::sources::Rail\n\n/// A rail with a name of its own.\ninterface Supply {\n    .rail: Rail\n}\n";

/// `two_boards`' port as the project's one top-level file, importing a module beside it, read
/// on the reset road.
fn project(name: &str) -> (TempDir, Workspace, String) {
    let root = TempDir::new(&format!("reset-source-{name}"));
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("netsmith.toml"),
        "[project]\nname = \"demo\"\ntop_level = [\"src/main.nsm\"]\n",
    )
    .unwrap();
    let main = TWO_BOARDS.replace(
        "import std::sources::Rail\n",
        "import std::sources::Rail\nimport src::power::Supply\n",
    );
    let main = main.replace(
        "system TwoBoards {\n",
        "system TwoBoards {\n    .spare: Supply\n",
    );
    fs::write(root.join("src/main.nsm"), &main).unwrap();
    fs::write(root.join("src/power.nsm"), MODULE).unwrap();
    let editor = Workspace::open_deferred(Target::resolve_from(&root, None).unwrap())
        .unwrap_or_else(|e| panic!("{e}"))
        .with_language(Language::Reset(Box::default()));
    (root, editor, main)
}

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line has {needle}")) as u32
        + 1
}

fn std_text(file: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std-next").join(file))
        .unwrap()
}

#[test]
fn go_to_definition_follows_imports_types_members_and_variants_of_the_new_language() {
    let (_root, editor, main) = project("definition");
    let at = |needle: &str, nth: usize| {
        main.match_indices(needle)
            .nth(nth)
            .unwrap_or_else(|| panic!("no {needle} {nth}"))
            .0
    };
    let find = |offset: usize| editor.definition("src/main.nsm", &main, offset).unwrap();

    // A type of a declaration, defined in the new std, which the tree lists by that name.
    let resistor = find(at(".r1: Resistor", 0) + 7).expect("a definition");
    assert_eq!(resistor.at.file, "std/parts/passive.nsm");
    assert_eq!(
        resistor.at.line,
        line_of(&std_text("parts/passive.nsm"), "generic Resistor {")
    );
    let tree = editor.project();
    assert!(
        tree.files
            .iter()
            .any(|f| f.path == "std/parts/passive.nsm" && f.role == FileRole::Std),
        "the new std is in the tree"
    );

    // The same name in its import, and the module of an import.
    let imported = find(at("Resistor}", 0) + 1).unwrap();
    assert_eq!(imported.at, resistor.at);
    let module = find(at("passive", 0) + 1).unwrap();
    assert_eq!((module.at.file.as_str(), module.at.line), ("std/parts/passive.nsm", 1));
    assert!(module.doc.unwrap().starts_with("Two-terminal parts"));

    // A module of the project, through its import.
    let supply = find(at("Supply", 1) + 1).unwrap();
    assert_eq!(
        (supply.at.file.as_str(), supply.at.line),
        ("src/power.nsm", line_of(MODULE, "interface Supply"))
    );

    // A type of this file.
    let ldo = find(at("LdoStage", 1) + 1).unwrap();
    assert_eq!(
        (ldo.at.file.as_str(), ldo.at.line),
        ("src/main.nsm", line_of(&main, "module LdoStage"))
    );

    // A member of the board, a member of that member's type, and one inside a declaration's
    // block, which is a block of the declared type.
    let stage = find(at(".stage.vout", 0) + 2).unwrap();
    assert_eq!(stage.at.line, line_of(&main, ".stage: LdoStage {"));
    let vout = find(at(".stage.vout", 0) + 8).unwrap();
    assert_eq!(
        (vout.at.file.as_str(), vout.at.line),
        ("src/main.nsm", line_of(&main, ".vout: Rail"))
    );
    let in_block = find(at(".vout.voltage &= 3.3V", 0) + 2).unwrap();
    assert_eq!(in_block.at, vout.at);
    let voltage = find(at(".vout.voltage &= 3.3V", 0) + 7).unwrap();
    assert_eq!(voltage.at.file, "std/sources.nsm");
    assert_eq!(
        voltage.at.line,
        line_of(&std_text("sources.nsm"), ".voltage: Voltage")
    );

    // A member of a part of std reached through two members: `.regulator.vin` of the module.
    let regulator_vin = find(at(".regulator.vin", 0) + 12).unwrap();
    assert_eq!(regulator_vin.at.file, "std/parts/regulator.nsm");

    // A declaration's own name is the member.
    let own = find(at(".vin: Rail", 0) + 2).unwrap();
    assert_eq!(own.at.line, line_of(&main, ".vin: Rail"));

    // Nothing on a number, a comment or a keyword.
    assert_eq!(find(at("1.6mm", 0) + 1), None);
    assert_eq!(find(at("Turns the 5 V", 0) + 3), None);
    assert_eq!(find(at("board LedBoard", 0) + 1), None);
}

#[test]
fn the_hover_card_of_the_new_language_has_a_signature_and_the_doc_comment() {
    let (_root, editor, main) = project("hover");
    let find = |needle: &str, nth: usize, plus: usize| {
        let offset = main.match_indices(needle).nth(nth).unwrap().0 + plus;
        editor
            .definition("src/main.nsm", &main, offset)
            .unwrap()
            .unwrap_or_else(|| panic!("nothing at {needle}"))
    };
    let ldo = find("LdoStage", 1, 1);
    assert_eq!(
        ldo.signature.as_deref(),
        Some("module LdoStage { .vin: Rail .vout: Rail ... }")
    );
    assert_eq!(
        ldo.doc.as_deref(),
        Some("A linear regulator with a capacitor on its input and on its output.")
    );
    // A board: its process (a generic that interfaces provide) and its rails.
    let board = find("PowerBoard", 1, 1);
    let signature = board.signature.unwrap();
    assert!(
        signature.starts_with("board PowerBoard { .process: TwoLayer .input: Rail")
            && signature.ends_with(" ... }"),
        "{signature}"
    );
    // The definition's own name gives its card too.
    assert_eq!(find("module LdoStage", 0, 8).signature, ldo.signature);
    // An interface of std lists its own members, and its whole doc comment, a line to a line.
    let rail = find("Rail", 0, 1);
    let signature = rail.signature.unwrap();
    assert!(
        signature.starts_with("interface Rail { .pos: Pin .neg: Pin .voltage: Voltage"),
        "{signature}"
    );
    let doc = rail.doc.unwrap();
    assert!(doc.contains("nothing\non the board drives"), "{doc}");
    // A member is its declaration, with its own doc comment.
    let vout = find(".stage.vout", 0, 8);
    assert_eq!(vout.signature.as_deref(), Some(".vout: Rail"));
    assert_eq!(vout.doc, None);
    let input = find(".input ~ .stage.vin", 0, 2);
    assert_eq!(input.signature.as_deref(), Some(".input: Rail"));
    assert_eq!(
        input.doc.as_deref(),
        Some("The input rail is supplied from outside the system.")
    );
}

#[test]
fn the_outline_of_the_new_language_has_each_definition_its_lines_and_its_declarations() {
    let (_root, editor, main) = project("outline");
    let tree = editor.project();
    let file = tree
        .files
        .iter()
        .find(|f| f.path == "src/main.nsm")
        .unwrap();
    assert_eq!(
        file.defs
            .iter()
            .map(|d| (d.kind.as_str(), d.name.as_str()))
            .collect::<Vec<_>>(),
        [
            ("module", "LdoStage"),
            ("board", "PowerBoard"),
            ("board", "LedBoard"),
            ("system", "TwoBoards")
        ]
    );
    let ldo = &file.defs[0];
    assert_eq!(ldo.line, line_of(&main, "module LdoStage"));
    assert_eq!(ldo.end_line, Some(line_of(&main, "board PowerBoard") - 3));
    let children: Vec<(&str, &str, Option<&str>)> = ldo
        .children
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| (c.name.as_str(), c.type_name.as_str(), c.kind.as_deref()))
        .collect();
    // The kind of each type is the checker's: `Rail` and `LdoIc` are std's.
    assert_eq!(
        children,
        [
            ("vin", "Rail", Some("interface")),
            ("vout", "Rail", Some("interface")),
            ("regulator", "LdoIc", Some("generic")),
            ("input_cap", "Capacitor", Some("generic")),
            ("output_cap", "Capacitor", Some("generic")),
        ]
    );
    // A declaration with a block ends on its closing line; only the body's own declarations
    // are children.
    let board = &file.defs[1];
    let process = &board.children.as_ref().unwrap()[0];
    assert_eq!(
        (process.name.as_str(), process.line, process.end_line),
        (
            "process",
            line_of(&main, ".process: TwoLayer"),
            line_of(&main, ".process: TwoLayer")
        )
    );
    assert!(
        board
            .children
            .as_ref()
            .unwrap()
            .iter()
            .all(|c| c.name != "thickness")
    );
    // The system's members are boards, and the module of the project an interface.
    let system = &file.defs[3];
    let kinds: Vec<(&str, Option<&str>)> = system
        .children
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| (c.name.as_str(), c.kind.as_deref()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("spare", Some("interface")),
            ("power", Some("board")),
            ("led", Some("board"))
        ]
    );
    // The module and the new std have their outlines too.
    let power = tree
        .files
        .iter()
        .find(|f| f.path == "src/power.nsm")
        .unwrap();
    assert_eq!(power.defs[0].name, "Supply");
    let sources = tree
        .files
        .iter()
        .find(|f| f.path == "std/sources.nsm")
        .unwrap();
    assert!(sources.defs.iter().any(|d| d.name == "Rail" && d.kind == "interface"));
}

#[test]
fn a_file_that_does_not_check_still_finds_what_resolves_and_keeps_its_outline() {
    let (_root, editor, main) = project("broken");
    // An unknown type in the editor's unsaved text: the rest of the file still resolves.
    let broken = main.replace(".r1: Resistor\n", ".r1: Resistr\n");
    let at = broken.find(".stage.vout").unwrap() + 8;
    let vout = editor
        .definition("src/main.nsm", &broken, at)
        .unwrap()
        .expect("a member of a type that checks");
    assert_eq!(vout.at.line, line_of(&broken, ".vout: Rail"));
    let unknown = broken.find("Resistr\n").unwrap() + 2;
    assert_eq!(
        editor.definition("src/main.nsm", &broken, unknown).unwrap(),
        None
    );
}

#[test]
fn in_a_file_of_the_new_std_a_variant_its_enum_and_a_bound_name_go_where_they_are_declared() {
    let (_root, editor, _main) = project("std");
    let env = std_text("env.nsm");
    let find = |file: &str, text: &str, needle: &str, plus: usize| {
        let offset = text.find(needle).unwrap_or_else(|| panic!("no {needle}")) + plus;
        editor
            .definition(file, text, offset)
            .unwrap()
            .unwrap_or_else(|| panic!("nothing at {needle}"))
    };
    // `.qualification ?= Qualification::None`: the enum, and its variant.
    let kind = find("std/env.nsm", &env, "Qualification::None", 2);
    assert_eq!(
        (kind.at.file.as_str(), kind.at.line),
        ("std/env.nsm", line_of(&env, "enum Qualification {"))
    );
    assert!(
        kind.signature.as_deref().unwrap().starts_with("enum Qualification { None"),
        "{:?}",
        kind.signature
    );
    let variant = find("std/env.nsm", &env, "Qualification::None", 16);
    assert_eq!(variant.signature.as_deref(), Some("Qualification::None"));
    assert_eq!(variant.at.line, kind.at.line + 2);

    // `for e in ends(.bus) { ... e.levels.vih ... }`: the bound name, and a member of its type.
    let bus = std_text("bus.nsm");
    let use_of = bus.find("e.levels.vih").unwrap();
    let bound = editor.definition("std/bus.nsm", &bus, use_of).unwrap().unwrap();
    let binder = bus[..use_of].rfind("for e in").unwrap() + 4;
    assert_eq!(bound.at.line, bus[..binder].matches('\n').count() as u32 + 1);
    let levels = editor
        .definition("std/bus.nsm", &bus, use_of + 3)
        .unwrap()
        .expect("a member of the bound name's type");
    assert_eq!(levels.at.file, "std/bus.nsm");
    assert!(
        levels.signature.as_deref().unwrap().starts_with(".levels: "),
        "{:?}",
        levels.signature
    );
}

#[test]
fn the_format_command_lays_out_the_new_language_and_names_where_a_text_does_not_parse() {
    let (_root, editor, main) = project("format");
    let messy = main.replace("    .vin: Rail\n", "    .vin:    Rail\n");
    assert_eq!(
        editor.format(&messy).unwrap(),
        netsmith_syntax::format(&main).unwrap()
    );
    let broken = format!("{main}\nmodule Broken {{\n    .x: \n");
    let error = editor.format(&broken).unwrap_err();
    assert_eq!(error.status, 422);
    assert_eq!(error.detail.unwrap().code, "does_not_parse");
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[test]
fn a_compare_on_the_reset_road_lists_a_module_that_moved_and_the_ports() {
    let (root, _editor, main) = project("compare");
    let setup = [
        vec!["init", "-q"],
        vec!["symbolic-ref", "HEAD", "refs/heads/main"],
        vec!["config", "user.name", "Test Author"],
        vec!["config", "user.email", "test@example.com"],
        vec!["config", "commit.gpgsign", "false"],
        vec!["add", "-A"],
        vec!["commit", "-q", "-m", "first"],
    ];
    if setup.iter().any(|args| git(&root, args).is_none()) {
        eprintln!("skipped: git is not on the PATH");
        return;
    }
    fs::write(root.join("src/main.nsm"), main.replace(".stage", ".ldo")).unwrap();
    let editor = Workspace::open_deferred(Target::resolve_from(&root, None).unwrap())
        .unwrap()
        .with_language(Language::Reset(Box::default()));
    let silent: netsmith_editor::Observer = std::sync::Arc::new(|_| {});
    let compared = editor
        .compare(
            "HEAD",
            None,
            &silent,
            &netsmith_editor::Cancel::new(),
        )
        .unwrap();
    let power = compared
        .boards
        .iter()
        .find(|b| b.name == "TwoBoards/power")
        .unwrap_or_else(|| {
            panic!(
                "{:?}",
                compared.boards.iter().map(|b| &b.name).collect::<Vec<_>>()
            )
        });
    let paths = |list: &[netsmith_editor::api::CompareInstance]| {
        list.iter().map(|m| m.path.clone()).collect::<Vec<_>>()
    };
    assert_eq!(paths(&power.modules.added), ["ldo"]);
    assert_eq!(paths(&power.modules.removed), ["stage"]);
    // The ports of the module moved with it; the board's own did not.
    assert!(paths(&power.interfaces.added).contains(&"ldo.vin".to_string()));
    assert!(!paths(&power.interfaces.removed).contains(&"input".to_string()));
}

#[test]
fn a_mistake_in_a_module_is_the_new_checkers_problem_once_and_the_old_checker_says_nothing() {
    let (root, _editor, _main) = project("module-problem");
    fs::write(
        root.join("src/power.nsm"),
        MODULE.replace(".rail: Rail", ".rail: Rial"),
    )
    .unwrap();
    let editor = Workspace::open_deferred(Target::resolve_from(&root, None).unwrap())
        .unwrap()
        .with_language(Language::Reset(Box::default()));
    let analysis = editor.analysis();
    let in_module: Vec<&str> = analysis
        .problems
        .iter()
        .filter(|p| p.at.as_ref().is_some_and(|at| at.file == "src/power.nsm"))
        .map(|p| p.message.as_str())
        .collect();
    assert_eq!(in_module.len(), 1, "{:#?}", analysis.problems);
    assert!(in_module[0].contains("Rial"), "{in_module:?}");
}
