//! Helpers of the tests (design 6.4): the proof (`proof::...`), elaboration's fixtures (`src::...`)
//! and resolve's (`fx::...`), read where those crates keep them so there is one copy, and this
//! crate's ported examples (`ports::...`, `tests/fixtures/ports`) as one source set; the
//! catalogs as resolve's tests have them, and the rows the ports add (`tests/fixtures/catalogs`)
//! as the project's; checking it, with an inline test module `ports::t` beside it; resolving
//! one board; and realizing it.

#![allow(dead_code)] // each test file uses some of the helpers

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use netsmith_core::Process;
use netsmith_realize::{Held, Realized, realize};
use netsmith_resolve::{Preferences, Project, Resolved, resolve};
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

/// The source files that are std in these tests, which `tests/std_names.rs` reads: the proof,
/// both stages' fixtures and the ports.
pub fn std_dirs() -> Vec<PathBuf> {
    vec![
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

/// The proof as `proof`, elaboration's fixtures as `src`, resolve's as `fx` and the ports as
/// `ports`; as std's catalogs the semantics crate's (`capacitor`, `inductor`, `resistor`, one
/// row each) and resolve's `led`, and as the project's resolve's `catalogs/` with this crate's
/// rows added (`tests/fixtures/catalogs`: the rows the ports were picked as that those lack).
pub fn sources() -> SourceSet {
    let mut set = from_dir(&proof_dir(), "proof");
    set.modules
        .extend(from_dir(&elaborate_fixtures_dir(), "src").modules);
    set.modules
        .extend(from_dir(&resolve_fixtures_dir().join("fx"), "fx").modules);
    set.modules.extend(from_dir(&ports_dir(), "ports").modules);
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
    add_rows(&mut set, &fixtures_dir().join("catalogs"));
    set
}

/// Adds the rows of each file of `dir` to the project's file of its family, which must have
/// the same header: a family has one project file (13), and resolve's rows stay where they are.
fn add_rows(set: &mut SourceSet, dir: &Path) {
    let mut mine = SourceSet::default();
    add_catalogs(&mut mine, dir, CatalogOrigin::Project);
    for file in mine.catalogs {
        let into = set
            .catalogs
            .iter_mut()
            .find(|c| c.family == file.family && c.origin == CatalogOrigin::Project)
            .unwrap_or_else(|| panic!("no project file of the {} family", file.family));
        let (header, rows) = file.text.split_once('\n').expect("a header line");
        assert_eq!(into.text.lines().next(), Some(header), "{}", file.family);
        if !into.text.ends_with('\n') {
            into.text.push('\n');
        }
        into.text.push_str(rows);
    }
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
/// (`examples/<stem>.nsm`, whose committed `<stem>.design.json` the parity test reads).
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
];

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

/// Resolves the board `name` of `module` in the fixtures, with no lock and the default
/// preferences.
pub fn resolve_board(module: &str, name: &str) -> Resolved {
    let checked = fixtures();
    resolve(&project(checked), def(checked, module, name))
}

/// The part numbers of `examples/<stem>.lock.toml`, by path: the `mpn = "..."` under each
/// `[<Board>.parts."<path>"]` header. The old lock records no manufacturer, so a lock of the
/// new path cannot be made from it (ADR 0143); the ports prefer these part numbers instead.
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

/// Resolves the ported example `name` of `module` preferring the part numbers its example's
/// lock records (`stem`, one of [`PORTS`]; 08 4.4.1).
pub fn resolve_port(module: &str, name: &str, stem: &str) -> Resolved {
    let checked = fixtures();
    let project = Project {
        prefs: Preferences {
            preferred: example_picks(stem)
                .into_values()
                .map(|mpn| (None, mpn))
                .collect(),
            ..Preferences::default()
        },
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
) -> (Resolved, Result<Vec<Realized>, Vec<Diagnostic>>) {
    let done = resolve_port(module, name, stem);
    let realized = realize(fixtures(), &done, &Held::new(), None);
    (done, realized)
}

/// Resolves the board `name` of the inline module `ports::t`, which must check clean.
pub fn resolve_with(src: &str, name: &str) -> (Checked, Resolved) {
    let checked = with(src);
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

/// Resolves and realizes the board `name` of `module` in the fixtures, with no designators
/// held and no process.
pub fn realize_board(
    module: &str,
    name: &str,
) -> (Resolved, Result<Vec<Realized>, Vec<Diagnostic>>) {
    realize_board_with(module, name, &Held::new(), None)
}

/// Resolves and realizes the board `name` of `module` in the fixtures with `held` and
/// `process`.
pub fn realize_board_with(
    module: &str,
    name: &str,
    held: &Held,
    process: Option<&Process>,
) -> (Resolved, Result<Vec<Realized>, Vec<Diagnostic>>) {
    let done = resolve_board(module, name);
    let realized = realize(fixtures(), &done, held, process);
    (done, realized)
}

/// Resolves and realizes the board `name` of the inline module `ports::t`, which must check
/// clean and resolve with no error, with `held` and no process.
pub fn realize_with(src: &str, name: &str, held: &Held) -> Result<Vec<Realized>, Vec<Diagnostic>> {
    let (checked, done) = resolve_with(src, name);
    assert!(done.is_ok(), "{:?}", errors(&done));
    realize(&checked, &done, held, None)
}
