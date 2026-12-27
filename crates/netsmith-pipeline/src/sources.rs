//! The files a source is built with ([`sources_with`]). A file in a project (a `netsmith.toml`
//! at or above its folder) is a module of the project's `src/`, which is loaded whole as `src`,
//! with each dependency's `src/` under its name, the manifest, and the catalogs of its
//! `catalog_dirs` (13 4.6). A file in no project is a module named after its folder, which is
//! loaded without its sub-folders, with the `catalogs/` folder beside that folder. A physical
//! file (`<stem>.physical.nsm`) is never a module.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{CatalogOrigin, SourceFile, SourceSet};

use crate::std_lib::STD;

/// The manifest of a project (13 4.6).
pub const MANIFEST: &str = "netsmith.toml";

/// The folder of a project's source below its root, the module root `src` (13 4.1.1).
pub const SOURCE_DIR: &str = "src";

/// The modules a caller holds already, by module path: an editor's unsaved copy of a file, or a
/// dependency by `git`, which the tool that fetched it read from its cache ([`held_of`]).
pub type HeldModules = BTreeMap<ModulePath, SourceFile>;

/// [`sources_with`], reading every file from disk.
pub fn sources_of(
    path: &Path,
    text: &str,
    std: SourceSet,
) -> Result<(SourceSet, ModulePath), String> {
    sources_with(path, text, std, &HeldModules::new())
}

/// `std` with the files the source at `path` is built with, the source itself with `text`
/// (what an editor holds, saved or not), and the module it is.
///
/// - **In a project**, the folder at or above the source's that holds a [`MANIFEST`]
///   ([`project_root`]): the source is a module of the project's `src/` (`src/power/buck.nsm`
///   is `src::power::buck`), and every file of `src/` is loaded as `src`, each dependency by
///   `path` as its name (`shared::power`), the manifest itself, and the catalogs of each
///   folder of its `catalog_dirs` (13 4.6).
/// - **In no project**, the source is a module of its folder, named after the folder
///   (`ports/led.nsm` is `ports::led`), and the files directly in that folder are loaded, not
///   its sub-folders, which may be projects of their own. The catalogs are those of the
///   `catalogs/` folder beside that folder.
///
/// A file is named, in a message and a note, as the old road names it: a file of a project
/// from the project's root (`src/power/buck.nsm`), one in no project from its folder
/// (`led.nsm`, not `ports/led.nsm`), so the folder a run is in never shows.
///
/// A physical file (`<stem>.physical.nsm`) is not a module and is never loaded. A module of
/// `held` takes the place of the file's text, and one with no file is added (a dependency by
/// `git`).
pub fn sources_with(
    path: &Path,
    text: &str,
    mut std: SourceSet,
    held: &HeldModules,
) -> Result<(SourceSet, ModulePath), String> {
    let file = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file = file.canonicalize().unwrap_or(file);
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{}: not a file", path.display()))?;
    let folder = file
        .parent()
        .ok_or_else(|| format!("{}: a build needs a file in a folder", path.display()))?
        .to_path_buf();
    let root = project_root(&folder);
    let module = match &root {
        Some(root) => {
            let module = project_module(root, &file, path)?;
            add_project(&mut std, root)?;
            module
        }
        None => {
            let prefix = folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .ok_or_else(|| format!("{}: a build needs a file in a folder", path.display()))?;
            if prefix == STD {
                return Err(format!(
                    "{}: a build reads a file's folder as the module root `{prefix}`, which its std already has",
                    path.display()
                ));
            }
            let mut mine = SourceSet::default();
            mine.add_files(&folder, &prefix)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            // A file is named from its folder, as the old road names it (`led.nsm`): the
            // folder's own name is a module root only, and may be a run's temporary folder.
            for file in mine.modules.values_mut() {
                if let Some(below) = file.name.strip_prefix(&format!("{prefix}/")) {
                    file.name = below.to_string();
                }
            }
            std.modules.extend(mine.modules);
            if let Some(dir) = folder.parent().map(|p| p.join("catalogs"))
                && dir.is_dir()
            {
                add_rows(&mut std, &dir)?;
            }
            ModulePath(vec![prefix, stem.clone()])
        }
    };
    for (path, file) in held {
        if path.segments().first().map(String::as_str) != Some(STD) {
            std.modules.insert(path.clone(), file.clone());
        }
    }
    let name = match &root {
        Some(_) => format!("{}.nsm", module.segments().join("/")),
        None => format!("{stem}.nsm"),
    };
    std.modules.insert(
        module.clone(),
        SourceFile {
            name,
            text: text.to_string(),
        },
    );
    Ok((std, module))
}

/// The root of the project the folder `dir` is in: `dir` or the nearest folder above it that
/// holds a [`MANIFEST`]. `None` for a folder in no project.
pub fn project_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|d| d.join(MANIFEST).is_file())
        .map(Path::to_path_buf)
}

/// The module of the source `file` of the project at `root`: its path below the project's
/// `src/` (13 4.1.1). `typed` is the path as it was given, for a message.
fn project_module(root: &Path, file: &Path, typed: &Path) -> Result<ModulePath, String> {
    let below = file
        .strip_prefix(root.join(SOURCE_DIR))
        .map_err(|_| {
            format!(
                "{}: a source of the project at {} is a file of its {SOURCE_DIR}/ folder (13 4.1.1)",
                typed.display(),
                root.display()
            )
        })?
        .with_extension("");
    let mut segments = vec![SOURCE_DIR.to_string()];
    segments.extend(
        below
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    Ok(ModulePath(segments))
}

/// Adds the project at `root` to `set`: its manifest, its `src/` as `src`, each dependency by
/// `path` as its name, and the catalogs of its `catalog_dirs` (a folder that is not there holds
/// none, as the default `catalogs` for a project that has none yet).
fn add_project(set: &mut SourceSet, root: &Path) -> Result<(), String> {
    let manifest_path = root.join(MANIFEST);
    let text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let manifest = netsmith_semantics::manifest::Manifest::parse(&text);
    set.manifest = Some(SourceFile {
        name: MANIFEST.to_string(),
        text,
    });
    let src = root.join(SOURCE_DIR);
    if src.is_dir() {
        set.add_dir(&src, SOURCE_DIR)
            .map_err(|e| format!("{}: {e}", src.display()))?;
    }
    for dependency in &manifest.dependencies {
        let Some(folder) = &dependency.path else {
            continue;
        };
        let src = root.join(folder).join(SOURCE_DIR);
        if !src.is_dir() {
            return Err(format!(
                "{MANIFEST}: the dependency `{}` has no {SOURCE_DIR}/ folder at {}",
                dependency.name,
                src.display()
            ));
        }
        let mut theirs = SourceSet::default();
        theirs
            .add_dir(&src, &dependency.name)
            .map_err(|e| format!("{}: {e}", src.display()))?;
        // A dependency's file is named from this project's root, as the old road names it.
        for (path, mut file) in theirs.modules {
            let below = file
                .name
                .strip_prefix(&format!("{}/", dependency.name))
                .unwrap_or(&file.name)
                .to_string();
            file.name = format!("{}/{SOURCE_DIR}/{below}", folder.trim_end_matches('/'));
            set.modules.insert(path, file);
        }
    }
    // A family has at most one project file (13 4.6): the same stem in two folders is refused,
    // naming both.
    let mut families: BTreeMap<String, String> = BTreeMap::new();
    for name in &manifest.catalog_dirs {
        let dir = root.join(name);
        if !dir.is_dir() {
            continue;
        }
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut stems: Vec<String> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "csv") && p.is_file())
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        stems.sort();
        let folder = name.trim_end_matches('/');
        for family in stems {
            let here = format!("{folder}/{family}.csv");
            if let Some(first) = families.get(&family) {
                return Err(format!(
                    "the {family} family has two project files, {first} and {here}; keep one"
                ));
            }
            families.insert(family, here);
        }
        add_rows(set, &dir)?;
    }
    Ok(())
}

/// The modules of `loader` that are not std's, as a build holds them ([`HeldModules`]):
/// a project's files as the caller read them (an editor's unsaved text), and its
/// dependencies', those by `git` among them.
pub fn held_of(loader: &crate::Loader) -> HeldModules {
    loader
        .modules()
        .into_iter()
        .filter(|(key, _, _)| !key.starts_with("std::") && *key != "std")
        .map(|(key, name, text)| {
            (
                ModulePath(key.split("::").map(str::to_string).collect()),
                SourceFile {
                    name: name.to_string(),
                    text: text.to_string(),
                },
            )
        })
        .collect()
}

/// Adds each file of `dir` to the project's catalog of its family: its rows after that file's
/// when std's project has one (with the same header: a family has one project file, 13), else
/// as the file.
fn add_rows(set: &mut SourceSet, dir: &Path) -> Result<(), String> {
    let mut mine = SourceSet::default();
    mine.add_catalogs(dir, CatalogOrigin::Project)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    for file in mine.catalogs {
        let Some(into) = set
            .catalogs
            .iter_mut()
            .find(|c| c.family == file.family && c.origin == CatalogOrigin::Project)
        else {
            set.catalogs.push(file);
            continue;
        };
        let (header, rows) = file.text.split_once('\n').unwrap_or((&file.text, ""));
        if into.text.lines().next() != Some(header) {
            return Err(format!(
                "{}/{}.csv: its header is not that of {}",
                dir.display(),
                file.family,
                into.name
            ));
        }
        if !into.text.ends_with('\n') {
            into.text.push('\n');
        }
        into.text.push_str(rows);
    }
    Ok(())
}
