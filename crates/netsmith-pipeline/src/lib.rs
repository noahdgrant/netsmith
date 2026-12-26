//! The pipeline from source text to a built board: check, solve, design and the KiCad schematic
//! (`outcome_with`), and what it hands to the stages after it (`Built`, `Outcome`, `Problem`).

pub mod alternates;
mod bus_roles;
pub mod constraints;
pub mod heights;
mod inputs;
pub mod libraries;
mod part_channels;
pub mod pick_lock;
pub mod pin_budget;
pub mod portable;
pub mod power;
pub mod providers;
pub mod reset;
pub mod solved;

use std::path::{Path, PathBuf};

use netsmith_check::{
    Assignment, Checked, Domain, FieldId, FieldKind, InstId, InstKind, Model, SourceId, Sources,
    check_with,
};
use netsmith_core::{Assembly, Cause, Design, Guideline, PanelSpec, Sourced, timings};
use netsmith_design::{
    Designed, SystemMate, design_board, design_panel, design_system_board, system_mates,
};
use netsmith_kicad::{Mapping, Pinout, emit_schematic, project_file};
use netsmith_lang::{ParseError, Span};
use netsmith_pcb::{Subject, validate_pinout, validate_table};
use netsmith_solve::{Catalogs, PickLock, Solution, solve, solve_system};

pub use inputs::{BuildPolicy, Loader};
pub use libraries::Libraries;
pub use netsmith_catalog::{picks, resolve, supply};
use netsmith_catalog::{stock, values};
pub use netsmith_editor::api::PowerIssue;
pub use providers::{MAX_PROVIDER_TRIALS, ProviderNote};

/// One board, built.
pub struct Built {
    /// The system this board is part of, if it was placed in one.
    pub system: Option<String>,
    /// The board's name: its definition's, or for a board in a system its member name in
    /// the system (`main`).
    pub board: String,
    pub design: Design,
    /// Where each part of the design comes from, in the design's order: its LCSC number,
    /// manufacturer part number and JLCPCB library, and whether the board house places it.
    pub sourcing: Vec<Sourced>,
    /// The parts whose height is their catalog row's `height` cell, because the design states
    /// none (ADR 0094). `design.features.heights` lists them with the heights the design states.
    pub catalog_heights: Vec<heights::CatalogHeight>,
    /// The text of the `.kicad_sch`: the whole schematic of a board with no module, and the
    /// root sheet of one with modules (issue #563).
    pub schematic: String,
    /// The sheet of each module file of the schematic, as `(file name, text)`: the files
    /// beside the root sheet. Empty for a board with no module.
    pub sheets: Vec<(String, String)>,
    /// The text of the `.kicad_pro`.
    pub project: String,
    /// The footprint each part is built with and the hash of its geometry, by the part's path,
    /// for the pick lock (issue #1683). Empty when the build read no footprint library.
    pub footprints: std::collections::BTreeMap<String, netsmith_core::LockedFootprint>,
    /// What was decided, for a person to read.
    pub report: String,
    /// Things worth knowing that did not stop the build: what the solver decided and left
    /// alone, then the notes of the design stage (the last `design_notes` of them).
    pub notes: Vec<String>,
    /// Why each of `notes` is there, in the same order (see [`Cause`]): the editor groups the
    /// notes by it.
    pub note_causes: Vec<Cause>,
    /// For each use of a generic on this board: the provider that stands in its place and the
    /// providers passed over (ADR 0068). Empty for a board that uses no generic.
    pub providers: Vec<ProviderNote>,
    /// How many of the last `notes` come from the design stage and not from the solver.
    pub design_notes: usize,
    /// What the design does against a guideline (ADR 0036): a warning that did not stop
    /// the build. With `guidelines = "error"` or `--strict` the build stops instead and
    /// this is empty.
    pub guidelines: Vec<Guideline>,
    /// What the power model leaves unsettled, as notes that did not stop the build: a rail
    /// nothing supplies, a load whose current the solver did not settle, a converter whose
    /// efficiency it did not settle. A rail that can draw more than its supply gives stops
    /// the build instead ([`Stage::Power`]), so none of these is an error.
    pub power: Vec<PowerIssue>,
    /// The `alternate` parts of the board (issue 1312), each of which passed the board's checks
    /// fitted in the place of its member: the bill of materials lists them as not fitted.
    pub alternates: Vec<alternates::FittedAlternate>,
    /// What the build knew about the source, for a tool that points back into it.
    pub trace: Trace,
    /// What only the old road fills: empty on the language's road.
    pub old: OldBuilt,
}

/// What only the old road fills in a [`Built`], with the old checker's and solver's types: the
/// language's road leaves it empty, and it goes with the old road.
#[derive(Default)]
pub struct OldBuilt {
    /// For each generic part that no catalog row stands for, the board's checks run again
    /// with each nearest alternative in its place (ADR 0047). Nothing is solved when the
    /// board is built: `rechecks.get(catalogs)` makes the solves, for the one who shows the result.
    /// Empty if every generic part has a row.
    pub rechecks: resolve::Rechecks,
    /// What the judgement against the board's environment did, for `fab-notes.txt` (ADR 0099):
    /// `None` for a board with no environment. `fab` judges the generic parts it resolves to a
    /// row after this.
    pub environment: Option<netsmith_design::environment::Tally>,
    /// The solver's pick of each part of this board that it chose a row for, in the order it
    /// picked them. With `Catalogs::with_explain` each has the rows it passed over and why
    /// (`Pick::passed`, issue #744).
    pub picks: Vec<netsmith_solve::Pick>,
}

/// What a board was built from, on the road it was built by ([`reset`]): for a tool that points
/// back into the source.
#[derive(Debug, Clone)]
pub enum Trace {
    /// The old road's solved model.
    Old(Box<OldTrace>),
    /// The reset road's resolve (#1781).
    Reset(ResetTrace),
}

impl Trace {
    /// The old road's trace, `None` for a board the reset road built.
    pub fn old(&self) -> Option<&OldTrace> {
        match self {
            Trace::Old(old) => Some(old),
            Trace::Reset(_) => None,
        }
    }

    /// The reset road's trace, `None` for a board the old road built.
    pub fn reset(&self) -> Option<&ResetTrace> {
        match self {
            Trace::Old(_) => None,
            Trace::Reset(reset) => Some(reset),
        }
    }
}

/// What the old road built a board from: the solved model, the sources its spans point into,
/// and the instance each part of the design was made from.
#[derive(Debug, Clone)]
pub struct OldTrace {
    /// The solved model. For a board of a system it is scoped to the board.
    pub model: Model,
    pub sources: Sources,
    /// The instance of each part of `design`, in the design's order.
    pub origins: Vec<InstId>,
}

impl OldTrace {
    /// The path of the instance a guideline is about ([`Guideline::at`]).
    pub fn path_of(&self, at: usize) -> String {
        self.model.path_of(InstId(at))
    }
}

/// What the reset road built a board from: the check (its program and the sources its places
/// point into), the resolve of the board or system, and the elaborated instance each part of
/// the design was made from.
#[derive(Debug, Clone)]
pub struct ResetTrace {
    pub checked: std::sync::Arc<netsmith_semantics::Checked>,
    /// The board's resolve; for a board of a system, the system's.
    pub resolved: std::sync::Arc<netsmith_resolve::Resolved>,
    /// The board's instance: the root for a board, the member board's for a system.
    pub root: netsmith_elaborate::model::InstId,
    /// The instance of each part of `design`, in the design's order.
    pub origins: Vec<netsmith_elaborate::model::InstId>,
}

impl ResetTrace {
    /// Where `at` is, in lines and columns.
    pub fn locate(&self, at: netsmith_semantics::At) -> Location {
        reset::location(&self.checked.sources, at)
    }

    /// Where the member the `part`th part of the design is (by the design's order) is
    /// declared.
    pub fn declared(&self, part: usize) -> Option<Location> {
        let inst = *self.origins.get(part)?;
        Some(self.locate(self.resolved.elaborated.board.inst(inst).declared))
    }
}

/// A system, solved: its whole model, with each board a member.
#[derive(Debug, Clone)]
pub struct SolvedSystem {
    pub name: String,
    pub model: Model,
    pub sources: Sources,
    /// The members: `(name in the system, board definition, instance)`.
    pub boards: Vec<(String, String, InstId)>,
    /// The mates, with each connector's seat and the mated height they give (ADR 0110), for
    /// the system scene.
    pub mates: Vec<SystemMate>,
}

/// Everything one source file builds.
pub struct Outcome {
    pub boards: Vec<Built>,
    /// The panels (ADR 0040). Each repeats a stand-alone board of `boards`.
    pub panels: Vec<PanelSpec>,
    /// The reset road's lock (`netsmith_resolve::write_lock`), with the designators the design
    /// stage gave: `None` on the old road, whose lock is `old.lock`.
    pub reset_lock: Option<netsmith_resolve::model::SourceLock>,
    /// What only the old road fills: empty on the language's road.
    pub old: OldOutcome,
}

/// What only the old road fills in an [`Outcome`], with the old checker's and solver's types: the
/// language's road leaves it empty, and it goes with the old road.
pub struct OldOutcome {
    /// The old road's solved systems. The language's road's are in each board's
    /// [`Trace::Reset`].
    pub systems: Vec<SolvedSystem>,
    /// The row each part of each board and system was picked as: the pick lock these picks make
    /// (`pick_lock`). Its `file` is empty; the command that writes it names the file.
    pub lock: PickLock,
    /// What says that a row of `lock` was taken for a hand pick, and where the source states
    /// it, by the board or system and the part's path (`pick_lock::hand_picks_of`).
    pub hand_picks: pick_lock::HandPickNotes,
    /// What the check decided about the pin file beside the source (ADR 0101): the pins the
    /// requests got, and for each board what the pin optimizer may move (`pin_swap`).
    pub pins: netsmith_check::PinsOutcome,
}

impl Default for OldOutcome {
    fn default() -> Self {
        OldOutcome {
            systems: Vec::new(),
            lock: PickLock::new(""),
            hand_picks: pick_lock::HandPickNotes::new(),
            pins: Default::default(),
        }
    }
}

/// Where a mistake is: 1-based lines and columns (in characters) of its first and last
/// character, in the file as the diagnostics name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

/// The stage of the pipeline that found a mistake (ADR 0019, "A diagnostic is a value").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The text does not parse.
    Syntax,
    /// The checker: names, types, connections, pin tables; a board file with nothing to build.
    Check,
    /// The solver.
    Solve,
    /// The design stage: making the parts and nets of a solved board (the `Design`), and the
    /// checks of the schematic and footprints against it.
    Design,
    /// A guideline that the project makes an error (ADR 0036).
    Guideline,
    /// The power model: a rail that can draw more than its supply can give (issue #187).
    Power,
}

/// One mistake that stops a build: the message, where it is if it is in the source, and
/// the text the command line prints for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    pub at: Option<Location>,
    pub rendered: String,
    /// The stage that found it.
    pub stage: Stage,
    /// The board it is about, as [`Built::label`] has it, if it is about one.
    pub board: Option<String>,
    /// The instance it is about, from the board, if it is about one.
    pub path: Option<String>,
    /// For the first problem of a board whose solve failed, when the catalogs explain
    /// (`Catalogs::with_explain`): what the solve left each member with and why each row was
    /// taken or passed over, as the solved file writes a board that failed
    /// ([`solved::failed_value`], issue 1008).
    pub solved: Option<serde_json::Value>,
}

impl Problem {
    /// A mistake of a board or system as a whole, with no line of its own.
    fn general(stage: Stage, message: String, rendered: String) -> Self {
        Self {
            message,
            at: None,
            rendered,
            stage,
            board: None,
            path: None,
            solved: None,
        }
    }

    fn of(stage: Stage, d: &netsmith_check::Diagnostic, sources: &Sources) -> Self {
        Self {
            message: d.message.clone(),
            at: Some(locate(sources, d.source, d.span)),
            rendered: d.render(sources),
            stage,
            board: None,
            path: None,
            solved: None,
        }
    }

    /// Say which board it is about.
    fn on_board(mut self, label: &str) -> Self {
        self.board = Some(label.to_string());
        self
    }
}

/// Whether `span` of `source` is inside the definition that made `inst`.
fn inside_definition(model: &Model, inst: InstId, source: SourceId, span: Span) -> bool {
    let inst = model.instance(inst);
    inst.source == source && inst.span.start <= span.start && span.end <= inst.span.end
}

/// The board a checker mistake is about, when it is written inside the definition of one
/// (not in a module or a system, which several boards share), as the summary names it. A board
/// that a system places is named as the system's member.
fn board_of_diagnostic(checked: &Checked, d: &netsmith_check::Diagnostic) -> Option<String> {
    let board = checked
        .boards
        .iter()
        .find(|b| inside_definition(&b.model, b.model.root, d.source, d.span))?;
    if checked.standalone_boards().any(|b| b.name == board.name) {
        Some(board.name.clone())
    } else {
        let mut placed = checked.systems.iter().flat_map(|s| {
            s.boards
                .iter()
                .filter(|m| m.type_name == board.name)
                .map(move |m| format!("{}/{}", s.name, m.name))
        });
        let first = placed.next()?;
        // A board a system places twice is two boards: the mistake is in both, in neither.
        placed.next().is_none().then_some(first)
    }
}

/// Where `span` of source `source` is, in lines and columns.
pub fn locate(sources: &Sources, source: SourceId, span: Span) -> Location {
    let source = sources.get(source);
    let position =
        |offset: usize| ParseError::new(Span::new(offset, offset), "").line_col(&source.text);
    let (line, column) = position(span.start);
    let (end_line, end_column) = position(span.end.max(span.start));
    Location {
        file: source.name.clone(),
        line,
        column,
        end_line,
        end_column,
    }
}

/// The problems of a checked file, one for each diagnostic.
pub fn problems_of(checked: &Checked) -> Vec<Problem> {
    checked
        .diagnostics
        .iter()
        .map(|d| {
            let stage = if checked.syntax.contains(d) {
                Stage::Syntax
            } else {
                Stage::Check
            };
            let mut problem = Problem::of(stage, d, &checked.sources);
            if stage == Stage::Check {
                problem.board = board_of_diagnostic(checked, d);
            }
            problem
        })
        .collect()
}

/// What the command line prints for a list of problems.
pub fn render_problems(problems: &[Problem]) -> String {
    problems.iter().map(|p| p.rendered.as_str()).collect()
}

impl Built {
    /// `LedExample`, or `Demo/main` for the board `main` of the system `Demo`.
    pub fn label(&self) -> String {
        match &self.system {
            Some(system) => format!("{system}/{}", self.board),
            None => self.board.clone(),
        }
    }

    /// The guideline findings as the command line prints them, one line each.
    pub fn guideline_warnings(&self) -> Vec<String> {
        self.guideline_warnings_except(&[])
    }

    /// [`Self::guideline_warnings`] without the environment findings about `replaced` parts,
    /// which `fab` says again with the rows it found for them (`fab_environment`).
    pub fn guideline_warnings_except(&self, replaced: &[InstId]) -> Vec<String> {
        let label = self.label();
        self.guidelines
            .iter()
            .filter(|g| {
                !(g.rule == "environment" && g.at.is_some_and(|at| replaced.contains(&InstId(at))))
            })
            .map(|g| format!("{label}: {} guideline: {}", g.rule, g.message))
            .collect()
    }

    /// The notes of the power model as the command line prints them, one line each.
    pub fn power_notes(&self) -> Vec<String> {
        let label = self.label();
        self.power
            .iter()
            .map(|i| format!("{label}: {} {}", i.subject, i.text))
            .collect()
    }

    /// Where this board's files go under `out`: a directory of its own, inside the system's
    /// directory for a board of a system.
    pub fn dir(&self, out: &Path) -> PathBuf {
        match &self.system {
            Some(system) => out.join(system).join(&self.board),
            None => out.join(&self.board),
        }
    }

    /// Write the KiCad schematic (the root sheet and the sheet of each module file) and the
    /// project file into this board's directory under `out`, and return the directory.
    ///
    /// A `.kicad_sch` in the directory that this does not write and that netsmith wrote
    /// before (its header's `generator` is `netsmith`, [`netsmith_kicad::is_netsmith_sheet`])
    /// is removed: the sheet of a module that was renamed or removed. Any other file stays,
    /// also a sheet a person saved in KiCad.
    pub fn write(&self, out: &Path) -> std::io::Result<PathBuf> {
        let dir = self.dir(out);
        std::fs::create_dir_all(&dir)?;
        let name = &self.design.name;
        let root = format!("{name}.kicad_sch");
        std::fs::write(dir.join(&root), &self.schematic)?;
        for (file, text) in &self.sheets {
            std::fs::write(dir.join(file), text)?;
        }
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let file = entry.file_name();
            let Some(file) = file.to_str() else { continue };
            let written = file == root || self.sheets.iter().any(|(f, _)| f == file);
            if written
                || !file.ends_with(".kicad_sch")
                || !entry.file_type().is_ok_and(|t| t.is_file())
            {
                continue;
            }
            // A file that is not text, or cannot be read, is not netsmith's.
            if std::fs::read_to_string(entry.path())
                .is_ok_and(|text| netsmith_kicad::is_netsmith_sheet(&text))
            {
                std::fs::remove_file(entry.path())?;
            }
        }
        std::fs::write(dir.join(format!("{name}.kicad_pro")), &self.project)?;
        Ok(dir)
    }
}

/// Check, resolve, realize and export every board in one source file, and every board of every
/// system in it, reading the installed KiCad libraries. A board that a system places is
/// built as that system's, not again alone. On failure the error is every problem,
/// rendered with its source line.
pub fn build(name: &str, text: &str, policy: &BuildPolicy) -> Result<Vec<Built>, String> {
    build_with(name, text, &Loader::new(), policy, &Libraries::standard())
}

/// [`build`], with the project's modules and the files beside them as `loader` holds them, and
/// with the KiCad libraries given.
pub fn build_with(
    name: &str,
    text: &str,
    loader: &Loader,
    policy: &BuildPolicy,
    libraries: &Libraries,
) -> Result<Vec<Built>, String> {
    outcome_with(name, text, loader, policy, Some(libraries))
        .map(|o| o.boards)
        .map_err(|problems| render_problems(&problems))
}

/// [`build_with`], keeping each problem as a value and the solved systems as well as the
/// boards: what an editor needs to show the source and the design side by side.
///
/// With `libraries` of `None` no KiCad library is read: each board's `design`, `sourcing`,
/// `notes` and `trace` are complete, and its `schematic`, `project` and `report` are empty.
/// That is what the editor and `compare` need, and they work on a machine with no KiCad.
pub fn outcome_with(
    name: &str,
    text: &str,
    loader: &Loader,
    policy: &BuildPolicy,
    libraries: Option<&Libraries>,
) -> Result<Outcome, Vec<Problem>> {
    outcome_observed(name, text, loader, policy, libraries, &|_| {})
}

/// What [`outcome_observed`] is about to do, for a caller that shows how far it has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step<'a> {
    /// `Solve` or `Design`.
    pub stage: Stage,
    /// The board or system it is about to work on (a board of a system is designed under the
    /// system's name).
    pub board: &'a str,
    /// How many of the file's boards and systems are finished, and how many there are.
    pub done: usize,
    pub total: usize,
}

/// Which language a build reads its source as (#1781): the road it takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Language {
    /// The old language, through the old checker and solver ([`legacy`]).
    Old,
    /// The reset language (`docs/spec`), through [`reset`], with its settings.
    Reset(Box<reset::Settings>),
}

impl Default for Language {
    /// The road of a call that names none: the language of the spec, with the default
    /// settings.
    fn default() -> Language {
        Language::Reset(Box::default())
    }
}

/// [`outcome_with`], telling `observe` before it solves and before it designs each board and
/// system of the file, with the default [`reset::Settings`].
pub fn outcome_observed(
    name: &str,
    text: &str,
    loader: &Loader,
    policy: &BuildPolicy,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    outcome_in(
        &reset::Settings::default(),
        name,
        text,
        loader,
        policy,
        libraries,
        observe,
    )
}

/// [`outcome_observed`] with the road's `settings`: two calls of one process may build with
/// different settings.
pub fn outcome_in(
    settings: &reset::Settings,
    name: &str,
    text: &str,
    loader: &Loader,
    policy: &BuildPolicy,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    reset::outcome_at(name, text, loader, policy, settings, libraries, observe)
}

/// The old road, which only the old road's own tests and the old road's branches take until it
/// is deleted: its [`outcome_with`](legacy::outcome_with) and
/// [`outcome_observed`](legacy::outcome_observed) build with the old checker and solver and the
/// old std (`std-old/`), from the old checker's `Loader` and the old solver's `Catalogs`.
pub mod legacy {
    use netsmith_check::Loader;
    use netsmith_solve::Catalogs;

    use super::{Built, Libraries, Outcome, Problem, Step, outcome_old, render_problems};

    /// [`crate::build`] on the old road.
    pub fn build(name: &str, text: &str, catalogs: &Catalogs) -> Result<Vec<Built>, String> {
        build_with(name, text, &Loader::std(), catalogs, &Libraries::standard())
    }

    /// [`crate::build_with`] on the old road.
    pub fn build_with(
        name: &str,
        text: &str,
        loader: &Loader,
        catalogs: &Catalogs,
        libraries: &Libraries,
    ) -> Result<Vec<Built>, String> {
        outcome_with(name, text, loader, catalogs, Some(libraries))
            .map(|o| o.boards)
            .map_err(|problems| render_problems(&problems))
    }

    /// [`crate::outcome_with`] on the old road.
    pub fn outcome_with(
        name: &str,
        text: &str,
        loader: &Loader,
        catalogs: &Catalogs,
        libraries: Option<&Libraries>,
    ) -> Result<Outcome, Vec<Problem>> {
        outcome_observed(name, text, loader, catalogs, libraries, &|_| {})
    }

    /// [`crate::outcome_observed`] on the old road.
    pub fn outcome_observed(
        name: &str,
        text: &str,
        loader: &Loader,
        catalogs: &Catalogs,
        libraries: Option<&Libraries>,
        observe: &dyn Fn(Step<'_>),
    ) -> Result<Outcome, Vec<Problem>> {
        outcome_old(name, text, loader, catalogs, libraries, observe)
    }
}

/// On the old road, give every part that the design states no height for the height of its
/// catalog row, if the row has one, and return which parts got one. A part whose height the design states is
/// left as the design says, whatever its row says.
fn heights_from_catalog_rows(
    design: &mut Design,
    sourcing: &[Sourced],
    catalogs: &Catalogs,
) -> Vec<heights::CatalogHeight> {
    let (resolved, _) = resolve::resolve_generics(sourcing, catalogs);
    let mut found = Vec::new();
    for (part, s) in design.parts.iter().zip(&resolved) {
        let Some(height) = s.catalog_height else {
            continue;
        };
        if design.features.heights.iter().any(|h| h.path == part.path) {
            continue;
        }
        found.push(heights::CatalogHeight {
            refdes: part.refdes.clone(),
            path: part.path.clone(),
            height,
            lcsc: s.sku.clone(),
            mpn: s.mpn.clone(),
        });
    }
    for h in &found {
        design.features.heights.push(netsmith_core::PartHeight {
            path: h.path.clone(),
            height: h.height,
        });
    }
    design.features.heights.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// The old road's body ([`legacy::outcome_observed`]).
fn outcome_old(
    name: &str,
    text: &str,
    loader: &netsmith_check::Loader,
    catalogs: &Catalogs,
    libraries: Option<&Libraries>,
    observe: &dyn Fn(Step<'_>),
) -> Result<Outcome, Vec<Problem>> {
    // A use whose provider the pick lock names is made with that provider (ADR 0113).
    let held = pick_lock::held_providers(catalogs.pick_lock());
    let checked = timings::stage("check", name, || check_with(name, text, loader, &held));
    let gone = locked_providers_gone(&checked, &held);
    if !gone.is_empty() {
        return Err(gone);
    }
    // A check that stopped only on contradictions inside uses with several providers is
    // tried with the other providers (ADR 0113); any other mistake stops here.
    if !checked.is_ok() && !only_provider_conflicts(&checked) {
        return Err(problems_of(&checked));
    }
    if checked.boards.is_empty() && checked.systems.is_empty() && checked.panels.is_empty() {
        let message = format!("{name} has no `board` to build");
        return Err(vec![Problem::general(
            Stage::Check,
            message.clone(),
            format!("{message}\n"),
        )]);
    }
    // A part that names its own channel must be a part of a board (`[supply.parts]`).
    let named = part_channels::problems(&checked, catalogs);
    if !named.is_empty() {
        return Err(named);
    }

    let mut built = Vec::new();
    let mut solved = Vec::new();
    let mut lock = PickLock::new("");
    let mut hand_picks = pick_lock::HandPickNotes::new();
    let total = checked.standalone_boards().count() + checked.systems.len();
    for (done, board) in checked.standalone_boards().enumerate() {
        let step = |stage| Step {
            stage,
            board: &board.name,
            done,
            total,
        };
        observe(step(Stage::Solve));
        let conflicts = &board.model.provider_conflicts;
        let first = conflicts
            .is_empty()
            .then(|| timings::stage("solve", &board.name, || solve(board, catalogs)));
        // A failure with a use that has several providers is tried with the others, and so is
        // a bound on such a use that could not be judged (ADR 0068), and a contradiction
        // inside such a use (ADR 0113).
        let mut picked = None;
        let opened = match &first {
            Some(first) => (!first.diagnostics.is_empty()
                || !providers::unjudged(first).is_empty())
            .then_some(providers::First::Solved(first)),
            None => Some(providers::First::Conflicts(conflicts)),
        };
        if let Some(opened) = opened {
            match timings::stage("providers", &board.name, || {
                providers::search(
                    providers::Source {
                        name,
                        text,
                        loader,
                        catalogs,
                    },
                    &board.name,
                    providers::Root::Board,
                    &checked,
                    opened,
                )
            }) {
                providers::Outcome::Unchanged => match &first {
                    None => return Err(held_conflicts(&checked, &held, &board.name)),
                    Some(first) if !first.diagnostics.is_empty() => {
                        return Err(with_solved(
                            diagnostic_problems(&first.diagnostics, &checked.sources, &|_| {
                                board.name.clone()
                            }),
                            catalogs,
                            &board.name,
                            Some(first),
                            &checked.sources,
                        ));
                    }
                    Some(_) => {}
                },
                providers::Outcome::Failed(problems) => {
                    return Err(with_solved(
                        problems,
                        catalogs,
                        &board.name,
                        first.as_ref(),
                        &checked.sources,
                    ));
                }
                providers::Outcome::Found(found) => picked = Some(*found),
            }
        }
        let (solution, passed) = match (picked.as_ref(), &first) {
            (Some(p), _) => (&p.solution, p.passed_over.clone()),
            (None, Some(first)) => (first, Default::default()),
            (None, None) => return Err(problems_of(&checked)),
        };
        let board = picked
            .as_ref()
            .and_then(|p| p.checked.board(&board.name))
            .unwrap_or(board);
        let sources = picked
            .as_ref()
            .map_or(&checked.sources, |p| &p.checked.sources);
        lock.set(&board.name, pick_lock::rows_of(solution));
        hand_picks.extend(pick_lock::hand_picks_of(&board.name, solution, sources));
        lock.set_providers(&board.name, pick_lock::providers_of(&solution.model));
        observe(step(Stage::Design));
        let mut designed = timings::stage("design", &board.name, || design_board(board, solution))
            .map_err(|errors| design_problems(Some(&board.name), &board.name, &errors))?;
        lock.designators.set(
            &board.name,
            pick_lock::designators_of(&designed.design, None),
        );
        designed
            .guidelines
            .extend(open_circle_findings(solution, sources, None));
        designed
            .guidelines
            .extend(values::unconstrained_pick_findings(solution, sources, None));
        designed
            .guidelines
            .extend(values::unstated_value_findings(solution, sources, None));
        designed
            .guidelines
            .extend(bus_roles::findings(solution, None));
        if catalogs.strict_guidelines() {
            refuse_guidelines(&board.name, &designed.guidelines, &solution.model, sources)?;
        }
        let power_issues = timings::stage("power", &board.name, || {
            power::board_tree(&solution.model, sources).issues
        });
        refuse_power(&board.name, &power_issues, |_| true)?;
        // The board again with each alternate fitted (issue 1312).
        let rechecked = if board.model.alternates.is_empty() {
            alternates::Rechecked::default()
        } else {
            let assignment = Assignment::from([(
                board.name.clone(),
                pick_lock::providers_of(&solution.model)
                    .into_iter()
                    .map(|p| (p.path, p.provider))
                    .collect(),
            )]);
            timings::stage("alternates", &board.name, || {
                alternates::check_each(
                    &alternates::Source {
                        name,
                        text,
                        loader,
                        assignment: &assignment,
                    },
                    alternates::Unit::Board(board),
                    sources,
                    &alternates::Primary {
                        design: &designed.design,
                        guidelines: &designed.guidelines,
                        model: &solution.model,
                    },
                    catalogs,
                )
            })?
        };
        designed.guidelines.extend(rechecked.guidelines);
        let provided = providers::notes_for(&solution.model, None, &passed);
        let mut notes = provider_lines(&provided);
        notes.extend(self::notes(solution, None));
        notes.extend(
            stock::notes(&designed, catalogs)
                .into_iter()
                .map(|n| (n, Cause::Pick)),
        );
        notes.extend(
            catalogs
                .offer_notes()
                .into_iter()
                .map(|n| (n, Cause::Other)),
        );
        let mut one = timings::stage("export", &board.name, || {
            export_old(
                None,
                &board.name,
                designed,
                notes,
                old_trace(solution.model.clone(), sources),
                sources,
                libraries.map(|l| (l, &l.mapping)),
            )
        })?;
        one.providers = provided;
        one.alternates = rechecked.fitted;
        one.power = power_issues;
        one.old.picks = solution.picks.clone();
        one.old.rechecks = resolve::Rechecks::plan(solution, &one.design.parts, catalogs, || {
            let board = board.clone();
            Box::new(move |pinned: &Catalogs| quietly(|| solve(&board, pinned)))
        });
        unresolved_generics(&mut one, &board.name, catalogs, sources)?;
        one.catalog_heights = heights_from_catalog_rows(&mut one.design, &one.sourcing, catalogs);
        lock.footprints.set(&board.name, one.footprints.clone());
        built.push(one);
    }
    let standalone = total - checked.systems.len();
    for (n, system) in checked.systems.iter().enumerate() {
        let step = |stage| Step {
            stage,
            board: &system.name,
            done: standalone + n,
            total,
        };
        if system.boards.is_empty() {
            let message = format!("system {} has no boards", system.name);
            return Err(vec![Problem::general(
                Stage::Check,
                message.clone(),
                format!("error: {message}\n"),
            )]);
        }
        observe(step(Stage::Solve));
        let conflicts = &system.model.provider_conflicts;
        let first = conflicts
            .is_empty()
            .then(|| timings::stage("solve", &system.name, || solve_system(system, catalogs)));
        let mut picked = None;
        let opened = match &first {
            Some(first) => (!first.diagnostics.is_empty()
                || !providers::unjudged(first).is_empty())
            .then_some(providers::First::Solved(first)),
            None => Some(providers::First::Conflicts(conflicts)),
        };
        if let Some(opened) = opened {
            match timings::stage("providers", &system.name, || {
                providers::search(
                    providers::Source {
                        name,
                        text,
                        loader,
                        catalogs,
                    },
                    &system.name,
                    providers::Root::System,
                    &checked,
                    opened,
                )
            }) {
                providers::Outcome::Unchanged if first.is_none() => {
                    return Err(held_conflicts(&checked, &held, &system.name));
                }
                providers::Outcome::Unchanged
                    if first.as_ref().is_some_and(|f| !f.diagnostics.is_empty()) =>
                {
                    let first = first.as_ref().expect("the guard says it is there");
                    // A message written inside the definition of a member's board is about that
                    // board; any other is about the system.
                    let problems =
                        diagnostic_problems(&first.diagnostics, &checked.sources, &|d| {
                            let member = system.boards.iter().find(|m| {
                                inside_definition(&first.model, m.inst, d.source, d.span)
                            });
                            match member {
                                Some(m) => format!("{}/{}", system.name, m.name),
                                None => system.name.clone(),
                            }
                        });
                    return Err(with_solved(
                        problems,
                        catalogs,
                        &system.name,
                        Some(first),
                        &checked.sources,
                    ));
                }
                providers::Outcome::Unchanged => {}
                providers::Outcome::Failed(problems) => {
                    return Err(with_solved(
                        problems,
                        catalogs,
                        &system.name,
                        first.as_ref(),
                        &checked.sources,
                    ));
                }
                providers::Outcome::Found(found) => picked = Some(*found),
            }
        }
        let (solution, passed) = match (picked.as_ref(), &first) {
            (Some(p), _) => (&p.solution, p.passed_over.clone()),
            (None, Some(first)) => (first, Default::default()),
            (None, None) => return Err(problems_of(&checked)),
        };
        let system = picked
            .as_ref()
            .and_then(|p| p.checked.system(&system.name))
            .unwrap_or(system);
        let sources = picked
            .as_ref()
            .map_or(&checked.sources, |p| &p.checked.sources);
        lock.set(&system.name, pick_lock::rows_of(solution));
        hand_picks.extend(pick_lock::hand_picks_of(&system.name, solution, sources));
        lock.set_providers(&system.name, pick_lock::providers_of(&solution.model));
        observe(step(Stage::Design));
        // The seats of the mates and the mated heights they give (ADR 0110), for the system
        // scene; a seat below its board is refused before any board is made.
        let mates = system_mates(system, solution)
            .map_err(|errors| design_problems(None, &system.name, &errors))?;
        // The issues of the whole system: a rail that a port of another board supplies has a
        // source here, which the board alone does not show.
        let power_issues = timings::stage("power", &system.name, || {
            power::system_tree(
                &solution.model,
                sources,
                &system
                    .boards
                    .iter()
                    .map(|m| (m.inst, Some(m.name.clone())))
                    .collect::<Vec<_>>(),
            )
            .issues
        });
        let mut designators = std::collections::BTreeMap::new();
        let mut footprints = std::collections::BTreeMap::new();
        for member in &system.boards {
            let label = format!("{}/{}", system.name, member.name);
            let mut designed = timings::stage("design", &label, || {
                design_system_board(system, member, solution)
            })
            .map_err(|errors| design_problems(Some(&label), &label, &errors))?;
            designators.extend(pick_lock::designators_of(
                &designed.design,
                Some(&member.name),
            ));
            designed
                .guidelines
                .extend(open_circle_findings(solution, sources, Some(member.inst)));
            designed
                .guidelines
                .extend(values::unconstrained_pick_findings(
                    solution,
                    sources,
                    Some(member.inst),
                ));
            designed.guidelines.extend(values::unstated_value_findings(
                solution,
                sources,
                Some(member.inst),
            ));
            designed
                .guidelines
                .extend(bus_roles::findings(solution, Some(member.inst)));
            let scoped = solution.model.scoped_to(member.inst);
            if catalogs.strict_guidelines() {
                refuse_guidelines(&label, &designed.guidelines, &scoped, sources)?;
            }
            let mine = |issue: &PowerIssue| issue.board.as_deref() == Some(member.name.as_str());
            refuse_power(&label, &power_issues, mine)?;
            // The board again with each alternate fitted, as the system uses it (issue 1414).
            let prefix = format!("{}.", member.name);
            let rechecked = if !system
                .model
                .alternates
                .iter()
                .any(|a| a.path.starts_with(&prefix))
            {
                alternates::Rechecked::default()
            } else {
                let assignment = Assignment::from([(
                    system.name.clone(),
                    pick_lock::providers_of(&solution.model)
                        .into_iter()
                        .map(|p| (p.path, p.provider))
                        .collect(),
                )]);
                timings::stage("alternates", &label, || {
                    alternates::check_each(
                        &alternates::Source {
                            name,
                            text,
                            loader,
                            assignment: &assignment,
                        },
                        alternates::Unit::Member { system, member },
                        sources,
                        &alternates::Primary {
                            design: &designed.design,
                            guidelines: &designed.guidelines,
                            model: &solution.model,
                        },
                        catalogs,
                    )
                })?
            };
            designed.guidelines.extend(rechecked.guidelines);
            let provided = providers::notes_for(&solution.model, Some(member.inst), &passed);
            let mut notes = provider_lines(&provided);
            notes.extend(self::notes(solution, Some(member.inst)));
            notes.extend(
                stock::notes(&designed, catalogs)
                    .into_iter()
                    .map(|n| (n, Cause::Pick)),
            );
            notes.extend(
                catalogs
                    .offer_notes()
                    .into_iter()
                    .map(|n| (n, Cause::Other)),
            );
            let mut one = timings::stage("export", &label, || {
                export_old(
                    Some(&system.name),
                    &member.name,
                    designed,
                    notes,
                    old_trace(scoped.clone(), sources),
                    sources,
                    libraries.map(|l| (l, &l.mapping)),
                )
            })?;
            one.providers = provided;
            one.alternates = rechecked.fitted;
            one.power = power_issues.iter().filter(|i| mine(i)).cloned().collect();
            one.old.picks = solution
                .picks
                .iter()
                .filter(|p| solution.model.is_inside(p.part, member.inst))
                .cloned()
                .collect();
            one.old.rechecks =
                resolve::Rechecks::plan(solution, &one.design.parts, catalogs, || {
                    let system = system.clone();
                    Box::new(move |pinned: &Catalogs| quietly(|| solve_system(&system, pinned)))
                });
            unresolved_generics(&mut one, &label, catalogs, sources)?;
            one.catalog_heights =
                heights_from_catalog_rows(&mut one.design, &one.sourcing, catalogs);
            footprints.extend(
                one.footprints
                    .iter()
                    .map(|(path, f)| (format!("{}.{path}", member.name), f.clone())),
            );
            built.push(one);
        }
        lock.designators.set(&system.name, designators);
        lock.footprints.set(&system.name, footprints);
        solved.push(SolvedSystem {
            mates,
            name: system.name.clone(),
            model: solution.model.clone(),
            sources: sources.clone(),
            boards: system
                .boards
                .iter()
                .map(|m| (m.name.clone(), m.type_name.clone(), m.inst))
                .collect(),
        });
    }
    let mut panels = Vec::new();
    for panel in &checked.panels {
        let spec = design_panel(panel)
            .map_err(|errors| design_problems(None, &format!("panel {}", panel.name), &errors))?;
        if !built
            .iter()
            .any(|b| b.system.is_none() && b.board == spec.cell)
        {
            let standalone: Vec<&str> = built
                .iter()
                .filter(|b| b.system.is_none())
                .map(|b| b.board.as_str())
                .collect();
            let message = format!(
                "panel {}: `{}` is not a stand-alone board of this file, and a panel repeats one (the stand-alone boards here: {}); a board that a system places is made as the system's, and a board is defined in the file of its panel",
                spec.name,
                spec.cell,
                if standalone.is_empty() {
                    "none".to_string()
                } else {
                    standalone.join(", ")
                }
            );
            return Err(vec![Problem::general(
                Stage::Check,
                message.clone(),
                format!("error: {message}\n"),
            )]);
        }
        panels.push(spec);
    }
    Ok(Outcome {
        boards: built,
        panels,
        old: OldOutcome {
            systems: solved,
            lock,
            hand_picks,
            pins: checked.pins.clone(),
        },
        reset_lock: None,
    })
}

/// Runs a solve that is a check of an alternative part, not the board's own: it counts nothing
/// of what it chooses, so that the count of the board's solve is not told again from zero
/// (`Rechecks::get` says how many alternatives it has solved).
fn quietly<T>(work: impl FnOnce() -> T) -> T {
    netsmith_core::job::reporting(std::rc::Rc::new(|_| {}), work)
}

/// The guideline of each assembled generic part that no catalog row can be ordered for (issue
/// #182), which is `fab`'s refusal said when the board is built: a warning, or with
/// guidelines made errors a problem for each, at the part. It is made after the board is
/// exported, because what is assembled by hand is known only then.
fn unresolved_generics(
    one: &mut Built,
    label: &str,
    catalogs: &Catalogs,
    sources: &Sources,
) -> Result<(), Vec<Problem>> {
    let Some(trace) = one.trace.old() else {
        return Ok(());
    };
    let findings = resolve::unresolved_findings(&one.sourcing, &trace.origins, catalogs, &|inst| {
        trace.model.path_of(inst)
    });
    if catalogs.strict_guidelines() {
        refuse_guidelines(label, &findings, &trace.model, sources)
    } else {
        one.guidelines.extend(findings);
        Ok(())
    }
}

/// With guidelines made errors (ADR 0036), a finding stops the build: one problem for each,
/// at the rail or part that carries the current.
fn refuse_guidelines(
    label: &str,
    findings: &[Guideline],
    model: &Model,
    sources: &Sources,
) -> Result<(), Vec<Problem>> {
    if findings.is_empty() {
        return Ok(());
    }
    Err(findings
        .iter()
        .map(|g| {
            let message = format!("{label}: {} guideline: {}", g.rule, g.message);
            let mut problem = match g.at.map(InstId) {
                Some(inst) => {
                    let (source, span) = model.instance(inst).at();
                    let mut problem = Problem::of(
                        Stage::Guideline,
                        &netsmith_check::Diagnostic {
                            source,
                            span,
                            message,
                        },
                        sources,
                    );
                    problem.path = Some(model.path_of(inst)).filter(|p| !p.is_empty());
                    problem
                }
                None => Problem::general(
                    Stage::Guideline,
                    message.clone(),
                    format!("error: {message}\n"),
                ),
            };
            problem.board = Some(label.to_string());
            problem
        })
        .collect())
}

/// A rail that can draw more than its supply can give stops the build, as a supply that the
/// solver can prove overdrawn does: one problem for each, at the supply (issue #187). `mine`
/// picks the issues that are about this board. The notes of the power model do not stop it.
fn refuse_power(
    label: &str,
    issues: &[PowerIssue],
    mine: impl Fn(&PowerIssue) -> bool,
) -> Result<(), Vec<Problem>> {
    use netsmith_editor::api::Severity;
    let problems: Vec<Problem> = issues
        .iter()
        .filter(|i| i.severity == Severity::Error && mine(i))
        .map(|i| {
            let message = format!("{label}: {} {}", i.subject, i.text);
            let at = i.at.as_ref().map(|l| Location {
                file: l.file.clone(),
                line: l.line as usize,
                column: l.column as usize,
                end_line: l.end_line as usize,
                end_column: l.end_column as usize,
            });
            let place = at.as_ref().map_or(String::new(), |l| {
                let pad = " ".repeat(l.line.to_string().len());
                format!("{pad} --> {}:{}:{}\n", l.file, l.line, l.column)
            });
            Problem {
                rendered: format!("error: {message}\n{place}"),
                message,
                at,
                stage: Stage::Power,
                board: Some(label.to_string()),
                path: Some(i.subject.clone()),
                solved: None,
            }
        })
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Puts what a failed solve left (`solved::failed_value`) on the first of `problems`, when the
/// catalogs explain (`Catalogs::with_explain`) and there is a solve to show.
fn with_solved(
    mut problems: Vec<Problem>,
    catalogs: &Catalogs,
    label: &str,
    solution: Option<&Solution>,
    sources: &Sources,
) -> Vec<Problem> {
    if catalogs.explain()
        && let Some(solution) = solution
        && let Some(first) = problems.first_mut()
    {
        first.solved = Some(solved::failed_value(label, solution, sources));
    }
    problems
}

/// The solver's mistakes. `board_of` says which board a mistake is about.
fn diagnostic_problems(
    diagnostics: &[netsmith_check::Diagnostic],
    sources: &Sources,
    board_of: &dyn Fn(&netsmith_check::Diagnostic) -> String,
) -> Vec<Problem> {
    diagnostics
        .iter()
        .map(|d| {
            let mut problem = Problem::of(Stage::Solve, d, sources);
            problem.board = Some(board_of(d));
            problem
        })
        .collect()
}

/// Mistakes of the design stage for `subject`: a board (`board` names it), or a panel.
fn design_problems(board: Option<&str>, subject: &str, errors: &[String]) -> Vec<Problem> {
    errors
        .iter()
        .map(|e| {
            let mut problem = Problem::general(
                Stage::Design,
                format!("{subject}: {e}"),
                format!("error: {subject}: {e}\n"),
            );
            problem.board = board.map(str::to_string);
            problem
        })
        .collect()
}

/// What was not decided: parts not chosen and relations not evaluated. For one board of a
/// system, only those inside it.
fn notes(solution: &Solution, board: Option<InstId>) -> Vec<Noted> {
    let whole = &solution.model;
    // Paths are shown from the board, as they are when it is built alone.
    let model = &board.map_or_else(|| whole.clone(), |b| whole.scoped_to(b));
    let inside = |inst: InstId| board.is_none_or(|b| whole.is_inside(inst, b));
    solution
        .unresolved
        .iter()
        .filter(|u| inside(u.part))
        .map(|u| {
            (
                format!("{}: not chosen: {}", model.path_of(u.part), u.reason),
                Cause::Other,
            )
        })
        .chain(whole.balances().iter().filter_map(|b| {
            // An incomplete balance (ADR 0027) is worth a line only where it kept the
            // current of a part from being set.
            let unset: Vec<String> = b
                .draws
                .iter()
                .filter(|d| {
                    let owner = whole.field(d.field).owner;
                    whole.instance(owner).kind == InstKind::Part
                        && !matches!(whole.field(d.field).domain, Domain::Quantity(_))
                })
                .map(|d| format!("`{}`", model.path_of_field(d.field)))
                .collect();
            if b.is_complete() || b.returns || unset.is_empty() || !inside(b.scope) {
                return None;
            }
            let pins: Vec<String> = b
                .unmodelled
                .iter()
                .map(|&p| format!("`{}`", model.path_of(p)))
                .collect();
            let scope = match model.path_of(b.scope) {
                path if path.is_empty() => String::new(),
                path => format!(" in `{path}`"),
            };
            Some((
                format!(
                    "the balance on net `{}`{scope} is incomplete: {} {} not modelled, so {} {} not set from it",
                    b.net,
                    pins.join(", "),
                    if pins.len() == 1 { "is" } else { "are" },
                    unset.join(", "),
                    if unset.len() == 1 { "is" } else { "are" },
                ),
                Cause::PartModel,
            ))
        }))
        // A net whose currents are two or more unknown ones stays unsolved: the solver works a
        // current out from a net only when one is unknown (issue #796).
        .chain(whole.balances().iter().filter_map(|b| {
            let unknown: Vec<String> = b
                .draws
                .iter()
                .filter(|d| !matches!(whole.field(d.field).domain, Domain::Quantity(_)))
                .map(|d| format!("`{}`", model.path_of_field(d.field)))
                .collect();
            // A module's own rail and the rail of the part inside it that it is joined to are
            // one current (ADR 0077): a balance of just the two says nothing more than the
            // balance of the net outside.
            let alias_pair = whole.instance(b.scope).kind == InstKind::Module
                && b.draws.len() == 2
                && b.draws.iter().all(|d| {
                    whole.instance(whole.field(d.field).owner).kind != InstKind::Part
                });
            if b.returns || unknown.len() < 2 || alias_pair || !inside(b.scope) {
                return None;
            }
            let scope = match model.path_of(b.scope) {
                path if path.is_empty() => String::new(),
                path => format!(" in `{path}`"),
            };
            Some((
                format!(
                    "net `{}`{scope} has {} unknown currents, {}, so none is worked out from the net: state all but one of them",
                    b.net,
                    unknown.len(),
                    unknown.join(", "),
                ),
                Cause::NotStated,
            ))
        }))
        .chain(
            solution
                .not_evaluated
                .iter()
                .filter(|n| inside(n.at))
                .map(|n| (n.message.clone(), n.cause)),
        )
        .chain(solution.deferred.iter().filter_map(|&i| {
            let r = &whole.relations()[i];
            let mut fields = Vec::new();
            r.lhs.fields(&mut fields);
            r.rhs.fields(&mut fields);
            fields
                .iter()
                .any(|&f| inside(whole.field(f).owner))
                .then(|| {
                    (
                        format!(
                            "not evaluated: {} {} {}",
                            model.show_expr(&r.lhs),
                            r.op.symbol(),
                            model.show_expr(&r.rhs)
                        ),
                        Cause::NotStated,
                    )
                })
        }))
        .chain(
            solution
                .circular
                .iter()
                .filter(|group| group.iter().any(|&f| inside(whole.field(f).owner)))
                .map(|group| (circular_note(model, group), Cause::Circular)),
        )
        .chain(
            solution
                .seeded
                .iter()
                .filter(|seed| inside(whole.field(seed.field).owner))
                .map(|seed| (started_note(model, seed), Cause::Circular)),
        )
        // A line of the board's `defaults` that reaches no field (issue #625).
        .chain(
            whole
                .default_notes
                .iter()
                .filter(|n| inside(n.board))
                .map(|n| (n.message.clone(), Cause::Other)),
        )
        .collect()
}

/// The check's mistakes when a contradiction inside a use stands whatever the search tried,
/// and, for each use of `unit` the pick lock holds, a line that says so: a board that asks for
/// another copper weight than its lock's provider has must refresh the lock (ADR 0113).
fn held_conflicts(
    checked: &Checked,
    held: &netsmith_check::Assignment,
    unit: &str,
) -> Vec<Problem> {
    let mut problems = problems_of(checked);
    for (path, id) in held.get(unit).into_iter().flatten() {
        let message = format!(
            "the pick lock holds `{path}` to the provider `{id}`; if the board now asks for what another provider has, run `netsmith project lock --update` to pick again, and review the change"
        );
        problems.push(
            Problem::general(Stage::Solve, message.clone(), format!("note: {message}\n"))
                .on_board(unit),
        );
    }
    problems
}

/// A use that the pick lock holds to a provider that is no longer in scope: an error, as a
/// locked row that is gone is (ADR 0100), because taking another provider would move the pick
/// with no line in a pull request.
fn locked_providers_gone(checked: &Checked, held: &netsmith_check::Assignment) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (unit, uses) in held {
        let model = checked
            .board(unit)
            .map(|b| &b.model)
            .or_else(|| checked.system(unit).map(|s| &s.model));
        let Some(model) = model else { continue };
        for (path, id) in uses {
            let Some(u) = model.uses.iter().find(|u| &u.path == path) else {
                continue;
            };
            if u.candidates.iter().any(|c| &c.id == id) {
                continue;
            }
            let in_scope: Vec<String> =
                u.candidates.iter().map(|c| format!("`{}`", c.id)).collect();
            let message = format!(
                "the pick lock holds `{path}` to the provider `{id}`, which is not a provider of `{}` in scope (in scope: {}); run `netsmith project lock --update` to pick again, and review the change",
                u.generic,
                in_scope.join(", ")
            );
            problems.push(
                Problem::general(Stage::Solve, message.clone(), format!("error: {message}\n"))
                    .on_board(unit),
            );
        }
    }
    problems
}

/// Whether every mistake the check found is a contradiction inside a use with several
/// providers (`Model::provider_conflicts`), which another provider may not have (ADR 0113): a
/// board that narrows `.process.stackup.copper_weight &= 2` against the first process's 1 oz.
fn only_provider_conflicts(checked: &Checked) -> bool {
    let conflicts: Vec<&netsmith_check::Diagnostic> = checked
        .boards
        .iter()
        .map(|b| &b.model)
        .chain(checked.systems.iter().map(|s| &s.model))
        .flat_map(|m| &m.provider_conflicts)
        .collect();
    !conflicts.is_empty()
        && checked.syntax.is_empty()
        && checked.diagnostics.iter().all(|d| conflicts.contains(&d))
}

/// A note and why it is there.
type Noted = (String, Cause);

/// A line of the notes for each use of a generic that a provider was picked for. A generic
/// that is its own provider (the standard passives, one day) says nothing: its pick is the
/// part.
fn provider_lines(notes: &[ProviderNote]) -> Vec<Noted> {
    notes
        .iter()
        .filter(|n| n.chosen != n.generic)
        .map(|n| (n.line(), Cause::Pick))
        .collect()
}

/// The checks that a circle of values left unmade (see `Solution::open_circles`, ADR 0057),
/// as findings of the kind a project may make blocking (`guidelines = "error"`, `--strict`):
/// the build passes with a warning by default, because the checks are the only thing that is
/// missing and the design may be right, and stops with `--strict`. For one board of a system,
/// only those inside it.
fn open_circle_findings(
    solution: &Solution,
    sources: &Sources,
    board: Option<InstId>,
) -> Vec<Guideline> {
    let whole = &solution.model;
    let model = &board.map_or_else(|| whole.clone(), |b| whole.scoped_to(b));
    let inside = |inst: InstId| board.is_none_or(|b| whole.is_inside(inst, b));
    solution
        .open_circles
        .iter()
        .filter(|c| c.fields.iter().any(|&f| inside(whole.field(f).owner)))
        .map(|c| {
            let quote = |fields: &[FieldId]| -> Vec<String> {
                let mut paths: Vec<String> = fields
                    .iter()
                    .map(|&f| format!("`{}`", model.path_of_field(f)))
                    .collect();
                paths.sort();
                paths
            };
            // The first few, in path order, and how many more there are.
            let names = |fields: &[FieldId]| -> String {
                let mut shown = quote(fields);
                let more = shown.len().saturating_sub(CIRCULAR_SHOWN);
                shown.truncate(CIRCULAR_SHOWN);
                match more {
                    0 => shown.join(", "),
                    n => format!("{} and {n} more", shown.join(", ")),
                }
            };
            let shown = names(&c.fields);
            // The design's own checks come before the library's (a part's rating): the line
            // shows only the first few.
            let mut order = c.checks.clone();
            order.sort_by_key(|&i| sources.get(whole.relations()[i].source).name.starts_with("std/"));
            let checks: Vec<String> = order
                .iter()
                .map(|&i| {
                    let r = &whole.relations()[i];
                    format!(
                        "`{} {} {}`",
                        model.show_expr(&r.lhs),
                        r.op.symbol(),
                        model.show_expr(&r.rhs)
                    )
                })
                .collect();
            let listed = checks.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            let rest = match checks.len().saturating_sub(3) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let start = start_of(whole, &c.fields);
            let waits = |c: &netsmith_solve::OpenCircle| -> Option<(String, InstId)> {
                // No sentence with an empty list in it: a group that waits on nothing to name
                // is advised like a closed one.
                if c.closed || c.waiting.is_empty() {
                    return None;
                }
                Some((
                    format!(
                        "a range on them alone would not start them, because they also read {}, which nothing states: state {} first",
                        names(&c.waiting),
                        if c.waiting.len() == 1 { "it" } else { "them" }
                    ),
                    c.waiting
                        .first()
                        .map_or(whole.field(start).owner, |&f| whole.field(f).owner),
                ))
            };
            let (what_to_state, at) = if let Some(first) = c.nets.first() {
                // A group that closes through the currents of a net (issue #18).
                let nets: Vec<String> = c
                    .nets
                    .iter()
                    .map(|n| {
                        format!(
                            "net `{}` carries {} currents ({}), none of which has a value",
                            n.net,
                            n.unknown.len(),
                            quote(&n.unknown).join(", ")
                        )
                    })
                    .collect();
                let current = first.unsolved.first().copied().unwrap_or(c.fields[0]);
                let voltage = (matches!(
                    whole.field(start).kind,
                    FieldKind::Quantity(d) if d == netsmith_quantity::Dimension::VOLTAGE
                ))
                .then(|| format!(", or on a voltage in the circle, for example `{}`", model.path_of_field(start)));
                // A rail or port of the net that nothing is said to draw from: the shortest path.
                let outside = first
                    .unknown
                    .iter()
                    .copied()
                    .filter(|&f| {
                        whole.instance(whole.field(f).owner).kind != InstKind::Part
                    })
                    .min_by_key(|&f| {
                        let path = model.path_of_field(f);
                        (path.matches('.').count(), path)
                    });
                let nothing_else = outside
                    .map(|f| {
                        format!(
                            "; if nothing else draws from the net, `{} &= 0A` makes it a circle of equations, which a voltage starts",
                            model.path_of_field(f)
                        )
                    })
                    .unwrap_or_default();
                let mut text = format!(
                    "{}, and the solver works a part's current out only from a net of two currents (ADR 0026), so what the checks wait on is never set: state a range on `{}` (the part's current: the most and the least that the net's loads draw through it){}{nothing_else}; the checks are then made against what you state, and nothing compares it with the net's other currents",
                    nets.join("; "),
                    model.path_of_field(current),
                    voltage.unwrap_or_default()
                );
                let mut at = whole.field(current).owner;
                if let Some((more, owner)) = waits(c) {
                    text = format!("{text}; and {more}");
                    at = owner;
                }
                (text, at)
            } else if let Some(waiting) = waits(c) {
                waiting
            } else {
                (
                    format!(
                        "state a range on one of them with `&=`, for example `{}`, that holds every value it can take: the checks are then made against it, and a range that is too small makes them fail",
                        model.path_of_field(start)
                    ),
                    whole.field(start).owner,
                )
            };
            Guideline {
                rule: "open circle",
                message: format!(
                    "these values depend on each other and none has a value: {shown}; so the checks {listed}{rest} are not evaluated, and the parts they would judge are chosen without them; {what_to_state}"
                ),
                at: Some(at.0),
            }
        })
        .collect()
}

/// The field of a circle to suggest a range for: one that an equation sets from a value of
/// the same kind that has a range already (the load's voltage from the supply's, the first cut
/// of ADR 0053), else the first voltage, else the first field.
fn start_of(model: &Model, fields: &[FieldId]) -> FieldId {
    let kind_of = |f: FieldId| match model.field(f).kind {
        FieldKind::Quantity(d) => Some(d),
        _ => None,
    };
    let from_a_range = fields.iter().copied().find(|&f| {
        model.relations().iter().any(|r| {
            let (netsmith_lang::ast::CmpOp::EqEq, netsmith_check::RExpr::Field(out)) =
                (&r.op, &r.lhs)
            else {
                return false;
            };
            let mut reads = Vec::new();
            r.rhs.fields(&mut reads);
            *out == f
                && reads.iter().any(|&g| {
                    g != f
                        && kind_of(g) == kind_of(f)
                        && matches!(model.field(g).domain, Domain::Quantity(_))
                })
        })
    });
    from_a_range
        .or_else(|| {
            fields
                .iter()
                .copied()
                .find(|&f| kind_of(f) == Some(netsmith_quantity::Dimension::VOLTAGE))
        })
        .unwrap_or(fields[0])
}

/// A circle of values that the solver started itself (see `Solution::seeded`, ADR 0053).
fn started_note(model: &Model, seed: &netsmith_solve::Seeded) -> String {
    let from: Vec<String> = seed
        .from
        .iter()
        .map(|&f| format!("`{}`", model.path_of_field(f)))
        .collect();
    format!(
        "`{}` depends on itself through its own equations and nothing stated a range for it, so the solver started it from {} and worked out {}, the range its equations map into itself; no other value inside {}, the range its part works in, satisfies them (state a range on it with `&=` to replace this)",
        model.path_of_field(seed.field),
        from.join(", "),
        seed.range,
        seed.within
    )
}

/// The fields a group names before the note says how many more there are.
const CIRCULAR_SHOWN: usize = 10;

/// Values that wait on each other (see `Solution::circular`).
fn circular_note(model: &Model, group: &[FieldId]) -> String {
    let mut paths: Vec<String> = group
        .iter()
        .map(|&f| format!("`{}`", model.path_of_field(f)))
        .collect();
    paths.sort();
    let more = paths.len().saturating_sub(CIRCULAR_SHOWN);
    paths.truncate(CIRCULAR_SHOWN);
    let more = match more {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!(
        "these values depend on each other and none has a value, so the checks that use them are not evaluated: {}{more}; state a range on one of them with `&=` to start the solver, or state the range the part works in (`>=` and `<=` on the voltage) so that the solver can start it",
        paths.join(", ")
    )
}

/// The trace of a board the old road built: its model and sources, with the origins `export`
/// puts in from the design.
fn old_trace(model: Model, sources: &Sources) -> Trace {
    Trace::Old(Box::new(OldTrace {
        model,
        sources: sources.clone(),
        origins: Vec::new(),
    }))
}

/// What the design stage hands [`export`] for one board: the design, the sourcing of each of
/// its parts in the same order, the design stage's notes with their causes, and the guidelines
/// the design does not meet (ADR 0036).
pub(crate) struct ToExport {
    pub design: Design,
    pub sourcing: Vec<Sourced>,
    pub notes: Vec<Noted>,
    pub guidelines: Vec<Guideline>,
}

/// [`export`] of a board the old road designed: the trace takes the design's origins, the
/// design's requirements are named by their place in `sources`, and the board keeps the
/// judgement against its environment.
fn export_old(
    system: Option<&str>,
    board: &str,
    designed: Designed,
    notes: Vec<Noted>,
    mut trace: Trace,
    sources: &Sources,
    libraries: Option<(&Libraries, &Mapping)>,
) -> Result<Built, Vec<Problem>> {
    if let Trace::Old(old) = &mut trace {
        old.origins = designed.origins.clone();
    }
    let mut design = designed.design;
    constraints::name_sources(&mut design, &designed.constraint_sites, sources);
    constraints::name_offset_sources(&mut design, &designed.offset_sites, sources);
    constraints::name_rf_sources(
        &mut design,
        (&designed.pin_distance_sites, &designed.net_route_sites),
        sources,
    );
    constraints::name_soft_margin_sources(&mut design, &designed.soft_margin_sites, sources);
    constraints::name_keep_apart_sources(&mut design, &designed.keep_apart_sites, sources);
    constraints::name_protrusion_sources(&mut design, &designed.protrusion_sites, sources);
    constraints::name_model_sources(&mut design, &designed.model_sites, sources);
    constraints::name_case_model_sources(&mut design, &designed.case_model_sites, sources);
    constraints::name_logo_sources(&mut design, &designed.logo_sites, sources);
    let made = ToExport {
        design,
        sourcing: designed.sourcing,
        notes: designed
            .notes
            .into_iter()
            .zip(designed.note_causes)
            .collect(),
        guidelines: designed.guidelines,
    };
    let mut built = export(system, board, made, notes, trace, libraries)?;
    built.old.environment = designed.environment;
    Ok(built)
}

/// The schematic and report of a designed board, with `notes` (the solver's) before the design
/// stage's. `trace` is what the board was built from.
pub(crate) fn export(
    system: Option<&str>,
    board: &str,
    made: ToExport,
    notes: Vec<Noted>,
    trace: Trace,
    libraries: Option<(&Libraries, &Mapping)>,
) -> Result<Built, Vec<Problem>> {
    // The nets with a current that is not known, whose tracks are a lower bound (ADR 0036).
    let design_notes = made.notes.len();
    let (mut notes, mut note_causes): (Vec<String>, Vec<Cause>) = notes.into_iter().unzip();
    notes.extend(made.notes.iter().map(|(n, _)| n.clone()));
    note_causes.extend(made.notes.iter().map(|(_, c)| *c));
    let label = match system {
        Some(system) => format!("{system}/{board}"),
        None => board.to_string(),
    };
    let mut design = made.design;
    let mut sourcing = made.sourcing;
    let mut footprints = std::collections::BTreeMap::new();
    let (schematic, sheets, project) = match libraries {
        None => (String::new(), Vec::new(), String::new()),
        Some((libraries, mapping)) => {
            // A through-hole footprint is soldered by hand, whatever kind of part it is,
            // unless the design or the catalog says who assembles it (ADR 0024); the
            // footprint file says which it is. The footprint and the symbol must also
            // agree with the part's pin table (ADR 0016, decision 8).
            let mut disagreements = Vec::new();
            let mut pick_notes: Vec<String> = Vec::new();
            for (s, part) in sourcing.iter_mut().zip(&design.parts) {
                let Ok(mapped) = mapping.map_part(&part.path, &s.kind, s.package.as_deref()) else {
                    // The schematic names the part the mapping lacks.
                    continue;
                };
                let footprint = libraries.footprints.load(&mapped.footprint).map_err(|e| {
                    // A KiCad footprint that netsmith does not make and no install has says
                    // the part, the id, the row and the ways out; any other error says itself.
                    let why = libraries
                        .footprint_needs_kicad(
                            &s.refdes,
                            &s.kind,
                            s.package.as_deref(),
                            &mapped,
                            &e,
                        )
                        .unwrap_or_else(|| format!("{}: {e}", s.refdes));
                    vec![
                        Problem::general(
                            Stage::Design,
                            format!("{label}: {why}"),
                            format!("error: {label}: {why}\n"),
                        )
                        .on_board(&label),
                    ]
                })?;
                footprints.insert(
                    part.path.clone(),
                    netsmith_solve::LockedFootprint {
                        id: mapped.footprint.clone(),
                        hash: footprint.geometry_hash(),
                    },
                );
                if footprint.mount == netsmith_pcb::Mount::ThroughHole && !s.assembly_stated {
                    s.assembly = Assembly::Hand;
                }
                let symbol = libraries.symbols.symbol_of(part, &mapped);
                if let Err(e) = &symbol
                    && let Some(why) = libraries.symbol_needs_kicad(
                        &s.refdes,
                        &s.kind,
                        s.package.as_deref(),
                        &mapped,
                        e,
                    )
                {
                    return Err(vec![
                        Problem::general(
                            Stage::Design,
                            format!("{label}: {why}"),
                            format!("error: {label}: {why}\n"),
                        )
                        .on_board(&label),
                    ]);
                }
                let subject = Subject {
                    refdes: &s.refdes,
                    kind: &s.kind,
                    package: s.package.as_deref(),
                };
                // The datasheet's table of the row, when it states one (issue #1281).
                disagreements.extend(validate_table(&subject, &mapped, &footprint));
                // A part picked from a catalog row whose package is not the footprint it names
                // (issue #1658): a note on the pick, which `netsmith catalog check` reports too.
                if s.mpn.is_some()
                    && let Some(package) = s.package.as_deref()
                    && let netsmith_pcb::PackageCheck::Disagrees(_, problems) =
                        netsmith_pcb::check_package(package, &mapped.footprint, &footprint)
                {
                    pick_notes.extend(problems.into_iter().map(|p| {
                        format!(
                            "{}: the catalog row {}'s package does not fit its footprint: {p}",
                            s.refdes,
                            s.mpn.as_deref().unwrap_or_default()
                        )
                    }));
                }
                // Any other symbol that cannot be read is named by the schematic below.
                if let (Some(pinout), Ok(symbol)) = (Pinout::of(part), symbol) {
                    disagreements.extend(validate_pinout(
                        &subject, &pinout, &mapped, &symbol, &footprint,
                    ));
                }
            }
            // Among the solver's notes, before those of the design stage.
            let at = notes.len() - design_notes;
            for note in pick_notes.into_iter().rev() {
                notes.insert(at, note);
                note_causes.insert(at, Cause::Pick);
            }
            if !disagreements.is_empty() {
                return Err(disagreements
                    .into_iter()
                    .map(|m| {
                        Problem::general(
                            Stage::Design,
                            format!("{label}: {m}"),
                            format!("error: {label}: {m}\n"),
                        )
                        .on_board(&label)
                    })
                    .collect());
            }
            // Silkscreen text is not in the circuit: it has no symbol.
            let drawn = Design {
                parts: design
                    .parts
                    .iter()
                    .filter(|p| !p.is_artwork())
                    .cloned()
                    .collect(),
                ..design.clone()
            };
            let schematic = emit_schematic(&drawn, mapping, &libraries.symbols).map_err(|e| {
                vec![
                    Problem::general(
                        Stage::Design,
                        format!("{label}: {e}"),
                        format!("error: {label}: {e}\n"),
                    )
                    .on_board(&label),
                ]
            })?;
            (schematic.root, schematic.sheets, project_file(&design.name))
        }
    };
    // The parts the board house does not fit, for the rule that a part over protruding pins is
    // fitted by hand after the pins are cut (ADR 0045 section 15).
    design.features.hand_fitted = design
        .parts
        .iter()
        .zip(&sourcing)
        .filter(|(_, s)| matches!(s.assembly, Assembly::Hand | Assembly::None))
        .map(|(p, _)| p.path.clone())
        .collect();
    let heading = match system {
        Some(_) => format!("{label} ({})", design.name),
        None => label,
    };
    Ok(Built {
        system: system.map(str::to_string),
        board: board.to_string(),
        report: match libraries {
            Some((_, mapping)) => report(&heading, &design, &sourcing, mapping),
            None => String::new(),
        },
        project,
        footprints,
        design,
        sourcing,
        catalog_heights: Vec::new(),
        schematic,
        sheets,
        notes,
        note_causes,
        providers: Vec::new(),
        design_notes,
        guidelines: made.guidelines,
        power: Vec::new(),
        alternates: Vec::new(),
        trace,
        old: OldBuilt::default(),
    })
}

fn report(heading: &str, design: &Design, sourcing: &[Sourced], mapping: &Mapping) -> String {
    let mut out = format!("board {heading}\n");
    for (p, source) in design.parts.iter().zip(sourcing) {
        let footprint = if p.declared_kind == Some(netsmith_core::PartKind::Label) {
            "silkscreen text".to_string()
        } else if p.declared_kind == Some(netsmith_core::PartKind::Logo) {
            match design.features.logos.iter().find(|l| l.path == p.path) {
                Some(l) => format!("logo in {}", l.layer.word()),
                None => "logo".to_string(),
            }
        } else {
            mapping
                .map_part(&p.path, &p.kind, p.package.as_deref())
                .map(|m| m.footprint)
                .unwrap_or_else(|e| format!("({e})"))
        };
        let supplier = match (&source.sku, source.library) {
            _ if source.assembly == Assembly::Hand => "hand-soldered".to_string(),
            _ if source.assembly == Assembly::None => "not fitted".to_string(),
            _ if source.assembly == Assembly::Consigned => "consigned".to_string(),
            (Some(lcsc), Some(library)) => format!("{lcsc} {library}"),
            (Some(lcsc), None) => lcsc.clone(),
            (None, _) if source.is_generic() => {
                "generic, resolved to a part when the bill of materials or fab is made".to_string()
            }
            (None, _) => "no LCSC number".to_string(),
        };
        out.push_str(&format!(
            "  {:<4} {:<15} {:<15} {footprint:<58} {supplier}\n",
            p.refdes, p.kind, p.value
        ));
    }
    for n in &design.nets {
        let pins: Vec<String> = n
            .pins
            .iter()
            .map(|p| format!("{}.{}", p.refdes, p.pin))
            .collect();
        out.push_str(&format!("  net {}: {}\n", n.name, pins.join(", ")));
    }
    out
}
