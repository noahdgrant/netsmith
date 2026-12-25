//! `netsmith project init`, the `netsmith.toml` manifest, and projects of several files.

use crate::common;

use netsmith_testkit::{TempDir, TempFile};
use std::fs;
use std::path::Path;
use std::process::Command;

use netsmith_pipeline::build_with;
use netsmith_workspace::Workspace;
use netsmith_fabricate::project::{Manifest, Project, Target};
use netsmith_editor::Backend;
use netsmith_solve::Catalogs;

const LED: &str = include_str!("../../../examples/led.nsm");

/// An empty directory of its own.
fn dir(name: &str) -> TempDir {
    TempDir::new(&format!("project-test-{name}"))
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

// ---- init ----------------------------------------------------------------------------

// ---- finding the project --------------------------------------------------------------

// ---- several files ----------------------------------------------------------------------

fn build_project(root: &Path) -> Result<Vec<netsmith_pipeline::Built>, String> {
    let target = Target::resolve_from(root, None)?;
    let mut all = Vec::new();
    for f in &target.files {
        let text = fs::read_to_string(&f.path).unwrap();
        all.extend(build_with(
            &f.name,
            &text,
            &target.loader()?,
            &Catalogs::jlcpcb(),
            &netsmith_pipeline::Libraries::sample(),
        )?);
    }
    Ok(all)
}

// ---- the program ------------------------------------------------------------------------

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

/// `project init` writes the starter board in the new language, which `board build` builds
/// (`--reset` on `init` is hidden and does nothing).
#[test]
fn init_in_the_reset_language_then_build_on_the_reset_road() {
    let root = TempFile::new("project-test-program-reset", "blink");
    fs::create_dir_all(&root).unwrap();
    let init = netsmith(&root, &["project", "init", "--reset"]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let main = fs::read_to_string(root.join("src/main.nsm")).unwrap();
    assert!(
        main.contains("board Blink {") && main.contains(".r1: Resistor\n"),
        "{main}"
    );
    let build = netsmith(&root, &["board", "build"]);
    assert!(
        build.status.success(),
        "{}{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
}

#[test]
fn init_then_build_from_a_subdirectory_through_the_program() {
    let root = TempFile::new("project-test-program", "blink");
    fs::create_dir_all(&root).unwrap();

    let init = netsmith(&root, &["project", "init"]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let said = String::from_utf8_lossy(&init.stdout);
    assert!(
        said.contains("created netsmith.toml") && said.contains("netsmith board build"),
        "{said}"
    );

    let again = netsmith(&root, &["project", "init"]);
    assert!(!again.status.success());
    let e = String::from_utf8_lossy(&again.stderr);
    assert!(
        e.contains("not overwriting") && e.contains("netsmith.toml"),
        "{e}"
    );

    let build = netsmith(&root.join("src"), &["board", "build"]);
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(
        root.join("out/Blink/Blink.kicad_sch").is_file(),
        "written under the project root, not the current directory"
    );
    assert!(!root.join("src/out").exists());

    // An explicit file still goes where it always did.
    let named = netsmith(&root, &["board", "build", "src/main.nsm", "--out", "elsewhere"]);
    assert!(named.status.success());
    assert!(root.join("elsewhere/Blink/Blink.kicad_sch").is_file());

    // With no project and no file there is a message, not a crash.
    let lost = netsmith(&dir("lost"), &["board", "build"]);
    assert_eq!(lost.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&lost.stderr).contains("netsmith project init"));
}

#[test]
fn init_refresh_through_the_program_writes_what_is_missing_and_needs_a_project() {
    let root = TempFile::new("project-test-refresh-program", "blink");
    fs::create_dir_all(&root).unwrap();
    assert!(netsmith(&root, &["project", "init"]).status.success());
    assert_eq!(fs::read_to_string(root.join("CLAUDE.md")).unwrap(), "@AGENTS.md\n");
    fs::remove_file(root.join("CLAUDE.md")).unwrap();

    let refreshed = netsmith(&root.join("src"), &["project", "refresh"]);
    assert!(
        refreshed.status.success(),
        "{}",
        String::from_utf8_lossy(&refreshed.stderr)
    );
    let said = String::from_utf8_lossy(&refreshed.stdout);
    assert!(said.contains("created CLAUDE.md"), "{said}");
    assert!(root.join("CLAUDE.md").is_file());

    let lost = netsmith(&dir("refresh-lost"), &["project", "refresh"]);
    assert_eq!(lost.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&lost.stderr).contains("netsmith.toml"));
    let both = netsmith(&root, &["project", "refresh", "--name", "x"]);
    assert_eq!(both.status.code(), Some(2));
}

/// A project that is only a library: `top_level = []`, and a module under `src/`.
fn library_project(name: &str) -> TempDir {
    let root = dir(name);
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"lib\"\ntop_level = []\n",
    );
    write(
        &root,
        "src/parts.nsm",
        "import std::parts::passive::Resistor\n\n/// A resistor.\npart Pull {\n    .r: Resistor\n}\n",
    );
    root
}

#[test]
fn a_library_only_project_lists_no_top_level_file_and_its_commands_say_so() {
    let root = library_project("library");
    let target = Target::resolve_from(&root, None).unwrap_or_else(|e| panic!("{e}"));
    assert!(target.files.is_empty());
    assert_eq!(target.title, "lib");

    for command in ["build", "fab"] {
        let run = netsmith(&root, &["board", command]);
        assert_eq!(run.status.code(), Some(2), "{command}");
        let e = String::from_utf8_lossy(&run.stderr);
        assert_eq!(
            e,
            "error: this project has no boards: `top_level` in netsmith.toml is empty; name a .nsm file to build it\n",
            "{command}"
        );
    }
    // A named file still builds, with the project's modules in reach.
    write(
        &root,
        "src/main.nsm",
        "import src::parts::Pull\nboard B {\n    .p: Pull\n}\n",
    );
    let named = netsmith(&root, &["board", "build", "src/main.nsm", "--out", "named"]);
    assert!(
        !String::from_utf8_lossy(&named.stderr).contains("no boards"),
        "{}",
        String::from_utf8_lossy(&named.stderr)
    );

    // The editor opens the project and has no board to show.
    let editor = Workspace::open(target).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(editor.analysis().boards.len(), 0);
}

// ---- a system in a project --------------------------------------------------------------

const TWO_BOARDS: &str = include_str!("../../../examples/two_boards.nsm");

/// A project whose only top-level file holds a `system`.
fn system_project(name: &str) -> TempDir {
    let root = dir(name);
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"pair\"\ntop_level = [\"src/pair.nsm\"]\n",
    );
    write(&root, "src/pair.nsm", TWO_BOARDS);
    root
}

#[test]
fn a_top_level_file_with_a_system_builds_into_a_directory_per_member() {
    let root = system_project("system-build");
    let built = build_project(&root).unwrap_or_else(|e| panic!("{e}"));
    let labels: Vec<_> = built.iter().map(|b| b.label()).collect();
    assert_eq!(labels, ["TwoBoards/power", "TwoBoards/led"]);

    // Through the program, from a subdirectory, with no file argument.
    let run = netsmith(&root.join("src"), &["board", "build"]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    for (member, board) in [("power", "PowerBoard"), ("led", "LedBoard")] {
        let dir = format!("out/TwoBoards/{member}");
        assert!(
            read(&root, &format!("{dir}/{board}.kicad_sch")).starts_with("(kicad_sch"),
            "{dir}"
        );
        assert!(root.join(&dir).join(format!("{board}.kicad_pro")).is_file());
    }
    // A board the system places is not also built on its own.
    assert!(!root.join("out/PowerBoard").exists() && !root.join("out/LedBoard").exists());
}

// ---- a project's own catalogs (ADR 0022) ---------------------------------------------

/// An invented regulator whose rows are in the project's own catalog file (page 08), as a
/// project module. Not a real part; the catalog file below is invented too.
const ZZ9: &str = r#"import std::parts::regulator::LdoIc

/// An invented fixed-output regulator, picked from the project's own family.
part Zz9 provides LdoIc {
    pins "SOT-23-5" {
        .vin.pos  power      "IN"  "1"
        .vin.neg  power      "GND" "2"
        .en       input      "EN"  "3"
        .nc       no_connect "NC"  "4"
        .vout.pos power      "OUT" "5"
    }

    order (.mpn, .manufacturer, .package, .vout.voltage, .dropout, .max_current, .max_power)
        from "zz9"
}
"#;

/// A board of the regulator, with a load of 33 mA on its output.
const ZZ9_BOARD: &str = r#"import std::sources::Rail
import std::parts::passive::Resistor
import src::ics::Zz9

board Zz9Board {
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN"; .neg.net &= "GND" }
    .u: Zz9 { .vout.voltage &= 3.0V..3.6V }
    .output: Rail { .pos.net &= "3V3"; .neg.net &= "GND" }
    .input ~ .u.vin
    .u.vout ~ .output
    .u.en ~ .u.vin.pos
    .load: Resistor { .resistance &= 100ohm +/- 1% }
    .output.pos ~> .load ~> .output.neg
}
"#;

/// The family's columns (page 08): the order header, the source, and the LCSC codes.
const ZZ9_CSV: &str = "mpn,manufacturer,package,vout.voltage,dropout,max_current,max_power,source,lcsc,lcsc_class\n\
ZZ9-33-S,Acme,SOT-23-5,3.3V +/- 2%,0.3V,0.5A,0.5W,https://example.invalid/zz9-33-s.pdf,C9900001,basic\n";

/// A project whose `netsmith.toml` has the `manifest_lines` (about its catalogs), with the
/// regulator module and board, and `catalogs/zz9.csv`.
fn catalog_project(name: &str, manifest_lines: &str, csv: &str) -> TempDir {
    let root = dir(name);
    write(
        &root,
        "netsmith.toml",
        &format!("[project]\nname = \"zz\"\ntop_level = [\"src/main.nsm\"]\n{manifest_lines}\n"),
    );
    write(&root, "src/ics.nsm", ZZ9);
    write(&root, "src/main.nsm", ZZ9_BOARD);
    write(&root, "catalogs/zz9.csv", csv);
    root
}

#[test]
fn a_manifest_assembly_that_is_no_assembly_stops_every_command_naming_the_field() {
    let root = dir("asm-bad");
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"asm\"\nassembly = \"solder\"\n",
    );
    write(&root, "src/main.nsm", LED);
    let run = netsmith(&root, &["board", "build"]);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(
        said.contains(
            "assembly = \"solder\" is not one of \"fab\", \"hand\", \"none\" or \"consigned\""
        ),
        "{said}"
    );
}

#[test]
fn a_project_file_named_like_a_standard_catalog_adds_parts_to_it_through_the_program() {
    let root = dir("own-resistor");
    write(&root, "netsmith.toml", "[project]\nname = \"zr\"\n");
    write(
        &root,
        "catalogs/resistor.csv",
        // The columns of std's `CatalogResistor` order (page 08).
        "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class\n\
         ZZR-316,Zeta,316ohm +/- 1%,250mW,0402,,-55degC,155degC,0.4mm,https://example.invalid/zzr,,\n",
    );
    // The LED example with its resistor fixed to a value only the project has.
    let board = LED.replace(
        ".r1: Resistor\n",
        ".r1: Resistor { .resistance &= 316ohm +/- 1% }\n",
    );
    assert_ne!(board, LED);
    write(&root, "src/main.nsm", &board);
    let run = netsmith(&root, &["board", "build"]);
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{}{said}",
        String::from_utf8_lossy(&run.stderr)
    );
    // The build's listing shows a resistor's value (`316ohm`); the row picked is in the lock.
    assert!(said.contains("R1   CatalogResistor 316ohm"), "{said}");
    let lock = read(&root, "src/main.lock.toml");
    assert!(
        lock.contains("r1 = { manufacturer = \"Zeta\", mpn = \"ZZR-316\" }"),
        "{lock}"
    );
}

#[test]
fn a_mistake_in_a_project_catalog_file_names_the_file_and_line_through_the_program() {
    for (csv, expect) in [
        (
            // The second row has no source.
            format!("{ZZ9_CSV}ZZ9-33-D,Acme,SOT-23-5,3.3V,0.2V,1A,0.5W,,,\n"),
            "catalogs/zz9.csv line 3: every row states its source",
        ),
        (
            ZZ9_CSV.replace("0.3V", "0.3A"),
            "catalogs/zz9.csv line 2, dropout: `.dropout` holds V, but `0.3A` is A",
        ),
        (
            ZZ9_CSV.replace("dropout", "droput"),
            "catalogs/zz9.csv: `droput` is not a column of Zz9's order header",
        ),
        (
            format!(
                "{ZZ9_CSV}{}",
                ZZ9_CSV.lines().nth(1).unwrap().to_string() + "\n"
            ),
            "Acme ZZ9-33-S is in catalogs/zz9.csv line 2 and catalogs/zz9.csv line 3",
        ),
    ] {
        let root = catalog_project("own-bad", "", &csv);
        let run = netsmith(&root, &["board", "build"]);
        let said = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{expect}");
        assert!(said.contains(expect), "wanted {expect}\n{said}");
    }
}

#[test]
fn a_project_file_that_repeats_a_standard_part_is_refused_naming_both_files() {
    let root = dir("own-dup");
    write(&root, "netsmith.toml", "[project]\nname = \"zd\"\n");
    write(
        &root,
        "catalogs/resistor.csv",
        // The columns of std's `CatalogResistor` order (page 08), and a row std has.
        "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class\n\
         0402WGF3300TCE,UNI-ROYAL,330ohm +/- 1%,62.5mW,0402,,-55degC,155degC,,https://example.invalid/x,,\n",
    );
    write(&root, "src/main.nsm", LED);
    let run = netsmith(&root, &["board", "build"]);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(
        said.contains("UNI-ROYAL 0402WGF3300TCE is in std/catalogs/resistor.csv line ")
            && said.contains(" and catalogs/resistor.csv line 2 [08-row-twice]"),
        "{said}"
    );
}

/// The catalog files of the project at `root`, as `catalog: file` pairs.
fn catalog_files(root: &Path) -> Result<Vec<String>, String> {
    Project::load(root)
        .and_then(|p| p.catalog_files())
        .map(|files| {
            files
                .into_iter()
                .map(|f| format!("{}: {}", f.name, f.file))
                .collect()
        })
}

#[test]
fn a_csv_in_a_catalog_folder_that_is_not_named_like_a_catalog_is_refused_naming_it() {
    let root = dir("folder-stray");
    write(&root, "netsmith.toml", "[project]\nname = \"p\"\n");
    write(&root, "catalogs/fine.csv", "mpn\n");
    for name in ["my-parts.csv", "3x.csv", "two words.csv", ".csv"] {
        write(&root, &format!("catalogs/{name}"), "x\n");
        let e = catalog_files(&root).unwrap_err();
        assert!(
            e.contains(&format!("catalogs/{name}"))
                && e.contains("is not a catalog")
                && e.contains("catalog_dirs"),
            "{name}: {e}"
        );
        fs::remove_file(root.join(format!("catalogs/{name}"))).unwrap();
    }
    // The program says the same, and does not build.
    write(&root, "catalogs/readings-2026.csv", "x\n");
    write(&root, "src/main.nsm", LED);
    let run = netsmith(&root, &["board", "build"]);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(
        said.contains("catalogs/readings-2026.csv") && said.contains("is not a catalog"),
        "{said}"
    );
}

#[test]
fn a_catalog_in_two_files_or_a_file_named_twice_is_refused_naming_both() {
    let root = dir("folder-twice");
    // A folder file that the list names too.
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"p\"\ncatalogs = [\"./catalogs/ldo.csv\"]\n",
    );
    write(&root, "catalogs/ldo.csv", "mpn\n");
    let e = catalog_files(&root).unwrap_err();
    assert!(
        e.contains("catalogs/ldo.csv is named twice")
            && e.contains("catalog_dirs")
            && e.contains("Remove it from `catalogs`"),
        "{e}"
    );
    // Two files of one stem: one in a folder, one from elsewhere.
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"p\"\ncatalogs = [\"other/ldo.csv\"]\n",
    );
    write(&root, "other/ldo.csv", "mpn\n");
    let e = catalog_files(&root).unwrap_err();
    assert!(
        e.contains("the catalog `ldo` is in two files, catalogs/ldo.csv and other/ldo.csv"),
        "{e}"
    );
    // Two folders.
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"p\"\ncatalog_dirs = [\"catalogs\", \"other\"]\n",
    );
    let e = catalog_files(&root).unwrap_err();
    assert!(
        e.contains("catalogs/ldo.csv") && e.contains("other/ldo.csv"),
        "{e}"
    );
    // The program refuses to build, with the message.
    write(&root, "src/main.nsm", LED);
    let run = netsmith(&root, &["board", "build"]);
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(
        said.contains("catalogs/ldo.csv") && said.contains("other/ldo.csv"),
        "{said}"
    );
    // Listing the file only (no folder) is the way it was.
    write(
        &root,
        "netsmith.toml",
        "[project]\nname = \"p\"\ncatalog_dirs = []\ncatalogs = [\"other/ldo.csv\"]\n",
    );
    assert_eq!(catalog_files(&root).unwrap(), ["ldo: other/ldo.csv"]);
}

#[test]
fn kicad_libs_import_prints_the_stanzas_to_paste_into_kicad_toml() {
    let root = dir("libs-import");
    fs::write(
        root.join("sym-lib-table"),
        "(sym_lib_table (version 7)\n  (lib (name \"acme\")(type \"KiCad\")(uri \"${KIPRJMOD}/libs/acme.kicad_sym\")(options \"\")(descr \"\")))\n",
    )
    .unwrap();
    fs::write(
        root.join("fp-lib-table"),
        "(fp_lib_table (version 7)\n  (lib (name \"acme\")(type \"KiCad\")(uri \"${KIPRJMOD}/libs/acme.pretty\")(options \"\")(descr \"\")))\n",
    )
    .unwrap();
    let out = netsmith(
        &root,
        &["import", "kicad-libs", "libraries", "sym-lib-table", "fp-lib-table"],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "[[library]]\nname = \"acme\"\nsymbols = \"libs/acme.kicad_sym\"\nfootprints = \"libs/acme.pretty\"\n\n"
    );
    // A table that is not there is a message.
    let lost = netsmith(&root, &["import", "kicad-libs", "libraries", "nope"]);
    assert_eq!(lost.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&lost.stderr).contains("nope"));
}

#[test]
fn kicad_libs_models_prints_the_model_rows_of_a_footprint_library_table() {
    let root = dir("libs-models");
    write(
        &root,
        "fp-lib-table",
        "(fp_lib_table (version 7)\n  (lib (name \"acme\")(type \"KiCad\")(uri \"${KIPRJMOD}/libs/acme.pretty\")(options \"\")(descr \"\")))\n",
    );
    write(
        &root,
        "libs/acme.pretty/Chip.kicad_mod",
        "(footprint \"Chip\" (version 20240108) (layer \"F.Cu\") (model \"${KIPRJMOD}/models/chip.step\" (offset (xyz 0 0 0.1)) (rotate (xyz 0 0 90))))\n",
    );
    write(
        &root,
        "libs/acme.pretty/Bare.kicad_mod",
        "(footprint \"Bare\" (version 20240108) (layer \"F.Cu\"))\n",
    );
    let out = netsmith(&root, &["import", "kicad-libs", "models", "fp-lib-table"]);
    assert_eq!(out.status.code(), Some(0));
    let rows = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        rows,
        "[[model]]\nfootprint = \"acme:Chip\"\nfile = \"models/chip.step\"\noffset = [0, 0, 0.1]\nrotation = [0, 0, 90]\n\n"
    );
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("note: the library `acme`: 1 footprint has no model line: left out"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The rows are the manifest's own.
    let manifest = format!("[project]\nname = \"p\"\n\n{rows}");
    let m = Manifest::parse(&manifest).unwrap();
    assert_eq!(m.model.len(), 1);
    assert_eq!(m.model[0].rotation, [0.0, 0.0, 90.0]);
    // A table that is not there is a message.
    let lost = netsmith(&root, &["import", "kicad-libs", "models", "nope"]);
    assert_eq!(lost.status.code(), Some(2));
}

/// `common::DUAL_BOARD` in the new language: an invented dual op-amp, `Dual`, that
/// `kicad.toml` maps to the project's own `acme:Dual` in a DIP-8, with a part number of its own
/// (12: every part has one), and its unused inputs written `may_float` (07).
const DUAL_BOARD: &str = "\
import std::parts::connector::Header1x2

part Dual {
    .mpn &= \"ACME-DUAL\"
    .package ?= \"DIP-8\"
    pins {
        .out1 output \"OUT\" \"1\"
        .inn1 input \"-\" \"2\" may_float
        .inp1 input \"+\" \"3\" may_float
        .vn power \"V-\" \"4\"
        .inp2 input \"+\" \"5\" may_float
        .inn2 input \"-\" \"6\" may_float
        .out2 output \"OUT\" \"7\"
        .vp power \"V+\" \"8\"
    }
}

board B {
    .u: Dual
    .j1: Header1x2
    .j2: Header1x2
    .u.out1 ~ .u.inn2
    .u.out2 ~ .j1.p1
    .u.vp ~ .j2.p1
    .u.vn ~ .j2.p2
    .j1.p2 ~ .u.vn
}
";

#[test]
fn a_projects_kicad_toml_gives_its_own_libraries_to_build_and_the_tables_to_kicad() {
    let root = dir("own-libs");
    fs::write(root.join("netsmith.toml"), Manifest::new("own").render()).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/main.nsm"), DUAL_BOARD).unwrap();
    let _ = common::project_libraries(&root);
    let out = netsmith(&root, &["board", "build"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    let board = root.join("out/B");
    let schematic = fs::read_to_string(board.join("B.kicad_sch")).unwrap();
    assert!(schematic.contains("(lib_id \"acme:Dual\")"));
    // KiCad is told where the project's libraries are, relative to the board's folder.
    let symbols = fs::read_to_string(board.join("sym-lib-table")).unwrap();
    assert!(
        symbols.contains("${KIPRJMOD}/../../libs/acme.kicad_sym"),
        "{symbols}"
    );
    let footprints = fs::read_to_string(board.join("fp-lib-table")).unwrap();
    assert!(
        footprints.contains("${KIPRJMOD}/../../libs/acme.pretty"),
        "{footprints}"
    );

    // A mistake in kicad.toml is one message with the file's name, not a crash.
    fs::write(root.join("kicad.toml"), "[[part]]\nknid = 1\n").unwrap();
    let bad = netsmith(&root, &["board", "build"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).starts_with("kicad.toml: "));
}
