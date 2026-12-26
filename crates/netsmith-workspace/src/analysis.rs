//! Building the project's files and keeping what came of it: the boards that built, the
//! systems, and every problem.
//!
//! **What a cancelled job leaves (ADR 0062).** A cancelled analysis publishes nothing: `fresh`
//! changes nothing of the state before the analysis has a result (the PCBs are cleared after,
//! not before), and a cancelled analysis ends in one write, `cancelled`, the stamp of the files it
//! was cancelled on. The snapshot, the version, the stamp, `ready` and the PCBs are as they were,
//! to the byte (`a_cancelled_analysis_publishes_nothing`), so every view goes on showing the last
//! good reading. While the files are as they were at the cancel the watcher does not start the
//! analysis again (it would at once: the stamp differs from the reading's); a change to a file,
//! or `POST /api/analysis/run`, does, and `Analysis.cancelled` says so until then, for a page that
//! connects later. Publishing the analysis as it was when cancelled was rejected: a half-made
//! snapshot has boards that are not drawn and problems that are not found, so the page would show
//! a project that is neither the old nor the new. Marking the reading stale instead was rejected
//! too: stale is the word for a file that does not build (the last good boards, with an error); a
//! cancel is the person's choice and says so in its own words. A background thread that the
//! cancel could abandon was rejected: a thread cannot be stopped from outside, and an abandoned
//! one runs to its end for nothing, holding a core. The cancel routes never wait for the
//! analysis and take no lock it holds, which is why earlier work refused to cancel: the token is
//! outside the lock.
//!
//! A cancelled **first** analysis leaves the server ready: there is no reading to keep, and a
//! server that stayed pending would answer `503` for ever. The reading is an empty one (no
//! boards, no systems) with one note, at version 1, so `rebuilt` is sent and the page leaves its
//! skeleton; the views say there is no board, and `Run again` or a change to a file analyses.
//!
//! A cancelled **compare** answers `499` and keeps nothing of the ref: not the reading (the
//! cache gets a reading only from a whole analysis), not the scratch folder, and the live
//! project's analysis is not touched. A compare whose client disconnects is cancelled the same
//! way (the request's future is dropped when the connection closes, and a guard that the handler
//! holds cancels the job if it is dropped before the answer); a compare that waits for its turn
//! behind another ends when it gets it. A cancelled **build or fab** answers `499`: the
//! checkpoints are all before a board's files are written, and none is in the writing, so a
//! board has all its files or none (a fab keeps the packages of the boards it finished and
//! nothing of the board it was on). A page that closes does not cancel a fab or a build, which
//! have files to write and are cancelled only by the button; only a compare, which has nothing to
//! write, follows its page, because cancelling a fab on a reload would lose a package that takes
//! minutes. The job's own request answers `499` (`code: "cancelled"` for a request that accepts
//! JSON) and the socket says `cancelled` with `{task, board, message}`.
//!
//! **Not cancellable:** KiCad's own design rules check and the check of parts against LCSC (a
//! program and a network wait that a flag does not reach). The router's `Stop` button is another
//! thing and stays one: it stops the router and keeps what it routed (`/api/pcb/cancel`, `204`),
//! whereas a cancelled `fab` unwinds out of the router, because a package that was stopped
//! halfway must not be written as if it were whole.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use netsmith_core::job;
use netsmith_editor::{
    AnalysisEvent, ApiError, Observer, Work,
    api::{
        Analysis, BoardDetail, BoardSummary, Cause, Location, ModuleUse, NetInfo, PanelSummary,
        PartInfo, PinInfo, Problem, ProblemStage, Severity, SystemSummary,
    },
};

use super::{Workspace, hints};
use netsmith_pipeline::{Built, Libraries, Stage, outcome_in};

/// A board that built, with its drawing.
pub struct BoardData {
    pub file: String,
    pub built: Built,
    pub svg: Result<String, String>,
    /// The KiCad libraries of the project, for what needs a footprint: the bill of
    /// materials and the PCB. A mistake in `kicad.toml` is the error.
    pub libraries: Arc<Result<Libraries, String>>,
    /// The layout file of the board (ADR 0032; beside the source file, or for a board of a
    /// system defined in another file beside that file, issue #1327), and the names of all the
    /// boards the source file holds, so that a table for a board that is gone is found (none for
    /// a board's own file, whose other tables are of the boards of its file).
    pub layout: Option<(std::path::PathBuf, Option<Vec<String>>)>,
    /// The physical file beside the source file (ADR 0048), which may not exist: where the
    /// editor writes the keepouts it draws.
    pub physical: std::path::PathBuf,
    /// Whether a requirement on where a part goes that is not met is a warning, as the
    /// manifest's `constraints = "warn"` makes it (ADR 0045), and not an error.
    pub constraints_warn: bool,
    /// How many seeds the placer tries (`place_seeds` in `netsmith.toml`, issue #458).
    pub place_seeds: u32,
    /// The weight of the placer's objective for routing (`routing_objective` in
    /// `netsmith.toml`, issue 1544); 0 leaves it out.
    pub routing_objective: f64,
    /// The rounds of rip-up the router gives a try that leaves connections (`rip_rounds` in
    /// `netsmith.toml`, issue #1088).
    pub rip_rounds: usize,
    /// The router's work budget (`route_budget` in `netsmith.toml`, or the default).
    pub route_budget: Option<u64>,
    /// The weights of the router's quality objective (`length_weight`, `via_weight` and
    /// `layer_change_weight` in `netsmith.toml`, issue 1536), if the project states any.
    pub weights: Option<netsmith_router::Weights>,
    /// The schematic layout file of the source file (ADR 0061) and what is not used of it for
    /// this board.
    pub hints: super::hints::Hints,
}

impl BoardData {
    pub fn libraries(&self) -> Result<&Libraries, ApiError> {
        (*self.libraries)
            .as_ref()
            .map_err(|e| ApiError::unprocessable(e.clone(), "libraries_unusable", &[]))
    }
}

/// A panel that built (ADR 0040).
pub struct PanelData {
    pub file: String,
    pub spec: netsmith_core::PanelSpec,
}

/// One reading of the project. A file that no longer builds keeps the boards of its last
/// good reading, marked stale.
#[derive(Default)]
pub struct Snapshot {
    pub boards: Vec<(Arc<BoardData>, bool)>,
    pub panels: Vec<(Arc<PanelData>, bool)>,
    pub problems: Vec<Problem>,
}

impl Snapshot {
    pub fn summary(&self, version: u64) -> Analysis {
        let count = |severity| {
            self.problems
                .iter()
                .filter(|p| p.severity == severity)
                .count() as u32
        };
        Analysis {
            version,
            errors: count(Severity::Error),
            warnings: count(Severity::Warning),
            notes: count(Severity::Note),
            problems: self.problems.clone(),
            boards: self
                .boards
                .iter()
                .map(|(b, stale)| BoardSummary {
                    name: b.built.label(),
                    definition: b.built.design.name.clone(),
                    file: b.file.clone(),
                    system: b.built.system.clone(),
                    stale: *stale,
                    parts: b.built.design.parts.len() as u32,
                    nets: b.built.design.nets.len() as u32,
                })
                .collect(),
            systems: self.reset_systems(),
            panels: self
                .panels
                .iter()
                .map(|(p, _)| PanelSummary {
                    name: p.spec.name.clone(),
                    file: p.file.clone(),
                    board: p.spec.cell.clone(),
                    columns: p.spec.columns,
                    rows: p.spec.rows,
                })
                .collect(),
            module_uses: self.module_uses(),
            elapsed_ms: None,
            cancelled: None,
            stale: None,
        }
    }

    /// The module definitions the boards use and the boards that use each, by file and line.
    fn module_uses(&self) -> Option<Vec<ModuleUse>> {
        let mut uses: Vec<ModuleUse> = Vec::new();
        for (board, _) in &self.boards {
            let label = board.built.label();
            if let Some(trace) = board.built.trace.reset() {
                reset_module_uses(trace, &label, &mut uses);
            }
        }
        uses.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        (!uses.is_empty()).then_some(uses)
    }

    pub fn panel(&self, name: &str) -> Result<Arc<PanelData>, ApiError> {
        self.panels
            .iter()
            .map(|(p, _)| p)
            .find(|p| p.spec.name == name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("there is no panel `{name}`")))
    }

    pub fn board(&self, name: &str) -> Result<&BoardData, ApiError> {
        self.boards
            .iter()
            .map(|(b, _)| &**b)
            .find(|b| b.built.label() == name)
            .ok_or_else(|| ApiError::not_found(format!("there is no board `{name}`")))
    }

    /// The board, as a handle that outlives the lock the snapshot is behind.
    pub fn board_handle(&self, name: &str) -> Result<Arc<BoardData>, ApiError> {
        self.boards
            .iter()
            .map(|(b, _)| b)
            .find(|b| b.built.label() == name)
            .cloned()
            .ok_or_else(|| ApiError::not_found(format!("there is no board `{name}`")))
    }

    /// The boards of the system `name` the reset road built, by their member names in the
    /// system's order, with their traces (one resolve, the system's).
    pub fn reset_system(&self, name: &str) -> Vec<(String, &netsmith_pipeline::ResetTrace)> {
        self.boards
            .iter()
            .filter(|(b, _)| b.built.system.as_deref() == Some(name))
            .filter_map(|(b, _)| Some((b.built.board.clone(), b.built.trace.reset()?)))
            .collect()
    }

    /// The names of the systems the reset road built, in the order of their first board, each
    /// with the file of that board and its boards' labels.
    fn reset_systems(&self) -> Vec<SystemSummary> {
        let mut out: Vec<SystemSummary> = Vec::new();
        for (b, _) in &self.boards {
            let (Some(system), Some(_)) = (&b.built.system, b.built.trace.reset()) else {
                continue;
            };
            match out.iter_mut().find(|s| &s.name == system) {
                Some(s) => s.boards.push(b.built.label()),
                None => out.push(SystemSummary {
                    name: system.clone(),
                    file: b.file.clone(),
                    boards: vec![b.built.label()],
                }),
            }
        }
        out
    }
}

/// `libraries` with a row of the package table for each part of `boards` its mapping cannot map
/// (`netsmith_pipeline::reset::add_packages`): the same libraries when it maps them all, else
/// the target's read again with the rows added, since the symbols a reading holds are its own.
/// Libraries that do not read, or rows that do not add, are left as they are: placing the board
/// says which part has no footprint.
fn with_packages(
    target: &netsmith_fabricate::project::Target,
    libraries: &Arc<Result<Libraries, String>>,
    boards: &[Built],
) -> Arc<Result<Libraries, String>> {
    let Ok(shared) = libraries.as_ref() else {
        return libraries.clone();
    };
    let maps_all = boards
        .iter()
        .flat_map(|b| &b.design.parts)
        .all(|p| p.package.is_none() || shared.mapping.map(&p.kind, p.package.as_deref()).is_ok());
    if maps_all {
        return libraries.clone();
    }
    let Ok(mut own) = target.libraries() else {
        return libraries.clone();
    };
    match netsmith_pipeline::reset::add_packages(&own.mapping, boards.iter().map(|b| &b.design)) {
        Ok(mapping) => {
            own.mapping = mapping;
            Arc::new(Ok(own))
        }
        Err(_) => libraries.clone(),
    }
}

fn problem(severity: Severity, p: &netsmith_pipeline::Problem) -> Problem {
    Problem {
        severity,
        message: p.message.clone(),
        rendered: p.rendered.clone(),
        at: p.at.as_ref().map(|l| Location {
            file: l.file.clone(),
            line: l.line as u32,
            column: l.column as u32,
            end_line: l.end_line as u32,
            end_column: l.end_column as u32,
        }),
        stage: Some(match p.stage {
            Stage::Syntax => ProblemStage::Syntax,
            Stage::Check => ProblemStage::Check,
            Stage::Solve => ProblemStage::Solve,
            Stage::Design => ProblemStage::Design,
            Stage::Guideline => ProblemStage::Guideline,
            Stage::Power => ProblemStage::Power,
        }),
        board: p.board.clone(),
        path: p.path.clone(),
        cause: None,
    }
}

fn general(message: String) -> Problem {
    Problem {
        severity: Severity::Error,
        rendered: format!("error: {message}\n"),
        message,
        at: None,
        stage: Some(ProblemStage::Check),
        board: None,
        path: None,
        cause: None,
    }
}

/// The warning of a project written for another release ([`netsmith_fabricate::release`]), which
/// refuses nothing.
pub(super) fn release_problem(message: String) -> Problem {
    Problem {
        severity: Severity::Warning,
        rendered: format!("warning: {message}\n"),
        ..general(message)
    }
}

/// The message of a panic, as the panic hook would print it.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic with no message".to_string())
}

/// Runs `work` and gives its result, or the message of the panic it ended in. The editor serves
/// a project for as long as its owner works on it: a bug in the analysis (an `expect` in the
/// layout, say) must end that one analysis with a problem the page shows, not leave the server
/// waiting for a result that never comes.
///
/// A cancellation (ADR 0062) is not a panic: it unwinds on, to whoever started the job.
pub(super) fn contained<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|payload| {
        if job::is_cancellation(&*payload) {
            std::panic::resume_unwind(payload)
        }
        panic_message(&*payload)
    })
}

/// The problem a panic is shown as: an error with no place, saying what panicked and that it
/// is a bug to report. Its stage is `check` (the page's types have no stage for it).
fn internal_problem(what: &str, message: &str, board: Option<String>) -> Problem {
    let message = format!(
        "internal error: {what} panicked ({message}). This is a bug in netsmith, not in the project: please report it with the file that causes it"
    );
    Problem {
        severity: Severity::Error,
        rendered: format!("error: {message}\n"),
        message,
        at: None,
        stage: Some(ProblemStage::Check),
        board,
        path: None,
        cause: None,
    }
}

impl Snapshot {
    /// What the project is when its first analysis was cancelled: no boards, and a note that
    /// says why and what to do (ADR 0062). The server is ready with it, as it is with any
    /// reading, and an analysis of the files replaces it.
    pub fn cancelled_first() -> Snapshot {
        let message = "The first analysis was cancelled: nothing is shown until the project is analysed. Run it again, or change a file.".to_string();
        Snapshot {
            problems: vec![Problem {
                severity: Severity::Note,
                rendered: format!("note: {message}\n"),
                message,
                at: None,
                stage: Some(ProblemStage::Check),
                board: None,
                path: None,
                cause: Some(Cause::Other),
            }],
            ..Snapshot::default()
        }
    }

    /// What the project is after an analysis that panicked: the last good reading (its boards
    /// marked stale, as for a file that does not build), or nothing on the first, and the
    /// internal error first among the problems.
    pub fn after_panic(message: &str, previous: Option<&Snapshot>) -> Snapshot {
        let mut snapshot = Snapshot::default();
        if let Some(previous) = previous {
            snapshot.boards = previous
                .boards
                .iter()
                .map(|(b, _)| (Arc::clone(b), true))
                .collect();
            snapshot.panels = previous
                .panels
                .iter()
                .map(|(p, _)| (Arc::clone(p), true))
                .collect();
            snapshot.problems = previous.problems.clone();
        }
        snapshot.problems.insert(
            0,
            internal_problem("the analysis of the project", message, None),
        );
        snapshot
    }
}

/// The least time between two progress lines about what the solver has counted.
const WORK_PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

/// The solve or design step being worked on, which the solver's counts are told with.
struct Where {
    stage: &'static str,
    board: String,
    done: u32,
    total: u32,
}

/// What [`job::report`] is told while a file is built: the lines of progress that carry the
/// count, at most one in each [`WORK_PROGRESS_EVERY`] (the first and the last of a step always).
fn work_sink(live: Option<Observer>, step: &Rc<RefCell<Option<Where>>>) -> Rc<dyn Fn(&job::Work)> {
    let step = Rc::clone(step);
    let told: Cell<Option<std::time::Instant>> = Cell::new(None);
    Rc::new(move |w: &job::Work| {
        let Some(live) = &live else { return };
        let step = step.borrow();
        let Some(step) = &*step else { return };
        let finished = w.total.is_some_and(|t| w.done >= t);
        let first = w.done == 0;
        if !first
            && !finished
            && told
                .get()
                .is_some_and(|at| at.elapsed() < WORK_PROGRESS_EVERY)
        {
            return;
        }
        told.set(Some(std::time::Instant::now()));
        let work = Work {
            unit: w.unit.to_string(),
            done: w.done.min(u64::from(u32::MAX)) as u32,
            total: w.total.map(|t| t.min(u64::from(u32::MAX)) as u32),
        };
        let verb = match step.stage {
            "solve" => "solving",
            "draw" => "drawing",
            _ => "designing",
        };
        let counted = match work.total {
            Some(total) => format!("{} of {total} {}", work.done, work.unit),
            None => format!("{} {}", work.done, work.unit),
        };
        live(AnalysisEvent::Progress {
            stage: step.stage.to_string(),
            board: step.board.clone(),
            done: step.done,
            total: step.total,
            message: format!(
                "{verb} {} ({} of {}): {counted}",
                step.board,
                step.done + 1,
                step.total
            ),
            work: Some(work),
        });
    })
}

impl Workspace {
    /// Build every top-level file, with `unsaved` read in place of the files it names, and
    /// check every module on its own so a mistake in one that nothing imports shows too.
    /// `previous` supplies the boards of a file that does not build now.
    pub(super) fn analyze(
        &self,
        unsaved: &HashMap<PathBuf, String>,
        previous: Option<&Snapshot>,
        observe: &dyn Fn(AnalysisEvent),
        live: Option<Observer>,
    ) -> Snapshot {
        let mut snapshot = Snapshot::default();
        // The manifest on disk cannot be read: nothing is built from it, as for `netsmith
        // build`, and its own message is the problem, until it is mended.
        if let Some(e) = self.manifest_error() {
            snapshot.problems.push(general(e));
            return snapshot;
        }
        let target = self.target();
        let loader = match target.loader_with(unsaved) {
            Ok(loader) => loader,
            Err(e) => {
                snapshot.problems.push(general(e));
                return snapshot;
            }
        };
        let policy = match target.policy() {
            Ok(policy) => policy,
            Err(e) => {
                snapshot.problems.push(general(e));
                return snapshot;
            }
        };
        let settings = self.settings();
        let libraries = Arc::new(target.libraries());
        // Where the target's files are, to find the STEP models its parts are drawn from in
        // the 3D view (ADR 0108).
        let places = netsmith_fabricate::models::Places::of(&target);
        let files = target.files.len() as u32;
        for (index, file) in target.files.iter().enumerate() {
            observe(AnalysisEvent::Progress {
                stage: "check".to_string(),
                board: file.name.clone(),
                done: index as u32,
                total: files,
                message: format!("checking {} ({} of {files})", file.name, index + 1),
                work: None,
            });
            // What the solver and the drawing count as they go is told with the step they are in.
            let current: Rc<RefCell<Option<Where>>> = Rc::default();
            let sink = work_sink(live.clone(), &current);
            let text = match unsaved.get(&file.path) {
                Some(text) => Ok(text.clone()),
                None => fs::read_to_string(&file.path),
            };
            // A picks file beside the source is refused with how to move it into the source
            // (ADR 0122); the lock is not read here.
            if let Err(e) = netsmith_catalog::picks::refuse(&file.path) {
                snapshot
                    .problems
                    .push(general(e.trim_start_matches("error: ").to_string()));
            }
            let outcome = match &text {
                Err(e) => Err(vec![netsmith_pipeline::Problem {
                    message: format!("{}: {e}", file.name),
                    at: None,
                    rendered: format!("{}: {e}\n", file.name),
                    stage: Stage::Check,
                    board: None,
                    path: None,
                    solved: None,
                }]),
                Ok(text) => job::reporting(Rc::clone(&sink), || {
                    let observer = |step: netsmith_pipeline::Step<'_>| {
                        let stage = if step.stage == Stage::Solve {
                            "solve"
                        } else {
                            "design"
                        };
                        let verb = if step.stage == Stage::Solve {
                            "solving"
                        } else {
                            "designing"
                        };
                        *current.borrow_mut() = Some(Where {
                            stage,
                            board: step.board.to_string(),
                            done: step.done as u32,
                            total: step.total as u32,
                        });
                        observe(AnalysisEvent::Progress {
                            stage: stage.to_string(),
                            board: step.board.to_string(),
                            done: step.done as u32,
                            total: step.total as u32,
                            message: format!(
                                "{verb} {} ({} of {})",
                                step.board,
                                step.done + 1,
                                step.total
                            ),
                            work: None,
                        });
                    };
                    outcome_in(
                        &settings, &file.name, text, &loader, &policy, None, &observer,
                    )
                }),
            };
            match outcome {
                Ok(outcome) => {
                    // The reset road's parts are drawn from the package table, as `fab` draws
                    // them (`reset::add_packages`).
                    let libraries = with_packages(&target, &libraries, &outcome.boards);
                    // The schematic layout file beside the source file: read once, for all of
                    // its boards. A file that is not there is not wrong; one that does not read
                    // is a problem, and the drawing is the one there is without it.
                    let hints_path = netsmith_view::schematic_hints_path(&file.path);
                    let hints_name = hints::name_of(&file.name);
                    let hints_file = hints::read_in(&hints_path, unsaved);
                    let source_boards: Vec<String> = outcome
                        .boards
                        .iter()
                        .map(|b| b.design.name.clone())
                        .collect();
                    snapshot.problems.extend(hints_file.problems(
                        &hints_name,
                        &source_boards.iter().map(String::as_str).collect::<Vec<_>>(),
                    ));
                    let beside = netsmith_fabricate::layout::layout_path(&file.path);
                    let drawn = outcome.boards.len() as u32;
                    for (n, mut built) in outcome.boards.into_iter().enumerate() {
                        let label = built.label();
                        // The STEP models the 3D view draws parts from: a file that is not
                        // there or cannot be read, or a path outside the project, is a problem
                        // and the part keeps its generated shape. The files are read once
                        // here and again only when they change (`models::read`).
                        let found = netsmith_fabricate::models::locate(
                            &mut built.design,
                            &places,
                            (*libraries).as_ref().ok().map(|l| &l.mapping),
                        );
                        for (severity, message) in found
                            .errors
                            .iter()
                            .map(|e| (Severity::Error, e))
                            .chain(found.warnings.iter().map(|w| (Severity::Warning, w)))
                        {
                            snapshot
                                .problems
                                .push(model_problem(&label, severity, message));
                        }
                        for w in netsmith_fabricate::models::uses(&built.design).1 {
                            snapshot
                                .problems
                                .push(model_problem(&label, Severity::Warning, &w));
                        }
                        // The entries of the layout file that match this board, and the ones
                        // the drawing cannot honour.
                        let groups = module_groups(&built);
                        let (resolved, mut hint_findings) = match hints_file.hints() {
                            Some(h) => h.resolve(&built.design, &groups),
                            None => Default::default(),
                        };
                        // One board's drawing that panics is that board's problem: the rest
                        // are drawn.
                        let drawing = contained(|| {
                            observe(AnalysisEvent::Progress {
                                stage: "draw".to_string(),
                                board: label.clone(),
                                done: n as u32,
                                total: drawn,
                                message: format!("drawing {label} ({} of {drawn})", n + 1),
                                work: None,
                            });
                            *current.borrow_mut() = Some(Where {
                                stage: "draw",
                                board: label.clone(),
                                done: n as u32,
                                total: drawn,
                            });
                            // The symbols come from KiCad's libraries; without them the
                            // schematic draws boxes and says why.
                            job::reporting(Rc::clone(&sink), || {
                                (*libraries).as_ref().map_err(Clone::clone).and_then(|l| {
                                    netsmith_fabricate::schematic::draw_resolved(
                                        &built, l, &groups, &resolved,
                                    )
                                })
                            })
                        });
                        let svg = match drawing {
                            Ok(Ok((svg, unusable))) => {
                                hint_findings.extend(unusable);
                                Ok(svg)
                            }
                            Ok(Err(shown)) => Err(shown),
                            Err(message) => {
                                eprintln!(
                                    "netsmith editor: drawing the schematic of {label} panicked: {message}"
                                );
                                let problem = internal_problem(
                                    &format!("drawing the schematic of {label}"),
                                    &message,
                                    Some(label.clone()),
                                );
                                let shown = problem.message.clone();
                                snapshot.problems.push(problem);
                                Err(shown)
                            }
                        };
                        hint_findings
                            .sort_by(|a, b| (a.line, &a.message).cmp(&(b.line, &b.message)));
                        for finding in &hint_findings {
                            snapshot.problems.push(hints::finding_problem(
                                finding,
                                &hints_name,
                                hints_file.text(),
                                Some(label.clone()),
                            ));
                        }
                        let solver_notes = built.notes.len() - built.design_notes;
                        for (n, (note, cause)) in
                            built.notes.iter().zip(&built.note_causes).enumerate()
                        {
                            snapshot.problems.push(note_problem(
                                &built,
                                note,
                                (*cause).into(),
                                n >= solver_notes,
                            ));
                        }
                        for guideline in &built.guidelines {
                            snapshot.problems.push(guideline_problem(&built, guideline));
                        }
                        for issue in &built.power {
                            snapshot.problems.push(power_problem(&built, issue));
                        }
                        // A board of a system defined in another file has the layout file
                        // and the physical file beside that file (issue #1327).
                        let at = netsmith_fabricate::layout::board_file(&built, &loader, &beside);
                        if let Some(note) = &at.note {
                            snapshot
                                .problems
                                .push(model_problem(&label, Severity::Note, note));
                        }
                        let layout = Some((at.file, (!at.own).then(|| source_boards.clone())));
                        let physical = match &built.system {
                            Some(_) => netsmith_fabricate::layout::defined_in(&built, &loader)
                                .unwrap_or_else(|| file.path.clone()),
                            None => file.path.clone(),
                        };
                        snapshot.boards.push((
                            Arc::new(BoardData {
                                file: file.name.clone(),
                                built,
                                svg,
                                libraries: libraries.clone(),
                                layout,
                                physical: netsmith_fabricate::physical::physical_path(&physical),
                                constraints_warn: policy.constraints_warn(),
                                place_seeds: netsmith_fabricate::layout::place_seeds(
                                    target.project.as_ref(),
                                ),
                                routing_objective: netsmith_fabricate::layout::routing_objective(
                                    target.project.as_ref(),
                                    None,
                                ),
                                rip_rounds: netsmith_fabricate::fab::rip_rounds(
                                    target.project.as_ref(),
                                ),
                                route_budget: netsmith_fabricate::fab::route_budget(
                                    target.project.as_ref(),
                                    None,
                                ),
                                weights: netsmith_fabricate::fab::project_weights(
                                    target.project.as_ref(),
                                ),
                                hints: hints::Hints {
                                    path: hints_path.clone(),
                                    name: hints_name.clone(),
                                    boards: source_boards.clone(),
                                    findings: hint_findings,
                                },
                            }),
                            false,
                        ));
                    }
                    for spec in outcome.panels {
                        snapshot.panels.push((
                            Arc::new(PanelData {
                                file: file.name.clone(),
                                spec,
                            }),
                            false,
                        ));
                    }
                }
                Err(problems) => {
                    snapshot
                        .problems
                        .extend(problems.iter().map(|p| problem(Severity::Error, p)));
                    if let Some(previous) = previous {
                        snapshot.boards.extend(
                            previous
                                .boards
                                .iter()
                                .filter(|(b, _)| b.file == file.name)
                                .map(|(b, _)| (Arc::clone(b), true)),
                        );
                        snapshot.panels.extend(
                            previous
                                .panels
                                .iter()
                                .filter(|(p, _)| p.file == file.name)
                                .map(|(p, _)| (Arc::clone(p), true)),
                        );
                    }
                }
            }
        }
        self.check_reset_modules(&target, unsaved, &loader, &mut snapshot);
        // A mistake in a module shows once, however many files import it.
        let mut seen = Vec::new();
        snapshot.problems.retain(|p| {
            let key = (p.severity, p.message.clone(), p.at.clone());
            let new = !seen.contains(&key);
            seen.push(key);
            new
        });
        snapshot
    }

    /// The modules of a project on the reset road. Its check reads the whole of `src/` with
    /// each top-level file, so a mistake in any module is a problem of that file's build
    /// already. A project with no top-level file is checked once, with its first module.
    fn check_reset_modules(
        &self,
        target: &netsmith_fabricate::project::Target,
        unsaved: &HashMap<PathBuf, String>,
        loader: &netsmith_pipeline::Loader,
        snapshot: &mut Snapshot,
    ) {
        if !target.files.is_empty() {
            return;
        }
        let Some(project) = &target.project else {
            return;
        };
        let Some(module) = project.modules().ok().and_then(|m| m.into_iter().next()) else {
            return;
        };
        let Some(text) = unsaved
            .get(&module.path)
            .cloned()
            .or_else(|| fs::read_to_string(&module.path).ok())
        else {
            return;
        };
        let held = netsmith_pipeline::reset::held_of(loader);
        let set = netsmith_pipeline::reset::std_sources().and_then(|std| {
            netsmith_pipeline::reset::sources_with(&module.path, &text, std, &held)
        });
        let set = match set {
            Ok((set, _)) => set,
            Err(e) => {
                snapshot.problems.push(general(e));
                return;
            }
        };
        let checked = netsmith_semantics::check(&set, &netsmith_pipeline::reset::options());
        for d in &checked.diagnostics {
            let severity = match d.severity {
                netsmith_semantics::Severity::Error => Severity::Error,
                netsmith_semantics::Severity::Warning => Severity::Warning,
                netsmith_semantics::Severity::Note => Severity::Note,
            };
            let (line, column) = checked.sources.line_col(d.at);
            let end = checked.sources.line_col(netsmith_semantics::At::new(
                d.at.file,
                netsmith_syntax::Span::at(d.at.span.end),
            ));
            snapshot.problems.push(Problem {
                severity,
                message: d.message.clone(),
                at: (d.at.file != netsmith_semantics::FileId::BUILTIN).then(|| Location {
                    file: checked.sources.name(d.at.file).to_string(),
                    line: line as u32,
                    column: column as u32,
                    end_line: end.0 as u32,
                    end_column: end.1 as u32,
                }),
                rendered: netsmith_semantics::diag::render(
                    &checked.sources,
                    std::slice::from_ref(d),
                ),
                stage: Some(ProblemStage::Check),
                board: None,
                path: None,
                cause: None,
            });
        }
    }

    pub(super) fn board_detail(&self, name: &str) -> Result<BoardDetail, ApiError> {
        let (mut detail, file, version, cached) = {
            let state = self.fresh();
            let data = state.snapshot.board(name)?;
            let detail = Self::detail_of(data);
            (
                detail,
                data.file.clone(),
                state.version,
                state.locks.get(&data.file).cloned(),
            )
        };
        // The pick lock is solved for on the first ask after a reading, outside the state's
        // lock: it is a solve of the whole file, and the others wait for the lock.
        let lock = match cached {
            Some(lock) => lock,
            None => {
                let target = self.target();
                let made =
                    contained(|| super::sidecars::lock_info(&target, &file, &self.settings()))
                        .map_err(|message| {
                            ApiError::internal(format!("the pick lock of {file}: {message}"))
                        })?;
                let made = made.map(Arc::new);
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if state.version == version {
                    state.locks.insert(file, made.clone());
                }
                made
            }
        };
        detail.lock = lock.map(|lock| (*lock).clone());
        Ok(detail)
    }

    fn detail_of(data: &BoardData) -> BoardDetail {
        let built = &data.built;
        let parts = match built.trace.reset() {
            Some(trace) => Self::reset_parts_of(built, trace),
            None => Vec::new(),
        };
        Self::detail_with(data, parts)
    }

    /// The parts of a board the reset road built (#1781): where each is declared and what the
    /// resolve worked out for it (#1863), and nothing of the old road's pin requests.
    fn reset_parts_of(built: &Built, trace: &netsmith_pipeline::ResetTrace) -> Vec<PartInfo> {
        built
            .design
            .parts
            .iter()
            .zip(&built.sourcing)
            .enumerate()
            .map(|(i, (part, source))| PartInfo {
                refdes: part.refdes.clone(),
                kind: part.kind.clone(),
                value: part.value.clone(),
                package: part.package.clone(),
                path: part.path.clone(),
                sku: source.sku.clone(),
                assembled: source.assembled(),
                decl: trace.declared(i).map(api_location),
                scopes: Vec::new(),
                solved: super::solved::of_reset(trace, i, source),
                pin_requests: None,
                package_from: trace
                    .origins
                    .get(i)
                    .and_then(|&inst| reset_value_from(trace, inst, "package")),
            })
            .collect()
    }

    /// The detail of a board, with its parts.
    fn detail_with(data: &BoardData, parts: Vec<PartInfo>) -> BoardDetail {
        let built = &data.built;
        let by_refdes: HashMap<&str, &netsmith_core::Part> = built
            .design
            .parts
            .iter()
            .map(|part| (part.refdes.as_str(), part))
            .collect();
        let nets = built
            .design
            .nets
            .iter()
            .map(|n| NetInfo {
                name: n.name.clone(),
                named: netsmith_view::layout::is_named(&n.name),
                pins: n
                    .pins
                    .iter()
                    .map(|p| {
                        // The part's pin table knows the datasheet's name for the pad.
                        let known = by_refdes.get(p.refdes.as_str()).and_then(|part| {
                            part.pins.iter().find(|pin| pin.pads.contains(&p.pin))
                        });
                        PinInfo {
                            refdes: p.refdes.clone(),
                            pin: p.pin.clone(),
                            name: known
                                .map(|k| k.datasheet.clone())
                                .filter(|name| !name.is_empty()),
                            function: known.and_then(|k| k.function.clone()),
                        }
                    })
                    .collect(),
            })
            .collect();
        BoardDetail {
            name: built.label(),
            file: data.file.clone(),
            parts,
            nets,
            notes: built.notes.clone(),
            lock: None,
            pin_budgets: Some(netsmith_pipeline::pin_budget::of(built))
                .filter(|budgets| !budgets.is_empty()),
        }
    }
}

pub use netsmith_fabricate::schematic::{module_groups, must_connect, rails_of, schematic_layout};

/// The layout the schematic view draws for `built` with the entries of the schematic layout file
/// that match it (`resolved`, from `LayoutHints::resolve` with the same `groups`), and a finding
/// for each entry the drawing could not honour. The editor's analysis and `netsmith schematic`
/// draw with this one call (issue #1093).
pub fn hinted_layout(
    built: &Built,
    groups: &[netsmith_view::Group],
    libraries: &Libraries,
    resolved: &netsmith_view::ResolvedHints,
) -> Result<(netsmith_view::Layout, Vec<netsmith_view::HintFinding>), String> {
    netsmith_view::layout_sheets_hinted_findings(
        &built.design,
        groups,
        &rails_of(built),
        &must_connect(built),
        resolved,
        &libraries.mapping,
        &libraries.symbols,
    )
    .map_err(|e| e.to_string())
}

pub(super) use netsmith_pipeline::power::api_location;

/// A note of the build, at the instance it is about if it names one. A part not chosen is a
/// warning, because the design has a hole; a relation not evaluated and a balance that is
/// incomplete are notes, which say what the solver left alone and are mostly expected.
fn note_problem(built: &Built, note: &str, cause: Cause, from_design: bool) -> Problem {
    let severity = if note.contains(": not chosen") {
        Severity::Warning
    } else {
        Severity::Note
    };
    // Only a note has a cause: a part not chosen is a warning, shown as one.
    let cause = (severity == Severity::Note).then_some(cause);
    Problem {
        severity,
        message: format!("{}: {note}", built.label()),
        rendered: format!("note: {}: {note}\n", built.label()),
        at: None,
        stage: Some(if from_design {
            ProblemStage::Design
        } else {
            ProblemStage::Solve
        }),
        board: Some(built.label()),
        path: None,
        cause,
    }
}

/// Which statement gave the member `name` of the reset road's instance `inst` its value (issue
/// #625): the last `&=` of its value class, else the `?=` in force. `None` when nothing states it.
fn reset_value_from(
    trace: &netsmith_pipeline::ResetTrace,
    inst: netsmith_elaborate::model::InstId,
    name: &str,
) -> Option<netsmith_editor::api::ValueFrom> {
    use netsmith_editor::api::{ValueFrom, ValueHow};
    use netsmith_elaborate::model::Yields;
    let board = &trace.resolved.elaborated.board;
    let program = &trace.checked.program;
    let def = board.inst(inst).def;
    let slot = board.slots.iter().find(|s| {
        s.owner == inst
            && s.pin.is_none()
            && s.elem.is_none()
            && program.member(def, s.member).name == name
    })?;
    let class = board.class(slot.class);
    let (rel, how) = match class.narrowings.last() {
        Some(&rel) => (rel, ValueHow::Stated),
        None => {
            let rel = class.default?;
            if board.relations[rel.index()].default != Some(Yields::InForce) {
                return None;
            }
            (rel, ValueHow::Default)
        }
    };
    let at = board.relations[rel.index()].written.at;
    Some(ValueFrom {
        at: api_location(trace.locate(at)),
        how,
    })
}

/// What finding a part's STEP model found (ADR 0108), for the board `label`.
fn model_problem(label: &str, severity: Severity, message: &str) -> Problem {
    let word = match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    };
    Problem {
        severity,
        message: format!("{label}: {message}"),
        rendered: format!("{word}: {label}: {message}\n"),
        at: None,
        stage: Some(ProblemStage::Design),
        board: Some(label.to_string()),
        path: None,
        cause: None,
    }
}

/// A finding against a guideline (ADR 0036) is a warning, at the rail or part that carries
/// the current. With `guidelines = "error"` the build fails and it is an error instead.
fn guideline_problem(built: &Built, guideline: &netsmith_core::Guideline) -> Problem {
    let message = format!(
        "{}: {} guideline: {}",
        built.label(),
        guideline.rule,
        guideline.message
    );
    Problem {
        severity: Severity::Warning,
        rendered: format!("warning: {message}\n"),
        message,
        at: None,
        stage: Some(ProblemStage::Guideline),
        board: Some(built.label()),
        path: None,
        cause: None,
    }
}

/// What the power model leaves unsettled (issue #187) is a note, at the rail or converter it is
/// about. A rail that can draw more than its supply gives stops the build, so it is an error
/// of the build and not one of these.
fn power_problem(built: &Built, issue: &netsmith_pipeline::PowerIssue) -> Problem {
    let message = format!("{}: {} {}", built.label(), issue.subject, issue.text);
    Problem {
        severity: Severity::Note,
        rendered: format!("note: {message}\n"),
        message,
        at: issue.at.clone(),
        stage: Some(ProblemStage::Power),
        board: Some(built.label()),
        path: Some(issue.subject.clone()),
        // Every note of the power model is about a supply, a load or a converter left unsettled.
        cause: Some(Cause::Supply),
    }
}

/// [`Snapshot::module_uses`] for a board the reset road built: each module instance under the
/// board's root, by the file and line of its definition.
fn reset_module_uses(
    trace: &netsmith_pipeline::ResetTrace,
    label: &str,
    uses: &mut Vec<ModuleUse>,
) {
    use netsmith_elaborate::model::InstKind;
    let board = &trace.resolved.elaborated.board;
    let program = &trace.checked.program;
    let root = &board.inst(trace.root).path.0;
    for inst in &board.insts {
        let under = root.is_empty()
            || inst
                .path
                .0
                .strip_prefix(root.as_str())
                .is_some_and(|p| p.starts_with('.'));
        if inst.kind != InstKind::Module || !under {
            continue;
        }
        let def = program.def(inst.def);
        let at = api_location(trace.locate(def.at));
        let found = uses
            .iter_mut()
            .find(|u| u.file == at.file && u.line == at.line && u.name == def.name);
        match found {
            Some(u) if !u.used_by.iter().any(|b| b == label) => u.used_by.push(label.to_string()),
            Some(_) => {}
            None => uses.push(ModuleUse {
                name: def.name.clone(),
                file: at.file,
                line: at.line,
                used_by: vec![label.to_string()],
            }),
        }
    }
}
