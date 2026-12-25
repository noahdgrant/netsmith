//! `netsmith.toml` (page 13, 4.6): the dependency names, the catalog folders, and the keys
//! that were cut (`environment`, `assembly`, 4.6.2).
//!
//! The manifest is read for what the language needs and nothing else: the keys of the tools
//! (the placer, the router, the fab package) are not the checker's, and an unknown key is not
//! refused here.

use netsmith_syntax::Span;
use toml::de::{DeTable, DeValue};

use crate::check::{Asts, Cx};
use crate::diag::Diagnostic;
use crate::source::{At, FileId};

/// A key of the manifest that was cut (13 4.6.2).
pub const CUT_KEY: &str = "13-cut-manifest-key";
/// A manifest that is not TOML.
pub const MANIFEST: &str = "13-manifest";

/// The catalog folder when the manifest names none.
pub const DEFAULT_CATALOG_DIR: &str = "catalogs";

/// What the manifest says, for the passes after it and for a driver that loads a project's
/// files ([`Manifest::parse`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// The entries of `[dependencies]`, in the order of their names: the first segment of their
    /// modules' paths.
    pub dependencies: Vec<Dependency>,
    /// The folders of the project's catalogs, `[project] catalog_dirs`, relative to the
    /// project's root; `catalogs` when none.
    pub catalog_dirs: Vec<String>,
}

/// An entry of `[dependencies]`: `shared = { path = "../shared" }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// Its key, the first segment of its modules' paths (`shared::power`).
    pub name: String,
    /// Its `path`, relative to the project's root; `None` for one by `git`, whose folder the
    /// tool that fetched it knows.
    pub path: Option<String>,
}

impl Manifest {
    /// What the text of a manifest says. A manifest that is not TOML says what the default
    /// does: the check reports it ([`MANIFEST`]).
    pub fn parse(text: &str) -> Manifest {
        read(FileId(0), text).0
    }
}

impl Default for Manifest {
    fn default() -> Self {
        Manifest {
            dependencies: Vec::new(),
            catalog_dirs: vec![DEFAULT_CATALOG_DIR.to_string()],
        }
    }
}

/// Reads the manifest (when the set has one) into `Cx::manifest`, and reports a cut key.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    let Some(file) = asts.manifest else {
        return;
    };
    let text = cx.sources.text(file).to_string();
    let (manifest, diags) = read(file, &text);
    cx.manifest = manifest;
    cx.diags.extend(diags);
}

/// The message of a cut key, for the keys that were cut.
fn cut_message(key: &str) -> Option<&'static str> {
    Some(match key {
        "environment" => {
            "netsmith.toml: `environment` is gone; declare the environment in the board (.env: Environment)"
        }
        // Awaiting the owner's review: the spec gives no message for `assembly`.
        "assembly" => {
            "netsmith.toml: `assembly` is gone; give a part's assembly in the source (.assembly ?= AssemblyMode::Hand)"
        }
        _ => return None,
    })
}

fn read(file: FileId, text: &str) -> (Manifest, Vec<Diagnostic>) {
    let mut manifest = Manifest::default();
    let mut diags = Vec::new();
    let table = match DeTable::parse(text) {
        Ok(t) => t,
        Err(e) => {
            let span = e.span().unwrap_or(0..0);
            diags.push(Diagnostic::error(
                MANIFEST,
                At::new(file, Span::new(span.start, span.end)),
                format!("netsmith.toml: {}", e.message().trim_end()),
            ));
            return (manifest, diags);
        }
    };
    let span_of = |r: std::ops::Range<usize>| At::new(file, Span::new(r.start, r.end));
    let cut = |table: &DeTable<'_>, diags: &mut Vec<Diagnostic>| {
        for (key, _) in table.iter() {
            if let Some(message) = cut_message(key.get_ref().as_ref()) {
                diags.push(Diagnostic::error(CUT_KEY, span_of(key.span()), message));
            }
        }
    };
    let root = table.get_ref();
    cut(root, &mut diags);
    for (key, value) in root.iter() {
        match (key.get_ref().as_ref(), value.get_ref()) {
            ("project", DeValue::Table(project)) => {
                cut(project, &mut diags);
                if let Some(dirs) = project.get("catalog_dirs")
                    && let DeValue::Array(dirs) = dirs.get_ref()
                {
                    manifest.catalog_dirs = dirs
                        .iter()
                        .filter_map(|d| match d.get_ref() {
                            DeValue::String(s) => Some(s.to_string()),
                            _ => None,
                        })
                        .collect();
                }
            }
            ("dependencies", DeValue::Table(deps)) => {
                manifest.dependencies = deps
                    .iter()
                    .map(|(name, entry)| Dependency {
                        name: name.get_ref().to_string(),
                        path: match entry.get_ref() {
                            DeValue::Table(entry) => {
                                entry.get("path").and_then(|p| match p.get_ref() {
                                    DeValue::String(s) => Some(s.to_string()),
                                    _ => None,
                                })
                            }
                            _ => None,
                        },
                    })
                    .collect();
                manifest.dependencies.sort_by(|a, b| a.name.cmp(&b.name));
            }
            _ => {}
        }
    }
    (manifest, diags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_text(text: &str) -> (Manifest, Vec<String>) {
        let (m, d) = read(FileId(1), text);
        (m, d.into_iter().map(|d| d.message).collect())
    }

    #[test]
    fn it_reads_the_dependencies_and_the_catalog_folders() {
        let (m, d) = read_text(
            "[project]\nname = \"x\"\ncatalog_dirs = [\"parts\", \"../shared\"]\n\n[dependencies]\nshared = { path = \"../shared\" }\nlib = { git = \"x\" }\n",
        );
        assert!(d.is_empty(), "{d:?}");
        let names: Vec<&str> = m.dependencies.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["lib", "shared"]);
        assert_eq!(m.dependencies[0].path, None);
        assert_eq!(m.dependencies[1].path.as_deref(), Some("../shared"));
        assert_eq!(m.catalog_dirs, ["parts", "../shared"]);
    }

    #[test]
    fn with_no_catalog_folder_it_reads_catalogs() {
        let (m, _) = read_text("[project]\nname = \"x\"\n");
        assert_eq!(m.catalog_dirs, ["catalogs"]);
        assert!(m.dependencies.is_empty());
    }

    #[test]
    fn a_manifest_that_is_not_toml_says_so() {
        let (_, d) = read_text("[project\n");
        assert_eq!(d.len(), 1);
        assert!(d[0].starts_with("netsmith.toml: "), "{d:?}");
    }
}
