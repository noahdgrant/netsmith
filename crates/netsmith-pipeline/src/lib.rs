//! The pipeline from source text to a built board: check, resolve, realize and the KiCad
//! schematic (`outcome_with`), and what it hands to the stages after it (`Built`, `Outcome`,
//! `Problem`).

pub mod constraints;
pub mod heights;
mod inputs;
pub mod libraries;
pub mod pick_lock;
pub mod portable;
pub mod power;
pub mod providers;
pub mod reset;
pub mod solved;

use std::path::{Path, PathBuf};

use netsmith_core::{Assembly, Cause, Design, Guideline, PanelSpec, Sourced};
use netsmith_kicad::{Mapping, Pinout, emit_schematic, project_file};
use netsmith_pcb::{Subject, validate_pinout, validate_table};

pub use inputs::{BuildPolicy, Loader};
pub use libraries::Libraries;
pub use netsmith_catalog::{picks, supply};
pub use netsmith_editor::api::PowerIssue;
pub use providers::ProviderNote;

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
    /// What the build knew about the source, for a tool that points back into it.
    pub trace: Trace,
}

/// What a board was built from, for a tool that points back into the source.
#[derive(Debug, Clone)]
pub enum Trace {
    /// The resolve (#1781).
    Reset(ResetTrace),
}

impl Trace {
    /// The resolve's trace.
    pub fn reset(&self) -> Option<&ResetTrace> {
        let Trace::Reset(reset) = self;
        Some(reset)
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

/// Everything one source file builds.
pub struct Outcome {
    pub boards: Vec<Built>,
    /// The panels (ADR 0040). Each repeats a stand-alone board of `boards`.
    pub panels: Vec<PanelSpec>,
    /// The lock (`netsmith_resolve::write_lock`), with the designators the design stage gave.
    pub reset_lock: Option<netsmith_resolve::model::SourceLock>,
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
        }
    }

    /// Say which board it is about.
    fn on_board(mut self, label: &str) -> Self {
        self.board = Some(label.to_string());
        self
    }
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
        let label = self.label();
        self.guidelines
            .iter()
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

/// Which language a build reads its source as (#1781): the language of the spec, with its
/// settings.
#[derive(Debug, Clone, PartialEq)]
pub enum Language {
    /// The language of the spec (`docs/spec`), through [`reset`], with its settings.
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

/// A note and why it is there.
type Noted = (String, Cause);

/// What the design stage hands [`export`] for one board: the design, the sourcing of each of
/// its parts in the same order, the design stage's notes with their causes, and the guidelines
/// the design does not meet (ADR 0036).
pub(crate) struct ToExport {
    pub design: Design,
    pub sourcing: Vec<Sourced>,
    pub notes: Vec<Noted>,
    pub guidelines: Vec<Guideline>,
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
                    netsmith_core::LockedFootprint {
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
        trace,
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
