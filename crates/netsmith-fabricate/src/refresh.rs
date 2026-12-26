//! The catalog refresh: the library is in `netsmith-catalog`; which files a catalog command acts
//! on needs the project's manifest, so it is here.

use std::path::{Path, PathBuf};

pub use netsmith_catalog::refresh::*;
/// The catalog tools, over catalogs of page 08's format.
pub use netsmith_catalog::reset;

use crate::project::{MANIFEST, Project};

/// The catalog files a catalog command acts on: catalogs of page 08's format,
/// which carry their supplier codes, so there is no offers file. With `paths`, each is a catalog
/// file or a folder of them. With none: the project's catalog files (its `catalog_dirs` folders
/// and its `catalogs` list) and, in the netsmith repository, std's in
/// [`netsmith_catalog::reset::STD_DIR`] (inside the binary too, but its copy cannot be written).
pub fn resolve_reset_targets(cwd: &Path, paths: &[PathBuf]) -> Result<Vec<Target>, String> {
    let mut targets = Vec::new();
    if paths.is_empty() {
        if let Some(project) = Project::find(cwd)? {
            for file in project.catalog_files()? {
                targets.push(Target::of(file.path, cwd)?);
            }
        }
        let std = cwd.join(netsmith_catalog::reset::STD_DIR);
        if std.is_dir() {
            targets.extend(directory(&std, cwd)?);
        }
        if targets.is_empty() {
            return Err(format!(
                "there are no catalog files to act on: {MANIFEST} (here or above) has no catalog files (`catalog_dirs`, `catalogs`), and there is no {}/ here; name a catalog file or a directory of them",
                netsmith_catalog::reset::STD_DIR
            ));
        }
        return Ok(targets);
    }
    for path in paths {
        let path = cwd.join(path);
        if path.is_dir() {
            targets.extend(directory(&path, cwd)?);
        } else if path.is_file() {
            targets.push(Target::of(path, cwd)?);
        } else {
            return Err(format!("{}: no such file or directory", path.display()));
        }
    }
    Ok(targets)
}

/// std as the build reads it: its definitions and its catalogs.
pub fn reset_std() -> Result<netsmith_semantics::SourceSet, String> {
    use netsmith_pipeline::reset;
    reset::std_sources()
}

/// What a catalog tool checks a row with: std, and the project's sources (its `src/` as the
/// module root `src`) and catalog files, as the build reads them.
pub fn reset_sources(project: Option<&Project>) -> Result<netsmith_semantics::SourceSet, String> {
    use netsmith_semantics::{CatalogFile, CatalogOrigin};
    let mut set = reset_std()?;
    let Some(project) = project else {
        return Ok(set);
    };
    let src = project.root.join(crate::project::SOURCE_DIR);
    if src.is_dir() {
        set.add_dir(&src, crate::project::SOURCE_DIR)
            .map_err(|e| format!("{}: {e}", src.display()))?;
    }
    for file in project.catalog_files()? {
        let text =
            std::fs::read_to_string(&file.path).map_err(|e| format!("{}: {e}", file.file))?;
        set.catalogs.push(CatalogFile {
            family: file.name,
            name: file.file,
            text,
            origin: CatalogOrigin::Project,
        });
    }
    Ok(set)
}

/// std's catalogs in `sources` ([`reset_sources`]), as `catalog check` lists files: each its
/// family, the file as messages name it (in [`netsmith_catalog::reset::STD_DIR`]) and its text.
pub fn reset_std_files(sources: &netsmith_semantics::SourceSet) -> Vec<(String, String, String)> {
    sources
        .catalogs
        .iter()
        .filter(|c| c.origin == netsmith_semantics::CatalogOrigin::Std)
        .map(|c| {
            let shown = format!("{}/{}.csv", netsmith_catalog::reset::STD_DIR, c.family);
            (c.family.clone(), shown, c.text.clone())
        })
        .collect()
}

/// What `catalog add` checks the row it adds to `to` with ([`reset_sources`] of the
/// project that contains `cwd`): `to` is one of std's catalogs when its folder is
/// [`netsmith_catalog::reset::STD_DIR`] (in the repository), else the project's. With no `to`
/// no row is written, and the check is empty.
pub fn reset_row_check(
    cwd: &Path,
    to: Option<&Path>,
) -> Result<netsmith_catalog::reset::RowCheck, String> {
    let Some(to) = to else {
        return Ok(netsmith_catalog::reset::RowCheck {
            sources: netsmith_semantics::SourceSet::default(),
            options: netsmith_pipeline::reset::options(),
            origin: netsmith_semantics::CatalogOrigin::Project,
        });
    };
    let project = Project::find(cwd)?;
    let folder = cwd.join(to);
    let folder = folder.parent().unwrap_or(Path::new("."));
    let in_std = folder
        .canonicalize()
        .is_ok_and(|f| f.ends_with(netsmith_catalog::reset::STD_DIR));
    Ok(netsmith_catalog::reset::RowCheck {
        sources: reset_sources(project.as_ref())?,
        options: netsmith_pipeline::reset::options(),
        origin: if in_std {
            netsmith_semantics::CatalogOrigin::Std
        } else {
            netsmith_semantics::CatalogOrigin::Project
        },
    })
}
