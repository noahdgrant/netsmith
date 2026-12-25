//! What a test of the fab driver needs to build on the language's road: a folder that holds the
//! source and the project's catalog files (page 08 reads them from `catalogs/` beside a file in
//! no project), and the libraries with a row for each part the package table maps, as the road's
//! export maps them (`netsmith_pipeline::reset::add_packages`).

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_pipeline::Libraries;
use netsmith_testkit::TempDir;

/// `libraries` with a row for every part of `designs` that the package table maps.
pub fn mapped<'d>(
    libraries: &Libraries,
    designs: impl IntoIterator<Item = &'d netsmith_core::Design>,
) -> Libraries {
    Libraries {
        mapping: netsmith_pipeline::reset::add_packages(&libraries.mapping, designs)
            .unwrap_or_else(|e| panic!("{e}")),
        symbols: libraries.symbols.clone(),
        footprints: libraries.footprints.clone(),
    }
}

/// A folder named for `label` that holds `files`, each a path under it and its text: the
/// source, its physical file, and `catalogs/<name>.csv`.
pub fn folder(label: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::unused(label);
    for (path, text) in files {
        write(&dir, path, text);
    }
    dir
}

/// Writes `text` at `path` under `dir`, making its folders.
pub fn write(dir: &Path, path: &str, text: &str) -> PathBuf {
    let file = dir.join(path);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&file, text).unwrap();
    file
}

/// The name a build gives `file` of `dir`: its path, so the road reads the folder it is in.
pub fn name(dir: &Path, file: &str) -> String {
    dir.join(file).to_string_lossy().into_owned()
}
