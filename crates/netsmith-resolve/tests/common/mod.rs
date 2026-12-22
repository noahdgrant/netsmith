//! Helpers of the tests (design section 7): the proof (`proof::...`), elaboration's fixtures
//! read by path (`src::...`, so there is one copy of them) and this crate's (`fx::...`, from
//! `tests/fixtures/fx`) as one source set; the semantics crate's fixture catalogs and this
//! crate's `led` catalog as std's (`CatalogOrigin::Std`), and this crate's `catalogs/` as the
//! project's; checking it, with an inline test module `fx::t` beside it; and resolving one
//! board.

#![allow(dead_code)] // each test file uses some of the helpers

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::{Preferences, Project, Resolved, resolve};
use netsmith_semantics::ids::DefId;
use netsmith_semantics::source::{ModulePath, SourceFile};
use netsmith_semantics::{CatalogOrigin, Checked, ItemPath, LangItems, Options, SourceSet, check};

pub fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `docs/spec`.
pub fn spec_dir() -> PathBuf {
    manifest_dir().join("../../docs/spec")
}

/// Elaboration's fixtures, `crates/netsmith-elaborate/tests/fixtures/src`.
pub fn elaborate_fixtures_dir() -> PathBuf {
    manifest_dir().join("../netsmith-elaborate/tests/fixtures/src")
}

/// This crate's fixtures, `tests/fixtures`.
pub fn fixtures_dir() -> PathBuf {
    manifest_dir().join("tests/fixtures")
}

fn from_dir(dir: &Path, prefix: &str) -> SourceSet {
    SourceSet::from_dir(dir, prefix).unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()))
}

fn add_catalogs(set: &mut SourceSet, dir: &Path, origin: CatalogOrigin) {
    set.add_catalogs(dir, origin)
        .unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()));
}

/// The proof as `proof`, elaboration's fixtures as `src` and this crate's as `fx`; as std's
/// catalogs the semantics crate's (`capacitor`, `inductor`, `resistor`, one row each) and
/// `led` (the proof has no LED), and as the project's this crate's `catalogs/`
/// (`capacitor`, `inductor`, `resistor`).
pub fn sources() -> SourceSet {
    let mut set = from_dir(&spec_dir().join("proof"), "proof");
    set.modules
        .extend(from_dir(&elaborate_fixtures_dir(), "src").modules);
    set.modules
        .extend(from_dir(&fixtures_dir().join("fx"), "fx").modules);
    let std = manifest_dir().join("../netsmith-semantics/tests/fixtures/proof/catalogs");
    add_catalogs(&mut set, &std, CatalogOrigin::Std);
    add_catalogs(
        &mut set,
        &fixtures_dir().join("std_catalogs"),
        CatalogOrigin::Std,
    );
    add_catalogs(
        &mut set,
        &fixtures_dir().join("catalogs"),
        CatalogOrigin::Project,
    );
    set
}

/// The options of a check against the proof: `Part` is `proof::env::Part`, and `Mating`
/// elaboration's `src::mating::Mating` (12 4.3.2).
pub fn options() -> Options {
    Options {
        lang: LangItems {
            mating: Some(ItemPath::new("src::mating", "Mating")),
            ..LangItems::proof()
        },
    }
}

/// Checks the proof and the fixtures.
pub fn check_fixtures() -> Checked {
    check(&sources(), &options())
}

/// Checks the proof and the fixtures with `src` beside them as the module `fx::t`
/// (`fx/t.nsm`), so a test's line numbers are its own.
pub fn with(src: &str) -> Checked {
    let mut set = sources();
    set.modules.insert(
        ModulePath::parse("fx::t"),
        SourceFile {
            name: "fx/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    check(&set, &options())
}

/// The definition `name` of the module `module` (`fx::boards::panel`).
pub fn def(checked: &Checked, module: &str, name: &str) -> DefId {
    checked
        .program
        .def_named(&ModulePath::parse(module), name)
        .unwrap_or_else(|| panic!("no {name} in {module}"))
}

/// Every fixture board: elaboration's and this crate's, each by its module and its name.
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

/// Checks the fixtures, which must check clean, and elaborates the board `name` of `module`
/// with no choices.
pub fn elaborate_board(module: &str, name: &str) -> (Checked, Elaborated) {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, module, name);
    let done = elaborate(&checked, unit, &Choices::none());
    (checked, done)
}

/// Checks the fixtures, which must check clean, and resolves the board `name` of `module`
/// with no lock and the default preferences.
pub fn resolve_board(module: &str, name: &str) -> (Checked, Resolved) {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, module, name);
    let done = resolve(&project(&checked), unit);
    (checked, done)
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

/// A resolve kept for the whole suite. A `Resolved` is not `Send` (the elaborated board keeps
/// a cache of `Rc`s in a `RefCell`), so it is only ever touched under its board's lock in
/// [`with_resolved`], which lets no reference to it out: its `Rc`s are never used by two
/// threads at once, which is what `Send` guards against.
struct Cached(Resolved);

// SAFETY: every access is under the `Mutex` of `with_resolved`, whose closure cannot return a
// reference into the resolve nor a clone of it (its result must be `Send`, and neither is).
unsafe impl Send for Cached {}

/// Calls `f` with the fixture board `name` of `module` (one of [`BOARDS`]), resolved once for
/// the whole suite with no lock and the default preferences: every
/// `its_rules_are_quiet_on_the_fixtures` reads the same resolve. Two tests that ask for one
/// board take turns.
pub fn with_resolved<R: Send>(module: &str, name: &str, f: impl FnOnce(&Resolved) -> R) -> R {
    static RESOLVED: [Mutex<Option<Cached>>; BOARDS.len()] =
        [const { Mutex::new(None) }; BOARDS.len()];
    let i = BOARDS
        .iter()
        .position(|&(m, n)| m == module && n == name)
        .unwrap_or_else(|| panic!("{module}::{name} is no fixture board"));
    // A test that failed holding the lock leaves the resolve as it was: read it still.
    let mut slot = RESOLVED[i].lock().unwrap_or_else(|e| e.into_inner());
    let done = slot.get_or_insert_with(|| {
        let checked = fixtures();
        Cached(resolve(&project(checked), def(checked, module, name)))
    });
    f(&done.0)
}

/// Resolves the board `name` of the inline module `fx::t`, which must check clean.
pub fn resolve_with(src: &str, name: &str) -> (Checked, Resolved) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "fx::t", name);
    let done = resolve(&project(&checked), unit);
    (checked, done)
}

/// The messages of a resolve's diagnostics, with their rule codes.
pub fn messages(done: &Resolved) -> Vec<(String, &'static str)> {
    done.diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// The diagnostics of `rules` only, as `(message, rule)`.
pub fn mine(done: &Resolved, rules: &[&str]) -> Vec<(String, &'static str)> {
    messages(done)
        .into_iter()
        .filter(|(_, r)| rules.contains(r))
        .collect()
}
