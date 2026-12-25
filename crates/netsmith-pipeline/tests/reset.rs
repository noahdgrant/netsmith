//! The reset road (#1781, `netsmith_pipeline::reset`): the ported examples of `netsmith-realize`
//! (`examples`, and the project folders beside it) built through the stages of the reset
//! language to the designs its parity test (`tests/parity.rs` there) holds against the old
//! road's, with the locks committed beside them; the adapter's sourcing and guidelines; and the
//! default process.
//!
//! `netsmith project lock --update` rewrites the examples' locks, whose diff is then reviewed;
//! the design files beside them (`<stem>.design.json`, what `board build --emit-design` writes)
//! are rewritten by `scripts/check-example-designs.sh --update`.

use std::path::{Path, PathBuf};

use netsmith_core::design_file;
use netsmith_elaborate::model::InstId;
use netsmith_pipeline::reset::physical::{self, File, Physical};
use netsmith_pipeline::reset::{self, Road, Settings};
use netsmith_pipeline::{Outcome, render_problems};
use netsmith_realize::{Held, realize};
use netsmith_resolve::model::SourceLock;
use netsmith_resolve::{Preferences, Project, resolve};
use netsmith_semantics::check;

use crate::common::each_port;

/// The ported examples with a lock beside them, which `board build --reset` builds: each by its
/// stem and its board. `carrier_and_cards` is not one: its parts are invented and have no KiCad
/// symbol, so it is checked and solved but never built, as its example
/// (`scripts/check-example-designs.sh`'s `no_design`); realize's tests hold its picks and its
/// designators.
const PORTS: &[(&str, &str)] = &[
    ("led", "LedExample"),
    ("linear_regulator", "RegulatorExample"),
    ("status_indicator", "IndicatorExample"),
    ("buck_converter", "BuckConverterExample"),
    ("led_panel", "LedTile"),
    ("two_boards", "TwoBoards"),
    ("enclosure_sensor", "EnclosureSensor"),
    ("four_layer", "FourLayerExample"),
    ("six_layer", "SixLayerExample"),
    ("ten_layer", "TenLayerExample"),
    ("outline_and_pours", "OutlineAndPours"),
    ("two_buck", "TwoBuck"),
    ("schematic_bench", "SchematicBench"),
    ("rp2350_minimal", "Rp2350Minimal"),
    ("easyduino_esp32s3", "EasyduinoEsp32s3"),
    ("orbit", "Orbit"),
];

/// The ports whose example is a project folder of its own, each with its source's path below
/// `examples/<stem>/`, less `.nsm`, and its lock and design file there: the port is one too,
/// `projects/<stem>/src/<file>.nsm` beside `ports/` (`<file>` the last part of that path),
/// whose `kicad.toml` maps the example's own parts for `board build --reset`.
const IN_A_FOLDER: &[(&str, &str)] = &[
    ("enclosure_sensor", "enclosure_sensor"),
    ("two_buck", "two_buck"),
    ("schematic_bench", "schematic_bench"),
    ("rp2350_minimal", "src/main"),
    ("easyduino_esp32s3", "src/main"),
    ("orbit", "src/main"),
];

fn in_a_folder(stem: &str) -> Option<&'static str> {
    IN_A_FOLDER.iter().find(|p| p.0 == stem).map(|p| p.1)
}

/// The old road's lock of the example `stem` (from before the switch, frozen in
/// `tests/fixtures/old-locks/` until PR 2 deletes the old road).
fn old_lock(stem: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/old-locks/{stem}.lock.toml"))
}

/// The old road's design file of the example `stem` (from before the switch, frozen in
/// `tests/fixtures/old-designs/` until PR 2 deletes the old road).
fn old_design(stem: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/old-designs/{stem}.design.json"))
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ports_dir() -> PathBuf {
    root().join("examples")
}

/// The preferences the parity test resolves a port with: the part numbers of its example's
/// lock (`examples/<stem>.lock.toml`), as `netsmith-realize`'s `example_picks` reads them.
fn example_prefs(stem: &str) -> Preferences {
    let path = old_lock(stem);
    let text = std::fs::read_to_string(&path).expect("the example's lock reads");
    let mut preferred = Vec::new();
    let mut in_part = false;
    for line in text.lines() {
        if line.starts_with('[') {
            in_part = line.contains(".parts.\"");
        } else if let (true, Some(mpn)) = (in_part, line.strip_prefix("mpn = \"")) {
            preferred.push((None, mpn.trim_end_matches('"').to_string()));
        }
    }
    Preferences {
        preferred,
        ..Preferences::default()
    }
}

/// The file at `path` on the reset road, with `prefs`, `lock`, the default settings and the
/// physical file beside it, and no KiCad library.
fn built(path: &Path, prefs: Preferences, lock: Option<&SourceLock>) -> Outcome {
    let std = reset::std_set(&root()).expect("the reset road's std reads");
    let text = std::fs::read_to_string(path).expect("the source reads");
    let (sources, module) = reset::sources_of(path, &text, std).expect("the sources read");
    let name = path.display().to_string();
    let physical = physical_beside(path);
    reset::outcome_with(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs,
            lock,
            settings: &Settings::default(),
        },
        physical.as_ref(),
        None,
        &|_| {},
    )
    .unwrap_or_else(|problems| panic!("{}", render_problems(&problems)))
}

/// The physical file beside the source `path` (`led_panel.physical.nsm`), read by the bridge as
/// `board build` reads it: named from the project's root (or the source's folder), and its
/// imports (`import src::case`) read from there.
fn physical_beside(path: &Path) -> Option<Physical> {
    let beside = path.with_extension("physical.nsm");
    let text = std::fs::read_to_string(&beside).ok()?;
    let folder = path.parent().expect("a folder");
    let base = if folder.join("../netsmith.toml").is_file() {
        folder.parent().expect("the project's root")
    } else {
        folder
    };
    let file = File {
        name: beside
            .strip_prefix(base)
            .expect("below the root")
            .display()
            .to_string(),
        text,
    };
    let find = |module: &str| -> Result<Option<File>, String> {
        let relative = format!("{}.physical.nsm", module.replace("::", "/"));
        Ok(std::fs::read_to_string(base.join(&relative))
            .ok()
            .map(|text| File {
                name: relative,
                text,
            }))
    };
    Some(Physical::read(file, &find).unwrap_or_else(|e| panic!("{e:?}")))
}

fn port(stem: &str) -> PathBuf {
    if let Some(at) = in_a_folder(stem) {
        let file = at.rsplit('/').next().expect("a file");
        root().join(format!(
            "examples/{stem}/src/{file}.nsm"
        ))
    } else {
        ports_dir().join(format!("{stem}.nsm"))
    }
}

/// The lock `text` less what a run with no KiCad library and no person's hold cannot give: its
/// footprints and the `held` notes of its picks. The examples' locks record both (the switch kept
/// some of the old picks held), and the tests that build or convert a lock with no library compare
/// with this.
pub(crate) fn bare_lock(text: &str) -> String {
    let mut lock = netsmith_resolve::read_lock(text).expect("the lock reads");
    for board in lock.boards.values_mut() {
        board.footprints.clear();
        board.picks.values_mut().for_each(|p| p.held = None);
    }
    netsmith_resolve::write_lock(&lock)
}

/// The ports the tests of [`each_port`] name are [`PORTS`].
fn ports_tested(stems: &[&str]) {
    let ports: Vec<&str> = PORTS.iter().map(|p| p.0).collect();
    assert_eq!(stems, ports);
}

/// The board of the port `stem`.
fn board_of(stem: &str) -> &'static str {
    PORTS.iter().find(|p| p.0 == stem).expect("a port").1
}

each_port!(
    mod the_ports_locks_are_the_picks_of_the_examples_locks =
        locks_are_the_picks_of_the_examples_locks
);

fn locks_are_the_picks_of_the_examples_locks(stem: &str) {
    let board = board_of(stem);
    let outcome = built(&port(stem), example_prefs(stem), None);
    let lock = outcome.reset_lock.expect("the reset road gives its lock");
    assert!(lock.boards.contains_key(board), "{stem}: {board}");
    let text = netsmith_resolve::write_lock(&lock);
    let file = reset::lock_path(&port(stem));
    // Less the footprints and the held notes, which a build with no KiCad library and no
    // preferences but the old picks does not give.
    assert!(
        std::fs::read_to_string(&file).ok().map(|t| bare_lock(&t)).as_deref()
            == Some(text.as_str()),
        "stale lock (`netsmith project lock --update` rewrites it):\n{}:\n{text}",
        file.display()
    );
}

/// The process of the committed design of the example `stem`, as the reset road states it: a
/// fictional fabricator's process says so in `.fictional` (P9 5), where the old road's design
/// leaves it out and `Process::is_fictional` knows the fabricator by name
/// (physical-decisions-log.md, "New std, step 10": the process is the old road's but for
/// `fictional`).
fn old_process(stem: &str) -> Option<netsmith_core::Process> {
    let committed =
        design_file::read(old_design(stem)).expect("the old road's design reads");
    committed[0].process.clone().map(|mut p| {
        p.fictional = p.is_fictional();
        p
    })
}

/// What the parity test realizes for a port: the port resolved preferring its example's part
/// numbers, realized with no designators held and the committed design file's process, which
/// the port states as its example does.
fn parity_design(stem: &str) -> String {
    let path = port(stem);
    let text = std::fs::read_to_string(&path).expect("the port reads");
    let std = reset::std_set(&root()).expect("the std reads");
    let (sources, module) = reset::sources_of(&path, &text, std).expect("the sources read");
    let checked = check(&sources, &reset::options());
    assert!(checked.is_ok(), "{}", checked.render());
    let process = old_process(stem);
    let board = board_of(stem);
    let unit = checked
        .program
        .def_named(&module, board)
        .expect("the port's board");
    let project = Project {
        checked: &checked,
        prefs: example_prefs(stem),
        lock: None,
        locked: false,
    };
    let done = resolve(&project, unit);
    let mut realized = realize(&checked, &done, &Held::new(), process.as_ref())
        .unwrap_or_else(|e| panic!("{stem}: {e:?}"));
    // The port's physical file, as the road reads it (`led_panel.physical.nsm`).
    if let (Some(read), [one]) = (physical_beside(&path), realized.as_mut_slice()) {
        physical::apply(&read, board, InstId::BOARD, &Held::new(), one)
            .unwrap_or_else(|e| panic!("{stem}: {e:?}"));
    }
    let designs: Vec<_> = realized.into_iter().map(|r| r.design).collect();
    design_file::to_json(&designs)
}

each_port!(
    /// As `board build --reset` builds it, the lock beside it and no preferences, each port is
    /// the design committed beside it, which [`parity_design_is_the_committed_one`] holds to
    /// the parity test's: the reset road's design is the one the parity test holds. Two tests,
    /// so that neither is the time of both (AGENTS.md: about two minutes a test).
    mod the_reset_road_builds_each_port_to_the_design_the_parity_test_holds =
        builds_the_committed_design
);

/// The design file committed beside the port `stem`, which `board build --reset --emit-design`
/// writes and scripts/check-example-designs.sh holds to the binary's build.
fn committed_design(stem: &str) -> (PathBuf, Option<String>) {
    let committed = port(stem).with_extension("design.json");
    let text = std::fs::read_to_string(&committed).ok();
    (committed, text)
}

fn builds_the_committed_design(stem: &str) {
    let lock_text =
        std::fs::read_to_string(reset::lock_path(&port(stem))).expect("the port's lock");
    let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
    // As `board build --reset` builds it: the lock beside it and no preferences.
    let outcome = built(&port(stem), Preferences::default(), Some(&lock));
    let designs: Vec<_> = outcome.boards.iter().map(|b| b.design.clone()).collect();
    // Each port states its process, as its example does, and is built with it.
    for built in &designs {
        assert_eq!(built.process, old_process(stem), "{stem}: the port's own process");
    }
    let (committed, text) = committed_design(stem);
    assert_eq!(
        Some(design_file::to_json(&designs)),
        text,
        "{stem}: the reset road's design is not the one committed beside the port, {}, which \
         the parity test holds (run scripts/check-example-designs.sh --update)",
        committed.display()
    );
    // The lock it would write is the one it read.
    assert_eq!(
        netsmith_resolve::write_lock(&outcome.reset_lock.expect("a lock")),
        lock_text,
        "{stem}"
    );
}

each_port!(
    /// What the parity test realizes for each port ([`parity_design`]) is the design committed
    /// beside it, which [`builds_the_committed_design`] holds the reset road's build to.
    mod the_parity_test_holds_the_design_committed_beside_each_port =
        parity_design_is_the_committed_one
);

fn parity_design_is_the_committed_one(stem: &str) {
    let parity = parity_design(stem);
    // `board build --reset --emit-design` wrote it beside the port, and
    // scripts/check-example-designs.sh holds that file to the binary's build.
    let (committed, text) = committed_design(stem);
    assert_eq!(
        text,
        Some(parity),
        "{}: run scripts/check-example-designs.sh --update",
        committed.display()
    );
}

each_port!(
    /// Each port builds, on the reset road with its lock, the process the old road builds for its
    /// example (its design file from before the switch), field by field: its build-up from the plies, and
    /// each inner layer's use (a plane on the net its area is joined to, a signal layer where no
    /// area is); and the same pours.
    mod each_port_s_process_and_areas_are_the_old_roads =
        process_and_areas_are_the_old_roads
);

fn process_and_areas_are_the_old_roads(stem: &str) {
    let lock_text =
        std::fs::read_to_string(reset::lock_path(&port(stem))).expect("the port's lock");
    let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
    let outcome = built(&port(stem), Preferences::default(), Some(&lock));
    let committed =
        design_file::read(old_design(stem)).expect("the old road's design reads");
    assert_eq!(outcome.boards.len(), committed.len(), "{stem}");
    for (board, theirs) in outcome.boards.iter().zip(&committed) {
        let mine = &board.design;
        let process = old_process(stem);
        let (a, b) = (
            serde_json::to_value(&mine.process).expect("JSON"),
            serde_json::to_value(&process).expect("JSON"),
        );
        let (serde_json::Value::Object(a), serde_json::Value::Object(b)) = (&a, &b) else {
            panic!("{stem}: a process is an object");
        };
        let fields: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
        let differ: Vec<String> = fields
            .into_iter()
            .filter(|f| a.get(*f) != b.get(*f))
            .map(|f| format!("{f}: {:?} != {:?}", a.get(f), b.get(f)))
            .collect();
        assert!(differ.is_empty(), "{stem}:\n{}", differ.join("\n"));
        assert_eq!(mine.process, process, "{stem}");
        assert_eq!(
            mine.process.as_ref().map(|p| p.is_fictional()),
            theirs.process.as_ref().map(|p| p.is_fictional()),
            "{stem}: fictional"
        );
        let inner = |d: &netsmith_core::Design| {
            d.process
                .as_ref()
                .and_then(|p| p.stackup.inner.as_ref())
                .map(|i| i.layers.clone())
        };
        assert_eq!(inner(mine), inner(theirs), "{stem}: the inner layers' use");
        let layers = mine.process.as_ref().map_or(0, |p| p.stackup.layers);
        assert_eq!(inner(mine).is_some(), layers > 2, "{stem}: a build-up");
        assert_eq!(mine.features.pours, theirs.features.pours, "{stem}: the pours");
    }
}

#[test]
fn the_adapter_sources_each_part_from_the_first_channel_that_buys_it() {
    let lock_text = std::fs::read_to_string(reset::lock_path(&port("led"))).expect("a lock");
    let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
    let outcome = built(&port("led"), Preferences::default(), Some(&lock));
    let board = &outcome.boards[0];
    assert_eq!(board.label(), "LedExample");
    let r1 = board
        .sourcing
        .iter()
        .find(|s| s.refdes == "R1")
        .expect("R1");
    assert_eq!(r1.mpn.as_deref(), Some("0402WGF3300TCE"));
    assert!(r1.sku.as_deref().is_some_and(|s| s.starts_with('C')), "{r1:?}");
    assert_eq!(
        r1.channel.map(|c| c.word()),
        Some("jlcpcb-assembly"),
        "{r1:?}"
    );
    assert_eq!(r1.library, Some(netsmith_solve::Library::Basic), "{r1:?}");
    assert!(r1.generic.is_none() && r1.resolved_row.is_none());
    let j1 = board
        .sourcing
        .iter()
        .find(|s| s.refdes == "J1")
        .expect("J1");
    assert_eq!(j1.assembly, netsmith_design::Assembly::Hand);
    // The trace is the reset road's, with the instance of each part.
    let trace = board.trace.reset().expect("the reset road's trace");
    assert_eq!(trace.origins.len(), board.design.parts.len());
    let at = trace.declared(0).expect("the first part is declared");
    assert_eq!(at.file, "led.nsm");
    // The lock records the designators the design stage gave.
    let held = &outcome.reset_lock.expect("a lock").boards["LedExample"].designators;
    assert_eq!(held.get("r1").map(String::as_str), Some("R1"));
}

/// A note names its file as the old road does, from the source's folder (issue #1876), so
/// one project built from two temporary folders, each of its own name, gives the same notes:
/// the folder a run is in never shows.
#[test]
fn two_runs_from_different_folders_give_the_same_notes() {
    let notes_from = |label: &str| {
        let dir = netsmith_testkit::TempDir::new(label);
        let folder = dir.path().join(label);
        std::fs::create_dir_all(&folder).expect("a folder");
        let source = folder.join("status_indicator.nsm");
        std::fs::copy(port("status_indicator"), &source).expect("the port is copied");
        let lock_text = std::fs::read_to_string(reset::lock_path(&port("status_indicator")))
            .expect("the port's lock");
        let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
        let outcome = built(&source, Preferences::default(), Some(&lock));
        let designs: Vec<_> = outcome.boards.iter().map(|b| b.design.clone()).collect();
        let notes: Vec<_> = designs.iter().map(|d| d.notes.clone()).collect();
        (notes, design_file::to_json(&designs))
    };
    let (first, first_file) = notes_from("reset-notes-one");
    let (second, second_file) = notes_from("reset-notes-two");
    assert!(first.iter().any(|n| !n.is_empty()), "the port writes notes");
    assert_eq!(first, second);
    assert_eq!(first_file, second_file);
    // The old road's name for the file, as its example's committed design file gives it.
    for note in first.iter().flatten() {
        assert_eq!(note.at.as_ref().map(|at| at.file.as_str()), Some("status_indicator.nsm"));
    }
}

#[test]
fn a_failing_warning_check_is_a_guideline_named_after_the_check() {
    let dir = netsmith_testkit::TempDir::new("reset-guideline");
    let folder = dir.path().join("extra");
    std::fs::create_dir_all(&folder).expect("a folder");
    let board = folder.join("warned.nsm");
    std::fs::write(
        &board,
        r#"import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2

board Warned {
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
    .supply.pos ~> .r1 ~> .led ~> .supply.neg

    check too_high: .supply.voltage <= 3V else warning "the supply is {.supply.voltage}"
}
"#,
    )
    .expect("the board is written");
    let outcome = built(&board, example_prefs("led"), None);
    let guidelines = &outcome.boards[0].guidelines;
    // std's own named warning is one too: the 0402 resistor is above half its rating.
    let rules: Vec<&str> = guidelines.iter().map(|g| g.rule).collect();
    assert_eq!(rules, ["too_high", "power_margin"], "{guidelines:?}");
    assert!(
        guidelines[0].message.starts_with("the supply is"),
        "{guidelines:?}"
    );
    assert_eq!(
        outcome.boards[0].guideline_warnings()[0],
        format!("Warned: too_high guideline: {}", guidelines[0].message)
    );
}

#[test]
fn a_folder_named_as_a_root_of_the_std_is_refused() {
    let dir = netsmith_testkit::TempDir::new("reset-root");
    let folder = dir.path().join("std");
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join("x.nsm");
    std::fs::write(&file, "").expect("written");
    let std = reset::std_set(&root()).expect("the std reads");
    let refused = reset::sources_of(&file, "", std).expect_err("refused");
    assert!(refused.contains("module root `std`"), "{refused}");
}

/// The parts of a port project whose row is in a package std's mapping lacks, which the
/// project maps by its `kicad.toml`, as its example does: rp2350_minimal's 0806 core inductor,
/// easyduino_esp32s3's two SMD1006 Schottky diodes and three tantalum capacitors in case A, and
/// orbit's 0806 inductor.
const PROJECT_MAPPED: &[(&str, &str)] = &[
    ("rp2350_minimal", "core_inductor"),
    ("easyduino_esp32s3", "usb_native_diode"),
    ("easyduino_esp32s3", "usb_uart_diode"),
    ("easyduino_esp32s3", "v3v3_22u[0]"),
    ("easyduino_esp32s3", "v3v3_22u[1]"),
    ("easyduino_esp32s3", "vbus_22u"),
    ("orbit", "buck_boost.inductor"),
];

each_port!(
    /// A catalog provider (`CatalogResistor provides Resistor`, every family a generic) has no row
    /// of its own in the standard mapping, and maps as the std generic it provides: the same symbol
    /// and footprint as the old road's `Resistor` and `Capacitor`. `CatalogLdo`'s `LdoIc` has no
    /// row of the old mapping, which names it `LinearRegulator`, and maps by the package table.
    mod a_catalog_provider_maps_as_the_family_it_provides =
        catalog_providers_map_as_the_families_they_provide
);

fn catalog_providers_map_as_the_families_they_provide(stem: &str) {
    let standard = netsmith_kicad::Mapping::standard();
    let lock_text =
        std::fs::read_to_string(reset::lock_path(&port(stem))).expect("the port's lock");
    let lock = netsmith_resolve::read_lock(&lock_text).expect("the lock reads");
    let outcome = built(&port(stem), Preferences::default(), Some(&lock));
    let designs: Vec<_> = outcome.boards.iter().map(|b| b.design.clone()).collect();
    let mapping = reset::add_packages(&standard, &designs).expect("the rows add");
    let mut providers = 0;
    for part in designs.iter().flat_map(|d| &d.parts) {
        if !part.kind.starts_with("Catalog") {
            continue;
        }
        let [family] = part.provides.as_slice() else {
            panic!("{stem}: {} provides {:?}", part.path, part.provides);
        };
        let family = family.as_str();
        // `CatalogLdo provides LdoIc`, today's `LinearRegulator`, which the old mapping
        // names by its old name only: it maps by the package table, as a project's part.
        if family == "LdoIc" {
            continue;
        }
        // A project catalog's row in a package that std's mapping lacks maps by the
        // project's `kicad.toml`, which this test does not read.
        if standard.map(family, part.package.as_deref()).is_err() {
            assert!(
                PROJECT_MAPPED.contains(&(stem, part.path.as_str())),
                "{stem}: {} ({family}, {:?}) has no footprint in std's mapping",
                part.path,
                part.package
            );
            continue;
        }
        providers += 1;
        assert_eq!(Some(family), part.kind.strip_prefix("Catalog"), "{stem}: {}", part.path);
        assert!(standard.map(&part.kind, part.package.as_deref()).is_err());
        let mine = mapping
            .map(&part.kind, part.package.as_deref())
            .expect("the provider maps");
        let theirs = standard
            .map(family, part.package.as_deref())
            .expect("the family maps");
        assert_eq!(
            (mine.lib_id, mine.footprint, mine.pin_names),
            (theirs.lib_id, theirs.footprint, theirs.pin_names),
            "{stem}: {}",
            part.path
        );
    }
    assert!(providers > 0, "{stem}: a catalog provider");
}

// ---------------------------------------------------------------------------------------------
// The process (P9, `netsmith_pipeline::reset::process`)
// ---------------------------------------------------------------------------------------------

/// The seam's fixture: the LED port on std's `std::mfg::jlcpcb::TwoLayer`.
fn process_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/process")
}

/// The file at `path` on the reset road with no process given for a board that states none.
fn built_on_its_own(path: &Path, text: &str) -> Result<Outcome, String> {
    let std = reset::std_set(&root()).expect("the reset road's std reads");
    let (sources, module) = reset::sources_of(path, text, std).expect("the sources read");
    let name = path.display().to_string();
    reset::outcome(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs: example_prefs("led"),
            lock: None,
            settings: &Settings {
                process: None,
                locked: false,
                unlocked: false,
            },
        },
        None,
        &|_| {},
    )
    .map_err(|problems| render_problems(&problems))
}

/// A board's own process, from its `.process: TwoLayer`, in a temporary copy of the fixture
/// with `led.nsm`'s board edited by `edit`.
fn led_on(edit: impl Fn(&str) -> String) -> Result<Outcome, String> {
    let dir = netsmith_testkit::TempDir::new("reset-process");
    let folder = dir.path().join("process");
    std::fs::create_dir_all(&folder).expect("a folder");
    let text = std::fs::read_to_string(process_dir().join("led.nsm")).expect("a fixture");
    std::fs::write(folder.join("led.nsm"), edit(&text)).expect("written");
    let path = folder.join("led.nsm");
    let text = std::fs::read_to_string(&path).expect("reads");
    built_on_its_own(&path, &text)
}

/// JLCPCB's two-layer process as the old road built it for `examples/led.nsm` (its design file)
/// with the 1.6 mm the example states, which the new std's `TwoLayer` keeps when a board states
/// none.
pub fn two_layer() -> netsmith_core::Process {
    old_process("led").expect("the example has a process")
}

/// The members of JLCPCB's two-layer 1 oz process, std's `std::mfg::jlcpcb::TwoLayer` with
/// the provider std lists first, build the process [`two_layer`] gives (the old std's, which the
/// examples' design files hold), field by field.
#[test]
fn a_two_layer_process_in_the_language_is_the_one_two_layer_gives() {
    let outcome = led_on(str::to_string).unwrap_or_else(|e| panic!("{e}"));
    let process = outcome.boards[0]
        .design
        .process
        .clone()
        .expect("the board's process");
    let mine = serde_json::to_value(&process).expect("a process is JSON");
    let theirs = serde_json::to_value(two_layer()).expect("a process is JSON");
    let (serde_json::Value::Object(mine), serde_json::Value::Object(theirs)) = (&mine, &theirs)
    else {
        panic!("a process is an object");
    };
    let fields: std::collections::BTreeSet<&String> = mine.keys().chain(theirs.keys()).collect();
    let differ: Vec<String> = fields
        .into_iter()
        .filter(|f| mine.get(*f) != theirs.get(*f))
        .map(|f| format!("{f}: {:?} != {:?}", mine.get(f), theirs.get(f)))
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    assert_eq!(process, two_layer());
    assert!(!process.is_fictional());
}

#[test]
fn a_board_s_narrowings_and_choices_reach_its_process() {
    let outcome = led_on(|t| {
        t.replace(
            "    .process: TwoLayer\n",
            "    .process: TwoLayer\n    .process.min_track &= 0.15mm..\n    .process.stackup.thickness &= 1.2mm\n    .process.finish &= Finish::Enig\n    .process.stackup.mask_colour &= MaskColour::Black\n    .process.via_drill &= 0.3mm\n    .process.via_hole_pad_reach &= 0.2mm\n    .process.fictional &= true\n",
        )
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let p = outcome.boards[0].design.process.clone().expect("a process");
    assert_eq!(p.name, "TwoLayer");
    assert_eq!(p.min_track, 0.15);
    // A narrowing that asks for less than the house keeps the house's figure (P9 4.1 rule 2).
    assert_eq!(p.min_clearance, 0.1);
    assert_eq!(p.stackup.thickness, (1.2, 1.2));
    assert_eq!(p.finish, "ENIG");
    assert_eq!(p.stackup.mask_colour.as_deref(), Some("Black"));
    assert_eq!(p.via_drill, 0.3);
    assert_eq!(p.via_hole_pad_reach, Some(0.2));
    assert!(p.fictional && p.is_fictional());
}

#[test]
fn a_finish_the_house_does_not_offer_is_an_error() {
    let Err(refused) = led_on(|t| {
        t.replace(
            "    .process: TwoLayer\n",
            "    .process: TwoLayer\n    .process.finish &= Finish::Enepig\n",
        )
    }) else {
        panic!("Enepig is not offered");
    };
    assert!(refused.contains("`.finish` is Finish::Enepig"), "{refused}");
}

#[test]
fn a_board_with_no_process_gets_none() {
    let outcome = led_on(|t| t.replace("    .process: TwoLayer\n", ""))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(outcome.boards[0].design.process, None);
}

/// `led.nsm` with its process replaced by `process`, a type `defs` define beside the board.
fn led_with_process(defs: &str, process: &str) -> Result<Outcome, String> {
    led_on(|t| {
        format!(
            "{}\n{defs}\n",
            t.replace(
                "    .process: TwoLayer\n",
                &format!("    .process: {process}\n")
            )
        )
    })
}

#[test]
fn a_member_the_process_does_not_state_is_an_error_that_names_it() {
    let refused = match led_with_process("interface Bare provides TwoLayer { }", "Bare") {
        Ok(_) => panic!("Bare states no track"),
        Err(e) => e,
    };
    for member in [
        ".min_track",
        ".min_clearance",
        ".min_annular_ring",
        ".min_mask_bridge",
    ] {
        assert!(
            refused.contains(&format!("Bare states no `{member}`")),
            "{member}: {refused}"
        );
    }
}

#[test]
fn a_finish_left_several_variants_is_an_error() {
    let refused = match led_on(|t| {
        t.replace(
            "    .process: TwoLayer\n",
            "    .process: TwoLayer\n    .process.finish &= Finish::{Enig, Osp}\n",
        )
    }) {
        Ok(_) => panic!("two finishes"),
        Err(e) => e,
    };
    assert!(
        refused.contains("`.process.finish` is several variants"),
        "{refused}"
    );
}

/// The built-in checks of P9 4.1 rule 7: more than two layers state the inner copper and the
/// plane's hole clearance.
#[test]
fn a_process_of_more_than_two_layers_states_its_inner_copper() {
    let four = "interface Four provides TwoLayer {\n    .min_track &= 0.1mm..\n    .min_clearance &= 0.1mm..\n    .min_annular_ring &= 0.18mm..\n    .min_mask_bridge &= 0.13mm..\n}";
    // `TwoLayer` says 2 layers; a generic of its own says 4.
    let defs = format!(
        "{}\n",
        four.replace("provides TwoLayer", "provides Four4")
    ) + "generic Four4 provides Process {\n    .stackup.layers &= 4\n}\n";
    let refused = match led_with_process(&defs, "Four") {
        Ok(_) => panic!("four layers"),
        Err(e) => e,
    };
    assert!(
        refused.contains("has 4 copper layers and states no `.stackup.inner_copper`")
            && refused.contains("has 4 copper layers and states no `.min_plane_hole_clearance`"),
        "{refused}"
    );
}

/// `examples/four_layer.nsm` ported (`tests/fixtures/process/four_layer.nsm`), with its planes
/// as areas on their nets (P9 4.8), built on the reset road.
fn four_layer() -> Outcome {
    let path = process_dir().join("four_layer.nsm");
    let text = std::fs::read_to_string(&path).expect("the fixture reads");
    let std = reset::std_set(&root()).expect("the reset road's std reads");
    let (sources, module) = reset::sources_of(&path, &text, std).expect("the sources read");
    let name = path.display().to_string();
    reset::outcome(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs: example_prefs("four_layer"),
            lock: None,
            settings: &Settings {
                process: None,
                locked: false,
                unlocked: false,
            },
        },
        None,
        &|_| {},
    )
    .unwrap_or_else(|problems| panic!("{}", render_problems(&problems)))
}

/// A four-layer board with a ground plane and a 3.3 V plane builds the process and the nets
/// the old road builds for the same board (its design file from before the switch): its build-up
/// from the plies, and each inner layer a plane on the net its area is joined to.
#[test]
fn a_four_layer_board_with_planes_builds_the_old_roads_process_and_nets() {
    let outcome = four_layer();
    let mine = &outcome.boards[0].design;
    let committed = design_file::read(old_design("four_layer")).expect("the old road's design reads");
    let theirs = &committed[0];
    let (a, b) = (
        serde_json::to_value(&mine.process).expect("JSON"),
        serde_json::to_value(&theirs.process).expect("JSON"),
    );
    let (serde_json::Value::Object(a), serde_json::Value::Object(b)) = (&a, &b) else {
        panic!("a process is an object");
    };
    let fields: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let differ: Vec<String> = fields
        .into_iter()
        .filter(|f| a.get(*f) != b.get(*f))
        .map(|f| format!("{f}: {:?} != {:?}", a.get(f), b.get(f)))
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    assert_eq!(mine.process, theirs.process);
    let inner = mine.process.as_ref().and_then(|p| p.stackup.inner.as_ref());
    assert_eq!(
        inner.map(|i| i.planes().collect::<Vec<_>>()),
        Some(vec![(1, "GND"), (2, "3V3")])
    );
    // The same nets on the same pads, and no part for an area: no designator, no line of the
    // bill of materials.
    assert_eq!(mine.nets, theirs.nets);
    assert_eq!(
        mine.parts.iter().map(|p| &p.refdes).collect::<Vec<_>>(),
        theirs.parts.iter().map(|p| &p.refdes).collect::<Vec<_>>()
    );
    assert!(mine.parts.iter().all(|p| !p.path.contains("ground") && !p.path.contains("supply")));
    assert_eq!(mine.features.pours, theirs.features.pours);
}

/// On std's six-layer process, the areas a board states give each inner layer its use:
/// a plane on its net where an area is, a signal layer where none is (P9 4.8 rule 2).
#[test]
fn a_six_layer_board_gives_each_inner_layer_the_use_its_areas_state() {
    let outcome = four_layer_with(|t| {
        t.replace("jlcpcb::FourLayer", "jlcpcb::SixLayer")
            .replace(".process: FourLayer", ".process: SixLayer")
            .replace("Layer::Inner2", "Layer::Inner4")
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let process = outcome.boards[0].design.process.clone().expect("a process");
    assert_eq!(process.stackup.layers, 6);
    let inner = process.stackup.inner.expect("a build-up");
    assert_eq!(inner.dielectrics.len(), 5);
    assert_eq!(
        inner.layers,
        [
            netsmith_core::InnerUse::Plane("GND".to_string()),
            netsmith_core::InnerUse::Signal,
            netsmith_core::InnerUse::Signal,
            netsmith_core::InnerUse::Plane("3V3".to_string()),
        ]
    );
}

/// An inner layer with no area on it is a signal layer (P9 4.8 rule 2).
#[test]
fn an_inner_layer_with_no_area_is_a_signal_layer() {
    let dir = netsmith_testkit::TempDir::new("reset-areas");
    let folder = dir.path().join("process");
    std::fs::create_dir_all(&folder).expect("a folder");
    let text = std::fs::read_to_string(process_dir().join("four_layer.nsm")).expect("a fixture");
    let text = text
        .replace("    .supply: Plane { .layer &= Layer::Inner2 }\n", "")
        .replace("    .supply.copper ~ .output.pos\n", "");
    std::fs::write(folder.join("four_layer.nsm"), text).expect("written");
    let path = folder.join("four_layer.nsm");
    let text = std::fs::read_to_string(&path).expect("reads");
    let outcome = built_on_its_own(&path, &text).unwrap_or_else(|e| panic!("{e}"));
    let inner = outcome.boards[0]
        .design
        .process
        .clone()
        .and_then(|p| p.stackup.inner)
        .expect("a build-up");
    assert_eq!(
        inner.layers,
        [
            netsmith_core::InnerUse::Plane("GND".to_string()),
            netsmith_core::InnerUse::Signal
        ]
    );
}

#[test]
fn an_hdi_process_has_its_vias() {
    let jlcpcb = std::fs::read_to_string(root().join("std/mfg/jlcpcb.nsm")).expect("std");
    // The two-layer figures on an HDI generic: what matters is that its type provides
    // `HdiProcess`.
    let start = jlcpcb.find("generic TwoLayer").expect("TwoLayer");
    let end = start + jlcpcb[start..].find("\n}\n").expect("its end") + 3;
    let hdi = jlcpcb[start..end]
        .replace("generic TwoLayer provides Process", "generic Hdi2 provides HdiProcess")
        + "    \n";
    let hdi = hdi.replacen(
        "{\n",
        "{\n    .hdi_order &= 1\n    .buried_vias &= false\n    .laser_drill ?= 0.1mm\n    .laser_via_diameter ?= 0.25mm\n    .min_laser_drill &= 0.075mm..\n    .max_laser_drill &= 0mm..0.15mm\n    .min_hdi_via_ring &= 0.075mm..\n    .max_laser_aspect &= 0..1\n    .max_drill_aspect &= 0..16\n    .min_laser_dielectric &= 0.05mm..\n    .max_laser_dielectric &= 0mm..0.1mm\n    .min_buried_core &= 0.1mm..\n    .max_buried_drill &= 0mm..0.3mm\n    .min_track &= 0.1mm..\n    .min_clearance &= 0.1mm..\n    .min_annular_ring &= 0.18mm..\n    .min_mask_bridge &= 0.13mm..\n    .stackup.copper_weight &= 1\n",
        1,
    );
    let hdi = hdi + "interface Hdi2Jlc provides Hdi2 { }\n";
    let outcome = led_with_process(&hdi, "Hdi2").unwrap_or_else(|e| panic!("{e}"));
    let p = outcome.boards[0].design.process.clone().expect("a process");
    let hdi = p.hdi.expect("an HDI process has its vias");
    assert_eq!((hdi.order, hdi.buried), (1, false));
    assert_eq!((hdi.laser_drill, hdi.max_laser_drill), (0.1, 0.15));
    assert_eq!((hdi.max_laser_aspect, hdi.max_drill_aspect), (1.0, 16.0));
    assert_eq!(p.name, "Hdi2");
    // A process that does not provide `HdiProcess` has none.
    let plain = led_on(str::to_string).unwrap_or_else(|e| panic!("{e}"));
    assert!(plain.boards[0].design.process.as_ref().is_some_and(|p| p.hdi.is_none()));
}

// ---------------------------------------------------------------------------------------------
// The areas on nets (P9 4.8, `netsmith_realize`'s areas)
// ---------------------------------------------------------------------------------------------

/// The four-layer fixture in a temporary copy, its board edited by `edit`, on the reset road.
fn four_layer_with(edit: impl Fn(&str) -> String) -> Result<Outcome, String> {
    let dir = netsmith_testkit::TempDir::new("reset-areas");
    let folder = dir.path().join("process");
    std::fs::create_dir_all(&folder).expect("a folder");
    let text = std::fs::read_to_string(process_dir().join("four_layer.nsm")).expect("a fixture");
    std::fs::write(folder.join("four_layer.nsm"), edit(&text)).expect("written");
    let path = folder.join("four_layer.nsm");
    let text = std::fs::read_to_string(&path).expect("reads");
    let std = reset::std_set(&root()).expect("the reset road's std reads");
    let (sources, module) = reset::sources_of(&path, &text, std).expect("the sources read");
    let name = path.display().to_string();
    reset::outcome(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs: example_prefs("four_layer"),
            lock: None,
            settings: &Settings {
                process: None,
                locked: false,
                unlocked: false,
            },
        },
        None,
        &|_| {},
    )
    .map_err(|problems| render_problems(&problems))
}

/// The four-layer board with `lines` added to its body.
fn four_layer_plus(lines: &str) -> Result<Outcome, String> {
    four_layer_with(|t| {
        t.replace(
            "    .process: FourLayer\n",
            &format!("    .process: FourLayer\n{lines}"),
        )
    })
}

#[track_caller]
fn refused(outcome: Result<Outcome, String>, message: &str) {
    match outcome {
        Ok(_) => panic!("built, and should have said: {message}"),
        Err(e) => assert!(e.contains(message), "{message}\n{e}"),
    }
}

/// A pour of the reset road is the pour the old road makes of the same settings on its
/// process (`.process.top`, `std/mfg/stackup.nsm`'s `Pour`), and the old road's board with the
/// same pours has the same features.
#[test]
fn a_pour_is_the_old_roads_pour_of_the_same_settings() {
    let outcome = four_layer_plus(
        "    .top: Pour { .layer &= Layer::Top; .clearance &= 0.3mm..; .min_width &= 0.2mm..; .stitch_pitch &= ..8mm; .pads &= PadConnection::Solid }\n    .top.copper ~ .input.neg\n    .bottom: Pour { .layer &= Layer::Bottom; .thermal_gap &= 0.3mm..; .spoke_width &= 0.4mm.. }\n    .bottom.copper ~ .input.pos\n",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mine = &outcome.boards[0].design;
    let old = include_str!("fixtures/old-examples/four_layer.nsm")
        .replace(
            r#".process: FourLayer { .inner1.net &= "GND"; .inner2.net &= "3V3" }"#,
            r#".process: FourLayer { .inner1.net &= "GND"; .inner2.net &= "3V3"; .top.net &= "GND"; .top.clearance &= 0.3mm..; .top.min_width &= 0.2mm..; .top.stitch_pitch &= 0mm..8mm; .top.pads &= PadConnection::Solid; .bottom.net &= "VIN"; .bottom.thermal_gap &= 0.3mm..; .bottom.spoke_width &= 0.4mm.. }"#,
        )
        .replace(
            "import std::mfg::jlcpcb::FourLayer\n",
            "import std::mfg::jlcpcb::FourLayer\nimport std::mfg::stackup::PadConnection\n",
        );
    let theirs = netsmith_pipeline::legacy::build_with(
        "four_layer.nsm",
        &old,
        &netsmith_check::Loader::std(),
        &netsmith_solve::Catalogs::jlcpcb(),
        &netsmith_pipeline::Libraries::sample(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let theirs = &theirs[0].design;
    assert_eq!(theirs.features.pours.len(), 2, "the old road's pours");
    assert_eq!(mine.features.pours, theirs.features.pours);
    assert_eq!(mine.process, theirs.process);
    assert_eq!(mine.nets, theirs.nets);
}

#[test]
fn an_area_on_a_layer_the_process_does_not_have_is_an_error() {
    refused(
        four_layer_plus("    .third: Plane { .layer &= Layer::Inner3 }\n    .third.copper ~ .input.neg\n"),
        "FourLayerExample's process has 4 copper layers, so it has no Layer::Inner3",
    );
    // On two layers, as P9's table of errors writes it.
    refused(
        led_on(|t| {
            t.replace(
                "    .process: TwoLayer\n",
                "    .process: TwoLayer\n    .ground: Plane { .layer &= Layer::Inner1 }\n    .ground.copper ~ .supply.neg\n",
            )
        }),
        "LedExample's process has 2 copper layers, so it has no Layer::Inner1",
    );
}

#[test]
fn two_areas_on_one_layer_are_an_error() {
    refused(
        four_layer_plus("    .again: Plane { .layer &= Layer::Inner1 }\n    .again.copper ~ .output.pos\n"),
        "`.again` and `.ground` are both on Layer::Inner1, and a layer has one area",
    );
}

#[test]
fn a_plane_on_an_outer_layer_and_a_pour_on_an_inner_one_are_errors() {
    refused(
        four_layer_plus("    .top: Plane { .layer &= Layer::Top }\n    .top.copper ~ .input.neg\n"),
        "is a plane, on an inner layer, and Layer::Top is an outer one: make it a `Pour`",
    );
    refused(
        four_layer_with(|t| t.replace("    .supply: Plane {", "    .supply: Pour {")),
        "is a pour, on an outer layer, and Layer::Inner2 is an inner one: make it a `Plane`",
    );
}

/// P9 4.5 rule 2: an area's clearance and least width are held to the process's floor. The
/// built-in check reads `board(Process)`, so it takes part in the pick of the provider (P9 4.2
/// rule 3), and the message says no provider works because of it.
#[test]
fn an_area_under_the_process_s_floor_is_an_error() {
    refused(
        four_layer_plus(
            "    .top: Pour { .layer &= Layer::Top; .clearance &= 0.05mm.. }\n    .top.copper ~ .input.neg\n",
        ),
        "FourLayerExample.top: the area's clearance is 50um, under .process.min_clearance 100um",
    );
    refused(
        four_layer_plus(
            "    .top: Pour { .layer &= Layer::Top; .min_width &= 0.05mm.. }\n    .top.copper ~ .input.neg\n",
        ),
        "FourLayerExample.top: the area's least width is 50um, under .process.min_track 90um",
    );
}

#[test]
fn an_area_joined_to_no_net_is_an_error() {
    refused(
        four_layer_with(|t| t.replace("    .supply.copper ~ .output.pos\n", "")),
        "`.supply` is on no net of the board: join `.supply.copper` to a pin of its net",
    );
}

#[test]
fn a_plane_that_states_a_pour_s_setting_is_an_error() {
    refused(
        four_layer_with(|t| {
            t.replace(
                "    .ground: Plane { .layer &= Layer::Inner1 }",
                "    .ground: Plane { .layer &= Layer::Inner1; .thermal_gap &= 0.3mm.. }",
            )
        }),
        "`.ground` is a plane and states `.thermal_gap`, which the board model holds only for a pour so far",
    );
}

/// A module states an area of its own (P9 4.8 rule 4), on the net its copper is joined to.
#[test]
fn a_module_states_an_area_of_its_own() {
    let outcome = four_layer_with(|t| {
        t.replace(
            "    .vin ~ .regulator.vin\n",
            "    .vin ~ .regulator.vin\n    .shield: Pour { .layer &= Layer::Bottom }\n    .shield.copper ~ .vin.neg\n",
        )
    })
    .unwrap_or_else(|e| panic!("{e}"));
    let pours = &outcome.boards[0].design.features.pours;
    assert_eq!(
        pours.iter().map(|p| (p.layer.as_str(), p.net.as_str())).collect::<Vec<_>>(),
        [("bottom", "GND")]
    );
}
