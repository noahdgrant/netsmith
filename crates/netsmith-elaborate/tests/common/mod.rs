//! Helpers of the tests: the proof (`proof::...`) and the fixtures (`src::...`, from
//! `tests/fixtures/src`) as one source set, with the semantics crate's fixture catalogs read
//! by path, so there is one copy of them; checking it, with an inline test module `src::t`
//! beside it; and elaborating one board.

#![allow(dead_code)] // each test file uses some of the helpers

use std::path::{Path, PathBuf};

use netsmith_elaborate::{Choices, Elaborated, elaborate};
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

/// The fixtures' source folder, `tests/fixtures/src`.
pub fn fixtures_dir() -> PathBuf {
    manifest_dir().join("tests/fixtures/src")
}

fn from_dir(dir: &Path, prefix: &str) -> SourceSet {
    SourceSet::from_dir(dir, prefix).unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()))
}

/// The proof as `proof`, the fixtures as `src`, and the semantics crate's fixture catalogs
/// (`capacitor`, `inductor`, `resistor`).
pub fn sources() -> SourceSet {
    let mut set = from_dir(&spec_dir().join("proof"), "proof");
    let src = from_dir(&fixtures_dir(), "src");
    set.modules.extend(src.modules);
    let catalogs = manifest_dir().join("../netsmith-semantics/tests/fixtures/proof/catalogs");
    set.add_catalogs(&catalogs, CatalogOrigin::Std)
        .unwrap_or_else(|e| panic!("{} reads: {e}", catalogs.display()));
    set
}

/// The options of a check against the proof: `Part` is `proof::env::Part`, and `Mating` the
/// fixtures' `src::mating::Mating` (12 4.3.2).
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

/// Checks the proof and the fixtures with `src` beside them as the module `src::t`
/// (`src/t.nsm`), so a test's line numbers are its own.
pub fn with(src: &str) -> Checked {
    let mut set = sources();
    set.modules.insert(
        ModulePath::parse("src::t"),
        SourceFile {
            name: "src/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    check(&set, &options())
}

/// The definition `name` of the module `module` (`src::boards::buck`).
pub fn def(checked: &Checked, module: &str, name: &str) -> DefId {
    checked
        .program
        .def_named(&ModulePath::parse(module), name)
        .unwrap_or_else(|| panic!("no {name} in {module}"))
}

/// The fixture boards: each module of `src::boards` and its board.
pub const BOARDS: &[(&str, &str)] = &[
    ("src::boards::buck", "BuckSupply"),
    ("src::boards::buck_open", "BuckOpen"),
    ("src::boards::indicator", "Indicator"),
    ("src::boards::sensor_node", "SensorNode"),
];

/// Checks the fixtures, which must check clean, and elaborates the board `name` of `module`
/// with `choices`.
pub fn board(module: &str, name: &str, choices: &Choices) -> (Checked, Elaborated) {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, module, name);
    let done = elaborate(&checked, unit, choices);
    (checked, done)
}

/// Elaborates the board `name` of the inline module `src::t`, which must check clean.
pub fn board_with(src: &str, name: &str, choices: &Choices) -> (Checked, Elaborated) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "src::t", name);
    let done = elaborate(&checked, unit, choices);
    (checked, done)
}

/// The messages of a run's diagnostics, with their rule codes.
pub fn messages(done: &Elaborated) -> Vec<(String, &'static str)> {
    done.diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// The diagnostics of `rules` only, as `(message, rule)`.
pub fn mine(done: &Elaborated, rules: &[&str]) -> Vec<(String, &'static str)> {
    messages(done)
        .into_iter()
        .filter(|(_, r)| rules.contains(r))
        .collect()
}
