//! The layout file beside a source file (ADR 0020 item 7, ADR 0032): `<stem>.pcb.toml`.
//!
//! It is optional. `fab` and the editor's PCB view read it when it exists. A board of a system
//! defined in another file reads the one beside that file ([`board_file`], issue #1327). It tells the placer
//! which face each part is on and what to keep clear of
//! ([`netsmith_pcb::place_options`]), and then puts what it holds on the placed board with
//! [`netsmith_pcb::apply_layout`].
//!
//! Why a file beside the source, with the geometry of a placement in it (ADR 0020 item 7,
//! decided by the owner on 2026-11-02, and amended by ADR 0048: a requirement on where a part
//! goes is in the physical file, and the solutions stay here). A generated `.kicad_pcb` is
//! never read back (ADR 0006), so a hand layout survives regeneration only if netsmith owns
//! where it is stored. The file is keyed by instance path (`stage.output_cap`), which does not
//! change when reference designators are renumbered. A part with no entry is placed by the
//! placer, a `locked` entry is fixed and the placer places the rest round it, and an entry for
//! a path that is gone is an error naming it. The source stays free of geometry. What the
//! circuit implies is derived by the placer (a capacitor between a rail's two pins on the net
//! of a supply pin of a part is a decoupling capacitor, and parts of one module are grouped
//! by instance path). Rejected: constraints in the source (`.c1 near .u.vdd`): a hint that
//! travels with the module is an advantage, but `near` is an unordered relation over geometry
//! that needs a distance and a checker, it cannot say a fixed position (so a file is needed
//! anyway), and a module can name only its own parts. A `near` or `group` statement waits for
//! a case the derived placement gets wrong, and is then a decision with a real example.

use std::path::{Path, PathBuf};

use netsmith_pcb::Layout;

/// The layout file of a source file: `led.nsm` has `led.pcb.toml`.
pub fn layout_path(source: &Path) -> PathBuf {
    source.with_extension("pcb.toml")
}

/// The layout in the file at `file`, with the name to quote it by, or `None` if there is no
/// such file. `boards` are the names of all the boards of the source file: a table for a board
/// that is gone is read past (P4 4.3.3), and [`read_noted`] says it. A file that cannot be read
/// or has a wrong table is an error naming it.
pub fn read(file: &Path, boards: &[String]) -> Result<Option<(Layout, String)>, String> {
    read_checked(file, Some(boards))
}

/// [`read`], with the tables of the boards that are not among `boards` left out when it is
/// given: none for a board's own layout file read by a build of a system ([`BoardFile::own`]).
pub fn read_checked(
    file: &Path,
    boards: Option<&[String]>,
) -> Result<Option<(Layout, String)>, String> {
    read_noted(file, boards).map(|(layout, _)| layout)
}

/// A note of what a read left out, if it left something out.
type Note = Option<String>;

/// [`read_checked`], with the note that names the tables it left out (a board the source no
/// longer has, P4 4.3.3): the next tool write of the file leaves them out too.
pub fn read_noted(
    file: &Path,
    boards: Option<&[String]>,
) -> Result<(Option<(Layout, String)>, Note), String> {
    let name = file.display().to_string();
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((None, None)),
        Err(e) => return Err(format!("{name}: {e}")),
    };
    let mut layout = Layout::parse(&text, &name).map_err(|e| e.to_string())?;
    let note = boards.and_then(|boards| {
        let known: Vec<&str> = boards.iter().map(String::as_str).collect();
        layout.drop_stale_boards(&known, &name)
    });
    Ok((Some((layout, name)), note))
}

/// What a build reads of the layout file for the board of `design` (P4 4.2, 4.3), with the
/// notes that say what it read past: `layout` with
///
/// - each entry for a part the board does not have left out (P4 4.3.1); when the record of the
///   last placement ([`crate::parts_record`]) shows that the part was renamed and the match is
///   certain (P4 4.3.2), the note names the new path and `netsmith layout rename`, which carries
///   the entry, and so does the next write of the file by a tool ([`tidy`]): a build gives the
///   board a clean checkout gives;
/// - each unlocked entry that is no longer legal left out, so that the placer places the part
///   again (P4 4.2.3, question 20 (a)): what the placement check finds of the entries before
///   anything is placed among the parts and on the outline (its courtyard overlaps a part the
///   file places or a requirement pins, or lies on another's pins; it is past the outline or in
///   a cutout, or a pad is too near either; its hole is too near another). Of two unlocked
///   entries that overlap, the first by path stays. A keepout, a height limit or a requirement
///   of the physical file that an entry breaks is a finding with its numbers, as before: the
///   person who moved the part sees the two statements that disagree.
///
/// The file is not written. A locked entry in a fault stays, and the placer refuses it as
/// before.
pub fn for_board(
    design: &netsmith_core::Design,
    layout: Option<&(Layout, String)>,
    libraries: &netsmith_pipeline::Libraries,
) -> (Option<(Layout, String)>, Vec<String>) {
    read_for(design, layout, libraries, true)
}

/// [`for_board`], with the unlocked entries that are no longer legal left in when `again` is
/// false: the editor's board, where a part the person just moved into a fault stays where it
/// was put and the fault is a finding on it.
fn read_for(
    design: &netsmith_core::Design,
    layout: Option<&(Layout, String)>,
    libraries: &netsmith_pipeline::Libraries,
    again: bool,
) -> (Option<(Layout, String)>, Vec<String>) {
    let Some((read, file)) = layout else {
        return (None, Vec::new());
    };
    let mut notes = Vec::new();
    let mut laid = (read.clone(), file.clone());
    if laid
        .0
        .boards
        .get(&design.name)
        .is_some_and(|t| !t.parts.is_empty())
    {
        let mut probe = laid.0.clone();
        let carried = probe.carry_renames(
            design,
            &crate::parts_record::facts(design, &libraries.mapping),
            &crate::parts_record::read(Path::new(file), &design.name),
        );
        notes.extend(laid.0.drop_stale_parts(design, file));
        for (old, new) in carried {
            notes.push(format!(
                "{file}: `{new}` is `{old}` renamed (the same footprint, each pin on the net it was on), and the board places it as a part with no entry: keep its entry with `netsmith layout rename {old} {new}`"
            ));
        }
        if again {
            notes.extend(
                illegal_unlocked(design, &mut laid, libraries)
                    .into_iter()
                    .map(|(_, note)| note),
            );
        }
    }
    (Some(laid), notes)
}

/// The placement check's faults ([`netsmith_pcb::PlacementFault::kind`]) that make an unlocked
/// entry no longer legal, so that the placer places its part again ([`illegal_unlocked`]).
const AGAIN: [&str; 7] = [
    "overlap",
    "over_pins",
    "outside_outline",
    "pad_near_edge",
    "in_cutout",
    "pad_near_cutout",
    "hole_too_near",
];

/// Take out of `layout` each unlocked entry of the board of `design` that is no longer legal
/// ([`for_board`]), and give the path and a note for each, naming the entry and the fault.
/// Nothing is placed.
pub fn illegal_unlocked(
    design: &netsmith_core::Design,
    layout: &mut (Layout, String),
    libraries: &netsmith_pipeline::Libraries,
) -> Vec<(String, String)> {
    let mut notes = Vec::new();
    // Each round takes out at least one entry, so it ends.
    while let Some(table) = layout.0.boards.get(&design.name) {
        // A file of locked entries alone has nothing to place again.
        if table.parts.values().all(|p| p.lock) {
            break;
        }
        let unlocked = |path: &str| table.parts.get(path).is_some_and(|p| !p.lock);
        let options = netsmith_pcb::place_options(design, Some(&layout.0));
        let mut out: Vec<(String, String)> = Vec::new();
        let take = |out: &mut Vec<(String, String)>, path: &str, why: String| {
            if !out.iter().any(|(p, _)| p == path) {
                out.push((path.to_string(), why));
            }
        };
        if let Ok(board) = netsmith_pcb::stage::Placed::laid_out_entries(
            design,
            &libraries.mapping,
            &libraries.footprints,
            &options,
            Some(layout),
        ) {
            // The faults of where the entries stand among the parts and on the outline (P4
            // 4.2.3: the footprint grew, the outline shrank, it overlaps another entry). A
            // keepout or a height limit is a statement of the physical file, as a requirement
            // is: a part the person put in one is a finding with the numbers, not moved.
            for fault in board
                .placement_faults()
                .into_iter()
                .filter(|f| AGAIN.contains(&f.kind))
            {
                let paths: Vec<&str> = fault.parts.iter().map(|p| p.part.path.as_str()).collect();
                let free: Vec<&str> = paths.iter().copied().filter(|p| unlocked(p)).collect();
                // Among unlocked entries alone, the first by path stays where it is.
                let moved: Vec<&str> = if free.len() == paths.len() && free.len() > 1 {
                    let mut sorted = free.clone();
                    sorted.sort_unstable();
                    sorted[1..].to_vec()
                } else {
                    free
                };
                for path in moved {
                    take(&mut out, path, fault.text.clone());
                }
            }
        }
        if out.is_empty() {
            break;
        }
        let table = layout
            .0
            .boards
            .get_mut(&design.name)
            .expect("looked for above");
        for (path, why) in out {
            table.parts.remove(&path);
            let note = format!(
                "{}: the unlocked entry of `{path}` is no longer legal ({why}), so the placer places the part again; the file keeps the entry as it is (`netsmith layout capture` keeps the new place)",
                layout.1
            );
            notes.push((path, note));
        }
    }
    notes
}

/// The layout file's `layout` as a tool that writes it reads it for the board of `design` (P4
/// 4.3), with a note for each change: an entry the record of the last placement shows was
/// renamed, certainly ([`Layout::carry_renames`]), carried to its new path, and each other entry
/// for a part the board does not have left out. `file` is the layout file, whose record is
/// read.
pub fn tidy(
    layout: &mut Layout,
    design: &netsmith_core::Design,
    file: &Path,
    mapping: &netsmith_kicad::Mapping,
) -> Vec<String> {
    let name = file.display().to_string();
    let carried = layout.carry_renames(
        design,
        &crate::parts_record::facts(design, mapping),
        &crate::parts_record::read(file, &design.name),
    );
    let mut notes: Vec<String> = carried
        .into_iter()
        .map(|(old, new)| {
            format!(
                "{name}: the entry of `{old}` is carried to `{new}`: the board has no `{old}`, and `{new}` has its footprint and each pin on the net it was on"
            )
        })
        .collect();
    notes.extend(layout.drop_stale_parts(design, &name));
    notes
}

/// The layout file a board of a build reads its table from and writes it to (issue #1327).
///
/// A board built alone, or a board of a system defined in the system's own file, has the
/// layout file beside the source built. A board of a system defined in another file of the
/// project has the layout file beside that file, the one it reads when it is built alone: a
/// board placed by hand once is placed so in every system it is a member of, and the system's
/// layout file says only what is the system's (the tables of the boards defined in it). A
/// system's layout file written before this held a table for each member: such a table is
/// still read, and wins over the member's own file, with a note when that file exists, so that
/// nothing an older project placed moves (a table of the board in the routes file beside the
/// system's layout file keeps it there too, so its copper stays with its places). The routes
/// file is the one beside the layout file the board reads. A board of a dependency keeps the system's file: the
/// dependency's files are not the project's to write.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardFile {
    /// The layout file the board's table is read from and written to.
    pub file: PathBuf,
    /// Whether `file` is the member's own (beside the file its board is defined in), not the
    /// one beside the source built: its other tables are of the boards of that file, which this
    /// build does not have, so they are not checked here.
    pub own: bool,
    /// What to say: the system's layout file has a table for the board, and the board's own
    /// layout file exists too.
    pub note: Option<String>,
}

/// The [`BoardFile`] of `built`, a board of the build of a source whose layout file is
/// `layout`, with `loader` the loader it was built with ([`netsmith_pipeline::Loader::path_of`]
/// says where its files are).
pub fn board_file(
    built: &netsmith_pipeline::Built,
    loader: &netsmith_pipeline::Loader,
    layout: &Path,
) -> BoardFile {
    let beside = || BoardFile {
        file: layout.to_path_buf(),
        own: false,
        note: None,
    };
    if built.system.is_none() {
        return beside();
    }
    let Some(source) = defined_in(built, loader) else {
        return beside();
    };
    let own = shown(&layout_path(&source));
    if same_file(&own, layout) {
        return beside();
    }
    // A table in the system's layout file, or in the routes file beside it, is of an older
    // project: the board stays with the system's files, both of them, so its copper stays too.
    let name = &built.design.name;
    let in_system = std::fs::read_to_string(layout)
        .ok()
        .and_then(|text| Layout::parse(&text, "").ok())
        .is_some_and(|l| l.boards.contains_key(name))
        || crate::routes::load(&crate::routes::beside_layout(layout))
            .is_ok_and(|r| r.boards.contains_key(name));
    if in_system {
        let note = own.exists().then(|| {
            format!(
                "{}: the table `{name}` is read for `{}`, and the layout file beside the source of the board, {}, is not: a board of a system reads its own layout file, so move what the table holds there (and its routes, from the routes file beside it) and remove it from {}",
                layout.display(),
                built.label(),
                own.display(),
                layout.display(),
            )
        });
        return BoardFile {
            file: layout.to_path_buf(),
            own: false,
            note,
        };
    }
    BoardFile {
        file: own,
        own: true,
        note: None,
    }
}

/// The file of the project the board of `built` is defined in, when `loader` knows where it is
/// ([`netsmith_check::Loader::path_of`]): none for a board of the standard library or of a
/// dependency, or of a text given with no file. The reset road names a project's file as the
/// old road does, from the project's root (`src/power.nsm`), so one loader answers both.
pub fn defined_in(
    built: &netsmith_pipeline::Built,
    loader: &netsmith_pipeline::Loader,
) -> Option<PathBuf> {
    let name = match &built.trace {
        netsmith_pipeline::Trace::Old(trace) => {
            let model = &trace.model;
            trace
                .sources
                .get(model.instance(model.root).source)
                .name
                .clone()
        }
        netsmith_pipeline::Trace::Reset(trace) => {
            let def = trace.resolved.elaborated.board.inst(trace.root).def;
            let at = trace.checked.program.def(def).at;
            trace.checked.sources.name(at.file).to_string()
        }
    };
    loader.path_of(&name).map(Path::to_path_buf)
}

/// The layout of `built` ([`board_file`]) and where it is: the board's own file read without
/// checking its other tables, the source's checked against `boards`, the names of all the
/// boards of the source ([`read`]).
pub fn read_board(
    built: &netsmith_pipeline::Built,
    loader: &netsmith_pipeline::Loader,
    layout: &Path,
    boards: &[String],
) -> Result<(Option<(Layout, String)>, BoardFile), String> {
    let at = board_file(built, loader, layout);
    let read = read_checked(&at.file, (!at.own).then_some(boards))?;
    Ok((read, at))
}

/// `path` as a person would type it here: from the current folder when it is inside it.
fn shown(path: &Path) -> PathBuf {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok().map(Path::to_path_buf))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| path.to_path_buf())
}

/// Whether two paths name one file, however each was spelled.
fn same_file(a: &Path, b: &Path) -> bool {
    let whole = |p: &Path| std::path::absolute(p).ok().map(|p| normal(&p));
    a == b || matches!((whole(a), whole(b)), (Some(a), Some(b)) if a == b)
}

/// `path` with its `.` and `..` steps taken out.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The text to write to the layout file at `file` for `layout`: the file's own text with the
/// comments of the file as it is now kept ([`Layout::to_text_over`], issue #827); the text
/// [`Layout::to_text`] has when the file does not exist or cannot be read.
pub fn text_over(file: &Path, layout: &Layout) -> String {
    match std::fs::read_to_string(file) {
        Ok(old) => layout.to_text_over(&old),
        Err(_) => layout.to_text(),
    }
}

/// How many seeds the placer tries for a board before it gives up, when `netsmith.toml` does
/// not say (`place_seeds`, issue #458): the layout file's seed (0 when it states none) and
/// the ones after it.
pub const DEFAULT_PLACE_SEEDS: u32 = 8;

/// How many seeds the placer tries for a board of `project`: its `place_seeds`, or
/// [`DEFAULT_PLACE_SEEDS`].
pub fn place_seeds(project: Option<&crate::project::Project>) -> u32 {
    project
        .and_then(|p| p.manifest.place_seeds)
        .unwrap_or(DEFAULT_PLACE_SEEDS)
}

/// How [`place`] may look for a seed that places a board: how many seeds it may try
/// (`place_seeds`) and the place budget (`--place-budget`, `place_budget` in `netsmith.toml`,
/// issue #764, ADR 0152), which ends the placing early and keeps the closest try. A number
/// alone is that many seeds and the default budget ([`default_place_budget`]).
#[derive(Debug, Clone, Copy)]
pub struct Seeding {
    pub seeds: u32,
    pub budget: netsmith_core::job::Limit,
    /// The weight of the placer's objective for routing (`--routing-objective`,
    /// `routing_objective` in `netsmith.toml`, issue 1544); 0 leaves it out.
    pub routing_objective: f64,
    /// Where a caller that places through `dev board3d` wants the placer's progress lines
    /// ([`place_progress`]); `fab` tells its own. `None` tells nothing.
    pub progress: Option<fn(&str)>,
}

impl From<u32> for Seeding {
    fn from(seeds: u32) -> Seeding {
        Seeding {
            seeds,
            budget: default_place_budget(),
            routing_objective: 0.0,
            progress: None,
        }
    }
}

/// The weight of the placer's objective for routing for a board of `project`: `--routing-objective`
/// (`flag`), else its `routing_objective` (checked when the manifest was read), else 0, which
/// leaves the objective out and places every board as before (issue 1544).
pub fn routing_objective(project: Option<&crate::project::Project>, flag: Option<f64>) -> f64 {
    flag.or_else(|| project.and_then(|p| p.manifest.routing_objective))
        .unwrap_or(0.0)
}

/// The placer's work budget for a board when neither `--place-budget` nor `place_budget` in
/// `netsmith.toml` says (ADR 0152), in its units: a move of the annealer, or a pose a
/// legalising pass tries a part at. It is far more than any example needs, so no example's
/// placement stops on it (`docs/research/physical-decisions-log.md`, _Placer work budget_).
pub const DEFAULT_PLACE_BUDGET: u64 = 30_000_000;

/// The least place budget `--place-budget` and `place_budget` take: less than one run of the
/// placer on a board of four parts, so no budget a person means, and it catches a number of
/// seconds written as a place budget was before ADR 0152.
pub const LEAST_PLACE_BUDGET: u64 = 10_000;

/// A place budget of `work` units (`None`: no limit), with the hang guard every stage has
/// ([`netsmith_core::job::DEFAULT_HANG_GUARD`]).
pub fn place_limit(work: Option<u64>) -> netsmith_core::job::Limit {
    netsmith_core::job::Limit {
        work,
        hang_guard: Some(netsmith_core::job::DEFAULT_HANG_GUARD),
    }
}

/// The place budget a board is placed with when nothing says: [`DEFAULT_PLACE_BUDGET`] and
/// the hang guard.
pub fn default_place_budget() -> netsmith_core::job::Limit {
    place_limit(Some(DEFAULT_PLACE_BUDGET))
}

/// The place budget of a board of `project`, from `--place-budget` (`flag`) or else its
/// `place_budget` (checked when the manifest was read), else [`default_place_budget`].
pub fn place_budget(
    project: Option<&crate::project::Project>,
    flag: Option<netsmith_core::job::Limit>,
) -> netsmith_core::job::Limit {
    flag.or_else(|| {
        project
            .and_then(|p| p.manifest.place_budget)
            .map(|work| place_limit(Some(work)))
    })
    .unwrap_or_else(default_place_budget)
}

/// What a place budget that is too small, or in the units of before ADR 0152, is told.
fn retired_place_budget(text: &str) -> String {
    format!(
        "place budget `{text}`: a place budget is a count of the placer's work now, not seconds or tries (ADR 0152, docs/MIGRATING.md): write a whole number of units, at least 10k, such as 50M, or `none`"
    )
}

/// Reads a place budget as `--place-budget` writes it: a whole number of the placer's units of
/// work with an optional `k`, `M` or `G` (a thousand, a million, a billion), or `none` for no
/// limit, with the hang guard either way. A budget of less than [`LEAST_PLACE_BUDGET`] is
/// refused, and so are the seconds and tries of before (`120s`, `2m`, `5tries`, `90s+5tries`),
/// with a message that says the unit changed.
pub fn parse_place_budget(text: &str) -> Result<netsmith_core::job::Limit, String> {
    if text == "none" {
        return Ok(place_limit(None));
    }
    let (digits, scale) = match text.strip_suffix(['k', 'M', 'G']) {
        Some(digits) => (
            digits,
            match text.as_bytes()[text.len() - 1] {
                b'k' => 1_000,
                b'M' => 1_000_000,
                _ => 1_000_000_000,
            },
        ),
        None => (text, 1),
    };
    let Some(work) = digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(scale))
    else {
        let old = text.contains('+')
            || ["s", "m", "min", "try", "tries"].iter().any(|unit| {
                text.strip_suffix(unit)
                    .is_some_and(|n| !n.is_empty() && n.trim().parse::<f64>().is_ok())
            });
        return Err(if old {
            retired_place_budget(text)
        } else {
            format!(
                "place budget `{text}`: write a whole number of the placer's units of work (such as 50M or 2G) or `none`"
            )
        });
    };
    check_place_budget(work).map_err(|_| retired_place_budget(text))?;
    Ok(place_limit(Some(work)))
}

/// Whether `work` is a place budget that may be given: at least [`LEAST_PLACE_BUDGET`].
pub fn check_place_budget(work: u64) -> Result<(), String> {
    if work < LEAST_PLACE_BUDGET {
        Err(format!(
            "a place budget of {work} units is less than one run of the placer on a board of four parts; a place budget is a count of the placer's work, not seconds (ADR 0152): give at least {LEAST_PLACE_BUDGET}"
        ))
    } else {
        Ok(())
    }
}

/// The least time between two lines of the placer's progress that carry a count alone (`moves
/// tried`, `parts legalised`); a line that says what a run or a seed found is always told.
pub const PLACE_PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// A sink for the job's progress while a board is placed (issue #764) that tells `say` one
/// line at a time: `<label>: placing: seed 2 (3 of 8); the closest so far is seed 0, with 7
/// faults [41 s]`, `<label>: placing: run 2 in 35.0 x 60.0 mm: 11 overlaps and 2 parts
/// outside; the worst: ... [75 s]`, and the counts of a run (`120000 of 300000 moves tried`)
/// at most once in [`PLACE_PROGRESS_EVERY`]. The time is from when the sink was made.
pub fn place_progress(
    label: String,
    say: impl Fn(&str) + 'static,
) -> std::rc::Rc<dyn Fn(&netsmith_core::job::Work)> {
    stage_progress(label, "placing", say)
}

/// [`place_progress`] for the router (issue #764): `<label>: routing: try 1 of 3: 12 of 40
/// connections done, 2 not routed, now net GND: U1.3 to C4.1; 31 tracks and 4 vias so far [6 s]`,
/// and what each try ended with. The router sends a line at most once in two seconds, and each
/// carries a detail, so each is told.
pub fn route_progress(
    label: String,
    say: impl Fn(&str) + 'static,
) -> std::rc::Rc<dyn Fn(&netsmith_core::job::Work)> {
    stage_progress(label, "routing", say)
}

/// [`place_progress`] for `routes tidy` (issue #1225): `<label>: tidying: pass 1: net GND, 3 of
/// 41 net(s): 12 change(s) made so far, about 40 s left in the pass [12 s]`. Each line carries a
/// detail, so each is told.
pub fn tidy_progress(
    label: String,
    say: impl Fn(&str) + 'static,
) -> std::rc::Rc<dyn Fn(&netsmith_core::job::Work)> {
    stage_progress(label, "tidying", say)
}

fn stage_progress(
    label: String,
    stage: &'static str,
    say: impl Fn(&str) + 'static,
) -> std::rc::Rc<dyn Fn(&netsmith_core::job::Work)> {
    let began = std::time::Instant::now();
    let told = std::cell::Cell::new(None::<std::time::Instant>);
    std::rc::Rc::new(move |w: &netsmith_core::job::Work| {
        let what = match &w.detail {
            Some(detail) => detail.clone(),
            None => {
                if told
                    .get()
                    .is_some_and(|at| at.elapsed() < PLACE_PROGRESS_EVERY)
                {
                    return;
                }
                match w.total {
                    Some(total) => format!("{} of {total} {}", w.done, w.unit),
                    None => format!("{} {}", w.done, w.unit),
                }
            }
        };
        told.set(Some(std::time::Instant::now()));
        let elapsed = began.elapsed();
        let message = format!("{label}: {stage}: {what} [{:.0} s]", elapsed.as_secs_f64());
        let sink = EVENTS.with(|e| e.borrow().clone());
        match sink {
            Some(sink) => sink(&StageEvent {
                board: label.clone(),
                stage,
                unit: w.unit,
                done: w.done,
                total: w.total,
                detail: w.detail.clone(),
                elapsed_ms: elapsed.as_millis().min(u128::from(u64::MAX)) as u64,
                message,
            }),
            None => say(&message),
        }
    })
}

/// A line of the placer's or the router's progress ([`place_progress`], [`route_progress`]) as
/// data, for a program that reads it (`board fab --progress json`, issue #764): the board, the stage
/// (`placing`, `routing`, `tidying`), the count with its unit, what the step found if it says, the time
/// since the stage began and the line a person reads.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageEvent {
    pub board: String,
    pub stage: &'static str,
    pub unit: &'static str,
    pub done: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub elapsed_ms: u64,
    pub message: String,
}

type EventSink = std::rc::Rc<dyn Fn(&StageEvent)>;

thread_local! {
    static EVENTS: std::cell::RefCell<Option<EventSink>> = const { std::cell::RefCell::new(None) };
}

/// Runs `work` with the placer's and the router's progress lines on this thread handed to
/// `sink` as [`StageEvent`]s instead of told as text: what `--progress json` installs round a
/// whole `fab` or `dev board3d`. The sink before it comes back after, also if `work` unwinds.
pub fn stage_events<R>(sink: std::rc::Rc<dyn Fn(&StageEvent)>, work: impl FnOnce() -> R) -> R {
    struct Put(Option<EventSink>);
    impl Drop for Put {
        fn drop(&mut self) {
            let previous = self.0.take();
            EVENTS.with(|e| *e.borrow_mut() = previous);
        }
    }
    let previous = EVENTS.with(|e| e.borrow_mut().replace(sink));
    let _put = Put(previous);
    work()
}

/// Why [`place`] made no board.
pub enum PlaceFailure {
    /// The design cannot be made into a placed board (a footprint, a process, the placer).
    Board(netsmith_pcb::BoardError),
    /// The layout file does not fit the placed board.
    Layout(String),
    /// No seed tried fits the parts in the outline: the refusal of the closest try, and what
    /// was tried.
    Unplaced {
        error: Box<netsmith_pcb::DoesNotFit>,
        seeds: Box<Seeds>,
    },
    /// The placer was still working at its hang guard: a fault of the placer, never a result
    /// (ADR 0152). The message says so.
    Hung(String),
}

impl PlaceFailure {
    /// The message, as a person reads it.
    pub fn message(&self) -> String {
        match self {
            PlaceFailure::Board(e) => e.to_string(),
            PlaceFailure::Layout(e) | PlaceFailure::Hung(e) => e.clone(),
            PlaceFailure::Unplaced { error, seeds } => format!("{}\n{error}", seeds.report()),
        }
    }
}

/// A board placed by [`place`]: the board, the options the placer was given (for what
/// measures the requirements afterwards) and the seeds it took.
pub struct Placing {
    pub board: netsmith_pcb::stage::Placed,
    pub options: netsmith_pcb::PlaceOptions,
    pub seeds: Seeds,
    /// What [`for_board`] said of the layout file: the entries it read past.
    pub notes: Vec<String>,
    /// What [`place_cached`] did with the placed-board cache; `None` when it was given none.
    pub cache: Option<crate::placed_cache::CacheUse>,
}

/// The seeds [`place`] tried for a board, and which one the board it gives is of.
#[derive(Debug, Clone, PartialEq)]
pub struct Seeds {
    /// The seed tried first: the layout file's, or 0.
    pub first: u64,
    /// Whether the layout file states it.
    pub stated: bool,
    /// How many seeds may be tried (`place_seeds`).
    pub limit: u32,
    /// The seed of the board given.
    pub used: u64,
    /// Whether it places the board; if not, the board given is the closest try, and
    /// `blockers` says what is in its way.
    pub placed: bool,
    /// Each seed tried that does not place the board, in order, with the first thing that
    /// blocks it there.
    pub missed: Vec<(u64, String)>,
    /// What blocks the closest try, when no seed places the board: one sentence each, the
    /// members by path with the designator beside, and by how much.
    pub blockers: Vec<String>,
    /// The place budget the seeds were tried under (issue #764, ADR 0152).
    pub budget: netsmith_core::job::Limit,
    /// The units of work the placer spent on the seeds tried: the same on every machine.
    pub work: u64,
    /// Whether the budget was spent before a seed placed the board: the closest try is then
    /// of the seeds tried in it.
    pub ran_out: bool,
    /// A fault of the last seed tried that holds wherever its parts may be, so that the
    /// placer tried no seed after it (issue #1891): no seed places the board.
    pub lasting: Option<String>,
}

impl Seeds {
    /// Whether a seed other than the first placed the board: the one to write to the layout
    /// file.
    pub fn changed(&self) -> bool {
        self.placed && self.used != self.first
    }

    /// The seeds that missed, as a list: `seed 3 (...); seed 4 (...)`.
    fn missed_list(&self) -> String {
        self.missed
            .iter()
            .map(|(seed, why)| format!("seed {seed} ({why})"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// The sentence for a board that a seed after the first placed (`None` if the first did,
    /// or none did): the first seed, stale if the layout file states it, what blocked each
    /// seed tried, and the seed that places it. `file` is the layout file to name.
    pub fn note(&self, file: &str) -> Option<String> {
        if !self.changed() {
            return None;
        }
        let head = if self.stated {
            format!(
                "the seed {} that {file} states no longer places the board, so it is stale",
                self.first
            )
        } else {
            format!(
                "seed {} (the default: {file} states no seed) does not place the board",
                self.first
            )
        };
        Some(format!(
            "{head}: the placer tried {}; seed {} places it",
            self.missed_list(),
            self.used
        ))
    }

    /// The report for a board that no seed places: how many were tried, which, how to try
    /// more (or why no seed can place it), the closest, and what blocks it there.
    pub fn report(&self) -> String {
        let tried = self.missed.len();
        let mut out = if let Some(why) = &self.lasting {
            // Issue #1891: the seeds after it would meet the same fault.
            if tried <= 1 {
                format!(
                    "seed {} does not place the board, and no seed can: {why}, so the placer tried no other (`place_seeds = {}` in netsmith.toml)",
                    self.first, self.limit
                )
            } else {
                let last = self.missed.last().map_or(self.first, |(s, _)| *s);
                format!(
                    "no seed places the board: the placer tried {tried} seeds, {} to {last}, and no seed can: {why}, so it tried no more (`place_seeds = {}` in netsmith.toml), and the closest is seed {}",
                    self.first, self.limit, self.used
                )
            }
        } else if self.ran_out {
            format!(
                "placed nothing in a budget of {} (`--place-budget`, or `place_budget` in netsmith.toml): the placer tried {tried} of {} seeds from seed {}, and the closest is seed {}",
                self.budget, self.limit, self.first, self.used
            )
        } else if tried <= 1 {
            format!(
                "seed {} does not place the board, and no other was tried (`place_seeds = {}` in netsmith.toml; a larger number tries the seeds after it)",
                self.first, self.limit
            )
        } else {
            let last = self.missed.last().map_or(self.first, |(s, _)| *s);
            format!(
                "no seed places the board: the placer tried {tried} seeds, {} to {last} (`place_seeds = {}` in netsmith.toml sets how many), and the closest is seed {}",
                self.first, self.limit, self.used
            )
        };
        if self.blockers.is_empty() {
            out.push('.');
        } else {
            out.push_str(", where this blocks it:");
            for b in &self.blockers {
                out.push_str(&format!("\n  {b}"));
            }
        }
        out
    }
}

/// One seed's try: a board (here, the placed board and its options), or a refusal.
enum Try<B> {
    /// A board, with what blocks it (empty: the seed places it) and how badly it misses, and
    /// a fault among the blockers that no seed moves (issue #1891), if the placer proves one.
    Board {
        board: B,
        blockers: Vec<String>,
        badness: (usize, f64),
        lasting: Option<String>,
    },
    /// The parts do not fit the outline.
    Short(Box<netsmith_pcb::DoesNotFit>),
}

impl<B> Try<B> {
    fn badness(&self) -> (usize, f64) {
        match self {
            Try::Board { badness, .. } => *badness,
            Try::Short(e) => e.badness(),
        }
    }

    fn blockers(&self) -> Vec<String> {
        match self {
            Try::Board { blockers, .. } => blockers.clone(),
            Try::Short(e) => e.blockers(),
        }
    }
}

/// Try the seeds from `first`, up to `limit` of them, with `run`, and give the board of the
/// first that places it, or the closest try (the fewest faults, then the least area and
/// distance; the earlier seed on a tie) with what blocks it. An error of `run` is given at
/// once: no seed changes it.
///
/// The seeds are tried under the place budget (`job::limited`): once it is spent no other seed
/// is begun, the placer ends the run it is in with what it has, and the closest try so far is
/// given. Past the budget's hang guard no board is given: the placer hung
/// ([`PlaceFailure::Hung`]). The job's progress is told which seed begins and the closest so far (`seeds
/// tried`).
fn search<B>(
    first: u64,
    stated: bool,
    seeding: impl Into<Seeding>,
    run: impl FnMut(u64) -> Result<Try<B>, PlaceFailure>,
) -> Result<(B, Seeds), PlaceFailure> {
    let seeding = seeding.into();
    netsmith_core::job::limited(seeding.budget, || {
        search_within(first, stated, seeding, run)
    })
}

fn search_within<B>(
    first: u64,
    stated: bool,
    seeding: Seeding,
    mut run: impl FnMut(u64) -> Result<Try<B>, PlaceFailure>,
) -> Result<(B, Seeds), PlaceFailure> {
    let limit = seeding.seeds.max(1);
    let budget = seeding.budget;
    let mut missed = Vec::new();
    let mut best: Option<(u64, Try<B>)> = None;
    let mut ran_out = false;
    let mut lasting = None;
    for k in 0..limit {
        // The layout file's seed is a u32; the next ones wrap round within it.
        let seed = u64::from(u32::try_from(first).unwrap_or(0).wrapping_add(k));
        if k > 0 && netsmith_core::job::spent() {
            ran_out = true;
            break;
        }
        netsmith_core::job::report_detail(
            "seeds tried",
            u64::from(k),
            Some(u64::from(limit)),
            || {
                let closest = best.as_ref().map_or(String::new(), |(s, b)| {
                    let (faults, _) = b.badness();
                    format!(
                        "; the closest so far is seed {s}, with {faults} {}",
                        if faults == 1 { "fault" } else { "faults" }
                    )
                });
                format!("seed {seed} ({} of {limit}){closest}", k + 1)
            },
        );
        let attempt = run(seed)?;
        if netsmith_core::job::hung() {
            return Err(hung_failure(budget));
        }
        if let Try::Board { blockers, .. } = &attempt
            && blockers.is_empty()
        {
            let Try::Board { board, .. } = attempt else {
                unreachable!("matched above")
            };
            let seeds = Seeds {
                first,
                stated,
                limit,
                used: seed,
                placed: true,
                missed,
                blockers: Vec::new(),
                budget,
                work: netsmith_core::job::work_spent(),
                ran_out: false,
                lasting: None,
            };
            return Ok((board, seeds));
        }
        let why = attempt
            .blockers()
            .into_iter()
            .next()
            .unwrap_or_else(|| "the parts do not fit the outline".to_string());
        missed.push((seed, why));
        // A fault no seed moves: the seeds after this one would meet it too.
        let stop = match &attempt {
            Try::Short(e) => e.lasting().map(str::to_string),
            Try::Board { lasting, .. } => lasting.clone(),
        };
        if best
            .as_ref()
            .is_none_or(|(_, b)| attempt.badness() < b.badness())
        {
            best = Some((seed, attempt));
        }
        if stop.is_some() {
            lasting = stop;
            break;
        }
    }
    let (used, closest) = best.expect("at least one seed is tried");
    // A budget spent in the last seed's run cut that run short too.
    ran_out = ran_out || netsmith_core::job::ran_out();
    let seeds = Seeds {
        first,
        stated,
        limit,
        used,
        placed: false,
        missed,
        blockers: closest.blockers(),
        budget,
        work: netsmith_core::job::work_spent(),
        ran_out,
        lasting,
    };
    match closest {
        Try::Board { board, .. } => Ok((board, seeds)),
        Try::Short(error) => Err(PlaceFailure::Unplaced {
            error,
            seeds: Box::new(seeds),
        }),
    }
}

/// What the placer says when it was still working at the hang guard of `budget`.
fn hung_failure(budget: netsmith_core::job::Limit) -> PlaceFailure {
    let minutes = budget
        .hang_guard
        .map_or(0, |guard| guard.as_secs().div_ceil(60));
    PlaceFailure::Hung(format!(
        "the placer hung: {minutes} min with no end; this is a fault of the placer, not a result: please report it with the board"
    ))
}

/// What blocks a placed board that another seed could change, with how badly it misses:
/// every fault of the placement check when one of them is about no part the layout file puts
/// and about at least one part the placer moved (one no requirement pins), and, with no layout file, the requirements of the
/// physical file it does not meet (unless they are warnings for the run), as `fab` refuses
/// them. A fault about a part the layout file puts is the file's (a part moved by hand is put
/// where the file says after the placer, whatever the seed), and one about parts the
/// requirements pin is theirs: no seed moves it, and the board
/// is then placed as far as the placer goes, and `fab` reports the fault.
///
/// The last is a fault the placer proves holds wherever the parts it is about may be
/// ([`netsmith_placer::lasting_fault`], issue #1891), when the faults block the board and that
/// one is the placer's as above: every seed then has it, and none places the board.
fn blockers_of(
    board: &netsmith_pcb::stage::Placed,
    design: &netsmith_core::Design,
    (mapping, footprints): (&netsmith_kicad::Mapping, &netsmith_pcb::FootprintLibrary),
    options: &netsmith_pcb::PlaceOptions,
    layout: Option<&Layout>,
    lines_warn: bool,
) -> (Vec<String>, (usize, f64), Option<String>) {
    let entries = layout.and_then(|l| l.boards.get(&design.name));
    // Whether the layout file puts the part (a hand's place, whatever the seed).
    let in_file = |refdes: &str| {
        board
            .designed()
            .part(refdes)
            .is_none_or(|p| entries.is_some_and(|e| e.parts.contains_key(&p.path)))
    };
    let problems = board.check_placement();
    let mut blockers = Vec::new();
    let mut amount = 0.0;
    let mut count = 0;
    // A fault another seed may move: no part of it is the layout file's, and one of them is
    // the placer's to move (not pinned by a requirement).
    let the_placers = |p: &netsmith_pcb::PlacementProblem| {
        let parts = p.parts();
        !parts.iter().any(|r| in_file(r))
            && parts.iter().any(|r| !board.designed.pinned.contains(*r))
    };
    let mut lasting = None;
    if problems.iter().any(the_placers) {
        for p in &problems {
            blockers.push(p.to_string());
            amount += p.amount();
        }
        count += problems.len();
        lasting = netsmith_placer::lasting_fault(design, mapping, footprints, options, board)
            .filter(|(_, parts)| {
                !parts.iter().any(|r| in_file(r))
                    && parts.iter().any(|r| !board.designed.pinned.contains(r))
            })
            .map(|(why, _)| why);
    }
    if layout.is_none()
        && !lines_warn
        && let Some(report) = board.explain_requirements(design, options)
    {
        count += report.unmet.len();
        blockers.extend(report.unmet);
    }
    (blockers, (count, amount), lasting)
}

/// The board of `design` placed as `fab`, the editor's PCB view and `dev board3d` place it: the
/// layout file's faces and locks tell the placer what to keep, and its positions are then put on
/// the board. `lines_warn` makes an unmet requirement of the physical file a warning (ADR 0045).
///
/// When the layout file's seed (0 if it states none) does not place the board, the seeds after
/// it are tried, up to `seeds` in all (`place_seeds` in `netsmith.toml`, issue #458): a seed
/// places the board when the placer fits the parts, the placement check finds no fault the
/// placer could move and, with no layout file, every requirement of the physical file is met.
/// When none does, the closest try is given (the fewest faults, then the least area and
/// distance), with what blocks it: as the board, or as the refusal for parts that do not fit.
/// A failure no seed changes (a footprint, a process, a requirement proved not to hold) is
/// given at once. `seeds` may carry a place budget ([`Seeding`]): when it is spent the closest
/// try so far is given, as when no seed places the board, and [`Seeds::report`] says that the
/// budget ended it.
pub fn place(
    design: &netsmith_core::Design,
    layout: Option<&(Layout, String)>,
    libraries: &netsmith_pipeline::Libraries,
    lines_warn: bool,
    seeds: impl Into<Seeding>,
) -> Result<Placing, PlaceFailure> {
    place_cached(design, layout, libraries, lines_warn, seeds, None)
}

/// [`place`], reading and keeping the placed-board cache `cache`
/// ([`crate::placed_cache`]): when its file holds the key of this placement, the board is made
/// from it with no placing, and is the board [`place`] gives; otherwise the board is placed, and
/// kept when a seed placed it. [`Placing::cache`] says which.
///
/// Every entry of the layout file is an obstacle (P4 4.2.1): after the search, a part with no
/// entry whose courtyard an entry overlaps, whose pins it covers or whose hole is too near one
/// of it is placed again inside the outline round every other part, which stay where they are
/// ([`netsmith_placer::place_subset`]). The search for a seed reads no place of an unlocked
/// entry, so a move of one keeps the cached placement of the rest, and only the parts the move
/// covered are placed again: the parts nobody touched keep their poses. A part a requirement of
/// the physical file pins or keeps in a window is not placed again: the fault stays a finding.
pub fn place_cached(
    design: &netsmith_core::Design,
    layout: Option<&(Layout, String)>,
    libraries: &netsmith_pipeline::Libraries,
    lines_warn: bool,
    seeds: impl Into<Seeding>,
    cache: Option<&crate::placed_cache::PlacedCache>,
) -> Result<Placing, PlaceFailure> {
    let seeds = seeds.into();
    // What a build reads of the layout file: an entry for a part the board does not have is left
    // out. An unlocked entry that is no longer legal stays where the file puts it, and the
    // placement check's finding says what is wrong there: the editor, `dev board3d` and
    // `layout fit` show it so. `fab` and `layout capture` take such entries out first
    // ([`for_board`]), so that the placer places those parts again.
    let (read, notes) = read_for(design, layout, libraries, false);
    let layout = read.as_ref();
    let mut base = netsmith_pcb::place_options(design, layout.map(|l| &l.0));
    base.lines_warn = lines_warn;
    base.routing_objective = seeds.routing_objective;
    let table = layout.map(|l| l.0.boards.get(&design.name));
    let stated = table.flatten().and_then(|b| b.seed).is_some();
    let (mapping, footprints) = (&libraries.mapping, &libraries.footprints);
    // The board as the placer is handed it, which the cache's key is of.
    let keyed = cache.and_then(|cache| {
        let to_place = netsmith_pcb::stage::ToPlace::of(design, mapping, footprints, &base).ok()?;
        let key = cache.key(design, &to_place, &seeds, table, stated)?;
        let refdes: Vec<String> = to_place
            .designed
            .parts
            .iter()
            .map(|p| p.refdes.clone())
            .collect();
        Some((cache, key, refdes))
    });
    let mut used = None;
    let mut found = None;
    if let Some((cache, key, refdes)) = &keyed {
        let names: Vec<&str> = refdes.iter().map(String::as_str).collect();
        let file = cache.file(&design.name);
        let not_used = match cache.look(&design.name, key, &names) {
            Ok(None) => None,
            Err(why) => Some(why),
            Ok(Some(hit)) => {
                let mut options = base.clone();
                options.seed = hit.used;
                match netsmith_placer::board_from_arranged(
                    design,
                    mapping,
                    footprints,
                    &options,
                    &hit.arranged,
                ) {
                    Ok(Some(mut board)) => {
                        if let Some((layout, file)) = layout {
                            netsmith_pcb::apply_layout(&mut board, layout, file)
                                .map_err(|e| PlaceFailure::Layout(e.to_string()))?;
                            settle_labels(&mut board, layout, &design.name);
                        }
                        let report = Seeds {
                            first: base.seed,
                            stated,
                            limit: seeds.seeds.max(1),
                            used: hit.used,
                            placed: true,
                            missed: hit.missed,
                            blockers: Vec::new(),
                            budget: seeds.budget,
                            work: hit.work,
                            ran_out: false,
                            lasting: None,
                        };
                        found = Some(((board, options), report));
                        None
                    }
                    Ok(None) => Some("its parts are not the board's".to_string()),
                    Err(e) => Some(e.to_string()),
                }
            }
        };
        used = Some(crate::placed_cache::CacheUse {
            file,
            hit: found.is_some(),
            not_used,
            not_kept: None,
        });
    }
    let ((mut board, options), seeds) = match found {
        Some(found) => found,
        None => {
            let ((board, options, arranged), report) = search(base.seed, stated, seeds, |seed| {
                let mut options = base.clone();
                options.seed = seed;
                match netsmith_placer::board_from_design_arranged(
                    design, mapping, footprints, &options,
                ) {
                    Ok((mut board, arranged)) => {
                        if let Some((layout, file)) = layout {
                            netsmith_pcb::apply_layout(&mut board, layout, file)
                                .map_err(|e| PlaceFailure::Layout(e.to_string()))?;
                            settle_labels(&mut board, layout, &design.name);
                        }
                        let (blockers, badness, lasting) = blockers_of(
                            &board,
                            design,
                            (mapping, footprints),
                            &options,
                            layout.map(|l| &l.0),
                            lines_warn,
                        );
                        Ok(Try::Board {
                            board: (board, options, arranged),
                            blockers,
                            badness,
                            lasting,
                        })
                    }
                    Err(netsmith_pcb::BoardError::DoesNotFit(e)) if e.seed_may_help() => {
                        Ok(Try::Short(Box::new(e)))
                    }
                    Err(e) => Err(PlaceFailure::Board(e)),
                }
            })?;
            if let (Some((cache, key, refdes)), Some(used)) = (&keyed, used.as_mut())
                && cache.writes()
            {
                used.not_kept = if report.placed {
                    let names: Vec<&str> = refdes.iter().map(String::as_str).collect();
                    cache
                        .keep(&design.name, key, &report, &names, &arranged)
                        .err()
                } else {
                    Some("no seed placed the board".to_string())
                };
            }
            ((board, options), report)
        }
    };
    if let Some((layout, _)) = layout {
        place_round_entries(&mut board, design, layout, libraries, &options);
    }
    Ok(Placing {
        board,
        options,
        seeds,
        notes,
        cache: used,
    })
}

/// The placement check's faults ([`netsmith_pcb::PlacementFault::kind`]) between two parts that
/// make the one with no entry give way to an entry ([`place_round_entries`]).
const COVERED: [&str; 3] = ["overlap", "over_pins", "hole_too_near"];

/// Place again round the layout file's entries each part with no entry that one of them covers
/// (P4 4.2.1, every entry is an obstacle): a part in a fault of [`COVERED`] with a part the file
/// puts, which no requirement of the physical file pins or keeps in a window. They are placed
/// inside the outline with every other part where it stands, from the seed that placed the board.
/// When they do not fit, nothing moves, and the placement check says what overlaps. Gives the
/// parts placed again, by reference designator.
fn place_round_entries(
    board: &mut netsmith_pcb::stage::Placed,
    design: &netsmith_core::Design,
    layout: &Layout,
    libraries: &netsmith_pipeline::Libraries,
    options: &netsmith_pcb::PlaceOptions,
) -> Vec<String> {
    let Some(entries) = layout
        .boards
        .get(&design.name)
        .filter(|t| !t.parts.is_empty())
    else {
        return Vec::new();
    };
    let in_file = |path: &str| entries.parts.contains_key(path);
    let mut covered: Vec<String> = Vec::new();
    for fault in board
        .placement_faults()
        .into_iter()
        .filter(|f| COVERED.contains(&f.kind))
    {
        if !fault.parts.iter().any(|p| in_file(&p.part.path)) {
            continue;
        }
        for p in fault.parts.iter().filter(|p| !in_file(&p.part.path)) {
            if !board.designed.pinned.contains(&p.part.refdes) && !covered.contains(&p.part.refdes)
            {
                covered.push(p.part.refdes.clone());
            }
        }
    }
    if covered.is_empty() {
        return covered;
    }
    // A part the requirements keep in a window, or tie to another part or a pin, stays: placed
    // round the entries alone it could leave the window.
    if let Ok(to_place) =
        netsmith_pcb::stage::ToPlace::of(design, &libraries.mapping, &libraries.footprints, options)
    {
        let placement = &to_place.placement;
        covered.retain(|r| {
            !placement.wants.contains_key(r)
                && !placement.offsets.iter().any(|o| &o.a == r || &o.b == r)
                && !placement
                    .pin_distances
                    .iter()
                    .any(|n| &n.part == r || &n.to == r)
        });
    }
    if covered.is_empty() {
        return covered;
    }
    covered.sort_by_key(|r| board.designed.parts.iter().position(|p| &p.refdes == r));
    let names: Vec<&str> = covered.iter().map(String::as_str).collect();
    let outline = board.designed.outline;
    if netsmith_placer::place_subset(board, &names, outline, options.seed).is_err() {
        return Vec::new();
    }
    settle_labels(board, layout, &design.name);
    covered
}

/// Place again the designators the layout file does not place, now that its entries stand
/// where it says (issue #1729): those of the parts it has no entry for, and of the parts whose
/// entry gives no label, whose side the placer chooses (P4 4.5.2).
fn settle_labels(board: &mut netsmith_pcb::stage::Placed, layout: &Layout, name: &str) {
    let Some(entries) = layout.boards.get(name).filter(|b| !b.parts.is_empty()) else {
        return;
    };
    netsmith_placer::settle_labels(board, |p| {
        entries.parts.get(&p.path).is_none_or(|e| !e.has_label())
    });
}

/// The board of a placement the layout file makes the placer refuse, with the layout file's
/// places put on it: what the editor and `dev board3d` show, with its findings, in place of no board
/// (issue #779). Two refusals have one:
///
/// - a lock that breaks a requirement of the physical file (a part dragged out of its window):
///   the parts so locked are placed as if free and then put where the file locks them, so the
///   board shows them there and the requirement they break is measured on it;
/// - the parts do not fit with the locks (two locks whose courtyards overlap, locks that leave the
///   free parts no room): the board is where the placer ended.
///
/// `None` where there is no such board: the layout file puts no part of the board (the refusal
/// is the design's), or the failure is of another kind (a footprint, a process, a requirement
/// proved before placing, courtyards that are more than the outline holds, so that the placer did
/// not try).
pub fn where_ended(
    design: &netsmith_core::Design,
    layout: Option<&(Layout, String)>,
    libraries: &netsmith_pipeline::Libraries,
    lines_warn: bool,
    failure: &PlaceFailure,
) -> Option<Ended> {
    let (read, _) = read_for(design, layout, libraries, false);
    let (file_layout, file) = read.as_ref()?;
    if file_layout
        .boards
        .get(&design.name)
        .is_none_or(|b| b.parts.is_empty())
    {
        return None;
    }
    let mut options = netsmith_pcb::place_options(design, Some(file_layout));
    options.lines_warn = lines_warn;
    let (mapping, footprints) = (&libraries.mapping, &libraries.footprints);
    let laid_out = |mut board: netsmith_pcb::stage::Placed, options: netsmith_pcb::PlaceOptions| {
        netsmith_pcb::apply_layout(&mut board, file_layout, file).ok()?;
        Some(Ended { board, options })
    };
    let ended = |error: &netsmith_pcb::DoesNotFit, options: netsmith_pcb::PlaceOptions| {
        // A refusal before the placer tried has no place where it ended.
        error.ended.as_ref()?;
        let board =
            netsmith_placer::board_where_ended(design, mapping, footprints, &options, error)
                .ok()?;
        laid_out(board, options)
    };
    match failure {
        PlaceFailure::Board(netsmith_pcb::BoardError::DoesNotFit(e)) => ended(e, options),
        PlaceFailure::Unplaced { error, .. } => ended(error, options),
        PlaceFailure::Board(netsmith_pcb::BoardError::Constraints(_)) => {
            let loaded =
                netsmith_pcb::LoadedBoard::of(design, mapping, footprints, &options).ok()?;
            let broken =
                netsmith_pcb::constraint_locked_breaks(design, &loaded.parts_at(), &options);
            if broken.is_empty() {
                return None;
            }
            for (path, _) in &broken {
                if let Some(part) = loaded.parts.iter().find(|p| &p.path == path) {
                    options.fixed.remove(&part.refdes);
                }
            }
            match netsmith_placer::board_from_design_placed(design, mapping, footprints, &options) {
                Ok(board) => laid_out(board, options),
                Err(netsmith_pcb::BoardError::DoesNotFit(e)) => ended(&e, options),
                Err(_) => None,
            }
        }
        PlaceFailure::Board(_) | PlaceFailure::Layout(_) | PlaceFailure::Hung(_) => None,
    }
}

/// A board of [`where_ended`] and the options it was placed with, which the requirements are
/// explained against.
pub struct Ended {
    pub board: netsmith_pcb::stage::Placed,
    pub options: netsmith_pcb::PlaceOptions,
}

impl Ended {
    /// What the requirements of the physical file say of the board as it stands: the
    /// requirements not met and the lines and locks that cannot all hold.
    pub fn explain(&self, design: &netsmith_core::Design) -> netsmith_pcb::RequirementReport {
        self.board
            .explain_requirements(design, &self.options)
            .unwrap_or_default()
    }
}

/// Write `seed` as the seed of `board` in the layout file at `file`, keeping the rest of what
/// it holds; the file is made, with that alone, if it does not exist.
pub fn write_seed(file: &Path, board: &str, seed: u64) -> Result<(), String> {
    let name = file.display().to_string();
    let mut layout = match std::fs::read_to_string(file) {
        Ok(text) => Layout::parse(&text, &name).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Layout::default(),
        Err(e) => return Err(format!("{name}: {e}")),
    };
    let seed = u32::try_from(seed).map_err(|_| format!("{name}: seed {seed} is too big"))?;
    layout.boards.entry(board.to_string()).or_default().seed = Some(seed);
    std::fs::write(file, text_over(file, &layout)).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A try of a board that `bad` faults block, each of `area` mm2.
    fn board(bad: usize, area: f64) -> Try<u64> {
        Try::Board {
            board: 0,
            blockers: (0..bad)
                .map(|k| {
                    format!("the courtyards of `a{k}` (C{k}) and `b` (R1) overlap by {area:.2} mm2")
                })
                .collect(),
            badness: (bad, area * bad as f64),
            lasting: None,
        }
    }

    #[test]
    fn the_seeds_after_the_first_are_tried_until_one_places_the_board() {
        let mut tried = Vec::new();
        let (got, seeds) = search(3, true, 8, |seed| {
            tried.push(seed);
            Ok(if seed == 5 {
                Try::Board {
                    board: seed,
                    blockers: Vec::new(),
                    badness: (0, 0.0),
                    lasting: None,
                }
            } else {
                board(1, 0.5)
            })
        })
        .ok()
        .unwrap();
        assert_eq!(tried, [3, 4, 5]);
        assert_eq!(
            (got, seeds.used, seeds.placed, seeds.changed()),
            (5, 5, true, true)
        );
        assert_eq!(
            seeds.note("main.pcb.toml").unwrap(),
            "the seed 3 that main.pcb.toml states no longer places the board, so it is stale: the placer tried seed 3 (the courtyards of `a0` (C0) and `b` (R1) overlap by 0.50 mm2); seed 4 (the courtyards of `a0` (C0) and `b` (R1) overlap by 0.50 mm2); seed 5 places it"
        );
    }

    #[test]
    fn the_first_seed_that_places_the_board_says_nothing() {
        let (_, seeds) = search(0, false, 8, |seed| {
            Ok(Try::Board {
                board: seed,
                blockers: Vec::new(),
                badness: (0, 0.0),
                lasting: None,
            })
        })
        .ok()
        .unwrap();
        assert_eq!((seeds.used, seeds.changed()), (0, false));
        assert_eq!(seeds.note("main.pcb.toml"), None);
    }

    #[test]
    fn a_default_seed_that_does_not_place_the_board_is_said_as_the_default() {
        let (_, seeds) = search(0, false, 8, |seed| {
            Ok(if seed == 0 {
                board(1, 1.0)
            } else {
                Try::Board {
                    board: seed,
                    blockers: Vec::new(),
                    badness: (0, 0.0),
                    lasting: None,
                }
            })
        })
        .ok()
        .unwrap();
        assert_eq!(
            seeds.note("main.pcb.toml").unwrap(),
            "seed 0 (the default: main.pcb.toml states no seed) does not place the board: the placer tried seed 0 (the courtyards of `a0` (C0) and `b` (R1) overlap by 1.00 mm2); seed 1 places it"
        );
    }

    #[test]
    fn when_no_seed_places_the_board_the_closest_is_given_with_what_blocks_it() {
        let mut tried = 0;
        let (got, seeds) = search(u64::from(u32::MAX), false, 3, |seed| {
            tried += 1;
            // The second seed (the first wraps to 0) misses by least.
            Ok(match seed {
                0 => Try::Board {
                    board: seed,
                    blockers: vec![
                        "the courtyards of `usb` (J2) and `c37` (C37) overlap by 0.42 mm2".into(),
                    ],
                    badness: (1, 0.42),
                    lasting: None,
                },
                _ => board(2, 3.0),
            })
        })
        .ok()
        .unwrap();
        assert_eq!(tried, 3);
        assert_eq!((got, seeds.used, seeds.placed), (0, 0, false));
        assert_eq!(seeds.note("f"), None);
        assert_eq!(
            seeds.report(),
            "no seed places the board: the placer tried 3 seeds, 4294967295 to 1 (`place_seeds = 3` in netsmith.toml sets how many), and the closest is seed 0, where this blocks it:\n  the courtyards of `usb` (J2) and `c37` (C37) overlap by 0.42 mm2"
        );
    }

    #[test]
    fn one_seed_only_says_that_no_other_was_tried() {
        let (_, seeds) = search(7, true, 1, |_| Ok(board(1, 2.0))).ok().unwrap();
        assert_eq!(
            seeds.report(),
            "seed 7 does not place the board, and no other was tried (`place_seeds = 1` in netsmith.toml; a larger number tries the seeds after it), where this blocks it:\n  the courtyards of `a0` (C0) and `b` (R1) overlap by 2.00 mm2"
        );
    }

    /// A refusal where `R3` (`stage.r3`) is `by` mm outside the left edge.
    fn short(by: f64) -> Try<u64> {
        Try::Short(Box::new(netsmith_pcb::DoesNotFit {
            needs: (30.0, 20.0),
            outline: (25.0, 20.0),
            ended: Some(Box::new(netsmith_pcb::Ended {
                outside: 1,
                outside_parts: vec![netsmith_pcb::OutsideAt {
                    part: "R3".into(),
                    why: vec![format!("{by:.2} mm outside the left edge")],
                    worst: by,
                }],
                ..netsmith_pcb::Ended::default()
            })),
            wall: 0.5,
            oversize: Vec::new(),
            area: (100.0, 900.0),
            parts: vec![netsmith_pcb::PartState {
                part: "R3".into(),
                path: "stage.r3".into(),
                kind: "Resistor".into(),
                side: netsmith_pcb::Side::Front,
                at: (0.0, 0.0),
                rotation: 0.0,
                size: (1.0, 1.0),
                fixed: false,
                state: Vec::new(),
            }]
            .into_boxed_slice(),
            requirements: None,
        }))
    }

    #[test]
    fn when_no_seed_fits_the_parts_the_closest_refusal_is_given_with_the_seeds() {
        let failure = search::<u64>(0, false, 2, |seed| {
            Ok(short(if seed == 0 { 0.8 } else { 0.3 }))
        })
        .err()
        .unwrap();
        let PlaceFailure::Unplaced { error, seeds } = &failure else {
            panic!("not a refusal");
        };
        assert_eq!(seeds.used, 1);
        assert_eq!(
            seeds.missed,
            [
                (
                    0,
                    "`stage.r3` (R3): 0.80 mm outside the left edge".to_string()
                ),
                (
                    1,
                    "`stage.r3` (R3): 0.30 mm outside the left edge".to_string()
                ),
            ]
        );
        assert_eq!(
            failure.message(),
            format!(
                "no seed places the board: the placer tried 2 seeds, 0 to 1 (`place_seeds = 2` in netsmith.toml sets how many), and the closest is seed 1, where this blocks it:\n  `stage.r3` (R3): 0.30 mm outside the left edge\n{error}"
            )
        );
    }

    #[test]
    fn a_refusal_no_seed_moves_ends_the_search_and_the_report_says_why() {
        // Issue #1891: the placer proved that `stage.r3` is outside wherever its requirements
        // let it be, so the seven seeds after the first would meet the same fault.
        let lasting = |seed: u64| {
            let Try::Short(mut e) = short(0.8 + seed as f64) else {
                unreachable!("a refusal")
            };
            e.ended.as_mut().unwrap().lasting = Some(
                "`stage.r3` (R3) is outside what is kept clear wherever its requirements let it be"
                    .into(),
            );
            Try::Short(e)
        };
        let mut tried = 0;
        let failure = search::<u64>(0, false, 8, |seed| {
            tried += 1;
            Ok(lasting(seed))
        })
        .err()
        .unwrap();
        let PlaceFailure::Unplaced { error, seeds } = &failure else {
            panic!("not a refusal");
        };
        assert_eq!((tried, seeds.used, seeds.missed.len()), (1, 0, 1));
        assert_eq!(
            failure.message(),
            format!(
                "seed 0 does not place the board, and no seed can: `stage.r3` (R3) is outside what is kept clear wherever its requirements let it be, so the placer tried no other (`place_seeds = 8` in netsmith.toml), where this blocks it:\n  `stage.r3` (R3): 0.80 mm outside the left edge\n{error}"
            )
        );
        // A later seed that proves it ends the search there, with the closest of those tried.
        let failure = search::<u64>(0, false, 8, |seed| {
            Ok(if seed < 2 { short(0.3) } else { lasting(seed) })
        })
        .err()
        .unwrap();
        let PlaceFailure::Unplaced { seeds, .. } = &failure else {
            panic!("not a refusal");
        };
        assert_eq!(seeds.missed.len(), 3);
        assert!(
            seeds.report().starts_with(
                "no seed places the board: the placer tried 3 seeds, 0 to 2, and no seed can: `stage.r3` (R3) is outside what is kept clear wherever its requirements let it be, so it tried no more (`place_seeds = 8` in netsmith.toml), and the closest is seed 0, where"
            ),
            "{}",
            seeds.report()
        );
    }

    #[test]
    fn a_spent_budget_begins_no_other_seed_and_the_report_says_so() {
        use netsmith_core::job;
        let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = {
            let heard = std::rc::Rc::clone(&heard);
            std::rc::Rc::new(move |w: &job::Work| heard.borrow_mut().push(w.clone()))
        };
        // Each seed's run spends 3 units of the placer's work: a budget of 6 lets two seeds run
        // whole and begins no third.
        let budget = job::Limit {
            work: Some(6),
            hang_guard: None,
        };
        let mut tried = Vec::new();
        let (_, seeds) = job::reporting(sink, || {
            search(
                0,
                false,
                Seeding {
                    seeds: 8,
                    budget,
                    routing_objective: 0.0,
                    progress: None,
                },
                |seed| {
                    tried.push(seed);
                    for _ in 0..3 {
                        assert!(job::spend());
                    }
                    Ok(board(1, 0.5 + seed as f64))
                },
            )
        })
        .ok()
        .unwrap();
        assert_eq!(tried, [0, 1]);
        assert!(seeds.ran_out && !seeds.placed);
        assert_eq!(seeds.work, 6);
        assert_eq!(
            seeds.report(),
            "placed nothing in a budget of 6 units (`--place-budget`, or `place_budget` in netsmith.toml): the placer tried 2 of 8 seeds from seed 0, and the closest is seed 0, where this blocks it:\n  the courtyards of `a0` (C0) and `b` (R1) overlap by 0.50 mm2"
        );
        let told: Vec<(u64, Option<u64>, Option<String>)> = heard
            .borrow()
            .iter()
            .map(|w| (w.done, w.total, w.detail.clone()))
            .collect();
        assert_eq!(
            told,
            [
                (0, Some(8), Some("seed 0 (1 of 8)".to_string())),
                (
                    1,
                    Some(8),
                    Some("seed 1 (2 of 8); the closest so far is seed 0, with 1 fault".to_string())
                ),
            ]
        );
        // With no budget every seed is tried, and nothing is said of a budget.
        let (_, seeds) = search(0, false, 3, |_| Ok(board(1, 0.5))).ok().unwrap();
        assert!(!seeds.ran_out);
        assert!(seeds.report().starts_with("no seed places the board"));
    }

    #[test]
    fn a_place_budget_is_a_count_of_work_or_none_and_never_seconds() {
        let limit = |work: Option<u64>| place_limit(work);
        assert_eq!(parse_place_budget("50000"), Ok(limit(Some(50_000))));
        assert_eq!(parse_place_budget("40k"), Ok(limit(Some(40_000))));
        assert_eq!(parse_place_budget("50M"), Ok(limit(Some(50_000_000))));
        assert_eq!(parse_place_budget("2G"), Ok(limit(Some(2_000_000_000))));
        assert_eq!(parse_place_budget("none"), Ok(limit(None)));
        assert_eq!(
            limit(None).hang_guard,
            Some(netsmith_core::job::DEFAULT_HANG_GUARD)
        );
        // The seconds and tries of before, and a number too small to be a budget of work
        // (a number of seconds, as it was), say that the unit changed.
        for old in ["120", "120s", "2m", "1try", "5tries", "90s+5tries", "0"] {
            let e = parse_place_budget(old).unwrap_err();
            assert!(
                e.contains("not seconds or tries (ADR 0152") && e.contains("at least 10k"),
                "{old}: {e}"
            );
        }
        for bad in ["", "soon", "5x", "-3", "2.5M"] {
            let e = parse_place_budget(bad).unwrap_err();
            assert!(e.contains("units of work"), "{bad}: {e}");
        }
        assert_eq!(place_budget(None, None), default_place_budget());
        assert_eq!(default_place_budget().work, Some(DEFAULT_PLACE_BUDGET));
    }

    #[test]
    fn a_search_still_working_at_the_hang_guard_gives_no_board_and_says_the_placer_hung() {
        use netsmith_core::job;
        let budget = job::Limit {
            work: None,
            hang_guard: Some(std::time::Duration::ZERO),
        };
        let mut tried = Vec::new();
        let failure = search(
            0,
            false,
            Seeding {
                seeds: 8,
                budget,
                routing_objective: 0.0,
                progress: None,
            },
            |seed| {
                tried.push(seed);
                // The placer stops at the first unit the guard refuses.
                while job::spend() {}
                Ok(board(1, 0.5))
            },
        )
        .expect_err("a hung search gives no board");
        assert_eq!(tried, [0]);
        let PlaceFailure::Hung(message) = failure else {
            panic!("not a hang");
        };
        assert!(
            message
                .starts_with("the placer hung: 0 min with no end; this is a fault of the placer"),
            "{message}"
        );
    }

    #[test]
    fn the_progress_of_the_placer_is_one_line_with_the_board_and_the_time() {
        use netsmith_core::job;
        let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let sink = {
            let said = std::rc::Rc::clone(&said);
            place_progress("Board".into(), move |line| {
                said.borrow_mut().push(line.to_string())
            })
        };
        job::reporting(sink, || {
            job::report_detail("seeds tried", 0, Some(8), || "seed 0 (1 of 8)".into());
            job::report_detail("placer runs", 1, None, || {
                "run 1 in 35.0 x 60.0 mm: placed".into()
            });
        });
        let lines: Vec<String> = said
            .borrow()
            .iter()
            .map(|l| l.rsplit_once(" [").expect("the time is last").0.to_string())
            .collect();
        assert_eq!(
            lines,
            [
                "Board: placing: seed 0 (1 of 8)",
                "Board: placing: run 1 in 35.0 x 60.0 mm: placed"
            ]
        );
        assert!(said.borrow().iter().all(|l| l.ends_with(" s]")));
    }

    #[test]
    fn the_progress_of_the_router_is_one_line_with_the_board_and_the_time() {
        use netsmith_core::job;
        let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let sink = {
            let said = std::rc::Rc::clone(&said);
            route_progress("Board".into(), move |line| {
                said.borrow_mut().push(line.to_string())
            })
        };
        job::reporting(sink, || {
            job::report_detail("connections routed", 12, Some(40), || {
                "try 1 of 3: 12 of 40 connections done, 0 not routed, now net GND: U1.3 to C4.1; \
                 31 tracks and 4 vias so far"
                    .into()
            });
        });
        let said = said.borrow();
        let (line, time) = said[0].rsplit_once(" [").expect("the time is last");
        assert_eq!(
            line,
            "Board: routing: try 1 of 3: 12 of 40 connections done, 0 not routed, now net GND: \
             U1.3 to C4.1; 31 tracks and 4 vias so far"
        );
        assert!(time.ends_with(" s]"), "{time}");
    }

    #[test]
    fn with_a_sink_of_events_a_progress_line_is_an_event_and_is_not_said() {
        use netsmith_core::job;
        let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::<StageEvent>::new()));
        let sink = {
            let said = std::rc::Rc::clone(&said);
            place_progress("Board".into(), move |line| {
                said.borrow_mut().push(line.to_string())
            })
        };
        let heard = std::rc::Rc::clone(&events);
        stage_events(
            std::rc::Rc::new(move |e: &StageEvent| heard.borrow_mut().push(e.clone())),
            || {
                job::reporting(sink, || {
                    job::report_detail("placer runs", 1, None, || "run 1: placed".into());
                })
            },
        );
        assert!(said.borrow().is_empty());
        let events = events.borrow();
        let e = &events[0];
        assert_eq!(
            (e.board.as_str(), e.stage, e.unit, e.done, e.total),
            ("Board", "placing", "placer runs", 1, None)
        );
        assert_eq!(e.detail.as_deref(), Some("run 1: placed"));
        assert!(e.message.starts_with("Board: placing: run 1: placed ["));
        let json = serde_json::to_value(e).unwrap();
        assert_eq!(json["unit"], "placer runs");
        assert!(json.get("total").is_none() && json.get("elapsedMs").is_some());
    }

    #[test]
    fn a_failure_no_seed_changes_is_given_at_once() {
        let mut tried = 0;
        let e = search::<u64>(0, false, 8, |_| {
            tried += 1;
            Err(PlaceFailure::Layout("the layout is wrong".into()))
        })
        .err()
        .unwrap();
        assert_eq!((tried, e.message()), (1, "the layout is wrong".to_string()));
    }

    #[test]
    fn the_seed_is_written_to_the_layout_file_and_the_rest_is_kept() {
        let dir = netsmith_testkit::TempDir::new("write-seed");
        let file = dir.path().join("main.pcb.toml");
        // No file: one is made with the seed alone.
        write_seed(&file, "Board", 4).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "version = 2\n\n[Board]\nseed = 4\n"
        );
        // A file with entries keeps them.
        std::fs::write(
            &file,
            "version = 1\n[Board]\nseed = 1\n[Board.parts.r1]\nat = [1.0, 2.0]\nlock = true\n[Other]\nseed = 9\n",
        )
        .unwrap();
        write_seed(&file, "Board", 6).unwrap();
        let layout = Layout::parse(&std::fs::read_to_string(&file).unwrap(), "f").unwrap();
        assert_eq!(layout.boards["Board"].seed, Some(6));
        assert!(layout.boards["Board"].parts["r1"].lock);
        assert_eq!(layout.boards["Other"].seed, Some(9));
    }

    #[test]
    fn the_comments_of_the_layout_file_stay_when_the_seed_is_written() {
        let dir = netsmith_testkit::TempDir::new("write-seed-comments");
        let file = dir.path().join("main.pcb.toml");
        std::fs::write(
            &file,
            "# my board\nversion = 1\n\n# the seed\n[Board]\nseed = 1  # tried\n\n# the resistor\n[Board.parts.r1]\nat = [1.0, 2.0]\n",
        )
        .unwrap();
        write_seed(&file, "Board", 6).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        for kept in [
            "# my board\nversion = 2",
            "# the seed\n[Board]\nseed = 6  # tried",
            "# the resistor\n[Board.parts.r1]",
        ] {
            assert!(text.contains(kept), "{kept:?} is gone from\n{text}");
        }
    }
}
