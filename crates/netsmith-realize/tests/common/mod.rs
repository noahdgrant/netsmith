//! Helpers of the tests (design 6.4), over two source sets:
//!
//! - **the fixtures:** the proof (`proof::...`), elaboration's fixtures (`src::...`) and
//!   resolve's (`fx::...`), read where those crates keep them so there is one copy, with the
//!   catalogs as resolve's tests have them;
//! - **the new std and the ports:** `std-next/` as `std` with its catalogs, as the reset road
//!   loads it, and this crate's ported examples (`ports::...`, `tests/fixtures/ports`).
//!
//! Each is checked once, with an inline test module beside it (`ports::t`); a board is
//! resolved and realized from either.

#![allow(dead_code)] // each test file uses some of the helpers

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use netsmith_core::Process;
use netsmith_realize::{Held, Realized, realize};
use netsmith_resolve::model::LockedPick;
use netsmith_resolve::{BoardLock, Preferences, Project, Resolved, resolve};
use netsmith_semantics::ids::DefId;
use netsmith_semantics::source::{ModulePath, SourceFile};
use netsmith_semantics::{
    CatalogOrigin, Checked, Diagnostic, ItemPath, LangItems, Options, SourceSet, check,
};

pub fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The proof of the spec, `docs/spec/proof`: std, in these tests.
pub fn proof_dir() -> PathBuf {
    manifest_dir().join("../../docs/spec/proof")
}

/// Elaboration's fixtures, `crates/netsmith-elaborate/tests/fixtures/src`.
pub fn elaborate_fixtures_dir() -> PathBuf {
    manifest_dir().join("../netsmith-elaborate/tests/fixtures/src")
}

/// Resolve's fixtures, `crates/netsmith-resolve/tests/fixtures`.
pub fn resolve_fixtures_dir() -> PathBuf {
    manifest_dir().join("../netsmith-resolve/tests/fixtures")
}

/// This crate's fixtures, `tests/fixtures`.
pub fn fixtures_dir() -> PathBuf {
    manifest_dir().join("tests/fixtures")
}

/// The ported examples and their parts, `tests/fixtures/ports`.
pub fn ports_dir() -> PathBuf {
    fixtures_dir().join("ports")
}

/// The ported examples that are project folders, `tests/fixtures/projects`: each its `src/`
/// and its `catalogs/`. Not under `ports/`, which the reset road reads whole as one folder of
/// modules (`netsmith_pipeline::reset::sources_of`).
pub fn projects_dir() -> PathBuf {
    fixtures_dir().join("projects")
}

/// The new std, `std-next/`, which the reset road loads as `std`.
pub fn std_next_dir() -> PathBuf {
    manifest_dir().join("../../std-next")
}

/// The source files that are std in these tests, which `tests/std_names.rs` reads: the new std,
/// the proof, both stages' fixtures and the ports.
pub fn std_dirs() -> Vec<PathBuf> {
    vec![
        std_next_dir(),
        proof_dir(),
        elaborate_fixtures_dir(),
        resolve_fixtures_dir().join("fx"),
        ports_dir(),
    ]
}

fn from_dir(dir: &Path, prefix: &str) -> SourceSet {
    SourceSet::from_dir(dir, prefix).unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()))
}

fn add_catalogs(set: &mut SourceSet, dir: &Path, origin: CatalogOrigin) {
    set.add_catalogs(dir, origin)
        .unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()));
}

/// The proof as `proof`, elaboration's fixtures as `src` and resolve's as `fx`; as std's
/// catalogs the semantics crate's (`capacitor`, `inductor`, `resistor`, one row each) and
/// resolve's `led`, and as the project's resolve's `catalogs/`.
pub fn sources() -> SourceSet {
    let mut set = from_dir(&proof_dir(), "proof");
    set.modules
        .extend(from_dir(&elaborate_fixtures_dir(), "src").modules);
    set.modules
        .extend(from_dir(&resolve_fixtures_dir().join("fx"), "fx").modules);
    let std = manifest_dir().join("../netsmith-semantics/tests/fixtures/proof/catalogs");
    add_catalogs(&mut set, &std, CatalogOrigin::Std);
    add_catalogs(
        &mut set,
        &resolve_fixtures_dir().join("std_catalogs"),
        CatalogOrigin::Std,
    );
    add_catalogs(
        &mut set,
        &resolve_fixtures_dir().join("catalogs"),
        CatalogOrigin::Project,
    );
    set
}

/// The new std as `std` with its catalogs (`std-next/catalogs`), as the reset road loads it
/// (`netsmith_pipeline::reset::std_set`).
fn std_next_sources() -> SourceSet {
    let mut set = from_dir(&std_next_dir(), "std");
    add_catalogs(
        &mut set,
        &std_next_dir().join("catalogs"),
        CatalogOrigin::Std,
    );
    set
}

/// The new std ([`std_next_sources`]) and the ports as `ports`. A project folder
/// ([`projects_dir`]) is checked on its own ([`port_set`]).
pub fn std_sources() -> SourceSet {
    let mut set = std_next_sources();
    set.modules.extend(from_dir(&ports_dir(), "ports").modules);
    set
}

/// The new std and the project folder `projects/<folder>` as the reset road loads a project's
/// `src/main.nsm` (`netsmith_pipeline::reset::sources_of`): its `src/` as the module root
/// `src`, and its `catalogs/` as the project's rows.
pub fn project_sources(folder: &str) -> SourceSet {
    let mut set = std_next_sources();
    let dir = projects_dir().join(folder);
    set.modules
        .extend(from_dir(&dir.join("src"), "src").modules);
    if dir.join("catalogs").is_dir() {
        add_catalogs(&mut set, &dir.join("catalogs"), CatalogOrigin::Project);
    }
    set
}

/// The checked set of the port `stem` (one of [`PORTS`]): [`ports`] for a port of one file,
/// and for a project folder (`power_manifold_charger/src/main`, `enclosure_sensor/enclosure_sensor`,
/// [`projects_dir`]) its own, [`project_sources`], checked once for the whole suite (it must
/// check clean).
pub fn port_set(stem: &str) -> &'static Checked {
    static SETS: OnceLock<std::sync::Mutex<BTreeMap<String, &'static Checked>>> = OnceLock::new();
    let Some((folder, _)) = stem
        .split_once('/')
        .filter(|(folder, _)| projects_dir().join(folder).is_dir())
    else {
        return ports();
    };
    let mut sets = SETS.get_or_init(Default::default).lock().expect("the sets");
    sets.entry(folder.to_string()).or_insert_with(|| {
        let checked = check(&project_sources(folder), &std_options());
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        Box::leak(Box::new(checked))
    })
}

/// The options of a check against the new std: `Part`, `Board` and `Mating` std's.
pub fn std_options() -> Options {
    Options {
        lang: LangItems::std(),
    }
}

/// The new std and the ports, checked once for the whole suite (they must check clean).
pub fn ports() -> &'static Checked {
    static CHECKED: OnceLock<Checked> = OnceLock::new();
    CHECKED.get_or_init(|| {
        let checked = check(&std_sources(), &std_options());
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        checked
    })
}

/// Checks the new std and the ports with `src` beside them as the module `ports::t`
/// (`ports/t.nsm`), so a test's line numbers are its own.
pub fn with_std(src: &str) -> Checked {
    let mut set = std_sources();
    set.modules.insert(
        ModulePath::parse("ports::t"),
        SourceFile {
            name: "ports/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    check(&set, &std_options())
}

/// The options of a check against the proof: `Part` is `proof::env::Part`, and `Mating`
/// elaboration's `src::mating::Mating` (12 4.3.2), as resolve's tests have them.
pub fn options() -> Options {
    Options {
        lang: LangItems {
            mating: Some(ItemPath::new("src::mating", "Mating")),
            ..LangItems::proof()
        },
    }
}

/// Checks the proof, the fixtures and the ports.
pub fn check_fixtures() -> Checked {
    check(&sources(), &options())
}

/// The fixtures checked once for the whole suite (they must check clean).
pub fn fixtures() -> &'static Checked {
    static CHECKED: OnceLock<Checked> = OnceLock::new();
    CHECKED.get_or_init(|| {
        let checked = check_fixtures();
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        checked
    })
}

/// Checks the fixtures with `src` beside them as the module `ports::t` (`ports/t.nsm`), so a
/// test's line numbers are its own.
pub fn with(src: &str) -> Checked {
    let mut set = sources();
    set.modules.insert(
        ModulePath::parse("ports::t"),
        SourceFile {
            name: "ports/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    check(&set, &options())
}

/// The definition `name` of the module `module` (`ports::led`).
pub fn def(checked: &Checked, module: &str, name: &str) -> DefId {
    checked
        .program
        .def_named(&ModulePath::parse(module), name)
        .unwrap_or_else(|| panic!("no {name} in {module}"))
}

/// The ported examples (design 6.1), each by its module, its board and its example's stem
/// (`examples/<stem>.nsm`, whose committed `<stem>.design.json` the parity test reads). The
/// stem of an example in a folder is its path (`enclosure_sensor/enclosure_sensor`); a
/// project folder's port is `projects/<folder>/src`, in a set of its own ([`port_set`]), so its
/// module is `src::<file>` (`src::main`).
pub const PORTS: &[(&str, &str, &str)] = &[
    ("ports::led", "LedExample", "led"),
    (
        "ports::linear_regulator",
        "RegulatorExample",
        "linear_regulator",
    ),
    (
        "ports::status_indicator",
        "IndicatorExample",
        "status_indicator",
    ),
    (
        "ports::buck_converter",
        "BuckConverterExample",
        "buck_converter",
    ),
    ("ports::led_panel", "LedTile", "led_panel"),
    ("ports::two_boards", "TwoBoards", "two_boards"),
    (
        "ports::carrier_and_cards",
        "CarrierAndCards",
        "carrier_and_cards",
    ),
    (
        "src::enclosure_sensor",
        "EnclosureSensor",
        "enclosure_sensor/enclosure_sensor",
    ),
    (
        "src::main",
        "PowerManifoldCharger",
        "power_manifold_charger/src/main",
    ),
    ("ports::four_layer", "FourLayerExample", "four_layer"),
    ("ports::six_layer", "SixLayerExample", "six_layer"),
    ("ports::ten_layer", "TenLayerExample", "ten_layer"),
    (
        "ports::outline_and_pours",
        "OutlineAndPours",
        "outline_and_pours",
    ),
    ("src::two_buck", "TwoBuck", "two_buck/two_buck"),
    (
        "src::schematic_bench",
        "SchematicBench",
        "schematic_bench/schematic_bench",
    ),
    ("src::main", "Rp2350Minimal", "rp2350_minimal/src/main"),
    (
        "src::main",
        "EasyduinoEsp32s3",
        "easyduino_esp32s3/src/main",
    ),
    ("src::main", "Orbit", "orbit/src/main"),
];

/// The port of [`PORTS`] whose stem is `stem`.
pub fn port(stem: &str) -> (&'static str, &'static str, &'static str) {
    *PORTS
        .iter()
        .find(|p| p.2 == stem)
        .unwrap_or_else(|| panic!("no port {stem}"))
}

/// The stems of [`PORTS`], in its order.
pub fn port_stems() -> Vec<&'static str> {
    PORTS.iter().map(|p| p.2).collect()
}

/// `each_port!(mod name = check)` is the module `name` with one test per port of [`PORTS`],
/// named after it (`name::orbit`), that calls `check` of the file with the port: nextest runs
/// each test in a process of its own, so a test of every port in one is as long as all of
/// them together (AGENTS.md: under about two minutes a test). Its `every_port_has_its_test`
/// holds the list to [`PORTS`].
macro_rules! each_port {
    ($(#[$attr:meta])* mod $name:ident = $check:ident) => {
        $(#[$attr])*
        mod $name {
            $crate::common::each_port!(@tests $check:
                led "led",
                linear_regulator "linear_regulator",
                status_indicator "status_indicator",
                buck_converter "buck_converter",
                led_panel "led_panel",
                two_boards "two_boards",
                carrier_and_cards "carrier_and_cards",
                enclosure_sensor "enclosure_sensor/enclosure_sensor",
                power_manifold_charger "power_manifold_charger/src/main",
                four_layer "four_layer",
                six_layer "six_layer",
                ten_layer "ten_layer",
                outline_and_pours "outline_and_pours",
                two_buck "two_buck/two_buck",
                schematic_bench "schematic_bench/schematic_bench",
                rp2350_minimal "rp2350_minimal/src/main",
                easyduino_esp32s3 "easyduino_esp32s3/src/main",
                orbit "orbit/src/main",
            );
        }
    };
    (@tests $check:ident: $($port:ident $stem:literal,)*) => {
        $(
            #[test]
            fn $port() {
                super::$check($crate::common::port($stem));
            }
        )*

        #[test]
        fn every_port_has_its_test() {
            assert_eq!($crate::common::port_stems(), [$($stem),*]);
        }
    };
}
pub(crate) use each_port;

/// Every fixture board of the two stages (design 6.3): elaboration's and resolve's, each by
/// its module and its name, as resolve's tests list them.
pub const BOARDS: &[(&str, &str)] = &[
    ("src::boards::buck", "BuckSupply"),
    ("src::boards::buck_open", "BuckOpen"),
    ("src::boards::indicator", "Indicator"),
    ("src::boards::sensor_node", "SensorNode"),
    ("src::boards::pair", "Pair"),
    ("src::boards::pair", "Stack"),
    ("fx::boards::buck_load", "BuckLoad"),
    ("fx::boards::buck_tps", "BuckTps"),
    ("fx::boards::indicator_led", "Indicator"),
    ("fx::boards::logger", "Logger"),
    ("fx::boards::panel", "Panel"),
];

/// A project of `checked` with no lock and the default preferences.
pub fn project(checked: &Checked) -> Project<'_> {
    Project {
        checked,
        prefs: Preferences::default(),
        lock: None,
        locked: false,
    }
}

/// The checked set a module is in: the ports' (`ports::...`) are checked with the new std, every
/// other with the fixtures.
pub fn set_of(module: &str) -> &'static Checked {
    if module.starts_with("ports::") {
        ports()
    } else {
        fixtures()
    }
}

/// Resolves the board `name` of `module` in its set ([`set_of`]), with no lock and the default
/// preferences.
pub fn resolve_board(module: &str, name: &str) -> Resolved {
    let checked = set_of(module);
    resolve(&project(checked), def(checked, module, name))
}

/// The part numbers of `examples/<stem>.lock.toml`, by path: the `mpn = "..."` under each
/// `[<Board>.parts."<path>"]` header. The old lock records no manufacturer (ADR 0143), so the
/// ports hold these part numbers by path with none, and prefer them as well.
pub fn example_picks(stem: &str) -> BTreeMap<String, String> {
    let path = manifest_dir().join(format!("../../examples/{stem}.lock.toml"));
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{} reads: {e}", path.display()));
    let mut picks = BTreeMap::new();
    let mut part = None;
    for line in text.lines() {
        if line.starts_with('[') {
            part = line
                .split_once(".parts.\"")
                .and_then(|(_, rest)| rest.strip_suffix("\"]"))
                .map(str::to_string);
        } else if let (Some(p), Some(mpn)) = (&part, line.strip_prefix("mpn = \"")) {
            picks.insert(p.clone(), mpn.trim_end_matches('"').to_string());
        }
    }
    picks
}

/// Resolves the ported example `name` of `module` holding, and preferring, the part numbers
/// its example's lock records (`stem`, one of [`PORTS`]; 08 4.4.1). Each port is resolved once
/// for the whole suite: the tests that read it share it, and one waits for another that
/// resolves it.
pub fn resolve_port(module: &str, name: &str, stem: &str) -> &'static Resolved {
    type Cell = &'static OnceLock<Resolved>;
    type Cache = std::sync::Mutex<BTreeMap<(String, String, String), Cell>>;
    static RESOLVED: OnceLock<Cache> = OnceLock::new();
    let key = (module.to_string(), name.to_string(), stem.to_string());
    let cell: Cell = *RESOLVED
        .get_or_init(Default::default)
        .lock()
        .expect("no test panicked holding the cache")
        .entry(key)
        .or_insert_with(|| Box::leak(Box::new(OnceLock::new())));
    cell.get_or_init(|| resolve_port_once(module, name, stem))
}

fn resolve_port_once(module: &str, name: &str, stem: &str) -> Resolved {
    let checked = port_set(stem);
    let picks = example_picks(stem);
    // By path as well as by part number: a preferred list ranks one part number above another
    // for every part (`power_manifold_charger`'s 100 nF capacitors are of two rows).
    let lock = BoardLock {
        picks: picks
            .iter()
            .map(|(path, mpn)| {
                let pick = LockedPick {
                    manufacturer: None,
                    mpn: mpn.clone(),
                    count: None,
                    held: None,
                };
                (path.clone(), pick)
            })
            .collect(),
        ..BoardLock::default()
    };
    let project = Project {
        prefs: Preferences {
            preferred: picks.into_values().map(|mpn| (None, mpn)).collect(),
            ..Preferences::default()
        },
        lock: Some(&lock),
        ..project(checked)
    };
    resolve(&project, def(checked, module, name))
}

/// Resolves and realizes the ported example `name` of `module` preferring the part numbers its
/// example's lock records (`stem`), with no designators held and no process.
pub fn realize_port(
    module: &str,
    name: &str,
    stem: &str,
) -> (&'static Resolved, Result<Vec<Realized>, Vec<Diagnostic>>) {
    let done = resolve_port(module, name, stem);
    let realized = realize(port_set(stem), done, &Held::new(), None);
    (done, realized)
}

/// Resolves the board `name` of the inline module `ports::t` beside the fixtures, which must
/// check clean.
pub fn resolve_with(src: &str, name: &str) -> (Checked, Resolved) {
    resolve_checked(with(src), name)
}

/// Resolves the board `name` of the inline module `ports::t` beside the new std and the ports,
/// which must check clean.
pub fn resolve_with_std(src: &str, name: &str) -> (Checked, Resolved) {
    resolve_checked(with_std(src), name)
}

fn resolve_checked(checked: Checked, name: &str) -> (Checked, Resolved) {
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "ports::t", name);
    let done = resolve(&project(&checked), unit);
    (checked, done)
}

/// The messages of diagnostics, with their rule codes.
pub fn messages(diagnostics: &[Diagnostic]) -> Vec<(String, &'static str)> {
    diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// The resolve's errors, with their rule codes.
pub fn errors(done: &Resolved) -> Vec<(String, &'static str)> {
    messages(
        &done
            .diagnostics
            .iter()
            .filter(|d| d.severity == netsmith_semantics::Severity::Error)
            .cloned()
            .collect::<Vec<_>>(),
    )
}

/// Resolves and realizes the board `name` of `module` in its set, with no designators
/// held and no process.
pub fn realize_board(
    module: &str,
    name: &str,
) -> (Resolved, Result<Vec<Realized>, Vec<Diagnostic>>) {
    realize_board_with(module, name, &Held::new(), None)
}

/// Resolves and realizes the board `name` of `module` in its set with `held` and
/// `process`.
pub fn realize_board_with(
    module: &str,
    name: &str,
    held: &Held,
    process: Option<&Process>,
) -> (Resolved, Result<Vec<Realized>, Vec<Diagnostic>>) {
    let done = resolve_board(module, name);
    let realized = realize(set_of(module), &done, held, process);
    (done, realized)
}

/// Resolves and realizes the board `name` of the inline module `ports::t`, which must check
/// clean and resolve with no error, with `held` and no process.
pub fn realize_with(src: &str, name: &str, held: &Held) -> Result<Vec<Realized>, Vec<Diagnostic>> {
    let (checked, done) = resolve_with(src, name);
    assert!(done.is_ok(), "{:?}", errors(&done));
    realize(&checked, &done, held, None)
}

/// Resolves and realizes the board `name` of the inline module `ports::t` beside the new std
/// and the ports, which must check clean and resolve with no error, with `held` and no process.
pub fn realize_with_std(
    src: &str,
    name: &str,
    held: &Held,
) -> Result<Vec<Realized>, Vec<Diagnostic>> {
    let (checked, done) = resolve_with_std(src, name);
    assert!(done.is_ok(), "{:?}", errors(&done));
    realize(&checked, &done, held, None)
}
