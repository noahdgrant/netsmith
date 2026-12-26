//! The reset road (#1781; `docs/research/design-seam-design.md` 5.3): a source of the reset
//! language (`docs/spec`) built through `netsmith-semantics`, `netsmith-elaborate`,
//! `netsmith-resolve` and `netsmith-realize`, and handed on as the [`Outcome`] the old road
//! makes, so that everything after the design stage reads it unchanged.
//!
//! - **The road** is the default ([`crate::Language::default`]): a call takes the old one only
//!   by [`crate::Language::Old`] ([`crate::outcome_in`], [`crate::legacy`]), which only the
//!   old road's own tests do. It goes when the old road goes.
//! - **Its std** is `std/`, loaded as `std` with its catalogs `std/catalogs`, embedded in the
//!   binary by `build.rs` ([`std_sources`]). `NETSMITH_RESET_STD` names a checkout to read it
//!   from instead ([`std_set`]), for the tests.
//! - **The files** ([`sources_with`]). A file in a project (a `netsmith.toml` at or above its
//!   folder) is a module of the project's `src/`, which is loaded whole as `src`, with each
//!   dependency's `src/` under its name, the manifest, and the catalogs of its `catalog_dirs`
//!   (13 4.6). A file in no project is a module named after its folder, which is loaded
//!   without its sub-folders, with the `catalogs/` folder beside that folder. A physical
//!   file (`<stem>.physical.nsm`) is never a module.
//! - **The lock** is the new road's (`netsmith_resolve::read_lock`), beside the source as
//!   `<stem>.lock.toml`, with the designators the design stage gave and the footprint of each
//!   part with the hash of its geometry (ADR 0145) when the build read the footprints
//!   ([`Outcome::reset_lock`], [`settle_lock`]). Every command reads it on this road, and an
//!   old lock only `project lock --update` reads, to convert it ([`lock`]).
//! - **The process** of a board is its process member, found by its type and read by
//!   [`process::process_of`] (P9 5). A board that states none has none, so every stage after
//!   the design refuses it (P9 4.7): it builds a schematic and no layout. [`Settings::process`]
//!   gives one to such a board, for the tests.
//! - **The adapter** ([`adapt`]) makes the old [`Designed`] from a [`Realized`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use netsmith_core::{Cause, NotFitted, Process, timings};
use netsmith_design::guidelines::Guideline;
use netsmith_design::{Designed, Sourced};
use netsmith_elaborate::model::InstId;
use netsmith_kicad::Mapping;
use netsmith_realize::{Held, Realized, Sourcing, realize_each};
use netsmith_resolve::model::judged::{Origin, Outcome as Judgement};
use netsmith_resolve::model::{LockedFootprint, SourceLock};
use netsmith_resolve::{Preferences, Project, Resolved, WarningLevel, resolve};
use netsmith_semantics::ir::DefKind;
use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{
    CatalogOrigin, Checked, Diagnostic, LangItems, Options, Severity, SourceFile, SourceSet, check,
};
use netsmith_solve::offers::Offer;
use netsmith_solve::{Channel, Library};

use crate::heights::CatalogHeight;
use crate::{Libraries, Location, Noted, Outcome, Problem, Stage, Step, Trace, export};

pub mod lock;
pub mod physical;
pub mod process;

/// What the reset road is given that the source does not say.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// The process of a board that states none, for the tests: `None`, the default, leaves
    /// such a board with no process (P9 4.7). A board that states its process gets its own.
    pub process: Option<Process>,
    /// `--locked` (13 4.6.3): a locked choice that no longer works is an error, and so is a lock
    /// that the build would change or that is not there.
    pub locked: bool,
    /// A source the project leaves out of the locks (`lock` in netsmith.toml): the lock beside
    /// it is not read, and is built as if there were none (#1908).
    pub unlocked: bool,
}

/// The folder of std in a checkout, loaded as the module root [`STD`].
pub const STD_DIR: &str = "std";

/// The module root of std (13 4.1.1): `std::env`, `std::sources`, `std::parts::passive`.
pub const STD: &str = "std";

/// std's files, embedded by `build.rs`: each `.nsm` file's path below [`STD_DIR`] and its text.
const STD_FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/std_next_files.rs"));

/// std's catalogs, embedded by `build.rs`: each file of [`STD_DIR`]`/catalogs` by its family.
const STD_CATALOGS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/std_next_catalogs.rs"));

/// The reset road's std: the one embedded in the binary ([`embedded_std`]), or, with
/// `NETSMITH_RESET_STD` naming the root of a checkout, the one of its [`STD_DIR`] folder
/// ([`std_set`]), for the tests.
pub fn std_sources() -> Result<SourceSet, String> {
    match std::env::var_os("NETSMITH_RESET_STD") {
        Some(root) => std_set(Path::new(&root)),
        None => Ok(embedded_std().clone()),
    }
}

/// std as `build.rs` embedded it: the set [`std_set`] reads from the folder it was built from.
pub fn embedded_std() -> &'static SourceSet {
    static SET: OnceLock<SourceSet> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = SourceSet::default();
        for &(relative, text) in STD_FILES {
            let stem = relative.strip_suffix(".nsm").expect("a .nsm file");
            let mut path = vec![STD.to_string()];
            path.extend(stem.split('/').map(str::to_string));
            set.modules.insert(
                ModulePath(path),
                SourceFile {
                    name: format!("{STD}/{relative}"),
                    text: text.to_string(),
                },
            );
        }
        for &(family, text) in STD_CATALOGS {
            set.catalogs.push(netsmith_semantics::CatalogFile {
                family: family.to_string(),
                // std's file, named apart from a project's file of the family (08 4.1).
                name: format!("{STD_DIR}/catalogs/{family}.csv"),
                text: text.to_string(),
                origin: CatalogOrigin::Std,
            });
        }
        set
    })
}

/// The reset road's std in the checkout at `root`: the files of [`STD_DIR`] as `std`, and the
/// catalogs of its `catalogs/` folder as std's (08 4.2.1).
pub fn std_set(root: &Path) -> Result<SourceSet, String> {
    let dir = root.join(STD_DIR);
    let mut set = SourceSet::from_dir(&dir, STD)
        .map_err(|e| format!("the reset road's std: {}: {e}", dir.display()))?;
    let catalogs = dir.join("catalogs");
    set.add_catalogs(&catalogs, CatalogOrigin::Std)
        .map_err(|e| format!("the reset road's std: {}: {e}", catalogs.display()))?;
    for file in &mut set.catalogs {
        file.name = format!("{STD_DIR}/catalogs/{}.csv", file.family);
    }
    Ok(set)
}

/// What a check of the reset road's std is run with: `Part`, `Board` and `Mating` std's
/// ([`LangItems::std`]).
pub fn options() -> Options {
    Options {
        lang: LangItems::std(),
    }
}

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
        .ok_or_else(|| {
            format!(
                "{}: the reset road needs a file in a folder",
                path.display()
            )
        })?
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
                .ok_or_else(|| {
                    format!(
                        "{}: the reset road needs a file in a folder",
                        path.display()
                    )
                })?;
            if prefix == STD {
                return Err(format!(
                    "{}: the reset road reads a file's folder as the module root `{prefix}`, which its std already has",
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

/// The modules of `loader` that are not std's, as the reset road holds them ([`HeldModules`]):
/// a project's files as the caller read them (an editor's unsaved text), and its
/// dependencies', those by `git` among them.
pub fn held_of(loader: &netsmith_check::Loader) -> HeldModules {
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

/// The lock file beside a source: `<stem>.lock.toml`.
pub fn lock_path(path: &Path) -> PathBuf {
    path.with_extension("lock.toml")
}

/// The lock beside `path`, if there is one. A lock of the old format is refused with the
/// command that converts it ([`lock::old_format`]).
pub fn read_lock_beside(path: &Path) -> Result<Option<SourceLock>, String> {
    let file = lock_path(path);
    match std::fs::read_to_string(&file) {
        Ok(text) => lock::parse(&file, &text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// What the lock beside a source became: the file written, if any, and what a person should
/// know.
#[derive(Debug, Default)]
pub struct Settled {
    pub wrote: Option<PathBuf>,
    pub notes: Vec<String>,
}

/// Writes `lock` beside `path` when there is no lock there; says when the one there differs, and
/// with `locked` refuses both a missing lock and one that differs.
///
/// The footprints (ADR 0145) are written with a new lock and never rewritten: a lock with no
/// footprints of a board is not refused for them, a part built with another footprint follows
/// its row or the mapping, which say so themselves, and a part whose footprint's geometry is not
/// the one the lock records is a note each, with `locked` an error.
pub fn settle_lock(path: &Path, lock: &SourceLock, locked: bool) -> Result<Settled, String> {
    settle_lock_file(&lock_path(path), lock, locked)
}

/// [`settle_lock`] with the lock file itself named.
pub fn settle_lock_file(file: &Path, lock: &SourceLock, locked: bool) -> Result<Settled, String> {
    let file = file.to_path_buf();
    let text = netsmith_resolve::write_lock(lock);
    let old = match std::fs::read_to_string(&file) {
        Ok(old) => old,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if locked {
                return Err(format!(
                    "error: {} is not there, and --locked needs it",
                    file.display()
                ));
            }
            std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            return Ok(Settled {
                wrote: Some(file),
                notes: Vec::new(),
            });
        }
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    if old == text {
        return Ok(Settled::default());
    }
    let before = lock::parse(&file, &old).map_err(|e| format!("error: {e}"))?;
    let mut notes = Vec::new();
    for (unit, board) in &lock.boards {
        let Some(theirs) = before.boards.get(unit) else {
            continue;
        };
        for (part, now) in &board.footprints {
            if let Some(was) = theirs.footprints.get(part)
                && was.footprint == now.footprint
                && was.hash != now.hash
            {
                notes.push(format!(
                    "{unit}: `{part}`: footprint changed: `{}` is not the one the lock records (hash {} in the lock, {} now)",
                    now.footprint, was.hash, now.hash
                ));
            }
        }
    }
    let without_footprints = |lock: &SourceLock| {
        let mut lock = lock.clone();
        for board in lock.boards.values_mut() {
            board.footprints.clear();
        }
        netsmith_resolve::write_lock(&lock)
    };
    let differs = without_footprints(lock) != without_footprints(&before);
    let parts = differing_parts(&before, lock);
    if locked && differs {
        // The resolve's `13-lock-moved` is a warning a caller may not print before this error,
        // so the picks that moved are named here too.
        let moved = moved_picks(&before, lock);
        return Err(format!(
            "error: the build would change {}, and --locked keeps it{}",
            file.display(),
            moved
                .iter()
                .chain(&parts)
                .map(|l| format!("\n  {l}"))
                .collect::<String>()
        ));
    }
    if locked && !notes.is_empty() {
        return Err(format!(
            "error: {}, and --locked keeps {}",
            notes.join("; "),
            file.display()
        ));
    }
    if differs {
        let mut said = vec![format!(
            "the choices made differ from {}; `netsmith project lock --update` records them",
            file.display()
        )];
        said.extend(parts);
        notes.splice(0..0, said);
    }
    Ok(Settled { wrote: None, notes })
}

/// A line for each part whose pick in `before` is another row in `now`.
fn moved_picks(before: &SourceLock, now: &SourceLock) -> Vec<String> {
    let mut lines = Vec::new();
    for (unit, is) in &now.boards {
        let Some(was) = before.boards.get(unit) else {
            continue;
        };
        for (key, pick) in &is.picks {
            if let Some(old) = was.picks.get(key)
                && (old.mpn != pick.mpn || old.manufacturer != pick.manufacturer)
            {
                lines.push(format!(
                    "{unit}: `{key}` is in the lock as `{}`; the build picks `{}`",
                    old.mpn, pick.mpn
                ));
            }
        }
    }
    lines
}

/// What a build's lock `now` changes of the file's `before`, a line for each part: a part the
/// lock has no pick for, a part the lock picks that the board no longer has, and a part the
/// lock has no designator for. A pick that moved is the resolve's own `13-lock-moved`.
fn differing_parts(before: &SourceLock, now: &SourceLock) -> Vec<String> {
    let empty = netsmith_resolve::model::BoardLock::default();
    let mut lines = Vec::new();
    let units: BTreeSet<&String> = before.boards.keys().chain(now.boards.keys()).collect();
    for unit in units {
        let was = before.boards.get(unit).unwrap_or(&empty);
        let is = now.boards.get(unit).unwrap_or(&empty);
        for key in is.picks.keys().filter(|k| !was.picks.contains_key(*k)) {
            lines.push(format!("{unit}: `{key}` is not in the lock"));
        }
        for (key, pick) in was.picks.iter().filter(|(k, _)| !is.picks.contains_key(*k)) {
            lines.push(format!(
                "{unit}: `{key}` is in the lock as `{}`, and is no longer a part of the board",
                pick.mpn
            ));
        }
        for (key, designator) in &is.designators {
            if !was.designators.contains_key(key) && !is.picks.contains_key(key) {
                lines.push(format!(
                    "{unit}: `{key}` has no designator in the lock (it is numbered {designator})"
                ));
            }
        }
    }
    lines
}

/// `mapping` with a row for each part of `designs` that it cannot map and either a std generic
/// the part provides or the package table (`netsmith_kicad::package_row`, the seam's section 3)
/// can: by the part's definition, its `.kind` and its `.package` (the seam's open question 13).
/// The old mapping is keyed by a kind's name, so each row is keyed by the part's definition
/// name and package. A part whose definition is not mapped, such as std's catalog provider
/// `CatalogResistor` (the owner's decision of 2026-12-24 that every family is a generic), is
/// mapped first as the first generic it provides that is (`Resistor`), as `Part::provides`
/// says a tool reads it, and only then by the package table. A caller of the reset road maps
/// the boards it built with it, as the road's own export does.
pub fn add_packages<'d>(
    mapping: &Mapping,
    designs: impl IntoIterator<Item = &'d netsmith_core::Design>,
) -> Result<Mapping, String> {
    /// A row to add: its footprint, its symbol and its pin names.
    type Row = (String, Option<String>, Vec<(String, String)>);
    let mut rows: BTreeMap<(String, String), Row> = BTreeMap::new();
    for part in designs.into_iter().flat_map(|d| &d.parts) {
        let Some(package) = part.package.as_deref() else {
            continue;
        };
        if mapping.map(&part.kind, Some(package)).is_ok() {
            continue;
        }
        let key = (part.kind.clone(), package.to_string());
        // A generated footprint's id is not what a row writes, so only a library's is taken.
        let provided = part
            .provides
            .iter()
            .filter_map(|g| mapping.map(g, Some(package)).ok())
            .find(|m| !m.footprint.starts_with("gen:"));
        if let Some(m) = provided {
            let names = m.pin_names.into_iter().collect();
            rows.insert(key, (m.footprint, m.lib_id, names));
            continue;
        }
        let kind = part.declared_kind.unwrap_or(netsmith_core::PartKind::Ic);
        if let Some(row) = netsmith_kicad::package_row(&part.kind, kind, package) {
            let names = row
                .pin_names
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
            let symbol = row.symbol.map(str::to_string);
            rows.insert(key, (row.footprint.to_string(), symbol, names));
        }
    }
    if rows.is_empty() {
        return Ok(mapping.clone());
    }
    let mut text = String::new();
    for ((kind, package), (footprint, symbol, pin_names)) in &rows {
        let quote = |s: &str| toml::Value::String(s.to_string()).to_string();
        text.push_str(&format!(
            "[[part]]\nkind = {}\npackage = {}\nfootprint = {}\n",
            quote(kind),
            quote(package),
            quote(footprint)
        ));
        if let Some(symbol) = symbol {
            text.push_str(&format!("symbol = {}\n", quote(symbol)));
        }
        if !pin_names.is_empty() {
            text.push_str("[part.pin_names]\n");
            for (from, to) in pin_names {
                text.push_str(&format!("{} = {}\n", quote(from), quote(to)));
            }
        }
    }
    let extra =
        Mapping::parse(&text, "the package table", Path::new(".")).map_err(|e| e.to_string())?;
    mapping.clone().merged(extra).map_err(|e| e.to_string())
}

/// One build of the reset road: the file, its sources and what the project gives.
pub struct Road<'a> {
    /// The name a message gives the file.
    pub name: &'a str,
    /// The set to check, with the file's module ([`sources_of`]).
    pub sources: &'a SourceSet,
    pub module: &'a ModulePath,
    pub prefs: Preferences,
    /// The lock of the file, if it has one.
    pub lock: Option<&'a SourceLock>,
    pub settings: &'a Settings,
}

/// The reset road for `name` (with `text`, on disk where `loader` says, else at `name`), as
/// [`crate::outcome_in`] takes it: the std of [`std_sources`], the files of [`sources_with`] with the project's
/// modules as `loader` holds them ([`held_of`]), the lock beside the file, and what the
/// project's manifest says of the build as `catalogs` carries it: the supply channels in its
/// order, and the warnings made errors (`guidelines = "error"` or `--strict`).
pub fn outcome_at(
    name: &str,
    text: &str,
    loader: &netsmith_check::Loader,
    catalogs: &netsmith_solve::Catalogs,
    settings: &Settings,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    let general = |message: String| {
        vec![Problem::general(
            Stage::Check,
            message.clone(),
            format!("error: {message}\n"),
        )]
    };
    let path = loader
        .path_of(name)
        .map_or_else(|| PathBuf::from(name), Path::to_path_buf);
    let lock = match settings.unlocked {
        true => None,
        false => read_lock_beside(&path).map_err(general)?,
    };
    outcome_locked(
        name,
        text,
        loader,
        catalogs,
        settings,
        lock.as_ref(),
        libraries,
        observe,
    )
}

/// [`outcome_at`] with `lock` in place of the lock beside the file: what `project lock` builds
/// with ([`lock::refresh`]).
#[allow(clippy::too_many_arguments)]
pub fn outcome_locked(
    name: &str,
    text: &str,
    loader: &netsmith_check::Loader,
    catalogs: &netsmith_solve::Catalogs,
    settings: &Settings,
    lock: Option<&SourceLock>,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    let general = |message: String| {
        vec![Problem::general(
            Stage::Check,
            message.clone(),
            format!("error: {message}\n"),
        )]
    };
    let path = loader
        .path_of(name)
        .map_or_else(|| PathBuf::from(name), Path::to_path_buf);
    let std = std_sources().map_err(general)?;
    let (sources, module) = sources_with(&path, text, std, &held_of(loader)).map_err(general)?;
    let prefs = preferences(catalogs);
    let physical = physical_of(name, &path, loader).map_err(|errors| {
        errors
            .into_iter()
            .flat_map(general)
            .collect::<Vec<Problem>>()
    })?;
    outcome_with(
        &Road {
            name,
            sources: &sources,
            module: &module,
            prefs,
            lock,
            settings,
        },
        physical.as_ref(),
        libraries,
        observe,
    )
}

/// What the project's manifest says of a resolve, as `catalogs` carries it: the supply channels
/// in its order, and the warnings made errors (`guidelines = "error"` or `--strict`). The
/// editor's swap resolves again with it.
pub fn preferences(catalogs: &netsmith_solve::Catalogs) -> Preferences {
    // The default channels are no list of the project's: the solver's own order stands.
    let channels = catalogs.channels();
    Preferences {
        warnings: if catalogs.strict_guidelines() {
            WarningLevel::Error
        } else {
            WarningLevel::Report
        },
        channels: if channels == Channel::DEFAULT {
            Vec::new()
        } else {
            channels.iter().map(|c| c.word().to_string()).collect()
        },
        ..Preferences::default()
    }
}

/// The physical file paired with the source `name` (ADR 0048), read by the bridge
/// ([`physical::Physical::read`]): the one `loader` holds (an editor's unsaved text included),
/// else `<stem>.physical.nsm` beside `path` on disk; `None` when there is none.
///
/// An enclosure it imports (`src::case`, ADR 0132) is the file of that module below the
/// project's root, or below the source's folder's parent in no project:
/// `src/case.physical.nsm`, else the module `loader` holds, else `src/case.nsm` (switch plan
/// C2: the enclosure file becomes `src/case.physical.nsm` at the switch).
fn physical_of(
    name: &str,
    path: &Path,
    loader: &netsmith_check::Loader,
) -> Result<Option<physical::Physical>, Vec<String>> {
    let file = match loader.physical_of(name) {
        Some((file, text)) => physical::File {
            name: file.clone(),
            text: text.clone(),
        },
        None => {
            let beside = path.with_extension("physical.nsm");
            match std::fs::read_to_string(&beside) {
                Ok(text) => physical::File {
                    name: netsmith_check::physical_file_name(name),
                    text,
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(vec![format!("{}: {e}", beside.display())]),
            }
        }
    };
    let folder = std::path::absolute(path)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let base = folder
        .as_deref()
        .and_then(|f| project_root(f).or_else(|| f.parent().map(Path::to_path_buf)));
    let find = |module: &str| -> Result<Option<physical::File>, String> {
        let relative = module.replace("::", "/");
        let on_disk = |ext: &str| -> Result<Option<physical::File>, String> {
            let Some(base) = &base else { return Ok(None) };
            let at = base.join(format!("{relative}.{ext}"));
            match std::fs::read_to_string(&at) {
                Ok(text) => Ok(Some(physical::File {
                    name: format!("{relative}.{ext}"),
                    text,
                })),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(format!("{}: {e}", at.display())),
            }
        };
        if let Some(found) = on_disk("physical.nsm")? {
            return Ok(Some(found));
        }
        if let Some((_, name, text)) = loader.modules().into_iter().find(|(k, _, _)| *k == module) {
            return Ok(Some(physical::File {
                name: name.to_string(),
                text: text.to_string(),
            }));
        }
        on_disk("nsm")
    };
    physical::Physical::read(file, &find).map(Some)
}

/// Checks the sources, then resolves and realizes every board and system the file's module
/// defines (a board that one of its systems places is built as that system's, not again alone),
/// and exports each board as the old road does.
pub fn outcome(
    road: &Road<'_>,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    outcome_with(road, None, libraries, observe)
}

/// [`outcome`], with what the board's physical file states put into each board alone that a
/// unit of it names ([`physical::apply`]), and the panel it states ([`physical::panel`]). A
/// unit that names no such board is an error.
pub fn outcome_with(
    road: &Road<'_>,
    physical: Option<&physical::Physical>,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    // The stages are timed as the old road's are (`NETSMITH_TIMINGS=1`): `check` of the file,
    // `solve` (the resolve), `design` (the realize) and `export` of each board.
    let checked = Arc::new(timings::stage("check", road.name, || {
        check(road.sources, &options())
    }));
    if !checked.is_ok() {
        let mut found = problems(&checked, &checked.diagnostics, Stage::Check, None);
        note_old_language(road.sources, &mut found);
        return Err(found);
    }
    let program = &checked.program;
    let Some(module) = program.modules.iter().find(|m| &m.path == road.module) else {
        let message = format!("{} is not a module of the reset road", road.name);
        return Err(vec![Problem::general(
            Stage::Check,
            message.clone(),
            format!("error: {message}\n"),
        )]);
    };
    let units: Vec<_> = module
        .defs
        .iter()
        .copied()
        .filter(|&d| matches!(program.def(d).kind, DefKind::Board | DefKind::System))
        .collect();
    if units.is_empty() {
        let message = format!("{} has no `board` to build", road.name);
        return Err(vec![Problem::general(
            Stage::Check,
            message.clone(),
            format!("{message}\n"),
        )]);
    }
    let project = |lock| Project {
        checked: &checked,
        prefs: road.prefs.clone(),
        lock,
        locked: road.settings.locked,
    };
    let lock_of = |name: &str| road.lock.and_then(|l| l.boards.get(name));
    // What the progress lines count: each system, and each board no system of the file has
    // as a member, the units built on their own (a board a system places is built with it).
    let members: BTreeSet<_> = units
        .iter()
        .filter(|&&u| program.def(u).kind == DefKind::System)
        .flat_map(|&u| &program.def(u).members)
        .filter_map(|m| match m.ty {
            netsmith_semantics::ir::Ty::Inst { def, .. } => Some(def),
            _ => None,
        })
        .collect();
    let counted: Vec<_> = units
        .iter()
        .copied()
        .filter(|u| program.def(*u).kind == DefKind::System || !members.contains(u))
        .collect();
    let at = |unit| step_at(&counted, unit);
    // The systems first: a board one of them places is not built alone.
    let mut resolved: BTreeMap<usize, Resolved> = BTreeMap::new();
    let mut placed = BTreeSet::new();
    for (i, &unit) in units.iter().enumerate() {
        if program.def(unit).kind != DefKind::System {
            continue;
        }
        let name = &program.def(unit).name;
        let (n, total) = at(unit);
        observe(step(Stage::Solve, name, n, total));
        let done = timings::stage("solve", name, || resolve(&project(lock_of(name)), unit));
        if let Some(system) = &done.elaborated.system {
            placed.extend(
                system
                    .boards
                    .iter()
                    .map(|&b| done.elaborated.board.inst(b).def),
            );
        }
        resolved.insert(i, done);
    }
    if let Some(physical) = physical {
        let alone: Vec<String> = units
            .iter()
            .filter(|&&u| program.def(u).kind == DefKind::Board && !placed.contains(&u))
            .map(|&u| program.def(u).name.clone())
            .collect();
        let stray = physical::stray_units(physical, &alone);
        if !stray.is_empty() {
            return Err(stray.into_iter().flat_map(design_problem).collect());
        }
    }
    let mut boards = Vec::new();
    let mut panels = Vec::new();
    let mut lock = SourceLock::default();
    for (i, &unit) in units.iter().enumerate() {
        let def = program.def(unit);
        if def.kind == DefKind::Board && placed.contains(&unit) {
            continue;
        }
        let name = def.name.clone();
        let done = match resolved.remove(&i) {
            Some(done) => done,
            None => {
                let (n, total) = at(unit);
                observe(step(Stage::Solve, &name, n, total));
                timings::stage("solve", &name, || resolve(&project(lock_of(&name)), unit))
            }
        };
        let errors: Vec<Diagnostic> = done
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .cloned()
            .collect();
        if !errors.is_empty() {
            return Err(problems(&checked, &errors, Stage::Solve, Some(&name)));
        }
        let (n, total) = at(unit);
        observe(step(Stage::Design, &name, n, total));
        let held: Held = lock_of(&name)
            .map(|l| l.designators.clone())
            .unwrap_or_default();
        let roots: Vec<InstId> = match &done.elaborated.system {
            Some(system) => system.boards.clone(),
            None => vec![InstId::BOARD],
        };
        let realized = timings::stage("design", &name, || {
            let mut processes = BTreeMap::new();
            for &root in &roots {
                let own = process::process_of(&checked, &done, root)?;
                processes.insert(root, own.or_else(|| road.settings.process.clone()));
            }
            realize_each(&checked, &done, &held, &|root| {
                processes.get(&root).cloned().flatten()
            })
        })
        .map_err(|errors| problems(&checked, &errors, Stage::Design, Some(&name)))?;
        let mut board_lock = done.lock.clone();
        for r in &realized {
            board_lock.designators.extend(r.designators.clone());
        }
        let done = Arc::new(done);
        let members: Vec<String> = roots
            .iter()
            .map(|&r| done.elaborated.board.inst(r).path.0.clone())
            .collect();
        // The board's panel (P2 4.6), read with the checked std's `VCutPanel` (switch plan C3).
        if let Some(physical) = physical
            && done.elaborated.system.is_none()
        {
            let spec = physical::panel(physical, &name, program).map_err(|errors| {
                errors
                    .into_iter()
                    .flat_map(design_problem)
                    .collect::<Vec<_>>()
            })?;
            panels.extend(spec);
        }
        let mut footprints = BTreeMap::new();
        for (n, (mut one, root)) in realized.into_iter().zip(&roots).enumerate() {
            if let Some(physical) = physical
                && done.elaborated.system.is_none()
            {
                physical::apply(physical, &name, *root, &held, &mut one).map_err(|errors| {
                    errors
                        .into_iter()
                        .flat_map(design_problem)
                        .collect::<Vec<_>>()
                })?;
                board_lock.designators.extend(one.designators.clone());
            }
            let (system, board) = match &done.elaborated.system {
                Some(_) => (Some(name.as_str()), members[n].clone()),
                None => (None, name.clone()),
            };
            let mine = |path: &str| match &done.elaborated.system {
                None => true,
                Some(_) => {
                    let under = |m: &str| path == m || path.starts_with(&format!("{m}."));
                    under(&members[n]) || (n == 0 && !members.iter().any(|m| under(m)))
                }
            };
            let notes = solver_notes(&checked, &done);
            let origins = one.origins.clone();
            let row_heights = row_heights(&one);
            let mut designed = adapt(one, &channels(&road.prefs));
            designed.guidelines = guidelines(&done, &mine);
            let trace = Trace::Reset(crate::ResetTrace {
                checked: checked.clone(),
                resolved: done.clone(),
                root: *root,
                origins,
            });
            let mapping = match libraries {
                Some(l) => Some(add_packages(&l.mapping, [&designed.design]).map_err(|e| {
                    vec![Problem::general(
                        Stage::Design,
                        format!("{name}: {e}"),
                        format!("error: {name}: {e}\n"),
                    )]
                })?),
                None => None,
            };
            let label = match system {
                Some(system) => format!("{system}/{board}"),
                None => board.clone(),
            };
            let mut built = timings::stage("export", &label, || {
                export(
                    system,
                    &board,
                    designed,
                    notes,
                    trace,
                    &netsmith_check::Sources::default(),
                    libraries.map(|l| (l, mapping.as_ref().unwrap_or(&l.mapping))),
                )
            })?;
            built.catalog_heights = row_heights;
            // Keyed by the part's path in the unit, as the designators are: `led.r1` in a
            // system.
            let prefix = match &done.elaborated.system {
                Some(_) => format!("{}.", members[n]),
                None => String::new(),
            };
            built.providers = provider_notes(&checked.program, &done.choices, &prefix);
            footprints.extend(built.footprints.iter().map(|(path, f)| {
                (
                    format!("{prefix}{path}"),
                    LockedFootprint {
                        footprint: f.id.clone(),
                        hash: f.hash.clone(),
                    },
                )
            }));
            boards.push(built);
        }
        // The footprints the export read (ADR 0145); with no library read, the lock's own.
        if libraries.is_some() {
            board_lock.footprints = footprints;
        }
        lock.boards.insert(name.clone(), board_lock);
    }
    Ok(Outcome {
        boards,
        systems: Vec::new(),
        panels,
        lock: netsmith_solve::PickLock::new(""),
        hand_picks: crate::pick_lock::HandPickNotes::new(),
        pins: Default::default(),
        reset_lock: Some(lock),
    })
}

/// A problem of the design stage with no place but the one its message names.
fn design_problem(message: String) -> Vec<Problem> {
    vec![Problem::general(
        Stage::Design,
        message.clone(),
        format!("error: {message}\n"),
    )]
}

/// What a file the reset language's parser refuses and the old one reads is told (switch plan
/// A6): the one hint a person with a project of before the switch gets.
pub const OLD_LANGUAGE: &str =
    "this file is in the language of netsmith 0.12 and before; see docs/MIGRATING.md";

/// Adds [`OLD_LANGUAGE`] as a note to the first problem of each file of the project (not of
/// std) that the new parser refuses and `netsmith_lang::parse` reads cleanly.
fn note_old_language(sources: &SourceSet, problems: &mut [Problem]) {
    for (path, file) in &sources.modules {
        if path.segments().first().map(String::as_str) == Some(STD)
            || netsmith_syntax::parse_file(&file.text).1.is_empty()
            || netsmith_lang::parse(&file.text).is_err()
        {
            continue;
        }
        let note = format!("note: {}: {OLD_LANGUAGE}\n", file.name);
        let first = problems
            .iter()
            .position(|p| p.at.as_ref().is_some_and(|at| at.file == file.name))
            .or((!problems.is_empty()).then_some(0));
        if let Some(i) = first {
            problems[i].rendered.push_str(&note);
        }
    }
}

/// Where `unit` stands among the units a progress line counts, and how many there are (a
/// unit outside them, a board a system places that the file's systems do not name, is
/// counted after them).
fn step_at<T: PartialEq>(counted: &[T], unit: T) -> (usize, usize) {
    match counted.iter().position(|u| *u == unit) {
        Some(i) => (i, counted.len()),
        None => (counted.len(), counted.len() + 1),
    }
}

fn step(stage: Stage, board: &str, done: usize, total: usize) -> Step<'_> {
    Step {
        stage,
        board,
        done,
        total,
    }
}

/// The project's supply channels in its order, the default when it names none.
fn channels(prefs: &Preferences) -> Vec<Channel> {
    let named: Vec<Channel> = prefs
        .channels
        .iter()
        .filter_map(|w| Channel::parse(w))
        .collect();
    if named.is_empty() {
        Channel::DEFAULT.to_vec()
    } else {
        named
    }
}

/// The heights of `realized` that are the picked row's alone (P3 3.1.1), with the row, so
/// that `fab-notes.txt` and the 3D view say where each figure came from, as the old road's
/// catalog heights do (`heights::CatalogHeight`).
fn row_heights(realized: &Realized) -> Vec<CatalogHeight> {
    let design = &realized.design;
    realized
        .row_heights
        .iter()
        .filter_map(|path| {
            let i = design.parts.iter().position(|p| &p.path == path)?;
            let height = design.features.heights.iter().find(|h| &h.path == path)?;
            let s = &realized.sourcing[i];
            Some(CatalogHeight {
                refdes: design.parts[i].refdes.clone(),
                path: path.clone(),
                height: height.height,
                lcsc: s
                    .suppliers
                    .iter()
                    .find(|o| o.supplier == "lcsc")
                    .map(|o| o.code.clone()),
                mpn: s.mpn.clone(),
            })
        })
        .collect()
}

/// The old [`Designed`] of a board realized (design 5.3): its design and the sourcing of each
/// part, with the notes of the design stage as track notes. Nothing of the old road's sites,
/// generics, environment or rows is known here, so those are empty; the old instances are
/// not known either, so `origins` is empty (the trace holds the new ones).
pub fn adapt(realized: Realized, channels: &[Channel]) -> Designed {
    let sourcing = realized
        .sourcing
        .iter()
        .zip(&realized.design.parts)
        .map(|(s, part)| sourced(s, part, &realized.design.features.not_fitted, channels))
        .collect();
    let note_causes = vec![Cause::Track; realized.notes.len()];
    Designed {
        design: realized.design,
        sourcing,
        origins: Vec::new(),
        guidelines: Vec::new(),
        environment: None,
        notes: realized.notes,
        note_causes,
        constraint_sites: Default::default(),
        offset_sites: Vec::new(),
        pin_distance_sites: Vec::new(),
        net_route_sites: Vec::new(),
        soft_margin_sites: Vec::new(),
        keep_apart_sites: Vec::new(),
        protrusion_sites: Vec::new(),
        model_sites: Vec::new(),
        case_model_sites: Vec::new(),
        logo_sites: Vec::new(),
    }
}

/// The old `Sourced` of a part: the first of its row's offers that a channel of the project
/// buys by, in the project's channel order, with its class as the old library.
fn sourced(
    s: &Sourcing,
    part: &netsmith_core::Part,
    not_fitted: &[NotFitted],
    channels: &[Channel],
) -> Sourced {
    let offer = |supplier: &netsmith_semantics::ir::Supplier| Offer {
        supplier: supplier.supplier.clone(),
        manufacturer: s.manufacturer.clone(),
        mpn: s.mpn.clone().unwrap_or_default(),
        sku: supplier.code.clone(),
        class: supplier.class.as_deref().and_then(library),
        source: String::new(),
        checked: None,
        notes: None,
        at: String::new(),
        built_in: false,
    };
    let bought = channels.iter().find_map(|&channel| {
        s.suppliers
            .iter()
            .map(offer)
            .find(|o| channel.takes(o))
            .map(|o| (channel, o))
    });
    Sourced {
        refdes: s.refdes.clone(),
        kind: part.kind.clone(),
        value: part.value.clone(),
        package: part.package.clone(),
        sku: bought.as_ref().map(|(_, o)| o.sku.clone()),
        channel: bought.as_ref().map(|(c, _)| *c),
        manufacturer: s.manufacturer.clone(),
        mpn: s.mpn.clone(),
        library: bought.and_then(|(_, o)| o.class),
        assembly: s.assembly,
        assembly_stated: s.assembly_stated,
        catalog_height: None,
        generic: None,
        resolved_row: None,
        not_fitted: s.not_fitted.then(|| {
            not_fitted
                .iter()
                .find(|n| n.refdes == s.refdes)
                .cloned()
                .unwrap_or(NotFitted {
                    refdes: s.refdes.clone(),
                    tune: None,
                })
        }),
    }
}

/// The old library of a supplier's class word (`basic`), as the offers files write it.
fn library(class: &str) -> Option<Library> {
    match class.trim().to_ascii_lowercase().as_str() {
        "basic" => Some(Library::Basic),
        "extended" => Some(Library::Extended),
        "preferred" => Some(Library::Preferred),
        _ => None,
    }
}

/// The judge's warnings that failed (`Resolved::judged`) as guidelines, with the check's name
/// as the rule (the seam's open question 12): those about the instances `mine` takes.
fn guidelines(resolved: &Resolved, mine: &dyn Fn(&str) -> bool) -> Vec<Guideline> {
    let board = &resolved.elaborated.board;
    resolved
        .judged
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Warning && f.outcome == Judgement::Fails)
        .filter(|f| mine(&f.inst.0))
        .map(|f| Guideline {
            rule: match f.origin {
                Origin::Check(c) => board.checks[c.index()]
                    .name
                    .as_deref()
                    .map_or(netsmith_resolve::messages::CHECK, rule_word),
                Origin::Relation(_) => netsmith_resolve::messages::BOUND,
                Origin::Tool(rule) => rule,
            },
            message: f.message.clone(),
            at: None,
        })
        .collect()
}

/// A check's name as the `'static` word a guideline's rule is: each name kept once, so the
/// words are as many as the names of the checks built, not the builds.
fn rule_word(name: &str) -> &'static str {
    static WORDS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut words = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(word) = words.get(name) {
        return word;
    }
    let word: &'static str = Box::leak(name.to_string().into_boxed_str());
    words.insert(word);
    word
}

/// The notes the resolve gave (a locked choice that moved), as the old road's solver notes.
/// The generic each chosen provider of a board stands for (ADR 0068), as the old road gave
/// it in [`crate::Built::providers`]: what the bill of materials' `via` reads. A lone provider
/// is no choice (`netsmith_elaborate::choices`), so a part of a catalog family has none. The
/// paths are from the board, without `prefix` (the board's path in a system).
fn provider_notes(
    program: &netsmith_semantics::ir::Program,
    choices: &netsmith_elaborate::Choices,
    prefix: &str,
) -> Vec<crate::ProviderNote> {
    choices
        .picks
        .iter()
        .filter(|(key, _)| key.slot == netsmith_elaborate::ChoiceSlot::Provider)
        .filter_map(|(key, &def)| {
            let path = key.inst.0.strip_prefix(prefix)?;
            let chosen = program.def(def);
            let generic = *chosen.provides.first()?;
            Some(crate::ProviderNote {
                path: path.to_string(),
                generic: program.def(generic).name.clone(),
                chosen: chosen.name.clone(),
                passed_over: Vec::new(),
                candidates: program.providers.of(generic).len(),
            })
        })
        .collect()
}

fn solver_notes(checked: &Checked, resolved: &Resolved) -> Vec<Noted> {
    resolved
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Note)
        .map(|d| {
            let (line, _) = checked.sources.line_col(d.at);
            (
                format!("{}:{line}: {}", checked.sources.name(d.at.file), d.message),
                Cause::Other,
            )
        })
        .collect()
}

/// Where `at` is in `sources`, in lines and columns.
pub(crate) fn location(
    sources: &netsmith_semantics::Sources,
    at: netsmith_semantics::At,
) -> Location {
    let (line, column) = sources.line_col(at);
    let mut end = at;
    end.span.start = at.span.end.max(at.span.start);
    let (end_line, end_column) = sources.line_col(end);
    Location {
        file: sources.name(at.file).to_string(),
        line,
        column,
        end_line,
        end_column,
    }
}

/// The problems of the diagnostics of a stage, each with its place.
fn problems(
    checked: &Checked,
    diagnostics: &[Diagnostic],
    stage: Stage,
    board: Option<&str>,
) -> Vec<Problem> {
    let sources = &checked.sources;
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| Problem {
            message: d.message.clone(),
            at: Some(location(sources, d.at)),
            rendered: netsmith_semantics::diag::render(sources, std::slice::from_ref(d)),
            stage,
            board: board.map(str::to_string),
            path: None,
            solved: None,
        })
        .collect()
}
