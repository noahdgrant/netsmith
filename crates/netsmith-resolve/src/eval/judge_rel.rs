//! Relations and requirements judged over a box (04 4.1–4.3; 01 4.1; 11 4.1.4, 4.3.1;
//! design 2.9): one holds when its outer bounds meet it, fails when its inner bounds already
//! break it, and between the two fails on a widening; a guarded one is judged where its guard
//! may be true. Its messages are rows S1 and S2 (`messages::WORKS_OUT`, `messages::BOUND`).
//!
//! - **A bound is judged at each point** (04 4.3.1, the owner's decision of 2026-12-22): `a <=
//!   b` holds when `a - b` is at most zero over the whole box, so an atom read on both sides
//!   cancels (`.x <= .x + 1V` holds for a wide `.x`). The sides first: when the highest value
//!   `a` can take is at most the lowest `b` can take, it holds. Otherwise the difference's
//!   node (`Graph::differences`), closed by `eval/exact.rs`, decides: it fails when a value
//!   the difference reaches is above zero, and is widened between. With independent atoms
//!   the two agree, and the message keeps the sides' ranges. The same holds for a comparison
//!   in a check's condition, and for the search's refusals (`search/dfs.rs`).
//! - **A requirement** (04 4.1.3) holds when the outer bound of what works the member out
//!   lies inside what the right side reaches, and fails when what it reaches is not inside the
//!   right side's outer bound. The right side is the range of values it takes over the box: a
//!   constant, or a range whose ends read members (04 4.1.4). A text, an enum or a `Bool`
//!   lies inside when each value it may be is one the right side may be.
//! - **An agreement and an `==` between numbers** (04 4.2.1–4.2.2) hold when the two sides
//!   reach a common value, and fail when their outer bounds share none. `==` between enum,
//!   text or `Bool` values holds when both are the same single value (04 4.2.4).
//! - **A check's condition** (09 4.1) holds when it is true: a comparison in it is judged as
//!   a bound, `and`, `or` and `not` in three values, and anything else by the evaluator's
//!   truth over the box. A condition left either with no comparison to say by how much is
//!   widened with the truth as a number, `0` false and `1` true.
//! - **Discrete atoms are split first** (design 2.5): a relation that reads an enum, a `Bool`
//!   left either or a driven pin is judged in each of its states.
//! - **A guard** (11 4.1.4; open question 3) is decided by splitting the box on what it reads,
//!   discrete atoms first; the relation is judged on each part where the guard may be true,
//!   over the whole part where splitting could not decide it.
//! - **A side with no value** makes the relation not evaluated (04 4.5.1); a side not given
//!   (an `optional` member left out, 04 4.5.2) makes it claim nothing: it holds. A check's
//!   condition that reads a value not given over all or part of the box (a curve past its
//!   end, a time a net may never reach) is not evaluated (09 4.1).
//!
//! The verdicts, worst first: fails, widened, not evaluated, holds. The work of one relation is
//! held by [`BUDGET`] work units, the DC analysis's point solves it asks for included.
//!
//! - **Decided first, closed after.** For a verdict alone (the search's), each side is first
//!   bounded over the whole box with no split; when that holds or fails, it is the verdict,
//!   since closing the bounds only narrows the outer one and grows the inner. Only a relation
//!   left widened is closed under the budget; so is each comparison in a check's condition.
//!   A message (`report`) closes both sides first, so the ranges it prints are as exact as the
//!   budget lets.
//!
//! Messages of this file that await the owner's review (no rules-table row):
//! - the widening clause, `; the range was widened by 12mW (it reaches at least 108mW)`, and
//!   for a low end `(it reaches at most 2.9V)`; none where the side has no bound;
//! - a bound whose side has no end: `.v must be at least 4V, but it has no lower bound`, and
//!   for the other side `... but .max has no upper bound`; a range with no end at all is
//!   `(not known)`;
//! - [`EQUAL`]: `.a + .b must equal .c, but 1V..2V and 3V..4V share no value`.

use std::collections::BTreeSet;

use netsmith_elaborate::model::{Board, IExpr, SlotId};
use netsmith_semantics::ir::{BinOp, MathFn, QTy, RelOp, Ty};
use netsmith_semantics::units::{Dim, TempKind};
use netsmith_semantics::{Diagnostic, Program, Sources};

use super::exact::{self, Frozen, close, discrete_reads, number, ranged_reads, refine};
use crate::Cx;
use crate::Work;
use crate::eval::expr::{Ctx, truth_of};
use crate::messages;
use crate::model::{
    AtomBox, AtomId, Bounds, Constraint, ConstraintOf, DcOracle, Dom, Graph, Iv, Node, NodeId,
    Truth, Val, Verdict, Widening,
};

/// The budget of one relation, in work units: its guard, its states and both sides.
pub const BUDGET: u64 = 4 * exact::BUDGET;

/// The rule of an `==` between numbers that share no value (awaiting the owner's review).
pub const EQUAL: &str = "04-equal";

/// The verdict of `constraint` over `sub`.
pub(crate) fn judge(
    cx: &mut Cx<'_>,
    graph: &Graph,
    constraint: &Constraint,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
) -> Verdict {
    judge_core(graph, constraint, sub, dc, &mut cx.work, BUDGET, true).verdict
}

/// Whether a check's condition `cond` is true over `sub` (09 4.1): shared by the search,
/// for error checks (09 4.3.1), and the judge.
pub(crate) fn check_truth(
    cx: &mut Cx<'_>,
    graph: &Graph,
    cond: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
) -> Verdict {
    truth_verdict(graph, cond, sub, dc, &mut cx.work, BUDGET)
}

/// The verdict of `constraint` over `sub`, and its message when it fails: S1 for a
/// requirement, S2 for a bound, the agreement's (`graph::agreement_message`) and [`EQUAL`].
/// A check's message is the judge's (P9): `None` here, as for a text or an enum.
pub(crate) fn report(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    constraint: &Constraint,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
) -> (Verdict, Option<Diagnostic>) {
    let (program, sources) = (cx.program(), cx.sources());
    report_with(
        program,
        sources,
        board,
        graph,
        constraint,
        sub,
        dc,
        &mut cx.work,
        BUDGET,
    )
}

/// [`judge`] with its work counted in `work` and its own budget: for this crate's tests.
pub fn relation_verdict(
    graph: &Graph,
    constraint: &Constraint,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    budget: u64,
) -> Verdict {
    judge_core(graph, constraint, sub, dc, work, budget, true).verdict
}

/// [`check_truth`] with its work counted in `work` and its own budget: for this crate's tests.
pub fn truth_verdict(
    graph: &Graph,
    cond: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    budget: u64,
) -> Verdict {
    let until = exact::used(work, dc).saturating_add(budget);
    let frozen = exact::freeze(graph, &[cond], sub, dc, work);
    by_states(
        graph,
        &[cond],
        sub,
        dc,
        work,
        until,
        &mut |sub, dc, work| {
            let mut widened = None;
            let t = truth(
                graph,
                cond,
                sub,
                &frozen,
                dc,
                work,
                until,
                true,
                &mut widened,
            );
            tri_judgement(t, widened)
        },
    )
    .verdict
}

/// [`report`] with what it reads given: for this crate's tests.
#[allow(clippy::too_many_arguments)]
pub fn report_with(
    program: &Program,
    sources: &Sources,
    board: &Board,
    graph: &Graph,
    constraint: &Constraint,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    budget: u64,
) -> (Verdict, Option<Diagnostic>) {
    // A message prints the bounds: they are closed as far as the budget lets.
    let j = judge_core(graph, constraint, sub, dc, work, budget, false);
    let message = match j.verdict {
        Verdict::Fails | Verdict::Widened(_) => {
            message(program, sources, board, graph, constraint, &j)
        }
        _ => None,
    };
    (j.verdict, message)
}

/// What a relation came to: its verdict, and where it fails, the two sides' bounds over the
/// part of the box that decided it and the end that was widened.
#[derive(Debug, Clone)]
struct Judgement {
    verdict: Verdict,
    left: Option<Bounds>,
    right: Option<Bounds>,
    gap: Option<Gap>,
}

/// The end of a value that was widened, for the widening clause: by how much, and the value
/// reached at that end.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Gap {
    by: f64,
    reached: f64,
    high: bool,
    /// Whether it is the right side's.
    right: bool,
}

impl Judgement {
    fn of(verdict: Verdict) -> Judgement {
        Judgement {
            verdict,
            left: None,
            right: None,
            gap: None,
        }
    }

    /// Worst first: fails, widened, not evaluated, holds.
    fn rank(&self) -> u8 {
        match self.verdict {
            Verdict::Fails => 3,
            Verdict::Widened(_) => 2,
            Verdict::NotEvaluated(_) => 1,
            Verdict::Holds => 0,
        }
    }
}

/// The worse of two judgements; between two that are not evaluated, every slot they wait for.
fn worse(a: Judgement, b: Judgement) -> Judgement {
    if let (Verdict::NotEvaluated(x), Verdict::NotEvaluated(y)) = (&a.verdict, &b.verdict) {
        return Judgement::of(Verdict::NotEvaluated(union(x, y)));
    }
    if b.rank() > a.rank() { b } else { a }
}

fn union(a: &[SlotId], b: &[SlotId]) -> Vec<SlotId> {
    let set: BTreeSet<SlotId> = a.iter().chain(b).copied().collect();
    set.into_iter().collect()
}

fn judge_core(
    graph: &Graph,
    c: &Constraint,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    budget: u64,
    early: bool,
) -> Judgement {
    let until = exact::used(work, dc).saturating_add(budget);
    let mut reads = vec![c.left, c.right];
    reads.extend(c.guard);
    let frozen = exact::freeze(graph, &reads, sub, dc, work);
    let parts = match c.guard {
        None => vec![sub.clone()],
        Some(g) => match decide(graph, g, sub, &frozen, dc, work, until) {
            Ok(parts) => parts,
            Err(slots) => return Judgement::of(Verdict::NotEvaluated(slots)),
        },
    };
    let mut out = Judgement::of(Verdict::Holds);
    for part in parts {
        let j = by_states(
            graph,
            &[c.left, c.right],
            &part,
            dc,
            work,
            until,
            &mut |sub, dc, work| match c.origin {
                ConstraintOf::Check(_) => {
                    let mut widened = None;
                    let t = truth(
                        graph,
                        c.left,
                        sub,
                        &frozen,
                        dc,
                        work,
                        until,
                        true,
                        &mut widened,
                    );
                    tri_judgement(t, widened)
                }
                _ => sides(
                    graph, c.op, c.left, c.right, sub, &frozen, dc, work, until, early,
                ),
            },
        );
        let failed = j.verdict == Verdict::Fails;
        out = worse(out, j);
        if failed {
            break;
        }
    }
    out
}

/// Judges `judge` on `sub` split on the discrete atoms `nodes` read, one state at a time, while
/// the work count is below `until`; the worst of the parts, stopping at the first that fails.
fn by_states(
    graph: &Graph,
    nodes: &[NodeId],
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    until: u64,
    judge: &mut dyn FnMut(&AtomBox, &mut dyn DcOracle, &mut Work) -> Judgement,
) -> Judgement {
    let mut stack = vec![sub.clone()];
    let mut out = Judgement::of(Verdict::Holds);
    while let Some(b) = stack.pop() {
        let discrete = if exact::used(work, dc) < until {
            discrete_reads(graph, nodes, &b, dc, work)
        } else {
            Vec::new()
        };
        if let Some(&a) = discrete.first() {
            work.splits += 1;
            let mut parts = exact::split_box(&b, a);
            parts.reverse();
            stack.extend(parts);
            continue;
        }
        let j = judge(&b, dc, work);
        let failed = j.verdict == Verdict::Fails;
        out = worse(out, j);
        if failed {
            break;
        }
    }
    out
}

/// The parts of `sub` where the guard `g` may be true, split on what it reads (discrete atoms
/// first, then the widest share of a range) until each part decides it or the work count
/// reaches `until`. `Err` with the slots it waits for when it has no value.
fn decide(
    graph: &Graph,
    g: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    until: u64,
) -> Result<Vec<AtomBox>, Vec<SlotId>> {
    let widths: Vec<f64> = sub
        .doms
        .iter()
        .map(|d| match d {
            Dom::Range(r) => r.width(),
            Dom::States(_) => 0.0,
        })
        .collect();
    let mut stack = vec![sub.clone()];
    let mut out = Vec::new();
    while let Some(b) = stack.pop() {
        let v = {
            let mut ctx = Ctx::new(graph, &b, dc, work);
            ctx.frozen = frozen_map(frozen);
            ctx.over_box(g)
        };
        let t = match &v {
            Val::NotEvaluated(s) => return Err(s.clone()),
            Val::Absent => Some(Truth::False),
            Val::Partial(_) => Some(Truth::Either),
            v => truth_of(v),
        };
        match t {
            Some(Truth::False) => continue,
            Some(Truth::True) => {
                out.push(b);
                continue;
            }
            _ => {}
        }
        if exact::used(work, dc) >= until {
            out.push(b);
            continue;
        }
        let atom = discrete_reads(graph, &[g], &b, dc, work)
            .first()
            .copied()
            .or_else(|| widest(&ranged_reads(graph, &[g], &b, dc, work), &b, &widths));
        match atom {
            Some(a) => {
                work.splits += 1;
                let mut parts = exact::split_box(&b, a);
                parts.reverse();
                stack.extend(parts);
            }
            None => out.push(b),
        }
    }
    // The parts in the order of the box, low halves first.
    Ok(out)
}

fn frozen_map(frozen: &Frozen) -> std::collections::HashMap<NodeId, Val> {
    frozen.values().clone()
}

/// The ranged atom of `atoms` with the largest share of its whole width left, ties by id; none
/// when no range can be halved.
fn widest(atoms: &[AtomId], sub: &AtomBox, widths: &[f64]) -> Option<AtomId> {
    let mut best: Option<(AtomId, f64)> = None;
    for &a in atoms {
        let Some(Dom::Range(r)) = sub.doms.get(a.index()) else {
            continue;
        };
        let w = r.width();
        if !(w.is_finite() && w > 0.0) || r.lo == r.mid() || r.hi == r.mid() {
            continue;
        }
        let whole = widths.get(a.index()).copied().unwrap_or(w);
        let share = if whole.is_finite() && whole > 0.0 {
            w / whole
        } else {
            1.0
        };
        if best.is_none_or(|(_, s)| share > s) {
            best = Some((a, share));
        }
    }
    best.map(|(a, _)| a)
}

/// A relation `left op right` over one box: each side's bounds closed, then judged.
#[allow(clippy::too_many_arguments)]
fn sides(
    graph: &Graph,
    op: RelOp,
    left: NodeId,
    right: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    until: u64,
    early: bool,
) -> Judgement {
    // Each side over the whole box first, with no split: when that decides the relation,
    // closing the bounds further cannot change it (the outer bound only narrows and the
    // inner only grows), so the verdict is the same at a fraction of the work. Only a
    // relation left widened is closed further.
    // A bound the sides do not keep is judged at each point, on `left - right` (04 4.3.1):
    // the sides' ranges keep it soundly, but break it only where they reach their ends at
    // one point, which an atom read on both sides may not.
    let bound = matches!(op, RelOp::AtMost | RelOp::AtLeast);
    if early {
        let l = refine(graph, left, sub, frozen, dc, work, 0);
        let r = refine(graph, right, sub, frozen, dc, work, 0);
        let j = judged_sides(graph, op, left, right, &l, &r);
        match j.verdict {
            Verdict::Holds | Verdict::NotEvaluated(_) => return j,
            Verdict::Fails if !bound => return j,
            Verdict::Fails | Verdict::Widened(_) if bound => {
                let d = pointwise(graph, op, false, left, right, sub, frozen, dc, work, 0);
                match d {
                    Some(Point::Holds) => return held(j),
                    Some(Point::Fails) | None if j.verdict == Verdict::Fails => return j,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let l = refine(graph, left, sub, frozen, dc, work, until);
    let r = refine(graph, right, sub, frozen, dc, work, until);
    let j = judged_sides(graph, op, left, right, &l, &r);
    if !bound || !matches!(j.verdict, Verdict::Fails | Verdict::Widened(_)) {
        return j;
    }
    let d = pointwise(graph, op, false, left, right, sub, frozen, dc, work, until);
    by_points(j, d)
}

/// What a bound comes to at each point, on its difference.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Point {
    Holds,
    Fails,
    Widened,
}

/// The bound `a op b` (`AtMost` or `AtLeast`, `strict` for `<` and `>`) judged on the node
/// `a - b` over `sub`: it holds when the difference's outer bound keeps it, fails when a value
/// it reaches breaks it, and is widened between. `None` where the graph has no difference
/// for the pair, or it is no number with a value reached (a circle's member).
#[allow(clippy::too_many_arguments)]
fn pointwise(
    graph: &Graph,
    op: RelOp,
    strict: bool,
    a: NodeId,
    b: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    until: u64,
) -> Option<Point> {
    let d = *graph.differences.get(&(a, b))?;
    let v = refine(graph, d, sub, frozen, dc, work, until);
    let bounds = number(&v)?;
    let inner = bounds.inner?;
    let outer = bounds.outer;
    // `a <= b` is `a - b <= 0`; `a >= b` is `a - b >= 0`.
    let (keeps, breaks) = match (op, strict) {
        (RelOp::AtMost, false) => (outer.hi <= 0.0, inner.hi > 0.0),
        (RelOp::AtMost, true) => (outer.hi < 0.0, inner.hi >= 0.0),
        (_, false) => (outer.lo >= 0.0, inner.lo < 0.0),
        (_, true) => (outer.lo > 0.0, inner.lo <= 0.0),
    };
    Some(if keeps {
        Point::Holds
    } else if breaks {
        Point::Fails
    } else {
        Point::Widened
    })
}

/// A judgement of the sides that the difference keeps: it holds.
fn held(j: Judgement) -> Judgement {
    Judgement {
        verdict: Verdict::Holds,
        gap: None,
        ..j
    }
}

/// The sides' judgement `j` of a bound they do not keep, with what its difference says: the
/// difference decides, and the sides' bounds stay for the message. A widening the sides do
/// not show has no clause.
fn by_points(j: Judgement, d: Option<Point>) -> Judgement {
    match (d, &j.verdict) {
        (None, _) => j,
        (Some(Point::Holds), _) => held(j),
        (Some(Point::Fails), Verdict::Fails) | (Some(Point::Widened), Verdict::Widened(_)) => j,
        (Some(Point::Fails), _) => Judgement {
            verdict: Verdict::Fails,
            gap: None,
            ..j
        },
        (Some(Point::Widened), _) => {
            let side = j.left.or(j.right).unwrap_or(Bounds::UNKNOWN);
            Judgement {
                verdict: Verdict::Widened(Widening {
                    outer: side.outer,
                    inner: side.inner.unwrap_or(side.outer),
                }),
                gap: None,
                ..j
            }
        }
    }
}

/// The judgement of `left op right` from each side's value.
fn judged_sides(
    graph: &Graph,
    op: RelOp,
    left: NodeId,
    right: NodeId,
    l: &Val,
    r: &Val,
) -> Judgement {
    match (l, r) {
        (Val::NotEvaluated(a), Val::NotEvaluated(b)) => {
            return Judgement::of(Verdict::NotEvaluated(union(a, b)));
        }
        (Val::NotEvaluated(a), _) | (_, Val::NotEvaluated(a)) => {
            return Judgement::of(Verdict::NotEvaluated(a.clone()));
        }
        // Not given: it claims nothing (04 4.5.2).
        (Val::Absent, _) | (_, Val::Absent) => return Judgement::of(Verdict::Holds),
        _ => {}
    }
    match (number(l), number(r)) {
        (Some(a), Some(b)) => numbers(op, false, a, b, circles(graph, &[left, right])),
        (None, None) => Judgement::of(values(op, l, r)),
        _ => Judgement::of(Verdict::NotEvaluated(Vec::new())),
    }
}

/// A relation between two numbers' bounds (`strict` for `<` and `>` in a check).
fn numbers(op: RelOp, strict: bool, a: Bounds, b: Bounds, circle: bool) -> Judgement {
    let mut j = Judgement {
        verdict: Verdict::Holds,
        left: Some(a),
        right: Some(b),
        gap: None,
    };
    // Exactly: the bounds are rounded outward already, so a tolerance would pass a value that
    // breaks the relation (ADR 0150).
    let le = |x: f64, y: f64| if strict { x < y } else { x <= y };
    let (ai, bi) = (a.inner, b.inner);
    match op {
        RelOp::AtMost | RelOp::AtLeast => {
            // `a <= b`, or `b <= a` for `>=`: the high end of the low side against the low end
            // of the high side.
            let (low, high, swapped) = if op == RelOp::AtMost {
                (a, b, false)
            } else {
                (b, a, true)
            };
            if le(low.outer.hi, high.outer.lo) {
                return j;
            }
            // The outer bounds hold every value, so where they break it everywhere, every
            // value breaks it, reached or not: `min(.out.voltage) >= 5V` of a rail that is
            // always below 5V (09 4.1, issue 1901), as `==` fails below.
            if !le(low.outer.lo, high.outer.hi) {
                j.verdict = Verdict::Fails;
                return j;
            }
            let (Some(li), Some(hi)) = (low.inner, high.inner) else {
                // Values with no point reached (a circle's range of uncertainty): the outer
                // bounds break it, and nothing shows a point that keeps it.
                j.verdict = unreached(low, high, circle);
                return j;
            };
            if !le(li.hi, hi.lo) {
                j.verdict = Verdict::Fails;
                return j;
            }
            let low_gap = Gap {
                by: low.outer.hi - li.hi,
                reached: li.hi,
                high: true,
                right: swapped,
            };
            let high_gap = Gap {
                by: hi.lo - high.outer.lo,
                reached: hi.lo,
                high: false,
                right: !swapped,
            };
            let (gap, side) = if low_gap.by >= high_gap.by {
                (low_gap, low)
            } else {
                (high_gap, high)
            };
            j.gap = Some(gap);
            j.verdict = Verdict::Widened(Widening {
                outer: side.outer,
                inner: side.inner.unwrap_or(side.outer),
            });
        }
        RelOp::Narrow | RelOp::Default => {
            let inside = |x: Iv, r: Iv| r.lo <= x.lo && x.hi <= r.hi;
            if bi.is_some_and(|r| inside(a.outer, r)) {
                return j;
            }
            let Some(ai) = ai else {
                j.verdict = unreached(a, b, circle);
                return j;
            };
            if !inside(ai, b.outer) {
                j.verdict = Verdict::Fails;
                return j;
            }
            let r = bi.unwrap_or(b.outer);
            // The end of the left side that leaves the right one, and by how much it is wide.
            let high = a.outer.hi > r.hi;
            let gap = if high {
                Gap {
                    by: a.outer.hi - ai.hi,
                    reached: ai.hi,
                    high: true,
                    right: false,
                }
            } else {
                Gap {
                    by: ai.lo - a.outer.lo,
                    reached: ai.lo,
                    high: false,
                    right: false,
                }
            };
            j.gap = Some(gap);
            j.verdict = Verdict::Widened(Widening {
                outer: a.outer,
                inner: ai,
            });
        }
        RelOp::Equate => {
            let share = |x: Iv, y: Iv| x.lo <= y.hi && y.lo <= x.hi;
            if let (Some(x), Some(y)) = (ai, bi)
                && share(x, y)
            {
                return j;
            }
            if !share(a.outer, b.outer) {
                j.verdict = Verdict::Fails;
                return j;
            }
            if ai.is_none() || bi.is_none() {
                j.verdict = unreached(a, b, circle);
                return j;
            }
            j.verdict = Verdict::Widened(Widening {
                outer: a.outer,
                inner: ai.unwrap_or(a.outer),
            });
        }
    }
    j
}

/// The verdict of a relation the outer bounds break where a side has no point reached. A side
/// that reads a circle's member has values, a range of uncertainty no point reaches (design
/// 2.6): the relation fails on a widening, the whole outer bound of that side (01 4.1: a
/// widening never passes). Any other side has no value reached at all: not evaluated.
fn unreached(a: Bounds, b: Bounds, circle: bool) -> Verdict {
    if !circle {
        return Verdict::NotEvaluated(Vec::new());
    }
    let side = if a.inner.is_none() { a } else { b };
    Verdict::Widened(Widening {
        outer: side.outer,
        inner: side.inner.unwrap_or(side.outer),
    })
}

/// Whether `nodes` read a member of a circle of equations (`Node::Clip`).
fn circles(graph: &Graph, nodes: &[NodeId]) -> bool {
    let mut seen = BTreeSet::new();
    let mut todo = nodes.to_vec();
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        match &graph.nodes[n.index()] {
            Node::Clip(_) => return true,
            other => todo.extend(crate::eval::expr::children(other)),
        }
    }
    false
}

/// A relation between two values that are not numbers: a truth, variants or a text.
fn values(op: RelOp, l: &Val, r: &Val) -> Verdict {
    fn set(v: &Val) -> Option<BTreeSet<String>> {
        match v {
            Val::Truth(t) => Some(match t {
                Truth::False => ["false".to_string()].into(),
                Truth::True => ["true".to_string()].into(),
                Truth::Either => ["false".to_string(), "true".to_string()].into(),
            }),
            Val::Variants(e, s) => Some(s.iter().map(|v| format!("{}:{}", e.0, v.0)).collect()),
            Val::Text(Some(t)) => Some([t.clone()].into()),
            _ => None,
        }
    }
    let (Some(a), Some(b)) = (set(l), set(r)) else {
        return Verdict::NotEvaluated(Vec::new());
    };
    let holds = match op {
        RelOp::Equate => a.len() == 1 && a == b,
        RelOp::Narrow | RelOp::Default => a.is_subset(&b),
        RelOp::AtMost | RelOp::AtLeast => return Verdict::NotEvaluated(Vec::new()),
    };
    if holds {
        Verdict::Holds
    } else {
        Verdict::Fails
    }
}

/// A check's condition over one box, in three values, with what a comparison in it widened.
#[derive(Debug, Clone, PartialEq)]
enum Tri {
    True,
    False,
    Either,
    NotEvaluated(Vec<SlotId>),
}

fn tri_judgement(t: Tri, widened: Option<(Widening, Option<Gap>, Bounds, Bounds)>) -> Judgement {
    match t {
        Tri::True => Judgement::of(Verdict::Holds),
        Tri::False => Judgement::of(Verdict::Fails),
        Tri::NotEvaluated(s) => Judgement::of(Verdict::NotEvaluated(s)),
        Tri::Either => match widened {
            Some((w, gap, l, r)) => Judgement {
                verdict: Verdict::Widened(w),
                left: Some(l),
                right: Some(r),
                gap,
            },
            None => Judgement::of(Verdict::Widened(Widening {
                outer: Iv::new(0.0, 1.0),
                inner: Iv::point(1.0),
            })),
        },
    }
}

/// The truth of the condition `cond` over `sub`, its comparisons judged as bounds. `sure`:
/// a part that is false somewhere makes the whole condition false somewhere (it is the
/// condition, or a side of an `and` that is), so a comparison that some values break is
/// false for the check; under `not` or `or` it is either.
#[allow(clippy::too_many_arguments)]
fn truth(
    graph: &Graph,
    cond: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    until: u64,
    sure: bool,
    widened: &mut Option<(Widening, Option<Gap>, Bounds, Bounds)>,
) -> Tri {
    match &graph.nodes[cond.index()] {
        Node::Not(a) => match truth(graph, *a, sub, frozen, dc, work, until, false, widened) {
            Tri::True => Tri::False,
            Tri::False => Tri::True,
            t => t,
        },
        Node::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
            let decides = if *op == BinOp::And {
                Tri::False
            } else {
                Tri::True
            };
            let sure = sure && *op == BinOp::And;
            let x = truth(graph, *a, sub, frozen, dc, work, until, sure, widened);
            if x == decides {
                return x;
            }
            let y = truth(graph, *b, sub, frozen, dc, work, until, sure, widened);
            if y == decides {
                return y;
            }
            match (x, y) {
                (Tri::NotEvaluated(s), Tri::NotEvaluated(t)) => Tri::NotEvaluated(union(&s, &t)),
                (Tri::NotEvaluated(s), _) | (_, Tri::NotEvaluated(s)) => Tri::NotEvaluated(s),
                (Tri::Either, _) | (_, Tri::Either) => Tri::Either,
                // Both are the value that does not decide: `true and true`, `false or false`.
                (x, _) => x,
            }
        }
        Node::Bin(op @ (BinOp::Le | BinOp::Ge | BinOp::Lt | BinOp::Gt), a, b) => {
            // Decided from the whole box first, as a relation is (`sides`): closing the bounds
            // only narrows the outer one and grows the inner, so a comparison the first bounds
            // decide keeps its truth, and only one left either is closed under the budget.
            let rel = if matches!(op, BinOp::Le | BinOp::Lt) {
                RelOp::AtMost
            } else {
                RelOp::AtLeast
            };
            let strict = matches!(op, BinOp::Lt | BinOp::Gt);
            match unsplit_truth(graph, *op, *a, *b, sub, frozen, dc, work, sure) {
                Some(Tri::True) => return Tri::True,
                // The sides break it: at each point too? (04 4.3.1)
                Some(t) => match pointwise(graph, rel, strict, *a, *b, sub, frozen, dc, work, 0) {
                    Some(Point::Holds) => return Tri::True,
                    Some(Point::Fails) | None => return t,
                    Some(Point::Widened) => {}
                },
                None => {}
            }
            let l = refine(graph, *a, sub, frozen, dc, work, until);
            let r = refine(graph, *b, sub, frozen, dc, work, until);
            match (&l, &r) {
                (Val::NotEvaluated(s), _) | (_, Val::NotEvaluated(s)) => {
                    return Tri::NotEvaluated(s.clone());
                }
                // A side not given over all or part of the box (a curve read past its end, a
                // time the net may never reach): the check is not evaluated (09 4.1), never
                // judged on the part that is given.
                (Val::Absent | Val::Partial(_), _) | (_, Val::Absent | Val::Partial(_)) => {
                    return Tri::NotEvaluated(Vec::new());
                }
                _ => {}
            }
            let (Some(x), Some(y)) = (number(&l), number(&r)) else {
                return leaf_truth(graph, cond, sub, frozen, dc, work);
            };
            let circle = circles(graph, &[*a, *b]);
            let mut j = numbers(rel, strict, x, y, circle);
            if matches!(j.verdict, Verdict::Fails | Verdict::Widened(_)) {
                let d = pointwise(graph, rel, strict, *a, *b, sub, frozen, dc, work, until);
                j = by_points(j, d);
            }
            match j.verdict {
                Verdict::Holds => Tri::True,
                Verdict::Widened(w) => {
                    if widened.is_none() {
                        *widened = Some((w, j.gap, x, y));
                    }
                    Tri::Either
                }
                Verdict::NotEvaluated(s) => Tri::NotEvaluated(s),
                // A value reached breaks it: is it false everywhere, or only somewhere?
                Verdict::Fails => {
                    let reverse = if rel == RelOp::AtMost {
                        RelOp::AtLeast
                    } else {
                        RelOp::AtMost
                    };
                    let opposite = numbers(reverse, !strict, x, y, circle);
                    let everywhere = opposite.verdict == Verdict::Holds
                        || pointwise(graph, reverse, !strict, *a, *b, sub, frozen, dc, work, 0)
                            == Some(Point::Holds);
                    if everywhere || sure {
                        Tri::False
                    } else {
                        // Some values break it and some keep it: under `not` or `or`, either.
                        Tri::Either
                    }
                }
            }
        }
        _ => leaf_truth(graph, cond, sub, frozen, dc, work),
    }
}

/// The truth of the comparison `a op b` over `sub` when the bounds of the whole box, with no
/// split, decide it: true when they keep it, false when they break it everywhere (or `sure`,
/// as `truth` reads a failure); `None` to close the bounds.
#[allow(clippy::too_many_arguments)]
fn unsplit_truth(
    graph: &Graph,
    op: BinOp,
    a: NodeId,
    b: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    sure: bool,
) -> Option<Tri> {
    let l = refine(graph, a, sub, frozen, dc, work, 0);
    let r = refine(graph, b, sub, frozen, dc, work, 0);
    // A side not given or with no value is the full path's to word.
    let given = |v: &Val| !matches!(v, Val::Absent | Val::Partial(_) | Val::NotEvaluated(_));
    if !(given(&l) && given(&r)) {
        return None;
    }
    let (x, y) = (number(&l)?, number(&r)?);
    let strict = matches!(op, BinOp::Lt | BinOp::Gt);
    let (rel, opposite) = if matches!(op, BinOp::Le | BinOp::Lt) {
        (RelOp::AtMost, RelOp::AtLeast)
    } else {
        (RelOp::AtLeast, RelOp::AtMost)
    };
    let circle = circles(graph, &[a, b]);
    match numbers(rel, strict, x, y, circle).verdict {
        Verdict::Holds => Some(Tri::True),
        Verdict::Fails
            if sure || numbers(opposite, !strict, x, y, circle).verdict == Verdict::Holds =>
        {
            Some(Tri::False)
        }
        _ => None,
    }
}

/// The evaluator's truth of `cond` over `sub`; where it is either, false when one of the box's
/// points makes it false.
fn leaf_truth(
    graph: &Graph,
    cond: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Tri {
    let mut ctx = Ctx::new(graph, sub, dc, work);
    ctx.frozen = frozen_map(frozen);
    let v = ctx.over_box(cond);
    let t = match &v {
        Val::NotEvaluated(s) => return Tri::NotEvaluated(s.clone()),
        // Not given over all or part of the box: a check is not evaluated (09 4.1); "claims
        // nothing" is for relations alone (04 4.5.2).
        Val::Absent | Val::Partial(_) => return Tri::NotEvaluated(Vec::new()),
        v => truth_of(v),
    };
    match t {
        Some(Truth::True) => Tri::True,
        Some(Truth::False) => Tri::False,
        Some(Truth::Either) => Tri::Either,
        None => Tri::NotEvaluated(Vec::new()),
    }
}

/// The words of a relation that fails.
fn message(
    program: &Program,
    sources: &Sources,
    board: &Board,
    graph: &Graph,
    c: &Constraint,
    j: &Judgement,
) -> Option<Diagnostic> {
    let (l, r) = (j.left?, j.right?);
    match &c.origin {
        ConstraintOf::Requirement(req) => {
            let q = slot_qty(board, req.slot)?;
            let path = messages::slot_path(program, board, req.slot);
            let text = format!(
                "{path} works out to {}, which is not inside {}{}",
                shown(l.outer, q),
                shown(r.outer, q),
                clause(j, q),
            );
            let at = board.relations[req.rel.index()].written.at;
            Some(Diagnostic::error(messages::WORKS_OUT, at, text))
        }
        ConstraintOf::Relation(rel) => {
            let relation = &board.relations[rel.index()];
            let q = qty(board, &relation.left)
                .or_else(|| qty(board, &relation.right))
                .unwrap_or(QTy::NUMBER);
            let a = messages::expr_as(program, board, &relation.left, Some(q));
            let b = messages::expr_as(program, board, &relation.right, Some(q));
            let point = |x: f64| messages::range(Iv::point(x), q);
            let (rule, text) = match c.op {
                RelOp::AtMost => (
                    messages::BOUND,
                    format!(
                        "{a} must be at most {b}, but {}",
                        past(l.outer.hi, r.outer.lo, &b, "above", "upper", "lower", point)
                    ),
                ),
                RelOp::AtLeast => (
                    messages::BOUND,
                    format!(
                        "{a} must be at least {b}, but {}",
                        past(l.outer.lo, r.outer.hi, &b, "below", "lower", "upper", point)
                    ),
                ),
                RelOp::Equate => (
                    EQUAL,
                    format!(
                        "{a} must equal {b}, but {} and {} share no value",
                        shown(l.outer, q),
                        shown(r.outer, q)
                    ),
                ),
                RelOp::Narrow | RelOp::Default => (
                    messages::WORKS_OUT,
                    format!(
                        "{a} works out to {}, which is not inside {}",
                        shown(l.outer, q),
                        shown(r.outer, q)
                    ),
                ),
            };
            Some(Diagnostic::error(
                rule,
                relation.written.at,
                format!("{text}{}", clause(j, q)),
            ))
        }
        ConstraintOf::Agreement { rel, quantity } => {
            let text = crate::graph::agreement_message(
                program, sources, board, graph, c, l.outer, r.outer,
            )?;
            let q = &graph.quantities[quantity.index()];
            let slot = q.slots.first().copied();
            let at = rel
                .map(|r| board.relations[r.index()].written.at)
                .or_else(|| {
                    q.requirements
                        .first()
                        .map(|r| board.relations[r.rel.index()].written.at)
                })
                .or_else(|| {
                    slot.and_then(|s| {
                        board
                            .relations
                            .iter()
                            .find(|r| matches!(r.left, IExpr::Slot(x) if x == s))
                            .map(|r| r.written.at)
                    })
                })?;
            let qty = slot.and_then(|s| slot_qty(board, s)).unwrap_or(QTy::NUMBER);
            Some(Diagnostic::error(
                crate::graph::nodes::AGREE,
                at,
                format!("{text}{}", clause(j, qty)),
            ))
        }
        ConstraintOf::Check(_) => None,
    }
}

/// What a bound's message says after `but`: `120mW can be above 100mW`, with the end of the
/// side that must be lower or higher (`side`) and the other side's end (`other`, written
/// `b`). An end with no bound says so: `it has no lower bound`, `.r.max_power has no upper
/// bound`.
fn past(
    side: f64,
    other: f64,
    b: &str,
    beyond: &str,
    own: &str,
    theirs: &str,
    point: impl Fn(f64) -> String,
) -> String {
    if !side.is_finite() {
        format!("it has no {own} bound")
    } else if !other.is_finite() {
        format!("{b} has no {theirs} bound")
    } else {
        format!("{} can be {beyond} {}", point(side), point(other))
    }
}

/// A range in a message: as page 01 writes it, or `(not known)` when nothing bounds it.
fn shown(iv: Iv, q: QTy) -> String {
    if iv == Iv::ENTIRE {
        crate::judge::render::NOT_KNOWN.to_string()
    } else {
        messages::range(iv, q)
    }
}

/// The widening clause (01 4.1), when the verdict is widened: `; the range was widened by
/// 12mW (it reaches at least 108mW)`. With no bound on the side, there is none.
fn clause(j: &Judgement, q: QTy) -> String {
    let (Verdict::Widened(_), Some(gap)) = (&j.verdict, j.gap) else {
        return String::new();
    };
    if close(gap.by, 0.0) || gap.by <= 0.0 || !gap.by.is_finite() || !gap.reached.is_finite() {
        return String::new();
    }
    let difference = if q.temp == TempKind::Point {
        QTy::TEMPERATURE_DIFFERENCE
    } else {
        q
    };
    format!(
        "; the range was widened by {} (it reaches {} {})",
        messages::range(Iv::point(gap.by), difference),
        if gap.high { "at least" } else { "at most" },
        messages::range(Iv::point(gap.reached), q),
    )
}

/// The quantity type of a slot.
fn slot_qty(board: &Board, s: SlotId) -> Option<QTy> {
    match &board.slot(s).ty {
        Ty::Quantity(q) => Some(*q),
        Ty::Optional(t) => match **t {
            Ty::Quantity(q) => Some(q),
            _ => None,
        },
        _ => None,
    }
}

/// The quantity type of `e`, where its members say it.
fn qty(board: &Board, e: &IExpr) -> Option<QTy> {
    let of = |d: Dim| QTy {
        dim: d,
        temp: TempKind::None,
    };
    match e {
        IExpr::Slot(s) => slot_qty(board, *s),
        IExpr::Voltage(..) => Some(of(Dim::VOLT)),
        IExpr::Neg(a) | IExpr::Tolerance(a, _) => qty(board, a),
        IExpr::Bin(BinOp::Add | BinOp::Sub | BinOp::Else, a, b) | IExpr::Else(a, b) => {
            qty(board, a).or_else(|| qty(board, b))
        }
        IExpr::Bin(BinOp::Mul, a, b) => {
            let (x, y) = (qty(board, a)?, qty(board, b)?);
            Some(of(x.dim.checked_mul(y.dim)?))
        }
        IExpr::Bin(BinOp::Div, a, b) => {
            let (x, y) = (qty(board, a)?, qty(board, b)?);
            Some(of(x.dim.checked_div(y.dim)?))
        }
        IExpr::Math(MathFn::Min | MathFn::Max | MathFn::Nominal | MathFn::Abs, args) => {
            args.first().and_then(|a| qty(board, a))
        }
        IExpr::Math(MathFn::Sqrt, args) => {
            let x = qty(board, args.first()?)?;
            Some(of(x.dim.half()?))
        }
        IExpr::If(_, a, b) => qty(board, a).or_else(|| qty(board, b)),
        IExpr::Range(Some(a), _) | IExpr::Range(None, Some(a)) => qty(board, a),
        _ => None,
    }
}

/// Every constraint of `graph` over `sub`, each with [`report_with`]: the verdicts by
/// constraint and the messages. For this crate's tests.
#[allow(clippy::too_many_arguments)]
pub fn report_all(
    program: &Program,
    sources: &Sources,
    board: &Board,
    graph: &Graph,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    budget: u64,
) -> (Vec<Verdict>, Vec<Diagnostic>) {
    let mut verdicts = Vec::new();
    let mut diagnostics = Vec::new();
    for c in &graph.constraints {
        let (v, d) = report_with(program, sources, board, graph, c, sub, dc, work, budget);
        verdicts.push(v);
        diagnostics.extend(d);
    }
    (verdicts, diagnostics)
}

/// The box of `graph` before any choice: each atom's own domain.
pub fn initial_box(graph: &Graph) -> AtomBox {
    AtomBox {
        doms: graph.atoms.iter().map(|a| a.dom.clone()).collect(),
    }
}

/// Whether `c` reads no choice atom (a row's cell, a count or a line's pin) over `sub`: a
/// static constraint, judged once before the search (design 4.4.1).
pub fn is_static(graph: &Graph, c: &Constraint, sub: &AtomBox, dc: &mut dyn DcOracle) -> bool {
    use crate::model::AtomKind;
    let mut work = Work::default();
    let mut ctx = Ctx::new(graph, sub, dc, &mut work);
    let mut nodes = vec![c.left, c.right];
    nodes.extend(c.guard);
    nodes.iter().all(|&n| {
        ctx.reads(n).iter().all(|a| {
            !matches!(
                graph.atoms.get(a.index()).map(|a| &a.kind),
                Some(AtomKind::Cell { .. } | AtomKind::Count(_) | AtomKind::Line(_))
            )
        })
    })
}
