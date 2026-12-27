//! std and every example lint with no finding: every file of std, each example file on its own
//! as `netsmith project lint FILE` lints it, and each example project's `src/` folder whole.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use netsmith_lint::Lint;
use netsmith_lint::Project;
use netsmith_pipeline::{sources, std_lib};
use netsmith_semantics::SourceSet;
use netsmith_semantics::source::ModulePath;

fn std_set() -> SourceSet {
    std_lib::std_sources().unwrap_or_else(|e| panic!("{e}"))
}

/// Every file of std lints with no finding.
#[test]
fn every_std_file_lints_clean() {
    let set = std_set();
    let files: Vec<ModulePath> = set
        .modules
        .keys()
        .filter(|p| p.segments().first().map(String::as_str) == Some(std_lib::STD))
        .cloned()
        .collect();
    assert!(files.len() > 10, "only {} std files", files.len());
    let options = std_lib::options();
    let project = Project {
        sources: &set,
        options: &options,
        files,
        whole: false,
        off: BTreeSet::new(),
    };
    let found = netsmith_lint::lint(&project).unwrap_or_else(|e| panic!("{e}"));
    let found: Vec<String> = found.iter().map(Lint::render).collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// The findings of the files `files` of the folder of `first`, loaded as the build loads
/// `first`.
fn lint_folder(first: &Path, files: &[PathBuf]) -> Vec<String> {
    let text = std::fs::read_to_string(first).unwrap();
    let (set, module) = sources::sources_of(first, &text, std_set()).unwrap_or_else(|e| panic!("{e}"));
    let prefix = &module.segments()[0];
    let modules: Vec<ModulePath> = files
        .iter()
        .map(|f| {
            ModulePath(vec![
                prefix.clone(),
                f.file_stem().unwrap().to_string_lossy().into_owned(),
            ])
        })
        .collect();
    let options = std_lib::options();
    let project = Project {
        sources: &set,
        options: &options,
        files: modules,
        whole: true,
        off: BTreeSet::new(),
    };
    let found = netsmith_lint::lint(&project).unwrap_or_else(|e| panic!("{}: {e}", first.display()));
    found.iter().map(Lint::render).collect()
}

fn sources_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|e| e == "nsm")
                && !p.to_string_lossy().ends_with(".physical.nsm")
        })
        .collect();
    out.sort();
    out
}

/// Every example file, each on its own as `netsmith project lint FILE` lints it.
#[test]
fn every_example_file_lints_clean() {
    let mut found = Vec::new();
    let ports = sources_in(&examples());
    assert!(ports.len() > 5);
    for port in &ports {
        found.extend(lint_folder(port, std::slice::from_ref(port)));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Every example project, its `src/` folder whole, as `netsmith project lint` lints it.
#[test]
fn every_example_project_lints_clean() {
    let mut found = Vec::new();
    let mut projects: Vec<PathBuf> = std::fs::read_dir(examples())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("netsmith.toml").is_file())
        .collect();
    projects.sort();
    assert!(projects.len() >= 3);
    for project in &projects {
        let files = sources_in(&project.join("src"));
        found.extend(lint_folder(&files[0], &files));
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
