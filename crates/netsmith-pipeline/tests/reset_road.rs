//! The reset road as the real thing (switch plan, item A): its std embedded in the binary, a
//! road for each call, the files it loads in and out of a project, a board with no process,
//! the footprints of its lock, and the note on a file in the old language.

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_check::Loader;
use netsmith_pipeline::reset::{self, HeldModules, Road, Settings};
use netsmith_pipeline::{Language, Libraries, Outcome, outcome_in, render_problems};
use netsmith_resolve::Preferences;
use netsmith_resolve::model::{BoardLock, LockedFootprint, SourceLock};
use netsmith_semantics::{ModulePath, SourceFile, SourceSet};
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

/// `examples/led.nsm`, which the old road builds.
fn led_example() -> String {
    fs::read_to_string(root().join("examples/led.nsm")).expect("the example reads")
}

fn modules(set: &SourceSet) -> Vec<String> {
    set.modules
        .keys()
        .map(|m| m.segments().join("::"))
        .filter(|m| !m.starts_with("std::"))
        .collect()
}

/// The file at `path` on the reset road with `settings`, the embedded std, no lock and no
/// KiCad library.
fn built(path: &Path, settings: &Settings) -> Result<Outcome, String> {
    let text = fs::read_to_string(path).expect("the source reads");
    let std = reset::std_sources().expect("std");
    let (sources, module) = reset::sources_of(path, &text, std).map_err(|e| e.to_string())?;
    let name = path.display().to_string();
    reset::outcome(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs: Preferences::default(),
            lock: None,
            settings,
        },
        None,
        &|_| {},
    )
    .map_err(|problems| render_problems(&problems))
}

// A1. std in the binary.

/// The std `build.rs` embedded is the folder it was built from, file for file and catalog for
/// catalog: a released binary needs no checkout.
#[test]
fn the_embedded_std_is_the_std_next_folder() {
    let folder = reset::std_set(&root()).expect("the folder reads");
    let embedded = reset::embedded_std();
    assert_eq!(embedded.modules, folder.modules);
    assert_eq!(embedded.catalogs, folder.catalogs);
    assert!(embedded.modules.len() > 10 && embedded.catalogs.len() > 10);
    assert!(
        embedded
            .modules
            .contains_key(&ModulePath(vec!["std".into(), "mfg".into(), "jlcpcb".into()]))
    );
}

// A2. A road for each call.

/// One process builds the old example on the old road and its port on the reset road, each
/// call naming its own, whatever the process chose.
#[test]
fn two_calls_of_one_process_take_two_roads() {
    let old = outcome_in(
        &Language::Old,
        "led.nsm",
        &led_example(),
        &Loader::std(),
        &Catalogs::jlcpcb(),
        None,
        &|_| {},
    )
    .unwrap_or_else(|p| panic!("{}", render_problems(&p)));
    assert!(old.reset_lock.is_none());
    assert_eq!(old.boards[0].label(), "LedExample");

    let dir = TempDir::new("reset-road-call");
    let folder = dir.path().join("boards");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("led.nsm");
    fs::write(&path, led_port()).unwrap();
    let mut loader = Loader::std();
    loader.attach_path("led.nsm", &path);
    let reset = outcome_in(
        &Language::Reset(Box::default()),
        "led.nsm",
        &led_port(),
        &loader,
        &Catalogs::jlcpcb(),
        None,
        &|_| {},
    )
    .unwrap_or_else(|p| panic!("{}", render_problems(&p)));
    assert!(reset.reset_lock.is_some());
    assert!(reset.boards[0].trace.reset().is_some());
}

// A7 and A3. The files the road loads.

/// A file in no project loads the files of its folder, not its physical file and not the
/// project folder below it, and builds.
#[test]
fn a_file_in_no_project_loads_its_folder_without_sub_folders_or_physical_files() {
    let dir = TempDir::new("reset-road-loose");
    let folder = dir.path().join("boards");
    fs::create_dir_all(folder.join("orbit/src")).unwrap();
    fs::write(folder.join("led.nsm"), led_port()).unwrap();
    // Neither is a module of the new language.
    fs::write(
        folder.join("led.physical.nsm"),
        "import std::pcb::Outline\nphysical for LedExample { .outline: Outline }\n",
    )
    .unwrap();
    fs::write(folder.join("orbit/netsmith.toml"), "[project]\nname = \"orbit\"\n").unwrap();
    fs::write(folder.join("orbit/src/main.nsm"), led_example()).unwrap();
    let path = folder.join("led.nsm");
    let std = reset::std_sources().expect("std");
    let (set, module) = reset::sources_of(&path, &led_port(), std).expect("the sources read");
    assert_eq!(modules(&set), ["boards::led"]);
    assert_eq!(module.segments(), ["boards", "led"]);
    assert!(set.manifest.is_none());
    built(&path, &Settings::default()).unwrap_or_else(|e| panic!("{e}"));
}

/// A file in a project is a module of its `src/`, which is loaded whole with the dependencies
/// by `path`, the manifest and the catalogs of `catalog_dirs`; the caller's held modules take
/// the place of a file's text and add those with no file (a dependency by `git`).
#[test]
fn a_file_in_a_project_loads_src_its_dependencies_and_its_catalog_dirs() {
    let dir = TempDir::new("reset-road-project");
    let project = dir.path().join("blink");
    let shared = dir.path().join("shared");
    for d in [
        project.join("src/power"),
        project.join("parts"),
        project.join("catalogs"),
        shared.join("src"),
    ] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(
        project.join("netsmith.toml"),
        "[project]\nname = \"blink\"\ncatalog_dirs = [\"parts\"]\n\n[dependencies]\nshared = { path = \"../shared\" }\nfar = { git = \"https://example.com/far\" }\n",
    )
    .unwrap();
    fs::write(project.join("src/main.nsm"), led_port()).unwrap();
    fs::write(project.join("src/main.physical.nsm"), "physical for X {}\n").unwrap();
    fs::write(project.join("src/power/buck.nsm"), "").unwrap();
    fs::write(project.join("src/power/note.nsm"), "").unwrap();
    fs::write(shared.join("src/lamp.nsm"), "").unwrap();
    let header = "mpn,manufacturer,package,resistance,tolerance,max_power,source,lcsc,lcsc_class\n";
    fs::write(project.join("parts/resistor.csv"), header).unwrap();
    fs::write(project.join("catalogs/capacitor.csv"), "mpn\n").unwrap();
    let path = project.join("src/main.nsm");

    let mut held = HeldModules::new();
    let module = |p: &[&str]| ModulePath(p.iter().map(|s| s.to_string()).collect());
    let file = |name: &str, text: &str| SourceFile {
        name: name.to_string(),
        text: text.to_string(),
    };
    held.insert(
        module(&["src", "power", "note"]),
        file("src/power/note.nsm", "//! unsaved\n"),
    );
    held.insert(module(&["far", "x"]), file("far@0123/src/x.nsm", ""));
    let std = reset::std_sources().expect("std");
    let (set, main) = reset::sources_with(&path, &led_port(), std, &held).expect("the sources");
    assert_eq!(main.segments(), ["src", "main"]);
    assert_eq!(
        modules(&set),
        [
            "far::x",
            "shared::lamp",
            "src::main",
            "src::power::buck",
            "src::power::note"
        ]
    );
    assert_eq!(set.modules[&module(&["src", "main"])].name, "src/main.nsm");
    assert_eq!(
        set.modules[&module(&["shared", "lamp"])].name,
        "../shared/src/lamp.nsm"
    );
    assert_eq!(
        set.modules[&module(&["src", "power", "note"])].text,
        "//! unsaved\n"
    );
    let manifest = set.manifest.as_ref().expect("the manifest");
    assert_eq!(manifest.name, "netsmith.toml");
    let project_rows: Vec<&str> = set
        .catalogs
        .iter()
        .filter(|c| c.origin == netsmith_semantics::CatalogOrigin::Project)
        .map(|c| c.family.as_str())
        .collect();
    assert_eq!(project_rows, ["resistor"], "the folder `catalog_dirs` names");

    // A source of the project outside its `src/` is not a module of it.
    fs::write(project.join("loose.nsm"), led_port()).unwrap();
    let std = reset::std_sources().expect("std");
    let refused = reset::sources_of(&project.join("loose.nsm"), "", std).expect_err("refused");
    assert!(refused.contains("is a file of its src/ folder"), "{refused}");
}

/// A project's board builds on the reset road as `src::main`.
#[test]
fn a_project_s_board_builds_as_a_module_of_src() {
    let dir = TempDir::new("reset-road-project-build");
    let project = dir.path().join("led");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("netsmith.toml"), "[project]\nname = \"led\"\n").unwrap();
    fs::write(project.join("src/main.nsm"), led_port()).unwrap();
    let outcome = built(&project.join("src/main.nsm"), &Settings::default())
        .unwrap_or_else(|e| panic!("{e}"));
    let trace = outcome.boards[0].trace.reset().expect("the reset road's trace");
    assert_eq!(trace.declared(0).expect("declared").file, "src/main.nsm");
}

// A4. A board with no process.

/// A board that states no process has none (P9 4.7): it builds a schematic and no layout.
/// [`Settings::process`] gives it one, for the tests.
#[test]
fn a_board_that_states_no_process_has_none() {
    let dir = TempDir::new("reset-road-no-process");
    let folder = dir.path().join("boards");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("led.nsm");
    let text = led_port().replace(
        "    /// Made by JLCPCB's two-layer process, on a board 1.6 mm thick.\n    .process: TwoLayer { .stackup.thickness &= 1.6mm }\n",
        "",
    );
    let text = text.replace("import std::mfg::jlcpcb::TwoLayer\n", "");
    assert!(!text.contains(".process"), "the port states its process as written here");
    fs::write(&path, &text).unwrap();
    let outcome = built(&path, &Settings::default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(outcome.boards[0].design.process, None);
    let stated = built(&root().join("crates/netsmith-realize/tests/fixtures/ports/led.nsm"), &Settings::default())
        .unwrap_or_else(|e| panic!("{e}"));
    let process = stated.boards[0].design.process.clone().expect("its own");
    let given = built(
        &path,
        &Settings {
            process: Some(process.clone()),
            locked: false,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(given.boards[0].design.process, Some(process));
}

// A5. The footprints of the lock.

fn lock_with(hash: &str, footprint: &str) -> SourceLock {
    let mut board = BoardLock::default();
    board.designators.insert("r1".into(), "R1".into());
    board.footprints.insert(
        "r1".into(),
        LockedFootprint {
            footprint: footprint.into(),
            hash: hash.into(),
        },
    );
    SourceLock {
        boards: [("Led".to_string(), board)].into(),
    }
}

/// A new lock is written with its footprints, which are never rewritten: a hash that changed is
/// a note (an error with `--locked`), another footprint id or a lock with none is not.
#[test]
fn the_lock_keeps_the_footprints_and_says_when_one_changed() {
    let dir = TempDir::new("reset-road-footprints");
    let source = dir.path().join("led.nsm");
    let file = reset::lock_path(&source);
    let first = lock_with("0123456789abcdef", "Lib:R");
    let settled = reset::settle_lock(&source, &first, false).expect("written");
    assert_eq!(settled.wrote.as_deref(), Some(file.as_path()));
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("[Led.footprints]\nr1 = { footprint = \"Lib:R\", hash = \"0123456789abcdef\" }\n"),
        "{text}"
    );

    let moved = lock_with("1111111111111111", "Lib:R");
    let settled = reset::settle_lock(&source, &moved, false).expect("a note");
    assert_eq!(
        settled.notes,
        ["Led: `r1`: footprint changed: `Lib:R` is not the one the lock records (hash 0123456789abcdef in the lock, 1111111111111111 now)"]
    );
    assert!(settled.wrote.is_none());
    assert_eq!(fs::read_to_string(&file).unwrap(), text, "never rewritten");
    let refused = reset::settle_lock(&source, &moved, true).expect_err("--locked");
    assert!(refused.contains("footprint changed") && refused.contains("--locked"), "{refused}");

    // Another footprint follows its row or the mapping, which say so themselves.
    let other = lock_with("2222222222222222", "Lib:R_Other");
    assert!(reset::settle_lock(&source, &other, true).expect("quiet").notes.is_empty());

    // A lock with no footprints is not refused for them.
    let mut bare = first.clone();
    bare.boards.get_mut("Led").unwrap().footprints.clear();
    fs::write(&file, netsmith_resolve::write_lock(&bare)).unwrap();
    assert!(reset::settle_lock(&source, &first, true).expect("quiet").notes.is_empty());
}

/// The lock a build that read the footprints gives has each part's footprint and hash; one
/// that read none keeps the lock's.
#[test]
fn a_build_that_reads_the_footprints_records_them() {
    let dir = TempDir::new("reset-road-footprints-build");
    let folder = dir.path().join("boards");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("led.nsm");
    fs::write(&path, led_port()).unwrap();
    let mut loader = Loader::std();
    loader.attach_path("led.nsm", &path);
    let language = Language::Reset(Box::default());
    let catalogs = Catalogs::jlcpcb();
    let libraries = Libraries::sample();
    let outcome = outcome_in(
        &language,
        "led.nsm",
        &led_port(),
        &loader,
        &catalogs,
        Some(&libraries),
        &|_| {},
    )
    .unwrap_or_else(|p| panic!("{}", render_problems(&p)));
    let lock = outcome.reset_lock.expect("a lock");
    let footprints = &lock.boards["LedExample"].footprints;
    let parts: Vec<&str> = footprints.keys().map(String::as_str).collect();
    assert_eq!(parts, ["led", "power_in", "r1"]);
    for f in footprints.values() {
        assert!(!f.footprint.is_empty(), "{f:?}");
        assert!(
            f.hash.len() == 16 && f.hash.chars().all(|c| c.is_ascii_hexdigit()),
            "{f:?}"
        );
    }
    // With no library read, the lock's own are kept.
    fs::write(reset::lock_path(&path), netsmith_resolve::write_lock(&lock)).unwrap();
    let again = outcome_in(&language, "led.nsm", &led_port(), &loader, &catalogs, None, &|_| {})
        .unwrap_or_else(|p| panic!("{}", render_problems(&p)));
    assert_eq!(&again.reset_lock.expect("a lock").boards["LedExample"].footprints, footprints);
}

// A6. A file in the old language.

/// A file the new parser refuses and the old one reads says it is in the old language.
#[test]
fn a_file_in_the_old_language_says_so() {
    let dir = TempDir::new("reset-road-old");
    let folder = dir.path().join("boards");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("led.nsm");
    // Its `panel` is of the old language only.
    let old = fs::read_to_string(root().join("examples/led_panel.nsm")).expect("the example");
    fs::write(&path, old).unwrap();
    let Err(refused) = built(&path, &Settings::default()) else {
        panic!("the old language built");
    };
    assert!(
        refused.contains(&format!("note: boards/led.nsm: {}", reset::OLD_LANGUAGE)),
        "{refused}"
    );
    // A file that neither parser reads is told nothing of the kind.
    fs::write(&path, "board {").unwrap();
    let Err(refused) = built(&path, &Settings::default()) else {
        panic!("no language built");
    };
    assert!(!refused.contains(reset::OLD_LANGUAGE), "{refused}");
}
