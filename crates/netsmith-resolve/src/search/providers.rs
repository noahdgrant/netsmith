//! Providers (06 4.3.2; 13 4.4; design 4.2): the contract view first; then each open key's
//! candidates in the order of the lock, then the preferred list, then std's and the project's
//! order, each pruned on its elaboration and its static relations, recursing into nested keys;
//! the first whose leaf holds wins; and row S3, no provider that works
//! (`messages::NO_PROVIDER`), nearest first.
//!
//! - **The contract view** is `Choices::none()`. A board with no open key is that one leaf.
//!   A generic member whose one provider is a part opens no key (elaboration builds that part,
//!   `netsmith_elaborate`'s `choices.rs`), so std's catalog part of a family is no trial and no
//!   entry of the lock's providers, and its failures are its own, not S3's.
//!   Otherwise, a static relation the contract view already breaks fails every provider. When
//!   it is a statement of the generic's member or reads one of its members (the board against
//!   the generic's own relations), S3 says so, with none tried; else it is the design's own,
//!   and its own message (S1 or S2) is reported, with no provider tried.
//! - **The order** of the keys: the first open key by instance path, then by the order the run
//!   reached them. Each key's candidates: the lock's provider first (13 4.6.3), then those
//!   the project's preferred list names, by the first entry that names a row of theirs (13
//!   4.4.3; the owner's decision of 2026-12-22), then the program's order of definitions
//!   (`ChoicePoint::candidates`).
//! - **Pruning** (design 4.2 step 2). A candidate's elaboration with an error fails it, with
//!   that error. Then its static relations (those that read no row's cell, count or line, and
//!   no DC quantity) are judged over its box; the first that fails, in constraint order, is
//!   its failure, with its own message (S1 or S2 form) and its normalised violation
//!   (`nearest`). A candidate that passes is recursed into while keys are open, and at the
//!   leaf the value search runs: a leaf with an error fails, with its first error (in source
//!   order), ranked after every failure with a violation.
//! - **S3** is reported at the outermost key whose candidates all fail. Each assignment of
//!   that key's subtree is spelled with its type arguments (`Buck<Zbuck>`), and a provider's
//!   own generic members after it (`Buck<Zbuck> with .reg.x: Foo`); one line per spelling, its
//!   nearest failure, nearest first, ties by the order tried: ``no provider of BuckConverter
//!   works for .reg: the nearest, Buck<Zbuck>, fails because …; Buck<Zbuck2> fails because
//!   …``. With every provider failing, the resolve is the contract view, with no picks.
//! - **A failure no provider changes.** When two or more assignments were tried and every one
//!   failed at its leaf with the same errors (a part's rows, a check of the design), those
//!   errors are reported as they are, in place of S3: the generic is not to blame.
//! - **Work.** Each candidate is a trial (`Work::trials`, `job::spend`) after a
//!   `job::checkpoint`, and each `Elaborator::run` that did work is one
//!   `Work::elaborations`. Once `job::spent()`, no further candidate is tried.
//!
//! Awaiting the owner's review: every word of S3 after its prefix (`the nearest, X, fails
//! because …; Y fails because …`, `every provider fails because …`, ` with .reg.x: Foo`,
//! `its elaboration fails: …`).
//!
//! This file belongs to P10 (wave E).

use netsmith_elaborate::model::{Board, IExpr, InstId, InstPath, RelId, SlotId};
use netsmith_elaborate::{ChoiceKey, ChoicePoint, ChoiceSlot, Choices, Elaborated, Elaborator};
use netsmith_semantics::diag::{Diagnostic, Severity};
use netsmith_semantics::ir::RelOp;

use crate::eval::exact::{BUDGET, exact_bounds};
use crate::eval::judge_rel::{self, initial_box, is_static};
use crate::lock::{choice_key, def_path};
use crate::messages::NO_PROVIDER;
use crate::model::{ConstraintOf, Graph, NoDc, Verdict};
use crate::search::nearest;
use crate::{Cx, Leaf};

/// The providers chosen, their elaboration, and its leaf.
pub(crate) struct Chosen {
    pub choices: Choices,
    pub elaborated: Elaborated,
    pub leaf: Leaf,
}

/// Searches the provider assignments of the unit through `elaborator`, solving each with
/// `leaf`.
pub(crate) fn search(
    cx: &mut Cx<'_>,
    elaborator: &mut Elaborator<'_>,
    leaf: &mut dyn FnMut(&mut Cx<'_>, &Elaborated) -> Leaf,
) -> Chosen {
    let mut s = Search { elaborator, leaf };
    let choices = Choices::none();
    let contract = s.elaborate(cx, &choices);
    if contract.open.is_empty() || !contract.is_ok() {
        let leaf = (s.leaf)(cx, &contract);
        let chosen = Chosen {
            choices,
            elaborated: contract,
            leaf,
        };
        crate::lock::notes(cx, &chosen.choices, &chosen.elaborated, &chosen.leaf);
        return chosen;
    }
    let point = first_open(&contract).clone();
    let generic = cx.program().def(point.generic).name.clone();
    let path = point.key.inst.dotted();
    let found = match static_failure(cx, &contract) {
        Some(f) if !f.reads_under(&contract.board, &point.key.inst) => {
            // The design breaks it whatever the provider: it is reported as it is.
            cx.report(f.diagnostic);
            return Chosen {
                choices,
                elaborated: contract,
                leaf: Leaf::default(),
            };
        }
        Some(f) => Err(Fail::Contract(f.failure.why)),
        None => s.node(cx, choices.clone(), contract.clone()),
    };
    match found {
        Ok(chosen) => {
            crate::lock::notes(cx, &chosen.choices, &chosen.elaborated, &chosen.leaf);
            chosen
        }
        Err(Fail::Tried(tried)) if same_leaf_errors(&tried).is_some() => {
            // No provider changes the failure: it is the design's own, not the generic's.
            for d in same_leaf_errors(&tried).unwrap_or_default() {
                cx.report(d.clone());
            }
            Chosen {
                choices,
                elaborated: contract,
                leaf: Leaf::default(),
            }
        }
        Err(fail) => {
            let rest = match fail {
                Fail::Contract(why) => format!("every provider fails because {why}"),
                Fail::Tried(mut tried) => {
                    let program = cx.program();
                    let spelled: Vec<(String, f64, String)> = tried
                        .drain(..)
                        .map(|t| (spell(program, &point.key, &t.choices), t.violation, t.why))
                        .collect();
                    nearest::listing(&rank(spelled))
                }
            };
            cx.report(Diagnostic::error(
                NO_PROVIDER,
                point.at,
                format!("no provider of {generic} works for {path}: {rest}"),
            ));
            Chosen {
                choices,
                elaborated: contract,
                leaf: Leaf::default(),
            }
        }
    }
}

/// The search's state: the elaborator and the leaf solver.
struct Search<'s, 'p, 'l> {
    elaborator: &'s mut Elaborator<'p>,
    leaf: &'l mut dyn FnMut(&mut Cx<'_>, &Elaborated) -> Leaf,
}

/// Why an assignment failed.
enum Fail {
    /// The contract view breaks a static relation: every provider fails.
    Contract(String),
    /// Every assignment tried failed, each with its first failure.
    Tried(Vec<Tried>),
}

/// One complete or pruned assignment that failed.
struct Tried {
    choices: Choices,
    violation: f64,
    why: String,
    /// The errors of its leaf, where the leaf's design failed.
    leaf: Option<Vec<Diagnostic>>,
}

/// A failure: its normalised violation (infinite where none is known), its words, and the
/// errors of the leaf, where the leaf's design failed.
struct Failure {
    violation: f64,
    why: String,
    leaf: Option<Vec<Diagnostic>>,
}

impl Tried {
    fn of(choices: Choices, f: Failure) -> Tried {
        Tried {
            choices,
            violation: f.violation,
            why: f.why,
            leaf: f.leaf,
        }
    }
}

/// The errors every assignment tried failed with at its leaf, when there are two or more and
/// all failed there with the same errors: a failure no provider changes.
fn same_leaf_errors(tried: &[Tried]) -> Option<&[Diagnostic]> {
    let first = tried.first()?.leaf.as_deref()?;
    (tried.len() >= 2 && tried.iter().all(|t| t.leaf.as_deref() == Some(first))).then_some(first)
}

impl Search<'_, '_, '_> {
    /// Elaborates with `choices`, counting the run when it did work.
    fn elaborate(&mut self, cx: &mut Cx<'_>, choices: &Choices) -> Elaborated {
        let before = self.elaborator.work();
        let done = self.elaborator.run(choices);
        if self.elaborator.work() != before {
            cx.work.elaborations += 1;
        }
        done
    }

    /// The first assignment below `choices` (whose elaboration is `el`, with keys open) that
    /// holds, or every failure.
    fn node(&mut self, cx: &mut Cx<'_>, choices: Choices, el: Elaborated) -> Result<Chosen, Fail> {
        let point = first_open(&el).clone();
        let mut tried = Vec::new();
        for def in ordered(cx, &el, &point) {
            if netsmith_core::job::spent() {
                break;
            }
            netsmith_core::job::checkpoint();
            netsmith_core::job::spend();
            cx.work.trials += 1;
            let next = choices.clone().with(point.key.clone(), def);
            let done = self.elaborate(cx, &next);
            if let Some(f) = elaboration_failure(&done) {
                tried.push(Tried::of(next, f));
                continue;
            }
            if let Some(f) = static_failure(cx, &done) {
                tried.push(Tried::of(next, f.failure));
                continue;
            }
            if done.open.is_empty() {
                match self.solve(cx, &done) {
                    Ok(leaf) => {
                        return Ok(Chosen {
                            choices: next,
                            elaborated: done,
                            leaf,
                        });
                    }
                    Err(f) => tried.push(Tried::of(next, f)),
                }
                continue;
            }
            match self.node(cx, next.clone(), done.clone()) {
                Ok(chosen) => return Ok(chosen),
                Err(Fail::Tried(below)) => tried.extend(below),
                Err(Fail::Contract(why)) => tried.push(Tried {
                    choices: next,
                    violation: f64::INFINITY,
                    why,
                    leaf: None,
                }),
            }
        }
        Err(Fail::Tried(tried))
    }

    /// Solves a leaf. Its diagnostics are kept only when it holds.
    fn solve(&mut self, cx: &mut Cx<'_>, el: &Elaborated) -> Result<Leaf, Failure> {
        let before = std::mem::take(&mut cx.diagnostics);
        let leaf = (self.leaf)(cx, el);
        let mut mine = std::mem::replace(&mut cx.diagnostics, before);
        netsmith_semantics::diag::sort(&mut mine);
        match mine.iter().find(|d| d.severity == Severity::Error) {
            None => {
                cx.diagnostics.extend(mine);
                Ok(leaf)
            }
            Some(d) => Err(Failure {
                violation: f64::INFINITY,
                why: d.message.clone(),
                leaf: Some(
                    mine.iter()
                        .filter(|d| d.severity == Severity::Error)
                        .cloned()
                        .collect(),
                ),
            }),
        }
    }
}

/// The open key the search decides next: the first by instance path, then by the order the
/// run reached it.
fn first_open(el: &Elaborated) -> &ChoicePoint {
    el.open
        .iter()
        .enumerate()
        .min_by(|(i, a), (j, b)| a.key.inst.cmp(&b.key.inst).then(i.cmp(j)))
        .map(|(_, p)| p)
        .expect("a key is open")
}

/// The candidates of `point`, the lock's first (13 4.6.3), then those the project's preferred
/// list names (13 4.4.3), in its order, then in the program's order.
fn ordered(
    cx: &Cx<'_>,
    el: &Elaborated,
    point: &ChoicePoint,
) -> Vec<netsmith_semantics::ids::DefId> {
    let program = cx.program();
    let locked = cx.project.lock.and_then(|l| {
        let name = choice_key(program, &el.board, &point.key)?;
        l.providers.get(&name)
    });
    let mut out = point.candidates.clone();
    if !cx.project.prefs.preferred.is_empty() {
        // A stable sort: the program's order stays among equals.
        out.sort_by_cached_key(|&d| preferred_rank(cx, d));
    }
    if let Some(locked) = locked
        && let Some(k) = out.iter().position(|&d| def_path(program, d) == *locked)
    {
        let d = out.remove(k);
        out.insert(0, d);
    }
    out
}

/// Where a provider ranks in the project's preferred list: the first entry that names one of
/// its order's rows (by `.mpn`, and by `.manufacturer` where the entry gives one); past the
/// end for a provider with no row it names, or no order.
fn preferred_rank(cx: &Cx<'_>, def: netsmith_semantics::ids::DefId) -> usize {
    use netsmith_semantics::ir::{OrderRows, Origin, Step, Value};
    let program = cx.program();
    let preferred = &cx.project.prefs.preferred;
    let Some(table) = &program.def(def).order else {
        return preferred.len();
    };
    let builtin = |name: &str| {
        table.columns.iter().position(|c| match c.steps.as_slice() {
            [Step::Member(d, m)] => {
                let m = program.member(*d, *m);
                m.name == name && matches!(m.origin, Origin::BuiltIn)
            }
            _ => false,
        })
    };
    let (Some(mpn), maker) = (builtin("mpn"), builtin("manufacturer")) else {
        return preferred.len();
    };
    let rows: Vec<Vec<Option<Value>>> = match &table.rows {
        OrderRows::Inline(rows) => rows.iter().map(|r| r.cells.clone()).collect(),
        OrderRows::Catalog(family) => netsmith_semantics::load_rows(cx.project.checked, family)
            .0
            .into_iter()
            .map(|r| r.cells)
            .collect(),
    };
    let text = |cells: &[Option<Value>], j: Option<usize>| match j.and_then(|j| cells.get(j)) {
        Some(Some(Value::Text(t))) => Some(t.clone()),
        _ => None,
    };
    rows.iter()
        .filter_map(|cells| {
            let (m, p) = (text(cells, maker), text(cells, Some(mpn))?);
            preferred
                .iter()
                .position(|(pm, pp)| *pp == p && (pm.is_none() || *pm == m))
        })
        .min()
        .unwrap_or(preferred.len())
}

/// An elaboration's first error, as a failure with no violation.
fn elaboration_failure(el: &Elaborated) -> Option<Failure> {
    let d = el
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)?;
    Some(Failure {
        violation: f64::INFINITY,
        why: format!("its elaboration fails: {}", d.message),
        leaf: None,
    })
}

/// A static relation that fails: the failure, its diagnostic, and the relation.
struct Static {
    failure: Failure,
    diagnostic: Diagnostic,
    rel: Option<RelId>,
}

impl Static {
    /// Whether the relation is a statement of an instance at or below `inst`, or reads a
    /// member of one; a constraint that is no relation is taken to.
    fn reads_under(&self, board: &Board, inst: &InstPath) -> bool {
        let Some(rel) = self.rel else { return true };
        let below = format!("{}.", inst.0);
        let under = |i: InstId| {
            let p = &board.inst(i).path.0;
            p == &inst.0 || p.starts_with(&below)
        };
        let r = &board.relations[rel.index()];
        if under(r.written.scope) {
            return true;
        }
        fn slots(e: &IExpr, out: &mut Vec<SlotId>) {
            if let IExpr::Slot(s) = e {
                out.push(*s);
            }
            for c in crate::judge::checks::children(e) {
                slots(c, out);
            }
        }
        let mut read = Vec::new();
        slots(&r.left, &mut read);
        slots(&r.right, &mut read);
        read.iter().any(|&s| under(board.slot(s).owner))
    }
}

/// The first static relation of `el` that fails over its own box, with its message and its
/// normalised violation: one that reads no row's cell, count or line and no DC quantity (with
/// no DC, every such read is every atom of the box). What this reports is not kept: the leaf
/// reports its own.
fn static_failure(cx: &mut Cx<'_>, el: &Elaborated) -> Option<Static> {
    let board = &el.board;
    let before = std::mem::take(&mut cx.diagnostics);
    let pins = crate::search::lines::assign(cx, board);
    let mut graph = crate::graph::build(cx, board, el.system.as_ref(), &pins);
    let domains = crate::search::domains::domains(cx, board, &graph);
    domains.fill(&mut graph);
    cx.diagnostics = before;
    let sub = initial_box(&graph);
    let mut dc = NoDc;
    for c in &graph.constraints {
        if matches!(c.origin, ConstraintOf::Check(_)) || !is_static(&graph, c, &sub, &mut dc) {
            continue;
        }
        let (verdict, d) = judge_rel::report(cx, board, &graph, c, &sub, &mut dc);
        if !matches!(verdict, Verdict::Fails | Verdict::Widened(_)) {
            continue;
        }
        let Some(d) = d else { continue };
        let rel = match &c.origin {
            ConstraintOf::Relation(rel) | ConstraintOf::Agreement { rel: Some(rel), .. } => {
                Some(*rel)
            }
            ConstraintOf::Requirement(req) => Some(req.rel),
            _ => None,
        };
        return Some(Static {
            failure: Failure {
                violation: violation(cx, &graph, c, &sub),
                why: d.message.clone(),
                leaf: None,
            },
            diagnostic: d,
            rel,
        });
    }
    None
}

/// How far a failing constraint is broken, normalised (design 4.4.6), from its sides' outer
/// bounds.
fn violation(
    cx: &mut Cx<'_>,
    graph: &Graph,
    c: &crate::model::Constraint,
    sub: &crate::model::AtomBox,
) -> f64 {
    let mut side = |n| exact_bounds(graph, n, sub, &mut NoDc, &mut cx.work, BUDGET).outer;
    let (l, r) = (side(c.left), side(c.right));
    let v = match c.op {
        RelOp::AtMost => nearest::above(l.hi, r.lo, r),
        RelOp::AtLeast => nearest::above(r.hi, l.lo, l),
        _ => nearest::outside(l, r),
    };
    if v.is_finite() { v } else { f64::INFINITY }
}

/// One line per spelling, its nearest failure, nearest first, ties by the order tried.
fn rank(tried: Vec<(String, f64, String)>) -> Vec<(String, String)> {
    let mut best: Vec<(usize, String, f64, String)> = Vec::new();
    for (i, (spelling, v, why)) in tried.into_iter().enumerate() {
        match best.iter_mut().find(|b| b.1 == spelling) {
            Some(b) if v < b.2 => {
                b.2 = v;
                b.3 = why;
            }
            Some(_) => {}
            None => best.push((i, spelling, v, why)),
        }
    }
    best.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    best.into_iter().map(|(_, s, _, w)| (s, w)).collect()
}

/// The assignment of `key`'s subtree in `choices`, spelled as a source writes it: the
/// provider with its type arguments (`Buck<Zbuck>`), and each provider chosen for a member
/// below it after (` with .reg.x: Foo`).
fn spell(program: &netsmith_semantics::Program, key: &ChoiceKey, choices: &Choices) -> String {
    let name = |d| program.def(d).name.clone();
    let args = |inst: &netsmith_elaborate::model::InstPath| -> Vec<String> {
        choices
            .picks
            .iter()
            .filter(|(k, _)| &k.inst == inst && matches!(k.slot, ChoiceSlot::Arg(_)))
            .map(|(_, &d)| name(d))
            .collect()
    };
    let with_args = |inst, d| {
        let a = args(inst);
        if a.is_empty() {
            name(d)
        } else {
            format!("{}<{}>", name(d), a.join(", "))
        }
    };
    let mut out = match (key.slot, choices.get(key)) {
        (ChoiceSlot::Provider, Some(d)) => with_args(&key.inst, d),
        (ChoiceSlot::Arg(_), Some(d)) => name(d),
        (_, None) => return String::new(),
    };
    let below = format!("{}.", key.inst.0);
    for (k, &d) in &choices.picks {
        if k.slot == ChoiceSlot::Provider && k.inst.0.starts_with(&below) {
            out.push_str(&format!(
                " with {}: {}",
                k.inst.dotted(),
                with_args(&k.inst, d)
            ));
        }
    }
    out
}
