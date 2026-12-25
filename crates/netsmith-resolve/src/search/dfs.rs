//! The value search (02; 04 4.3.2, 4.5.1, 4.5.4; 07 4.3.4; 08 4.3–4.4; 09 4.3; design
//! 4.4.1, 4.4.5): static constraints judged once; per group, counts upward and rows fewest
//! first, forward checking that refuses a row only soundly, conflict-directed backjumping, and
//! leaf verification; under `prefer`, warnings as constraints.
//!
//! - **Static constraints** (design 4.4.1) read no choice. Each relation, requirement and
//!   agreement among them is judged once over the box before any choice, with its own message
//!   (S1, S2); a check is the judge's (P9), which reports it. None refuses a row.
//! - **The constraints of the search** are the relations, requirements and agreements, the
//!   `error` checks, and the `warning` checks under `warnings = "error"`, or under `prefer`
//!   in a first search (09 4.3.2): when that finds nothing, the group is searched again
//!   without them. An accepted warning (09 4.6) holds; a note never steers a pick.
//! - **The variables** of a group are its counts, outermost, in path order, each tried upward
//!   from its least, so the first success has the fewest (02; open question 6; an open count
//!   stops at [`OPEN_COUNT_CAP`], open question 13); then its orders, fewest rows left first,
//!   ties by path, each row in the order of preference (08 4.4.1).
//! - **Forward checking.** A constraint whose choices are all made is judged exactly
//!   (`judge_rel::judge`): it holds, or the row is refused (a widening never passes, 01 4.1);
//!   one that is not evaluated claims nothing (04 4.5.1). A constraint with a choice not made
//!   only refuses, and only soundly: a choice not made takes the hull of its rows (the
//!   envelope), and the row is refused when, at one point of the stated ranges, the
//!   constraint fails for every value of that hull. For `a <= b`, a point that raises `a` and
//!   one that lowers `b` (by the derivatives' signs, and the all-low and all-high corners)
//!   bound the highest `a` from below and the lowest `b` from above; a requirement is refused
//!   when the value at such a point lies wholly outside the narrowing; an `==` when the two
//!   sides share no value over the box. `min`, `max` and `nominal` are taken as anywhere in
//!   their argument's range, since the box of the finished design is smaller.
//! - **Starved orders.** Before the search each row is tried alone, the others at their
//!   envelopes; a row refused there is refused for good, and an order with none left is
//!   starved and reported first (S4, S6), with its nearest rows (`nearest.rs`).
//! - **Backjumping** (conflict-directed). A refusal's conflict is the choices the failing
//!   constraint read that are made; a variable that runs out of values hands its conflicts up,
//!   and the search jumps to the latest of them, past choices that had no part in it.
//! - **Every trial** is counted (`Work::trials`, and `job::spend`) after a
//!   `job::checkpoint`; once `job::spent()`, or once a group has done [`SEARCH_BUDGET`]
//!   work units, the search stops, with an error naming the parts it left with no row.
//! - **DC** is read through [`SearchDc`]: where a source's `on:` may be either, the hull of
//!   it on and off, so a row is held to both states (the owner's decision of 2026-12-22).
//! - **Curve and empty cells.** A row's curve is put in place of its cell's atom (and an empty
//!   cell of an `optional` member is not given), in the graph the rest of the search and the
//!   leaf read ([`Found::patch`]).
//! - **Findings after the picks** (04 4.5.1, 4.5.4): a part picked while a constraint that
//!   reads it is not evaluated, and a pick with a value column that nothing reads.
//!
//! Messages of this file that await the owner's review (no rules-table row): [`UNLIMITED`]
//! ``nothing limits the pick of `.r1`: it took 0603WAF1200T5E; any row would do``;
//! [`UNEVALUATED`] `` `.led` was picked while `.led.current <= .max` is not evaluated: .x has
//! no value`` (or `what the board states of `.x``, `the agreement of `.x``, `the check "..."`); [`STOPPED`] ``the search stopped after 10 tries, and left `.r1` with no row``;
//! [`OPEN_COUNT`] `` `.caps` was tried up to 64 members, and none held``; and the words of
//! S4 and S6 after their prefixes (`nearest.rs`).
//!
//! This file belongs to P8 (wave D).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use netsmith_elaborate::model::{Board, CountId, IPiece, OrderId, OrderRowsRef, SlotId};
use netsmith_semantics::Severity;
use netsmith_semantics::diag::Diagnostic;
use netsmith_semantics::ir::{BinOp, MathFn, RelOp, Value};
use netsmith_semantics::source::At;

use super::coupling::{Group, Groups, Var};
use super::domains::{Domains, OrderDomain, Why};
use super::nearest::{self, NEAREST, Refusal};
use crate::dc::cases::SearchDc;
use crate::dc::netlist::Netlist;
use crate::eval::exact::number;
use crate::eval::expr::{Ctx, children, truth_of};
use crate::eval::judge_rel::{self, initial_box};
use crate::messages::{self, NO_ORDER_CODE, NO_ROW};
use crate::model::{
    AtomBox, AtomId, AtomKind, Bounds, Constraint, ConstraintOf, Dom, Graph, Iv, Node, NodeId,
    Pick, Truth, Val, Verdict,
};
use crate::{Cx, WarningLevel, Work};
use netsmith_elaborate::model::system::System;

/// A pick with a value column that nothing reads (04 4.5.4): a note.
pub const UNLIMITED: &str = "04-unlimited";
/// A part picked while a constraint that reads it is not evaluated (04 4.5.1): a note.
pub const UNEVALUATED: &str = "04-picked-unevaluated";
/// The search stopped at its limit of tries, its parts left with no row: an error.
pub const STOPPED: &str = "08-search-stopped";
/// An open count that held at no value up to [`OPEN_COUNT_CAP`] (open question 13): a note.
pub const OPEN_COUNT: &str = "02-open-count";
/// The work one group's search may do, in work units (`Work::work`, a point DC solve
/// counting its own): past it the search stops, with an error ([`STOPPED`]).
pub const SEARCH_BUDGET: u64 = 50_000_000;
/// How far an open count (`1..`) is searched.
pub const OPEN_COUNT_CAP: u32 = 64;

/// What the search found: a row per order and a value per count, and the box of atoms they
/// give (each cell and count a point, each stated range its own).
#[derive(Debug, Clone, Default)]
pub(crate) struct Found {
    pub picks: Vec<Pick>,
    pub counts: BTreeMap<CountId, u32>,
    pub atoms: AtomBox,
    /// The nodes the picks give a value the box cannot hold: a row's curve, or not given for
    /// an empty cell of an `optional` member.
    pub patches: Vec<(NodeId, Node)>,
    /// The constraints that read a pick and are not evaluated over the picks, by index in
    /// `Graph::constraints`, with the slots they wait for (04 4.5.1).
    pub unevaluated: BTreeMap<usize, Vec<SlotId>>,
}

impl Found {
    /// Puts the picks' curves and empty cells in `graph`.
    pub(crate) fn patch(&self, graph: &mut Graph) {
        for (n, node) in &self.patches {
            graph.nodes[n.index()] = node.clone();
        }
    }
}

/// Searches `board`'s rows and counts. A group with no solution is reported (S4, S6, or the
/// failing constraint's own message) and leaves its orders unpicked.
pub(crate) fn search(
    cx: &mut Cx<'_>,
    board: &Board,
    system: Option<&System>,
    graph: &Graph,
    domains: &Domains,
    netlist: &Netlist,
    groups: &Groups,
) -> Found {
    let mut sub = initial_box(graph);
    let mut ranges = SearchDc::new(cx.program(), board, system, graph, netlist, &sub);
    // The static constraints, judged once (design 4.4.1); checks are the judge's.
    for &i in &groups.statics {
        let c = &graph.constraints[i];
        if matches!(c.origin, ConstraintOf::Check(_)) {
            continue;
        }
        let (_, d) = judge_rel::report(cx, board, graph, c, &sub, &mut ranges);
        if let Some(d) = d
            && !cx.diagnostics.contains(&d)
        {
            cx.report(d);
        }
    }
    ranges.drain(cx);
    let atom_node: HashMap<AtomId, NodeId> = graph
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match n {
            Node::Atom(a) => Some((*a, NodeId::new(i))),
            _ => None,
        })
        .collect();
    let count_ids: HashMap<AtomId, CountId> = graph
        .atoms
        .iter()
        .enumerate()
        .filter_map(|(i, a)| match a.kind {
            AtomKind::Count(c) => Some((AtomId::new(i), c)),
            _ => None,
        })
        .collect();
    let mut found = Found::default();
    for group in &groups.groups {
        let level = cx.project.prefs.warnings;
        let warns = group
            .constraints
            .iter()
            .any(|&i| warning(board, &graph.constraints[i]));
        let passes: &[bool] = if level == WarningLevel::Prefer && warns {
            &[true, false]
        } else {
            &[level == WarningLevel::Error]
        };
        for (k, &with_warnings) in passes.iter().enumerate() {
            let last = k + 1 == passes.len();
            let mut s = Search {
                cx: &mut *cx,
                board,
                system,
                domains,
                netlist,
                groups,
                group,
                atom_node: &atom_node,
                with_warnings,
                vars: Vec::new(),
                active: Vec::new(),
                by_var: Vec::new(),
                live: BTreeMap::new(),
                assigned: Vec::new(),
                value: Vec::new(),
                refused: BTreeMap::new(),
                stopped: false,
                stated: HashMap::new(),
                patches: Vec::new(),
                last_fail: None,
                unevaluated: BTreeMap::new(),
                until: 0,
                count_ids: &count_ids,
            };
            let outcome = s.run(graph, &mut sub);
            let stopped = s.stopped;
            match outcome {
                Ok(()) => {
                    s.keep(&mut found, &mut sub);
                    break;
                }
                Err(_) if last && stopped => {
                    // The group's orders are left with no row, so the board cannot be built
                    // (12 4.1.4): an error, which names them, and not a later stage's.
                    let left: Vec<String> = group
                        .vars
                        .iter()
                        .filter_map(|v| match v {
                            Var::Order(o) => board.orders[o.index()]
                                .insts
                                .first()
                                .map(|&i| messages::inst_path(board, i)),
                            Var::Count(_) => None,
                        })
                        .collect();
                    let d = Diagnostic::error(
                        STOPPED,
                        board.insts[0].declared,
                        stopped_message(s.cx.work.trials, &left),
                    );
                    s.cx.report(d);
                }
                Err(starved) if last => s.fail(graph, &sub, &starved),
                Err(_) => {}
            }
        }
    }
    found.atoms = sub;
    notes(cx, board, graph, domains, groups, &found);
    found
}

/// How many of the parts a stopped search left with no row [`STOPPED`] names.
const STOPPED_NAMES: usize = 4;

/// [`STOPPED`]'s message: the tries, and the parts left with no row, by path.
fn stopped_message(tries: u64, left: &[String]) -> String {
    let mut out = format!("the search stopped after {tries} tries");
    if left.is_empty() {
        return out;
    }
    let shown: Vec<String> = left
        .iter()
        .take(STOPPED_NAMES)
        .map(|p| format!("`{p}`"))
        .collect();
    let mut names = shown.join(", ");
    if left.len() > STOPPED_NAMES {
        names.push_str(&format!(" and {} more", left.len() - STOPPED_NAMES));
    }
    out.push_str(&format!(", and left {names} with no row"));
    out
}

/// Whether `c` is a warning check.
fn warning(board: &Board, c: &Constraint) -> bool {
    matches!(c.origin, ConstraintOf::Check(id) if board.checks[id.index()].severity == Severity::Warning)
}

/// One group's search.
struct Search<'s, 'p> {
    cx: &'s mut Cx<'p>,
    board: &'s Board,
    system: Option<&'s System>,
    domains: &'s Domains,
    netlist: &'s Netlist,
    groups: &'s Groups,
    group: &'s Group,
    atom_node: &'s HashMap<AtomId, NodeId>,
    with_warnings: bool,
    /// The variables in search order.
    vars: Vec<Var>,
    /// The constraints the search keeps, by index.
    active: Vec<usize>,
    /// The constraints that read each variable, by its position.
    by_var: Vec<Vec<usize>>,
    /// The rows left of each order after the rows alone were tried, by index into its
    /// domain's rows.
    live: BTreeMap<OrderId, Vec<usize>>,
    assigned: Vec<bool>,
    /// The row index or the count of each variable, where made.
    value: Vec<usize>,
    /// Each order's refused rows, by row index: the least violation found.
    refused: BTreeMap<OrderId, BTreeMap<usize, Refusal>>,
    stopped: bool,
    /// The ranged atoms that are not choices each constraint reads, and its `min`, `max` and
    /// `nominal` nodes.
    stated: HashMap<usize, (Vec<AtomId>, Vec<NodeId>)>,
    /// The patches of the variables made, by position.
    patches: Vec<Vec<(NodeId, Node)>>,
    /// The last constraint that refused a value.
    last_fail: Option<usize>,
    /// The constraints whose last exact judgement was not evaluated, with what they wait for.
    unevaluated: BTreeMap<usize, Vec<SlotId>>,
    /// The work count at which the search stops ([`SEARCH_BUDGET`]).
    until: u64,
    count_ids: &'s HashMap<AtomId, CountId>,
}

/// A refusal: the positions of the choices made that the constraint read, and the
/// constraint with its violation.
type Conflict = (BTreeSet<usize>, usize, f64);

impl<'s, 'p> Search<'s, 'p> {
    /// Searches the group, its values left in `sub`'s place only on success (`keep`). The
    /// error is the orders found starved.
    fn run(&mut self, graph: &Graph, sub: &mut AtomBox) -> Result<(), Vec<OrderId>> {
        self.until = self.cx.work.work.saturating_add(SEARCH_BUDGET);
        let board = self.board;
        let accepted = |id| {
            board
                .accepts
                .iter()
                .any(|a| a.guard.is_none() && a.checks.contains(&id))
        };
        self.active = self
            .group
            .constraints
            .iter()
            .copied()
            .filter(|&i| match graph.constraints[i].origin {
                ConstraintOf::Check(id) => match board.checks[id.index()].severity {
                    Severity::Error => true,
                    Severity::Warning => self.with_warnings && !accepted(id),
                    Severity::Note => false,
                },
                _ => true,
            })
            .collect();
        // Each order's rows tried alone.
        let orders: Vec<OrderId> = self
            .group
            .vars
            .iter()
            .filter_map(|v| match v {
                Var::Order(o) => Some(*o),
                Var::Count(_) => None,
            })
            .collect();
        self.vars = self.group.vars.clone();
        self.index();
        let mut ranges = SearchDc::new(
            self.cx.program(),
            self.board,
            self.system,
            graph,
            self.netlist,
            sub,
        );
        let mut starved = Vec::new();
        for o in &orders {
            let p = self.position(Var::Order(*o));
            let n = self.domains.of(*o).rows.len();
            let mut live = Vec::new();
            for r in 0..n {
                netsmith_core::job::checkpoint();
                if self.cx.work.work + ranges.work().work > self.until {
                    self.stopped = true;
                    ranges.drain(self.cx);
                    return Err(Vec::new());
                }
                let saved = self.apply(p, r, sub);
                let patched = self.patched(graph, p);
                let g = patched.as_ref().unwrap_or(graph);
                if let Err((_, ci, v)) = self.consistent(p, g, &mut ranges, sub) {
                    self.refuse(*o, r, ci, v, g, &mut ranges, sub);
                } else {
                    live.push(r);
                }
                self.undo(p, saved, sub);
            }
            if live.is_empty() {
                starved.push(*o);
            }
            self.live.insert(*o, live);
        }
        if !starved.is_empty() {
            ranges.drain(self.cx);
            return Err(starved);
        }
        // Counts first, in path order; then the orders with the fewest rows left.
        let path = |v: &Var| self.group.vars.iter().position(|w| w == v);
        let mut vars = self.group.vars.clone();
        vars.sort_by_key(|v| match v {
            Var::Count(_) => (0, 0, path(v)),
            Var::Order(o) => (1, self.live[o].len(), path(v)),
        });
        self.vars = vars;
        self.index();
        self.unevaluated.clear();
        let out = self.solve(0, graph, &mut ranges, sub);
        ranges.drain(self.cx);
        match out {
            Ok(()) => Ok(()),
            Err(_) => Err(Vec::new()),
        }
    }

    /// The positions and the constraints of each variable.
    fn index(&mut self) {
        let n = self.vars.len();
        self.by_var = vec![Vec::new(); n];
        for &i in &self.active {
            for v in &self.groups.reads[i] {
                if let Some(p) = self.vars.iter().position(|w| w == v) {
                    self.by_var[p].push(i);
                }
            }
        }
        self.assigned = vec![false; n];
        self.value = vec![0; n];
        self.patches = vec![Vec::new(); n];
    }

    fn position(&self, v: Var) -> usize {
        self.vars.iter().position(|w| *w == v).unwrap_or(0)
    }

    /// The values of the variable at `p`, in the order they are tried.
    fn values(&self, p: usize) -> Vec<usize> {
        match self.vars[p] {
            Var::Order(o) => self.live.get(&o).cloned().unwrap_or_default(),
            Var::Count(a) => {
                let (lo, hi) = self.count_range(a);
                (lo as usize..=hi as usize).collect()
            }
        }
    }

    fn count_range(&self, a: AtomId) -> (u32, u32) {
        let c = self.count_of(a);
        let var = &self.board.counts[c.index()];
        (var.lo, var.hi.unwrap_or(OPEN_COUNT_CAP.max(var.lo)))
    }

    fn count_of(&self, a: AtomId) -> CountId {
        self.count_ids[&a]
    }

    /// Sets the variable at `p` to `value` in `sub`; what it replaced.
    fn apply(&mut self, p: usize, value: usize, sub: &mut AtomBox) -> Vec<(AtomId, Dom)> {
        self.assigned[p] = true;
        self.value[p] = value;
        let mut saved = Vec::new();
        let mut patches = Vec::new();
        match self.vars[p] {
            Var::Order(o) => {
                let d = self.domains.of(o);
                let row = &d.rows[value];
                for (a, dom) in d.doms(row) {
                    saved.push((a, std::mem::replace(&mut sub.doms[a.index()], dom)));
                }
                patches = row_patches(self.board, d, row, self.atom_node, Some(&self.groups.read));
            }
            Var::Count(a) => {
                let dom = Dom::Range(Iv::point(value as f64));
                saved.push((a, std::mem::replace(&mut sub.doms[a.index()], dom)));
            }
        }
        self.patches[p] = patches;
        saved
    }

    fn undo(&mut self, p: usize, saved: Vec<(AtomId, Dom)>, sub: &mut AtomBox) {
        for (a, dom) in saved.into_iter().rev() {
            sub.doms[a.index()] = dom;
        }
        self.assigned[p] = false;
        self.patches[p].clear();
    }

    /// `graph` with the patches of the variable at `p`, when it has any.
    fn patched(&self, graph: &Graph, p: usize) -> Option<Graph> {
        if self.patches[p].is_empty() {
            return None;
        }
        let mut g = graph.clone();
        for (n, node) in &self.patches[p] {
            g.nodes[n.index()] = node.clone();
        }
        Some(g)
    }

    /// Searches the variables from `depth`; the conflict when it finds nothing.
    fn solve(
        &mut self,
        depth: usize,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &mut AtomBox,
    ) -> Result<(), BTreeSet<usize>> {
        if depth == self.vars.len() {
            return Ok(());
        }
        let mut conflict: BTreeSet<usize> = BTreeSet::new();
        for value in self.values(depth) {
            if netsmith_core::job::spent() || self.cx.work.work + ranges.work().work > self.until {
                self.stopped = true;
                return Err((0..depth).collect());
            }
            netsmith_core::job::checkpoint();
            netsmith_core::job::spend();
            self.cx.work.trials += 1;
            let saved = self.apply(depth, value, sub);
            // A patch is of a curve, a text or an empty cell, which no DC parameter is: the
            // analysis of the unpatched graph answers for the patched one.
            let outcome = match self.patched(graph, depth) {
                Some(g) => self.step(depth, value, &g, ranges, sub),
                None => self.step(depth, value, graph, ranges, sub),
            };
            match outcome {
                Ok(()) => return Ok(()),
                Err(c) => {
                    self.undo(depth, saved, sub);
                    if !c.contains(&depth) {
                        return Err(c);
                    }
                    conflict.extend(c.into_iter().filter(|&x| x != depth));
                }
            }
            if self.stopped {
                return Err((0..depth).collect());
            }
        }
        Err(conflict)
    }

    /// Checks the value just made at `depth` and searches on: a conflict that holds `depth`
    /// when this value is refused.
    fn step(
        &mut self,
        depth: usize,
        value: usize,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &mut AtomBox,
    ) -> Result<(), BTreeSet<usize>> {
        if let Err((mut c, ci, v)) = self.consistent(depth, graph, ranges, sub) {
            self.last_fail = Some(ci);
            if let Var::Order(o) = self.vars[depth] {
                self.refuse(o, value, ci, v, graph, ranges, sub);
            }
            c.insert(depth);
            return Err(c);
        }
        self.solve(depth + 1, graph, ranges, sub)
    }

    /// Whether the choices made hold the constraints that read the variable at `p`.
    fn consistent(
        &mut self,
        p: usize,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &AtomBox,
    ) -> Result<(), Conflict> {
        for ci in self.by_var[p].clone() {
            let made: BTreeSet<usize> = self.groups.reads[ci]
                .iter()
                .filter_map(|v| self.vars.iter().position(|w| w == v))
                .filter(|&q| self.assigned[q])
                .collect();
            let all = made.len() == self.groups.reads[ci].len();
            let c = &graph.constraints[ci];
            // The sound refusal first, which is cheap: what it refuses fails exactly too.
            if let Some(v) = self.refute(ci, graph, ranges, sub) {
                return Err((made, ci, v));
            }
            if all {
                match judge_rel::judge(self.cx, graph, c, sub, ranges) {
                    Verdict::Fails | Verdict::Widened(_) => {
                        let v = self.refute(ci, graph, ranges, sub).unwrap_or(0.0);
                        return Err((made, ci, v));
                    }
                    Verdict::NotEvaluated(waits) => {
                        self.unevaluated.insert(ci, waits);
                    }
                    Verdict::Holds => {
                        self.unevaluated.remove(&ci);
                    }
                }
            }
        }
        Ok(())
    }

    /// Keeps a refusal of row `r` of `o` when it is its nearest yet, with its message.
    #[allow(clippy::too_many_arguments)]
    fn refuse(
        &mut self,
        o: OrderId,
        r: usize,
        ci: usize,
        violation: f64,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &AtomBox,
    ) {
        let row = self.domains.of(o).rows[r].at.clone();
        if self
            .refused
            .get(&o)
            .and_then(|m| m.get(&r))
            .is_some_and(|x| x.violation <= violation)
        {
            return;
        }
        let c = &graph.constraints[ci];
        let why = match &c.origin {
            ConstraintOf::Check(id) => {
                format!(
                    "its check fails: {}",
                    self.check_text(*id, graph, ranges, sub)
                )
            }
            _ => match judge_rel::report(self.cx, self.board, graph, c, sub, ranges) {
                (_, Some(d)) => d.message,
                _ => self.constraint_text(graph, c),
            },
        };
        self.refused.entry(o).or_default().insert(
            r,
            Refusal {
                row,
                filtered: false,
                violation,
                why,
            },
        );
    }

    /// A constraint in words, where it has no message of its own here.
    fn constraint_text(&self, graph: &Graph, c: &Constraint) -> String {
        constraint_words(self.cx, self.board, graph, c)
    }

    /// A check's message over `sub`, its `{expr}` parts printed as values as the judge prints
    /// them (09 4.5).
    fn check_text(
        &mut self,
        id: netsmith_elaborate::model::CheckId,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &AtomBox,
    ) -> String {
        let board = self.board;
        let program = self.cx.program();
        let check = &board.checks[id.index()];
        let mut lower = crate::judge::lower::Lower::new(board, graph, None);
        let reader = crate::judge::render::Reader {
            program,
            domains: None,
            found: None,
        };
        let mut out = String::new();
        for piece in &check.message {
            match piece {
                IPiece::Text(t) => out.push_str(t),
                IPiece::SelfPath(_) => {
                    out.push_str(&messages::self_path(program, board, check.inst))
                }
                IPiece::Expr(e) => {
                    out.push_str(&reader.expr(&mut lower, e, sub, ranges, &mut self.cx.work))
                }
            }
        }
        out
    }

    /// How far `c` is broken for every completion of the choices made, when it is: a sound
    /// refusal (design 4.4.5).
    fn refute(
        &mut self,
        ci: usize,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &AtomBox,
    ) -> Option<f64> {
        let c = graph.constraints[ci].clone();
        let (stated, ends) = self.stated_of(ci, graph, ranges, sub);
        let mut work = Work::default();
        // The refusal reads outer bounds only (`Refuter::side`), so the DC analysis solves
        // no points for inner ones: a constraint that reads a regulator's current, as a
        // header's rating reads what its pins carry (07 4.2.7), is refuted at the cost of the
        // runs alone.
        ranges.outer_only(true);
        let out = (|| {
            let frozen: HashMap<NodeId, Val>;
            {
                let mut ctx = Ctx::new(graph, sub, ranges, &mut work);
                // Inner ends first (ids rise from operands to what reads them), so an end
                // of an end reads the wide one.
                for &n in &ends {
                    if let Node::Math(_, args) = &graph.nodes[n.index()]
                        && let Some(&a) = args.first()
                        && let Some(b) = number(&ctx.over_box(a))
                    {
                        let wide = Val::Num(Bounds {
                            outer: b.outer,
                            inner: None,
                        });
                        ctx.frozen.insert(n, wide);
                    }
                }
                frozen = ctx.frozen.clone();
                if let Some(g) = c.guard
                    && truth_of(&ctx.over_box(g)) != Some(Truth::True)
                {
                    return None;
                }
            }
            let mut r = Refuter {
                graph,
                ranges,
                sub,
                stated: &stated,
                frozen: &frozen,
                work: &mut work,
                scratch: None,
            };
            match c.origin {
                ConstraintOf::Check(_) => r.condition(c.left),
                _ => r.relation(c.op, c.left, c.right),
            }
        })();
        ranges.outer_only(false);
        crate::dc::range::add(&mut self.cx.work, work);
        out
    }

    /// The ranged atoms that are not choices `ci` reads, and its `min`, `max` and `nominal`
    /// nodes.
    fn stated_of(
        &mut self,
        ci: usize,
        graph: &Graph,
        ranges: &mut SearchDc<'_>,
        sub: &AtomBox,
    ) -> (Vec<AtomId>, Vec<NodeId>) {
        if let Some(s) = self.stated.get(&ci) {
            return s.clone();
        }
        let c = &graph.constraints[ci];
        let mut roots = vec![c.left, c.right];
        roots.extend(c.guard);
        let mut work = Work::default();
        let mut atoms: BTreeSet<AtomId> = BTreeSet::new();
        {
            let mut ctx = Ctx::new(graph, sub, ranges, &mut work);
            for &n in &roots {
                atoms.extend(ctx.reads(n).iter().copied());
            }
        }
        crate::dc::range::add(&mut self.cx.work, work);
        let atoms: Vec<AtomId> = atoms
            .into_iter()
            .filter(|a| {
                !matches!(
                    graph.atoms[a.index()].kind,
                    AtomKind::Cell { .. } | AtomKind::Count(_) | AtomKind::Line(_)
                ) && matches!(sub.doms.get(a.index()), Some(Dom::Range(_)))
            })
            .collect();
        let mut ends = Vec::new();
        let mut seen = BTreeSet::new();
        let mut stack = roots;
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            let node = &graph.nodes[n.index()];
            if matches!(
                node,
                Node::Math(MathFn::Min | MathFn::Max | MathFn::Nominal, _)
            ) {
                ends.push(n);
            }
            stack.extend(children(node));
        }
        ends.sort();
        let s = (atoms, ends);
        self.stated.insert(ci, s.clone());
        s
    }

    /// Keeps the group's values: its picks and counts, its atoms and patches.
    fn keep(&mut self, found: &mut Found, sub: &mut AtomBox) {
        for p in 0..self.vars.len() {
            let value = self.value[p];
            match self.vars[p] {
                Var::Order(o) => {
                    let d = self.domains.of(o);
                    let row = &d.rows[value];
                    for (a, dom) in d.doms(row) {
                        sub.doms[a.index()] = dom;
                    }
                    // Every cell the row leaves empty or holds as a curve, a text or a
                    // variant, read by the search or not: the judge and the print read them.
                    found
                        .patches
                        .extend(row_patches(self.board, d, row, self.atom_node, None));
                    found.picks.push(d.pick(row));
                }
                Var::Count(a) => {
                    sub.doms[a.index()] = Dom::Range(Iv::point(value as f64));
                    let c = self.count_of(a);
                    for (i, var) in self.board.counts.iter().enumerate() {
                        let id = CountId::new(i);
                        if id == c || var.same_as == Some(c) {
                            found.counts.insert(id, value as u32);
                        }
                    }
                }
            }
        }
        found.picks.sort_by_key(|p| p.order);
        found.unevaluated.append(&mut self.unevaluated);
    }

    /// Reports the group's failure: its first starved order, or else the deepest order whose
    /// rows a constraint refused, with its nearest rows; for counts alone, the constraint
    /// that refused last.
    fn fail(&mut self, graph: &Graph, sub: &AtomBox, starved: &[OrderId]) {
        let orders: Vec<OrderId> = if starved.is_empty() {
            // The deepest order a constraint refused rows of, else the first.
            let orders: Vec<OrderId> = self
                .vars
                .iter()
                .filter_map(|v| match v {
                    Var::Order(o) => Some(*o),
                    Var::Count(_) => None,
                })
                .collect();
            orders
                .iter()
                .rev()
                .find(|o| self.refused.get(o).is_some_and(|m| !m.is_empty()))
                .or(orders.first())
                .copied()
                .into_iter()
                .collect()
        } else {
            // The first starved order, by path: the others wait on it.
            starved[..1].to_vec()
        };
        if orders.is_empty() {
            for &v in &self.vars {
                if let Var::Count(a) = v
                    && self.board.counts[self.count_of(a).index()].hi.is_none()
                {
                    let owner = self.board.counts[self.count_of(a).index()].owner;
                    let d = Diagnostic {
                        severity: Severity::Note,
                        ..Diagnostic::error(
                            OPEN_COUNT,
                            self.board.inst(owner).declared,
                            format!(
                                "`{}` was tried up to {OPEN_COUNT_CAP} members, and none held",
                                messages::inst_path(self.board, owner)
                            ),
                        )
                    };
                    self.cx.report(d);
                }
            }
            if let Some(ci) = self.last_fail {
                let mut ranges = SearchDc::new(
                    self.cx.program(),
                    self.board,
                    self.system,
                    graph,
                    self.netlist,
                    sub,
                );
                let c = &graph.constraints[ci];
                if let (_, Some(d)) =
                    judge_rel::report(self.cx, self.board, graph, c, sub, &mut ranges)
                    && !self.cx.diagnostics.contains(&d)
                {
                    self.cx.report(d);
                }
                ranges.drain(self.cx);
            }
            return;
        }
        for o in orders {
            let d = self.no_row(o);
            self.cx.report(d);
        }
    }

    /// S4 or S6 for `o`: its nearest rows, refused by the search or by a filter.
    fn no_row(&self, o: OrderId) -> Diagnostic {
        let (board, program) = (self.board, self.cx.program());
        let d = self.domains.of(o);
        let mut refusals: Vec<Refusal> = self
            .refused
            .get(&o)
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        for r in &d.refused {
            let (violation, why) = match &r.why {
                Why::Column {
                    column,
                    slot,
                    narrowed,
                } => {
                    let ty = &board.slot(*slot).ty;
                    let cell = r.row.cells.get(*column).and_then(|c| c.as_ref());
                    let violation = match (cell, narrowed) {
                        (Some(Value::Range(c)), Value::Range(n)) => {
                            nearest::outside(const_iv(c), const_iv(n))
                        }
                        _ => 1.0,
                    };
                    let cell = cell.map_or("empty".to_string(), |c| {
                        netsmith_semantics::display::value(program, c, ty)
                    });
                    (
                        violation,
                        format!(
                            "{} is {cell} in this row, and the board states {}",
                            messages::slot_path(program, board, *slot),
                            netsmith_semantics::display::value(program, narrowed, ty)
                        ),
                    )
                }
                Why::Package { pin, packages } => (
                    1.0,
                    format!(
                        "the board joins {}, which only {} {}",
                        messages::pin_path(program, board, *pin),
                        packages.iter().cloned().collect::<Vec<_>>().join(", "),
                        if packages.len() == 1 { "has" } else { "have" }
                    ),
                ),
            };
            refusals.push(Refusal {
                row: r.row.at.clone(),
                filtered: true,
                violation,
                why,
            });
        }
        let rows: Vec<(String, String)> = nearest::nearest(refusals, NEAREST)
            .into_iter()
            .map(|r| (self.mpn_of(d, &r.row), r.why))
            .collect();
        let order = &board.orders[o.index()];
        let inst = order.insts[0];
        let at: At = board.inst(inst).declared;
        match &order.rows {
            OrderRowsRef::Inline => Diagnostic::error(
                NO_ORDER_CODE,
                at,
                nearest::no_order_code(&program.def(order.table_of).name, &rows),
            ),
            OrderRowsRef::Catalog(family) => Diagnostic::error(
                NO_ROW,
                at,
                nearest::no_row(family, &messages::inst_path(board, inst), &rows),
            ),
        }
    }

    /// The `.mpn` of the row at `at` of `d`, kept or refused.
    fn mpn_of(&self, d: &OrderDomain, at: &crate::model::RowRef) -> String {
        let row = d
            .rows
            .iter()
            .chain(d.refused.iter().map(|r| &r.row))
            .find(|r| &r.at == at);
        row.and_then(|r| d.identity(r).1)
            .unwrap_or_else(|| "(a row with no .mpn)".to_string())
    }
}

/// What makes a row's curve, text, variant and empty cells known to the graph: the node of
/// each such cell's atom, and its value (the cell, or not given: an empty cell of an
/// `optional` member with no default, 08 4.1.5). With `read`, only the atoms it holds.
fn row_patches(
    board: &Board,
    d: &OrderDomain,
    row: &crate::model::Row,
    atom_node: &HashMap<AtomId, NodeId>,
    read: Option<&BTreeSet<AtomId>>,
) -> Vec<(NodeId, Node)> {
    let order = &board.orders[d.order.index()];
    let mut out = Vec::new();
    for (j, atom) in d.atoms.iter().enumerate() {
        let Some(a) = atom else { continue };
        if read.is_some_and(|read| !read.contains(a)) {
            continue;
        }
        let Some(&n) = atom_node.get(a) else { continue };
        match row.cells.get(j) {
            // A curve, a text or a variant as the row has it: the box holds a text or a
            // variant only as a state's index.
            Some(Some(
                v @ (Value::Curve(..) | Value::Text(_) | Value::Variant(..) | Value::Variants(..)),
            )) => out.push((n, Node::Const(v.clone()))),
            Some(None) | None => {
                let slot: Option<SlotId> = order
                    .columns
                    .iter()
                    .find_map(|c| c.get(j).copied().flatten());
                if slot.is_some_and(|s| board.slot(s).optional) {
                    out.push((n, Node::Absent));
                }
            }
            _ => {}
        }
    }
    out
}

fn const_iv(r: &netsmith_semantics::consts::ConstRange) -> Iv {
    Iv::new(
        r.lo.unwrap_or(f64::NEG_INFINITY),
        r.hi.unwrap_or(f64::INFINITY),
    )
}

/// A constraint in words, for a refused row's `because`: a check's message pieces, a
/// relation printed with board paths.
fn constraint_words(cx: &Cx<'_>, board: &Board, graph: &Graph, c: &Constraint) -> String {
    let program = cx.program();
    match &c.origin {
        ConstraintOf::Check(id) => {
            let check = &board.checks[id.index()];
            let text: String = check
                .message
                .iter()
                .map(|p| match p {
                    IPiece::Text(t) => t.clone(),
                    IPiece::Expr(e) => messages::expr(program, board, e),
                    IPiece::SelfPath(_) => messages::self_path(program, board, check.inst),
                })
                .collect();
            format!("its check fails: {text}")
        }
        ConstraintOf::Relation(rel) | ConstraintOf::Agreement { rel: Some(rel), .. } => {
            let r = &board.relations[rel.index()];
            let (left, right) = messages::sides(program, board, &r.left, &r.right);
            format!("{left} {} {right} does not hold", op_word(r.op))
        }
        ConstraintOf::Requirement(req) => format!(
            "{} is outside what the board states",
            messages::slot_path(program, board, req.slot)
        ),
        ConstraintOf::Agreement {
            quantity,
            rel: None,
        } => format!(
            "the values of {} do not agree",
            quantity_path(cx, board, *quantity, graph)
        ),
    }
}

/// A constraint named in a note: a relation by its text, a requirement or an agreement by
/// the member it is on, a check by its message.
fn constraint_name(cx: &Cx<'_>, board: &Board, graph: &Graph, c: &Constraint) -> String {
    let program = cx.program();
    match &c.origin {
        ConstraintOf::Check(id) => {
            let check = &board.checks[id.index()];
            let text: String = check
                .message
                .iter()
                .map(|p| match p {
                    IPiece::Text(t) => t.clone(),
                    IPiece::Expr(e) => messages::expr(program, board, e),
                    IPiece::SelfPath(_) => messages::self_path(program, board, check.inst),
                })
                .collect();
            format!("the check \"{text}\"")
        }
        ConstraintOf::Relation(rel) | ConstraintOf::Agreement { rel: Some(rel), .. } => {
            let r = &board.relations[rel.index()];
            let (left, right) = messages::sides(program, board, &r.left, &r.right);
            format!("`{left} {} {right}`", op_word(r.op))
        }
        ConstraintOf::Requirement(req) => format!(
            "what the board states of `{}`",
            messages::slot_path(program, board, req.slot)
        ),
        ConstraintOf::Agreement {
            quantity,
            rel: None,
        } => format!(
            "the agreement of `{}`",
            quantity_path(cx, board, *quantity, graph)
        ),
    }
}

fn quantity_path(cx: &Cx<'_>, board: &Board, q: crate::model::QId, graph: &Graph) -> String {
    match graph.quantities[q.index()].slots.first() {
        Some(&s) => messages::slot_path(cx.program(), board, s),
        None => "a member".to_string(),
    }
}

fn op_word(op: RelOp) -> &'static str {
    match op {
        RelOp::AtMost => "<=",
        RelOp::AtLeast => ">=",
        RelOp::Equate => "==",
        RelOp::Narrow => "&=",
        RelOp::Default => "?=",
    }
}

/// Whether `x <= y`: the outer bounds compare exactly.
fn at_most(x: f64, y: f64) -> bool {
    x <= y
}

/// The sound refusal of one constraint at the choices made (design 4.4.5).
struct Refuter<'r, 'g, 'x> {
    graph: &'g Graph,
    ranges: &'r mut SearchDc<'x>,
    sub: &'r AtomBox,
    stated: &'r [AtomId],
    frozen: &'r HashMap<NodeId, Val>,
    work: &'r mut Work,
    /// A copy of `sub` that [`Refuter::at`] sets to each point and puts back: one copy for a
    /// refusal, not one for each point it tries (issue #1883).
    scratch: Option<AtomBox>,
}

/// A point of the stated ranges: the atoms of `sub` it sets, by index, and the value each
/// takes. Empty for `sub` itself.
type Point = Vec<(usize, f64)>;

impl Refuter<'_, '_, '_> {
    /// The outer bound of `node` over `sub`.
    fn side(&mut self, node: NodeId, sub: &AtomBox) -> Option<Iv> {
        let mut ctx = Ctx::new(self.graph, sub, self.ranges, self.work);
        ctx.frozen = self.frozen.clone();
        let v = ctx.over_box(node);
        number(&v)
            .map(|b| b.outer)
            .filter(|x| !x.lo.is_nan() && !x.hi.is_nan())
    }

    /// `f` over `sub` with `point` set, in place in the scratch copy, which is put back after.
    fn at<T>(&mut self, point: &Point, f: impl FnOnce(&mut Self, &AtomBox) -> T) -> T {
        if point.is_empty() {
            let sub = self.sub;
            return f(self, sub);
        }
        let mut b = self.scratch.take().unwrap_or_else(|| self.sub.clone());
        for &(i, x) in point {
            b.doms[i] = Dom::Range(Iv::point(x));
        }
        let out = f(self, &b);
        for &(i, _) in point {
            b.doms[i].clone_from(&self.sub.doms[i]);
        }
        self.scratch = Some(b);
        out
    }

    /// The outer bound of `node` at `point`.
    fn side_at(&mut self, node: NodeId, point: &Point) -> Option<Iv> {
        self.at(point, |r, b| r.side(node, b))
    }

    /// The points of the stated ranges to try for `node`: the one that raises it (`up`) or
    /// lowers it, by its derivatives, and the all-low and all-high corners.
    fn points(&mut self, node: NodeId, up: bool) -> Vec<Point> {
        let mut out = Vec::new();
        if self.stated.is_empty() {
            out.push(Point::new());
            return out;
        }
        let grad = crate::num::ad::gradient(self.graph, node, self.sub, self.ranges, self.work);
        let grad: BTreeMap<AtomId, Iv> = grad.grad.into_iter().collect();
        let corner = |pick: &dyn Fn(AtomId, Iv) -> f64| {
            let mut p = Point::new();
            for &a in self.stated {
                if let Some(Dom::Range(r)) = self.sub.doms.get(a.index())
                    && r.lo.is_finite()
                    && r.hi.is_finite()
                {
                    p.push((a.index(), pick(a, *r)));
                }
            }
            p
        };
        out.push(corner(&|a, r| match grad.get(&a) {
            Some(g) if g.lo >= 0.0 => {
                if up {
                    r.hi
                } else {
                    r.lo
                }
            }
            Some(g) if g.hi <= 0.0 => {
                if up {
                    r.lo
                } else {
                    r.hi
                }
            }
            _ => r.mid(),
        }));
        out.push(corner(&|_, r| r.lo));
        out.push(corner(&|_, r| r.hi));
        out.dedup();
        out
    }

    /// A relation `left op right`.
    fn relation(&mut self, op: RelOp, left: NodeId, right: NodeId) -> Option<f64> {
        match op {
            RelOp::AtMost => self.bound(left, right),
            RelOp::AtLeast => self.bound(right, left),
            RelOp::Narrow | RelOp::Default => {
                let sub = self.sub;
                let r = self.side(right, sub)?;
                if let Some(x) = self.side(left, sub)
                    && at_most(r.lo, x.lo)
                    && at_most(x.hi, r.hi)
                {
                    return None;
                }
                let mut worst: Option<f64> = None;
                for up in [true, false] {
                    for p in self.points(left, up) {
                        let Some(x) = self.side_at(left, &p) else {
                            continue;
                        };
                        if !at_most(x.lo, r.hi) || !at_most(r.lo, x.hi) {
                            let v = nearest::outside(x, r);
                            worst = Some(worst.map_or(v, |w: f64| w.max(v)));
                        }
                    }
                }
                worst
            }
            RelOp::Equate => {
                let sub = self.sub;
                let (l, r) = (self.side(left, sub)?, self.side(right, sub)?);
                (!at_most(l.lo, r.hi) || !at_most(r.lo, l.hi)).then(|| nearest::outside(l, r))
            }
        }
    }

    /// `low <= high` fails for every completion: a point where `low` is surely above what
    /// `high` is surely below at another.
    fn bound(&mut self, low: NodeId, high: NodeId) -> Option<f64> {
        // Over the whole box first: what holds there holds at every point of it.
        let sub = self.sub;
        if let (Some(a), Some(b)) = (self.side(low, sub), self.side(high, sub))
            && at_most(a.hi, b.lo)
        {
            return None;
        }
        let mut l = f64::NEG_INFINITY;
        for p in self.points(low, true) {
            if let Some(x) = self.side_at(low, &p) {
                l = l.max(x.lo);
            }
        }
        let mut u = f64::INFINITY;
        for p in self.points(high, false) {
            if let Some(x) = self.side_at(high, &p) {
                u = u.min(x.hi);
            }
        }
        let scale = self.side(high, sub).unwrap_or(Iv::point(u));
        let sides = l.is_finite() && u.is_finite() && !at_most(l, u);
        // At each point (04 4.3.1): the difference must break it for every completion too,
        // or an atom read on both sides would refuse a row the relation keeps.
        match self.difference(low, high) {
            None if sides => Some(nearest::above(l, u, scale)),
            None => None,
            Some(d) if d > 0.0 => Some(if sides {
                nearest::above(l, u, scale)
            } else {
                nearest::above(d, 0.0, scale)
            }),
            Some(_) => None,
        }
    }

    /// How far `low - high` is surely above zero for every completion, at the point of the
    /// stated ranges that raises it most: from the graph's difference node of the pair, in
    /// either order. `None` where the graph has none.
    fn difference(&mut self, low: NodeId, high: NodeId) -> Option<f64> {
        if let Some(&d) = self.graph.differences.get(&(low, high)) {
            let mut most = f64::NEG_INFINITY;
            for p in self.points(d, true) {
                if let Some(x) = self.side_at(d, &p) {
                    most = most.max(x.lo);
                }
            }
            return Some(most);
        }
        let &d = self.graph.differences.get(&(high, low))?;
        let mut least = f64::INFINITY;
        for p in self.points(d, false) {
            if let Some(x) = self.side_at(d, &p) {
                least = least.min(x.hi);
            }
        }
        Some(-least)
    }

    /// A check's condition, which must be true.
    fn condition(&mut self, cond: NodeId) -> Option<f64> {
        match self.graph.nodes[cond.index()].clone() {
            Node::Bin(BinOp::Le | BinOp::Lt, a, b) => self.bound(a, b),
            Node::Bin(BinOp::Ge | BinOp::Gt, a, b) => self.bound(b, a),
            Node::Bin(BinOp::And, a, b) => self.condition(a).or_else(|| self.condition(b)),
            _ => {
                let mut ctx = Ctx::new(self.graph, self.sub, self.ranges, self.work);
                ctx.frozen = self.frozen.clone();
                if truth_of(&ctx.over_box(cond)) == Some(Truth::True) {
                    return None;
                }
                for p in self.points(cond, false) {
                    let truth = self.at(&p, |r, b| {
                        let mut ctx = Ctx::new(r.graph, b, r.ranges, r.work);
                        ctx.frozen = r.frozen.clone();
                        truth_of(&ctx.over_box(cond))
                    });
                    if truth == Some(Truth::False) {
                        return Some(1.0);
                    }
                }
                None
            }
        }
    }
}

/// The findings after the picks (04 4.5.1, 4.5.4).
fn notes(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    domains: &Domains,
    groups: &Groups,
    found: &Found,
) {
    let note = |rule, at, message: String| Diagnostic {
        severity: Severity::Note,
        ..Diagnostic::error(rule, at, message)
    };
    for pick in &found.picks {
        let o = pick.order;
        let d = domains.of(o);
        let Some(row) = d.rows.iter().find(|r| r.at == pick.row) else {
            continue;
        };
        let inst = board.orders[o.index()].insts[0];
        let path = messages::inst_path(board, inst);
        let at = board.inst(inst).declared;
        let reads = |vars: &Vec<Var>| vars.contains(&Var::Order(o));
        let valued =
            d.atoms.iter().enumerate().any(|(j, a)| {
                a.is_some() && matches!(row.cells.get(j), Some(Some(Value::Range(_))))
            });
        if valued && !groups.reads.iter().any(reads) {
            cx.report(note(
                UNLIMITED,
                at,
                format!(
                    "nothing limits the pick of `{path}`: it took {}; any row would do",
                    pick.mpn
                ),
            ));
            continue;
        }
        let Some((&ci, waits)) = found
            .unevaluated
            .iter()
            .find(|(ci, _)| reads(&groups.reads[**ci]))
        else {
            continue;
        };
        let program = cx.program();
        let waits: Vec<String> = waits
            .iter()
            .map(|s| messages::slot_path(program, board, *s))
            .collect();
        let waits = if waits.is_empty() {
            "a member it reads has no value".to_string()
        } else {
            format!(
                "{} {} no value",
                waits.join(", "),
                if waits.len() == 1 { "has" } else { "have" }
            )
        };
        let what = constraint_name(cx, board, graph, &graph.constraints[ci]);
        cx.report(note(
            UNEVALUATED,
            at,
            format!("`{path}` was picked while {what} is not evaluated: {waits}"),
        ));
    }
}
