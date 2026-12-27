//! The build (`netsmith_pipeline::stages`) for the tests of the writers that write the
//! language (`docs/research/switch-plan.md`, J): a file checked as a build checks it, with
//! std and the folders beside it, and a board built through it.

use std::path::Path;

use netsmith_pipeline::stages::Road;
use netsmith_pipeline::stages::Settings;
use netsmith_pipeline::{Outcome, render_problems};
use netsmith_resolve::{Preferences, Project, Resolved, resolve};
use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{Checked, Severity, check};

/// The file at `path` checked: the new std, its folder as a module root, and
/// the `catalogs/` beside that folder. With the file's module.
pub fn checked_in(path: &Path) -> (Checked, ModulePath) {
    let std = netsmith_pipeline::std_lib::std_sources().expect("std reads");
    let text = std::fs::read_to_string(path).expect("the source reads");
    let (sources, module) =
        netsmith_pipeline::sources::sources_of(path, &text, std).expect("the sources read");
    (
        check(&sources, &netsmith_pipeline::std_lib::options()),
        module,
    )
}

/// [`checked_in`], without the module.
pub fn checked(path: &Path) -> Checked {
    checked_in(path).0
}

/// The board `name` of the file at `path`, checked clean and resolved with the
/// default preferences, and the errors of the resolve, each its message.
pub fn resolved(path: &Path, name: &str) -> (Resolved, Vec<String>) {
    let (checked, module) = checked_in(path);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let def = checked
        .program
        .def_named(&module, name)
        .unwrap_or_else(|| panic!("no {name} in {}", path.display()));
    let project = Project {
        checked: &checked,
        prefs: Preferences::default(),
        lock: None,
        locked: false,
    };
    let done = resolve(&project, def);
    let errors = done
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect();
    (done, errors)
}

/// The file at `path` built with the default settings and no KiCad library;
/// the problems rendered when it fails.
pub fn built(path: &Path) -> Result<Outcome, String> {
    let std = netsmith_pipeline::std_lib::std_sources().expect("std reads");
    let text = std::fs::read_to_string(path).expect("the source reads");
    let (sources, module) =
        netsmith_pipeline::sources::sources_of(path, &text, std).expect("the sources read");
    let name = path.display().to_string();
    netsmith_pipeline::stages::outcome(
        &Road {
            name: &name,
            sources: &sources,
            module: &module,
            prefs: Preferences::default(),
            lock: None,
            settings: &Settings::default(),
        },
        None,
        &|_| {},
    )
    .map_err(|problems| render_problems(&problems))
}
