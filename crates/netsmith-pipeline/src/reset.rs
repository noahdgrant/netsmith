//! The reset road (#1781; `docs/research/design-seam-design.md` 5.3): a source of the reset
//! language (`docs/spec`) built through `netsmith-semantics`, `netsmith-elaborate`,
//! `netsmith-resolve` and `netsmith-realize`, and handed on as the [`Outcome`] the old road
//! makes, so that everything after the design stage reads it unchanged.
//!
//! - **The switch** is a tool setting, not language (the seam's open question 14): the hidden
//!   `--reset` flag of `board build` and `board fab` ([`choose`]), and `NETSMITH_RESET=1` for the
//!   editor. [`crate::outcome_observed`] takes this road when it is on ([`chosen`]). It goes when
//!   the old road goes.
//! - **Its std** is the proof of the spec and the stages' fixtures, as `netsmith-realize`'s tests
//!   read them ([`fixture_std`]), until the new std is written. The folder of the file built is a
//!   module root named after the folder: `ports/led.nsm` is `ports::led`, beside `ports::parts`.
//!   The project's catalogs are the `catalogs/` folder beside that folder, their rows added to
//!   std's project files of the same family.
//! - **The lock** is the new road's (`netsmith_resolve::read_lock`), beside the source as
//!   `<stem>.lock.toml`, with the designators the design stage gave ([`Outcome::reset_lock`]).
//! - **The process**: until the layout spec defines `Process`'s members, the caller gives one
//!   (the seam's open question 2); [`Settings::default`] gives [`two_layer`].
//! - **The adapter** ([`adapt`]) makes the old [`Designed`] from a [`Realized`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use netsmith_core::{Cause, NotFitted, Process};
use netsmith_design::guidelines::Guideline;
use netsmith_design::{Designed, Sourced};
use netsmith_elaborate::model::InstId;
use netsmith_kicad::Mapping;
use netsmith_realize::{Held, Realized, Sourcing, realize};
use netsmith_resolve::model::SourceLock;
use netsmith_resolve::model::judged::{Origin, Outcome as Judgement};
use netsmith_resolve::{Preferences, Project, Resolved, WarningLevel, resolve};
use netsmith_semantics::ir::DefKind;
use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{
    CatalogOrigin, Checked, Diagnostic, ItemPath, LangItems, Options, Severity, SourceFile,
    SourceSet, check,
};
use netsmith_solve::offers::Offer;
use netsmith_solve::{Channel, Library};

use crate::{Libraries, Location, Noted, Outcome, Problem, Stage, Step, Trace, export};

/// What the reset road is given that the source does not say.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Every board's process (the seam's open question 2): [`two_layer`] by default.
    pub process: Option<Process>,
    /// `--locked` (13 4.6.3): a locked choice that no longer works is an error, and so is a lock
    /// that the build would change or that is not there.
    pub locked: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            process: Some(two_layer()),
            locked: false,
        }
    }
}

static CHOSEN: Mutex<Option<Settings>> = Mutex::new(None);

/// Takes the reset road for every build of this process (the hidden `--reset` flag).
pub fn choose(settings: Settings) {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings);
}

/// The reset road's settings when it is chosen: by [`choose`], or by `NETSMITH_RESET=1` with
/// the default settings. `None`: the old road.
pub fn chosen() -> Option<Settings> {
    if let Some(settings) = CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(settings);
    }
    (std::env::var("NETSMITH_RESET").as_deref() == Ok("1")).then(Settings::default)
}

/// JLCPCB's two-layer process, as the old std's `TwoLayer` gives it and the examples' committed
/// design files hold it (`reset/two_layer.json`; a test holds the two equal).
pub fn two_layer() -> Process {
    static PROCESS: OnceLock<Process> = OnceLock::new();
    PROCESS
        .get_or_init(|| {
            serde_json::from_str(include_str!("reset/two_layer.json"))
                .expect("reset/two_layer.json is a process")
        })
        .clone()
}

/// The root of the checkout the reset road reads its std from: `NETSMITH_RESET_STD`, else the
/// checkout this crate was built in.
pub fn std_root() -> PathBuf {
    match std::env::var_os("NETSMITH_RESET_STD") {
        Some(root) => PathBuf::from(root),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    }
}

/// The module roots of the reset road's std, below [`std_root`], by prefix.
const STD_ROOTS: &[(&str, &str)] = &[
    ("proof", "docs/spec/proof"),
    ("src", "crates/netsmith-elaborate/tests/fixtures/src"),
    ("fx", "crates/netsmith-resolve/tests/fixtures/fx"),
];

/// The reset road's std, until the new std is written: the proof as `proof`, elaboration's
/// fixtures as `src` and resolve's as `fx`; as std's catalogs the semantics crate's and
/// resolve's `std_catalogs`, and as the project's resolve's `catalogs` (the set
/// `netsmith-realize`'s tests check against, `tests/common/mod.rs`).
pub fn fixture_std(root: &Path) -> Result<SourceSet, String> {
    let mut set = SourceSet::default();
    for (prefix, dir) in STD_ROOTS {
        let dir = root.join(dir);
        set.add_dir(&dir, prefix)
            .map_err(|e| format!("the reset road's std: {}: {e}", dir.display()))?;
    }
    let catalogs = [
        (
            "crates/netsmith-semantics/tests/fixtures/proof/catalogs",
            CatalogOrigin::Std,
        ),
        (
            "crates/netsmith-resolve/tests/fixtures/std_catalogs",
            CatalogOrigin::Std,
        ),
        (
            "crates/netsmith-resolve/tests/fixtures/catalogs",
            CatalogOrigin::Project,
        ),
    ];
    for (dir, origin) in catalogs {
        let dir = root.join(dir);
        set.add_catalogs(&dir, origin)
            .map_err(|e| format!("the reset road's std: {}: {e}", dir.display()))?;
    }
    Ok(set)
}

/// What a check of the reset road's std is run with: `Part` and `Board` the proof's, and
/// `Mating` elaboration's fixture's (12 4.3.2), as the stages' tests have them.
pub fn options() -> Options {
    Options {
        lang: LangItems {
            mating: Some(ItemPath::new("src::mating", "Mating")),
            ..LangItems::proof()
        },
    }
}

/// `std` with the folder of `path` as a module root named after the folder, the file itself
/// with `text` (what an editor holds, saved or not), and the rows of the `catalogs/` folder
/// beside that folder added to the project's catalogs. Gives the set and the file's module.
pub fn sources_of(
    path: &Path,
    text: &str,
    mut std: SourceSet,
) -> Result<(SourceSet, ModulePath), String> {
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let folder = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    let prefix = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| {
            format!(
                "{}: the reset road needs a file in a folder",
                path.display()
            )
        })?;
    if STD_ROOTS.iter().any(|(p, _)| *p == prefix) {
        return Err(format!(
            "{}: the reset road reads a file's folder as the module root `{prefix}`, which its std already has",
            path.display()
        ));
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{}: not a file", path.display()))?;
    let mine =
        SourceSet::from_dir(&folder, &prefix).map_err(|e| format!("{}: {e}", folder.display()))?;
    std.modules.extend(mine.modules);
    let module = ModulePath(vec![prefix.clone(), stem.clone()]);
    std.modules.insert(
        module.clone(),
        SourceFile {
            name: format!("{prefix}/{stem}.nsm"),
            text: text.to_string(),
        },
    );
    if let Some(dir) = folder.parent().map(|p| p.join("catalogs"))
        && dir.is_dir()
    {
        add_rows(&mut std, &dir)?;
    }
    Ok((std, module))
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

/// The lock beside `path`, if there is one.
pub fn read_lock_beside(path: &Path) -> Result<Option<SourceLock>, String> {
    let file = lock_path(path);
    match std::fs::read_to_string(&file) {
        Ok(text) => netsmith_resolve::read_lock(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", file.display())),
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
pub fn settle_lock(path: &Path, lock: &SourceLock, locked: bool) -> Result<Settled, String> {
    let file = lock_path(path);
    let text = netsmith_resolve::write_lock(lock);
    match std::fs::read_to_string(&file) {
        Ok(old) if old == text => Ok(Settled::default()),
        Ok(_) if locked => Err(format!(
            "error: the build would change {}, and --locked keeps it",
            file.display()
        )),
        Ok(_) => Ok(Settled {
            wrote: None,
            notes: vec![format!(
                "the choices made differ from {}; remove it to record them",
                file.display()
            )],
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if locked {
                return Err(format!(
                    "error: {} is not there, and --locked needs it",
                    file.display()
                ));
            }
            std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            Ok(Settled {
                wrote: Some(file),
                notes: Vec::new(),
            })
        }
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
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

/// The reset road for `name` (on disk at `path`, with `text`), as [`crate::outcome_observed`]
/// takes it: the std of [`fixture_std`], the lock beside the file, the default preferences
/// with the warnings made errors when `strict`.
pub fn outcome_at(
    name: &str,
    path: &Path,
    text: &str,
    strict: bool,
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
    let std = fixture_std(&std_root()).map_err(general)?;
    let (sources, module) = sources_of(path, text, std).map_err(general)?;
    let lock = read_lock_beside(path).map_err(general)?;
    let prefs = Preferences {
        warnings: if strict {
            WarningLevel::Error
        } else {
            WarningLevel::Report
        },
        ..Preferences::default()
    };
    outcome(
        &Road {
            name,
            sources: &sources,
            module: &module,
            prefs,
            lock: lock.as_ref(),
            settings,
        },
        libraries,
        observe,
    )
}

/// Checks the sources, then resolves and realizes every board and system the file's module
/// defines (a board that one of its systems places is built as that system's, not again alone),
/// and exports each board as the old road does.
pub fn outcome(
    road: &Road<'_>,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    let checked = Arc::new(check(road.sources, &options()));
    if !checked.is_ok() {
        return Err(problems(&checked, &checked.diagnostics, Stage::Check, None));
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
    // The systems first: a board one of them places is not built alone.
    let mut resolved: BTreeMap<usize, Resolved> = BTreeMap::new();
    let mut placed = BTreeSet::new();
    for (i, &unit) in units.iter().enumerate() {
        if program.def(unit).kind != DefKind::System {
            continue;
        }
        let name = &program.def(unit).name;
        observe(step(Stage::Solve, name, i, units.len()));
        let done = resolve(&project(lock_of(name)), unit);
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
    let mut boards = Vec::new();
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
                observe(step(Stage::Solve, &name, i, units.len()));
                resolve(&project(lock_of(&name)), unit)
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
        observe(step(Stage::Design, &name, i, units.len()));
        let held: Held = lock_of(&name)
            .map(|l| l.designators.clone())
            .unwrap_or_default();
        let realized = realize(&checked, &done, &held, road.settings.process.as_ref())
            .map_err(|errors| problems(&checked, &errors, Stage::Design, Some(&name)))?;
        let mut board_lock = done.lock.clone();
        for r in &realized {
            board_lock.designators.extend(r.designators.clone());
        }
        lock.boards.insert(name.clone(), board_lock);
        let roots: Vec<InstId> = match &done.elaborated.system {
            Some(system) => system.boards.clone(),
            None => vec![InstId::BOARD],
        };
        let done = Arc::new(done);
        let members: Vec<String> = roots
            .iter()
            .map(|&r| done.elaborated.board.inst(r).path.0.clone())
            .collect();
        for (n, (one, root)) in realized.into_iter().zip(&roots).enumerate() {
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
            let built = export(
                system,
                &board,
                designed,
                notes,
                trace,
                &netsmith_check::Sources::default(),
                libraries.map(|l| (l, mapping.as_ref().unwrap_or(&l.mapping))),
            )?;
            boards.push(built);
        }
    }
    Ok(Outcome {
        boards,
        systems: Vec::new(),
        panels: Vec::new(),
        lock: netsmith_solve::PickLock::new(""),
        hand_picks: crate::pick_lock::HandPickNotes::new(),
        pins: Default::default(),
        reset_lock: Some(lock),
    })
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
