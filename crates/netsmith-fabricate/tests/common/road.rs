//! What a test of the fab driver needs to build on the language's road: a folder that holds the
//! source and the project's catalog files (page 08 reads them from `catalogs/` beside a file in
//! no project), and the libraries with a row for each part the package table maps, as the road's
//! export maps them (`netsmith_pipeline::stages::add_packages`).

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
        mapping: netsmith_pipeline::stages::add_packages(&libraries.mapping, designs)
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

/// A folder for a source in no project, with the project's catalog files beside it: the source
/// is named in `src/`, and `catalogs/<family>.csv` holds each of `rows` (page 08's files, which
/// the road reads from `catalogs/` beside the folder of a file in no project). The file need not
/// be on disk: a build is given its text. The folder goes when the bench does.
pub struct Bench {
    pub dir: TempDir,
    /// What a build names the source: its path, under `src/`.
    pub name: String,
}

/// A [`Bench`] named for `label`, whose source is `file`, with `rows`, each a catalog's family
/// and the text of its file.
pub fn bench(label: &str, file: &str, rows: &[(&str, &str)]) -> Bench {
    let dir = TempDir::unused(label);
    fs::create_dir_all(dir.join("src")).unwrap();
    for (family, text) in rows {
        write(&dir, &format!("catalogs/{family}.csv"), text);
    }
    let name = name(&dir, &format!("src/{file}"));
    Bench { dir, name }
}

/// The header of the `resistor` catalog (`CatalogResistor`'s order header, page 08), with the
/// LCSC columns, for a project's file of rows.
pub const RESISTOR_HEADER: &str = "mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class";
