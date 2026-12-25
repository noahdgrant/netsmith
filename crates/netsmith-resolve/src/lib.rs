//! The solver and the judge of the reset language (`docs/spec`): one elaborated board or
//! system, with its providers, line pins, group counts and rows picked so that every relation
//! holds over every value of the ranges it reads, its operating points worked out, and its
//! checks judged. Its design is `docs/research/resolve-design.md` and its method ADR 0150.
//!
//! - [`resolve`] runs once; a [`Resolver`] keeps its [`Elaborator`] between the provider
//!   assignments it tries, so elaboration's caches work.
//! - [`model`] is what the solver works with and gives: a [`Resolved`](model::Resolved).
//! - The solver reads catalog rows itself (`netsmith_semantics::load_rows`); the lock and the
//!   preferences come in through [`Project`], and the lock to write goes out in the
//!   `Resolved`. It reads no file.
//! - Nothing is timed: what the solver does is counted in [`Work`] (AGENTS.md).
//!
//! The driver is this file: the provider search (`search::providers`) runs [`leaf`] once per
//! assignment. Each area of the design has its files, filled by its work package (section
//! 6): numbers and the evaluator (`num`, `eval/expr`, `eval/bool3`, `eval/curves`,
//! `eval/agg`; P1), quantities (`graph`, `model/quantity`; P2), exactness and relations
//! (`eval/exact`, `eval/judge_rel`; P3), the DC netlist and point solves (`dc/netlist`,
//! `dc/point`; P4), domains and lines (`search/domains`, `search/lines`; P5), DC over ranges
//! (`dc/range`, `dc/power`, `dc/cases`; P6), time (`time`; P7), the value search
//! (`search/coupling`, `search/dfs`, `search/nearest`; P8), the judge (`judge`,
//! `model/judged`; P9), and providers and the lock (`search/providers`, `lock`,
//! `model/lock`; P10).

mod dc;
mod eval;
mod graph;
mod judge;
mod lock;
pub mod messages;
pub mod model;
mod num;
pub mod print;
mod search;
mod settled;
mod time;

use netsmith_elaborate::{Elaborated, Elaborator};
use netsmith_semantics::ids::DefId;
use netsmith_semantics::{Checked, Diagnostic, Program, Sources};

pub use lock::{read_lock, write_lock};

/// The solver's parts, for this crate's own tests: not a stable interface. Each package adds
/// the entry points its tests call.
#[doc(hidden)]
pub mod internals {
    pub use crate::eval::agg::aggregate;
    pub use crate::eval::bool3::{compare, logic, may_hold, not};
    pub use crate::eval::curves::{breakpoints, read};
    pub use crate::eval::exact::{BUDGET, MEET, exact_bounds};
    pub use crate::eval::expr::{
        DIVISOR_ZERO, STATES, ZeroDivisor, divisor_message, eval, eval_noting, truth_of,
    };
    pub use crate::eval::judge_rel::{
        BUDGET as RELATION_BUDGET, EQUAL, initial_box, is_static, relation_verdict, report_all,
        report_with, truth_verdict,
    };
    pub use crate::graph::quantity_graph;
    pub use crate::judge::accept::{ACCEPTED, NOT_SETTLED, NOTHING_TO_ACCEPT};
    pub use crate::judge::judge_board;
    pub use crate::judge::limits::LIMIT;
    pub use crate::judge::render::{NOT_GIVEN, NOT_KNOWN};
    pub use crate::num::ad::{Dual, gradient};
    pub use crate::search::dfs::{
        OPEN_COUNT, OPEN_COUNT_CAP, SEARCH_BUDGET, STOPPED, UNEVALUATED, UNLIMITED,
    };
    pub use crate::search::domains::{
        Domains, OrderDomain, Refused, Why, mpn_findings, order_domains,
    };
    pub use crate::search::lines::assign_lines;
    pub use crate::time::{answers as time_answers, build_times};

    /// The DC netlist and its point solves (P4).
    pub mod dc {
        /// DC over ranges, the power tree and cases (P6).
        pub use crate::dc::cases::case_point;
        pub use crate::dc::netlist::{
            CYCLE, Contrib, Draw, Drive, Driven, DrivenIx, ElemIx, ElemKind, Element, Held, HeldBy,
            HeldIx, InjIx, Injection, Island, MIN_RESISTANCE, Netlist, NodeDef, NodeIx, Param,
            ParamDef, ParamIx, Port, Wait, Weight, driven_pins, of, physical,
        };
        pub use crate::dc::point::{
            Attempt, BoardPoint, COLLAPSE_VOLTS, CURRENT_SLACK, GMIN, Inputs, MAX_STATES, Solution,
            VOLTAGE_SLACK, WORK_PER_SOLVE, board, solve, solve_island, solve_state,
        };
        pub use crate::dc::power::order as power_order;
        pub use crate::dc::range::{BUDGET, COLLAPSE, Ranges, VERTEX_BITS};
    }
}
pub use model::{BoardLock, Resolved};
pub use search::nearby::{Nearby, judge_nearby, lock_with, nearby, order_key};
pub use settled::{DEPTH as SETTLE_DEPTH, Settled};

/// Resolves the board or system `unit` of `project`.
pub fn resolve(project: &Project<'_>, unit: DefId) -> Resolved {
    Resolver::new(project, unit).run()
}

/// What a resolve is given beside the program: the project's preferences and the lock.
#[derive(Debug, Clone)]
pub struct Project<'a> {
    pub checked: &'a Checked,
    pub prefs: Preferences,
    /// This board's lock, from the source's lock file.
    pub lock: Option<&'a BoardLock>,
    /// `locked: true` (13 4.6.3): a locked choice that no longer works is an error.
    pub locked: bool,
}

/// The project's preferences (08 4.4.1; 09 4.3.2), from its manifest.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Preferences {
    /// The preferred parts, each by its manufacturer (when given) and `.mpn`.
    pub preferred: Vec<(Option<String>, String)>,
    /// The supply channels, in the manifest's order.
    pub channels: Vec<String>,
    pub warnings: WarningLevel,
}

/// What a warning does to the search (09 4.3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WarningLevel {
    /// Reported, never avoided.
    #[default]
    Report,
    /// Avoided when a design without it exists.
    Prefer,
    /// An error.
    Error,
}

/// What the solver counts: never timed (AGENTS.md; design 4.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Work {
    /// Rows, counts, pins and providers tried (each also `job::spend()`).
    pub trials: u64,
    /// Evaluator units: one per interval operation, 16 per point DC solve, ...
    pub work: u64,
    /// `Elaborator::run` calls that did work.
    pub elaborations: u64,
    /// Point operating points solved.
    pub dc_solves: u64,
    /// Box bisections.
    pub splits: u64,
    /// Complete pin matchings tried.
    pub matchings: u64,
}

/// One unit's resolve: it keeps the elaborator between the provider assignments it tries.
pub struct Resolver<'p> {
    project: &'p Project<'p>,
    unit: DefId,
    elaborator: Elaborator<'p>,
    work: Work,
}

impl<'p> Resolver<'p> {
    pub fn new(project: &'p Project<'p>, unit: DefId) -> Self {
        let checked = project.checked;
        Resolver {
            project,
            unit,
            elaborator: Elaborator::new(&checked.program, &checked.sources, unit),
            work: Work::default(),
        }
    }

    /// Searches the providers, then each assignment's lines, counts and rows, and judges the
    /// first that holds (design 4.1).
    pub fn run(&mut self) -> Resolved {
        let mut cx = Cx::new(self.project, self.work);
        let found = search::providers::search(&mut cx, &mut self.elaborator, &mut leaf);
        self.work = cx.work;
        let search::providers::Chosen {
            choices,
            elaborated,
            leaf,
        } = found;
        let mut diagnostics = elaborated.diagnostics.clone();
        diagnostics.extend(cx.diagnostics);
        netsmith_semantics::diag::sort(&mut diagnostics);
        let lock = lock::record(self.project, &choices, &elaborated, &leaf);
        Resolved {
            unit: self.unit,
            choices,
            picks: leaf.found.picks,
            counts: leaf.found.counts,
            pins: leaf.pins,
            values: leaf.values,
            dc: leaf.dc,
            cases: leaf.cases,
            times: leaf.times,
            labels: leaf.labels,
            judged: leaf.judged,
            elaborated,
            diagnostics,
            lock,
            work: self.work,
        }
    }

    /// What the runs so far have done.
    pub fn work(&self) -> Work {
        self.work
    }
}

/// One resolve's state: the project, the diagnostics and the work.
pub(crate) struct Cx<'p> {
    pub project: &'p Project<'p>,
    pub diagnostics: Vec<Diagnostic>,
    pub work: Work,
}

impl<'p> Cx<'p> {
    fn new(project: &'p Project<'p>, work: Work) -> Cx<'p> {
        Cx {
            project,
            diagnostics: Vec::new(),
            work,
        }
    }

    pub fn program(&self) -> &'p Program {
        &self.project.checked.program
    }

    pub fn sources(&self) -> &'p Sources {
        &self.project.checked.sources
    }

    pub fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }
}

/// What one provider assignment came to: its lines, its picks and counts, its ranges and
/// operating points, and the judge's findings.
#[derive(Debug, Clone, Default)]
pub(crate) struct Leaf {
    pub pins: model::Pins,
    pub found: search::dfs::Found,
    pub values: Vec<model::Bounds>,
    pub dc: model::DcResult,
    pub cases: Vec<model::CaseResult>,
    pub times: std::collections::BTreeMap<netsmith_elaborate::model::NetId, model::TimeAnswer>,
    pub labels: std::collections::BTreeMap<netsmith_elaborate::model::InstId, String>,
    pub judged: model::Judged,
}

/// Solves one elaboration (design 4.1, steps 2 to 7): the static `.mpn` rule, the lines, the
/// quantity graph, the domains, the netlist, the value search, the ranges, operating points
/// and times over the picks, and the judge.
pub(crate) fn leaf(cx: &mut Cx<'_>, elaborated: &Elaborated) -> Leaf {
    let board = &elaborated.board;
    search::domains::check_mpn(cx, board);
    let pins = search::lines::assign(cx, board);
    let mut graph = graph::build(cx, board, elaborated.system.as_ref(), &pins);
    let domains = search::domains::domains(cx, board, &graph);
    domains.fill(&mut graph);
    let netlist = dc::netlist::build(cx, board, elaborated.system.as_ref(), &graph, &pins);
    time::build(cx.program(), board, &mut graph, &netlist);
    let groups = search::coupling::groups(cx, board, &graph, &netlist);
    let found = search::dfs::search(
        cx,
        board,
        elaborated.system.as_ref(),
        &graph,
        &domains,
        &netlist,
        &groups,
    );
    found.patch(&mut graph);
    let mut ranges = dc::range::Ranges::new(board, &graph, &netlist);
    let mut dc = dc::range::operating_point(cx, &mut ranges, &found.atoms);
    // A source whose `on:` may be either is two states: the DC is the hull of on and off,
    // and the checks are judged over both (the owner's decision of 2026-12-22).
    let mut off = dc::cases::either_off(
        cx.program(),
        board,
        elaborated.system.as_ref(),
        &graph,
        &netlist,
        &found.atoms,
        None,
    );
    let mut built = Work::default();
    let either = dc::cases::either_atoms(board, &netlist, &graph, &found.atoms, None, &mut built)
        .unwrap_or_default();
    dc::range::add(&mut cx.work, built);
    if let Some((analysis, work)) = &mut off {
        dc::range::add(&mut cx.work, *work);
        let off_dc = analysis.result();
        dc = dc::cases::hull_result(dc, &off_dc);
    }
    dc.held = model::solved::held_nets(&netlist);
    dc.held_alike = model::solved::held_alike(&graph);
    dc.fed = graph.fed.clone();
    let cases = dc::cases::solve(
        cx,
        board,
        elaborated.system.as_ref(),
        &graph,
        &netlist,
        &found.atoms,
    );
    let times = time::times(cx, board, &graph, &found.atoms);
    let labels;
    let mut judged;
    let values;
    {
        let mut both;
        let oracle: &mut dyn model::DcOracle = match &mut off {
            Some((analysis, _)) => {
                both = dc::cases::BothStates {
                    on: &mut ranges,
                    off: analysis,
                    either: &either,
                };
                &mut both
            }
            None => &mut ranges,
        };
        values = eval::exact::slot_bounds(cx, &graph, &found.atoms, oracle);
        labels = judge::render::labels(cx, board, &graph, &domains, &found);
        judged = judge::checks::judge(
            cx,
            board,
            &graph,
            &found.atoms,
            &found.picks,
            oracle,
            &cases,
            Some((&netlist, elaborated.system.as_ref())),
        );
        let atoms = &found.atoms;
        judge::limits::judge(
            cx,
            board,
            &graph,
            &pins,
            atoms,
            oracle,
            &dc,
            &cases,
            &mut judged,
        );
        judge::accept::apply(cx, board, &graph, atoms, oracle, &mut judged);
    }
    if let Some((analysis, _)) = &off {
        dc::range::add(&mut cx.work, analysis.work());
    }
    ranges.drain(cx);
    Leaf {
        pins,
        found,
        values,
        dc,
        cases,
        times,
        labels,
        judged,
    }
}
