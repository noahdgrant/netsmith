//! Exactness (01 4.1; ADR 0150; design 2.4–2.5, 2.10): a value's two bounds closed by
//! monotonicity and then by splitting, under a budget counted in work units; past it the outer
//! bound stands, and the gap is a widening.
//!
//! - **Monotonicity** (the monotonicity extension). Over a box, the interval derivatives of
//!   `num/ad.rs` say in which atoms the value keeps one direction. For its low end each such
//!   atom is fixed at the end its derivative points to, and the derivatives are taken again
//!   over that face, until none changes; the value's outer bound over the face is its low end
//!   over the box (and the same for the high end). A value monotone in every atom it reads is
//!   so exact from two points, with no split (the divider, the buck's ripple, `.x - .x`).
//! - **Splitting.** Otherwise a box is halved, and each half judged again: a discrete atom
//!   left with several states first, in id order, one half per state; then the ranged atom
//!   whose derivative changes sign (or is not known, through DC), with the largest derivative
//!   times width, ties by the larger share of its whole width and then the lower id. The box
//!   split next is the one whose outer bound reaches furthest past the inner bound found so
//!   far. The outer bound is the hull of the halves', the inner bound the hull of every value
//!   reached at a point; the split stops when they meet (within 1e-9 relative), when no box
//!   can be split, or when the budget is spent. Every split counts in `Work::splits`.
//! - **`min`, `max` and `nominal`** are worked out over the whole box first, and keep that
//!   value in every half (design 2.8).
//! - The order of the work is fixed by ids and positions: no randomness, no time.

use std::collections::HashMap;

use crate::Cx;
use crate::Work;
use crate::eval::expr::Ctx;
use crate::model::{
    AtomBox, AtomId, AtomPoint, Bounds, DcOracle, Dom, Graph, Iv, Node, NodeId, Val,
};
use crate::num::ad;

/// The budget of one value, in work units (`Work::work`): each node worked out over a box or
/// at a point is one, and each point solve the DC analysis does for it its
/// `WORK_PER_SOLVE` ([`DcOracle::spent`]).
pub const BUDGET: u64 = 20_000;

/// How close two ends must be to meet: relative to the larger, as the design's 1e-9. It only
/// stops a split and says whether a range is exact; whether a relation holds is decided on the
/// outer bounds exactly (`judge_rel`), since they are rounded outward already.
pub const MEET: f64 = 1e-9;

/// The bounds of `node` over `sub`, as exact as `budget` work units allow; a value that is not
/// a number is [`Bounds::UNKNOWN`].
#[allow(dead_code)] // the search (P8) and the judge (P9) call it
pub(crate) fn bounds(
    cx: &mut Cx<'_>,
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    budget: u64,
) -> Bounds {
    exact_bounds(graph, node, sub, dc, &mut cx.work, budget)
}

/// Every slot's bounds over the picks' box `atoms`, by `SlotId` (`Resolved::values`): each
/// quantity's value, worked out once, within [`BUDGET`]. A slot whose value is not a number,
/// or has none, is [`Bounds::UNKNOWN`].
pub(crate) fn slot_bounds(
    cx: &mut Cx<'_>,
    graph: &Graph,
    atoms: &AtomBox,
    dc: &mut dyn DcOracle,
) -> Vec<Bounds> {
    let mut of_quantity: HashMap<usize, Bounds> = HashMap::new();
    graph
        .of_slot
        .iter()
        .map(|q| {
            *of_quantity.entry(q.index()).or_insert_with(|| {
                let node = graph.quantities[q.index()].value;
                exact_bounds(graph, node, atoms, dc, &mut cx.work, BUDGET)
            })
        })
        .collect()
}

/// [`bounds`] with the work counted in `work`: for this crate's tests.
pub fn exact_bounds(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    budget: u64,
) -> Bounds {
    let frozen = freeze(graph, &[node], sub, dc, work);
    let until = used(work, dc).saturating_add(budget);
    match refine(graph, node, sub, &frozen, dc, work, until) {
        Val::Num(b) => b,
        Val::Partial(p) => match *p {
            Val::Num(b) => b,
            _ => Bounds::UNKNOWN,
        },
        _ => Bounds::UNKNOWN,
    }
}

/// The values of the `min`, `max` and `nominal` nodes `nodes` read, over the whole box `sub`:
/// a split keeps them (design 2.8).
#[derive(Debug, Clone, Default)]
pub(crate) struct Frozen(HashMap<NodeId, Val>);

impl Frozen {
    pub(crate) fn values(&self) -> &HashMap<NodeId, Val> {
        &self.0
    }
}

pub(crate) fn freeze(
    graph: &Graph,
    nodes: &[NodeId],
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Frozen {
    let mut ctx = Ctx::new(graph, sub, dc, work);
    for &n in nodes {
        ctx.over_box(n);
    }
    Frozen(std::mem::take(&mut ctx.frozen))
}

/// The work done so far towards a budget: the evaluator's and the DC oracle's point solves.
pub(crate) fn used(work: &Work, dc: &dyn DcOracle) -> u64 {
    work.work.saturating_add(dc.spent())
}

/// Whether `a` and `b` are the same to [`MEET`] (or the same infinity).
pub(crate) fn close(a: f64, b: f64) -> bool {
    // An infinite end is close to nothing but itself.
    a == b || (a.is_finite() && b.is_finite() && (a - b).abs() <= MEET * a.abs().max(b.abs()))
}

/// Whether the outer and the inner bound meet: the range is exact.
pub(crate) fn meets(outer: Iv, inner: Iv) -> bool {
    close(outer.lo, inner.lo) && close(outer.hi, inner.hi)
}

/// The value of `node` over `sub`, its bounds closed as far as the work count `until` lets:
/// what [`Ctx::over_box`] gives when it is not a number (or a number over part of the box).
pub(crate) fn refine(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    until: u64,
) -> Val {
    let mut inner: Option<Iv> = None;
    let (root_val, root) = leaf(graph, node, sub.clone(), frozen, dc, work, &mut inner);
    let Some(mut root) = root else {
        return root_val;
    };
    let whole = root.outer;
    let widths: Vec<f64> = sub
        .doms
        .iter()
        .map(|d| match d {
            Dom::Range(r) => r.width(),
            Dom::States(_) => 0.0,
        })
        .collect();
    root.choose(&widths);
    let mut leaves = vec![root];
    loop {
        let hull = hull_of(&leaves);
        if inner.is_some_and(|i| meets(hull, i)) || used(work, dc) >= until {
            break;
        }
        // The box whose outer bound reaches furthest past what is reached.
        let mut best: Option<(usize, f64)> = None;
        for (i, l) in leaves.iter().enumerate() {
            if l.split.is_none() {
                continue;
            }
            let excess = match inner {
                None => f64::INFINITY,
                Some(i) => (i.lo - l.outer.lo).max(l.outer.hi - i.hi).max(0.0),
            };
            let settled = inner.is_some_and(|i| i.encloses(l.outer) || meets(l.outer, i));
            if settled || excess <= 0.0 {
                continue;
            }
            if best.is_none_or(|(_, e)| excess > e) {
                best = Some((i, excess));
            }
        }
        let Some((i, _)) = best else { break };
        let parent = leaves.remove(i);
        work.splits += 1;
        let mut children = Vec::new();
        for half in parent.halves() {
            // A half where the value is not a number (not given there) adds nothing.
            if let (_, Some(mut l)) = leaf(graph, node, half, frozen, dc, work, &mut inner) {
                l.choose(&widths);
                children.push(l);
            }
        }
        leaves.splice(i..i, children);
        if leaves.is_empty() {
            break;
        }
    }
    let outer = if leaves.is_empty() {
        whole
    } else {
        hull_of(&leaves).intersect(whole).unwrap_or(whole)
    };
    let b = Bounds {
        outer,
        inner: inner.and_then(|i| i.intersect(outer)),
    };
    match root_val {
        Val::Partial(_) => Val::Partial(Box::new(Val::Num(b))),
        _ => Val::Num(b),
    }
}

fn hull_of(leaves: &[Leaf]) -> Iv {
    leaves
        .iter()
        .map(|l| l.outer)
        .reduce(Iv::hull)
        .unwrap_or(Iv::ENTIRE)
}

/// One box of a split: its outer bound, its derivatives and the atom to split it on.
struct Leaf {
    sub: AtomBox,
    outer: Iv,
    grad: Vec<(AtomId, Iv)>,
    /// The discrete atoms with several states it reads, in id order.
    discrete: Vec<AtomId>,
    split: Option<AtomId>,
}

impl Leaf {
    /// The atom to split on: a discrete one first, then the ranged one of design 2.5.
    fn choose(&mut self, widths: &[f64]) {
        if let Some(&a) = self.discrete.first() {
            self.split = Some(a);
            return;
        }
        let mut best: Option<(AtomId, f64, f64)> = None;
        for &(a, d) in &self.grad {
            let Some(Dom::Range(r)) = self.sub.doms.get(a.index()) else {
                continue;
            };
            let width = r.width();
            if !(width.is_finite() && width > 0.0) || r.lo == r.mid() || r.hi == r.mid() {
                continue;
            }
            let monotone = d.lo >= 0.0 || d.hi <= 0.0;
            if monotone {
                continue;
            }
            let mag = d.lo.abs().max(d.hi.abs());
            let score = if mag.is_finite() {
                mag * width
            } else {
                f64::INFINITY
            };
            let whole = widths.get(a.index()).copied().unwrap_or(width);
            let share = if whole > 0.0 && whole.is_finite() {
                width / whole
            } else {
                1.0
            };
            let better = match best {
                None => true,
                Some((_, s, h)) => score > s || (score == s && share > h),
            };
            if better {
                best = Some((a, score, share));
            }
        }
        self.split = best.map(|(a, _, _)| a);
    }

    /// The boxes it splits into: one per state of a discrete atom, or two halves of a range.
    fn halves(&self) -> Vec<AtomBox> {
        let Some(a) = self.split else {
            return Vec::new();
        };
        split_box(&self.sub, a)
    }
}

/// `sub` split on atom `a`: one box per state, or the two halves of its range.
pub(crate) fn split_box(sub: &AtomBox, a: AtomId) -> Vec<AtomBox> {
    match &sub.doms[a.index()] {
        Dom::States(states) => states
            .iter()
            .map(|&s| {
                let mut b = sub.clone();
                b.doms[a.index()] = Dom::States([s].into());
                b
            })
            .collect(),
        Dom::Range(r) => {
            let m = r.mid();
            [Iv::new(r.lo, m), Iv::new(m, r.hi)]
                .into_iter()
                .map(|half| {
                    let mut b = sub.clone();
                    b.doms[a.index()] = Dom::Range(half);
                    b
                })
                .collect()
        }
    }
}

/// The discrete atoms `nodes` read that `sub` leaves with several states, in id order.
pub(crate) fn discrete_reads(
    graph: &Graph,
    nodes: &[NodeId],
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Vec<AtomId> {
    let mut ctx = Ctx::new(graph, sub, dc, work);
    let mut out = std::collections::BTreeSet::new();
    for &n in nodes {
        for &a in ctx.reads(n).iter() {
            if matches!(sub.doms.get(a.index()), Some(Dom::States(s)) if s.len() > 1) {
                out.insert(a);
            }
        }
    }
    out.into_iter().collect()
}

/// The ranged atoms `nodes` read that `sub` leaves with a range of some width, in id order.
pub(crate) fn ranged_reads(
    graph: &Graph,
    nodes: &[NodeId],
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Vec<AtomId> {
    let mut ctx = Ctx::new(graph, sub, dc, work);
    let mut out = std::collections::BTreeSet::new();
    for &n in nodes {
        for &a in ctx.reads(n).iter() {
            if matches!(sub.doms.get(a.index()), Some(Dom::Range(r)) if r.width() > 0.0) {
                out.insert(a);
            }
        }
    }
    out.into_iter().collect()
}

/// A number's outer bound: of a number, or of one given over part of the box.
pub(crate) fn number(v: &Val) -> Option<Bounds> {
    match v {
        Val::Num(b) => Some(*b),
        Val::Partial(p) => match &**p {
            Val::Num(b) => Some(*b),
            _ => None,
        },
        _ => None,
    }
}

/// `node` over one box: its value, and as a [`Leaf`] its outer bound (cut by monotonicity)
/// when it is a number, with the values reached at its points added to `inner`.
fn leaf(
    graph: &Graph,
    node: NodeId,
    sub: AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    inner: &mut Option<Iv>,
) -> (Val, Option<Leaf>) {
    let (v, dual, discrete) = {
        let mut ctx = Ctx::new(graph, &sub, dc, work);
        ctx.frozen = frozen.0.clone();
        let v = ctx.over_box(node);
        if number(&v).is_none() {
            return (v, None);
        }
        let dual = ad::walk(&mut ctx, node);
        let discrete: Vec<AtomId> = ctx
            .reads(node)
            .iter()
            .copied()
            .filter(|a| matches!(sub.doms.get(a.index()), Some(Dom::States(s)) if s.len() > 1))
            .collect();
        (v, dual, discrete)
    };
    let b = number(&v).expect("a number");
    if matches!(graph.nodes[node.index()], Node::Dc(_))
        && let Some(i) = b.inner
    {
        // The DC analysis gives its own inner bound, from its vertices.
        reach(inner, i);
    }
    let mut outer = b.outer;
    // Each end, with the atoms it is monotone in fixed at the end their derivatives point to.
    for high in [false, true] {
        let face = face(graph, node, &sub, &dual, high, frozen, dc, work);
        let Some((face, end)) = face else { continue };
        let cut = if high {
            Iv::new(outer.lo, end.hi.min(outer.hi))
        } else {
            Iv::new(end.lo.max(outer.lo), outer.hi)
        };
        if cut.lo <= cut.hi {
            outer = cut;
        }
        // The face's centre is a point of the box: its value is reached.
        let values = face
            .doms
            .iter()
            .map(|d| match d {
                Dom::Range(r) => r.mid(),
                Dom::States(s) => s.first().copied().unwrap_or(0) as f64,
            })
            .collect();
        if let Some(x) = point(graph, node, &sub, frozen, dc, work, values) {
            reach(inner, x);
        }
    }
    // The low point, the high point and the centre, by the derivatives' signs.
    let mut lo = Vec::with_capacity(sub.doms.len());
    let mut hi = Vec::with_capacity(sub.doms.len());
    let mut mid = Vec::with_capacity(sub.doms.len());
    for (i, d) in sub.doms.iter().enumerate() {
        match d {
            Dom::Range(r) => {
                let g = dual.of(AtomId::new(i));
                let falls = g.hi <= 0.0 && g.lo < 0.0;
                let (l, h) = if falls { (r.hi, r.lo) } else { (r.lo, r.hi) };
                lo.push(l);
                hi.push(h);
                mid.push(r.mid());
            }
            Dom::States(s) => {
                let first = s.first().copied().unwrap_or(0) as f64;
                let last = s.last().copied().unwrap_or(0) as f64;
                lo.push(first);
                hi.push(last);
                mid.push(first);
            }
        }
    }
    for values in [lo, hi, mid] {
        if let Some(x) = point(graph, node, &sub, frozen, dc, work, values) {
            reach(inner, x);
        }
    }
    let grad = dual.grad;
    (
        v,
        Some(Leaf {
            sub,
            outer,
            grad,
            discrete,
            split: None,
        }),
    )
}

/// Adds `x`, a value reached, to `inner`.
fn reach(inner: &mut Option<Iv>, x: Iv) {
    if x.lo.is_nan() || x.hi.is_nan() || !x.lo.is_finite() || !x.hi.is_finite() {
        return;
    }
    *inner = Some(inner.map_or(x, |i| i.hull(x)));
}

/// The value of `node` at the point `values` of `sub`, when the point says something of the
/// inner bound.
fn point(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
    values: Vec<f64>,
) -> Option<Iv> {
    let mut ctx = Ctx::new(graph, sub, dc, work);
    ctx.frozen = frozen.0.clone();
    ctx.at_point(node, AtomPoint { values })
        .as_ref()
        .and_then(number)
        .map(|b| b.outer)
        .filter(|x| !(x.lo.is_nan() || x.hi.is_nan()))
}

/// The face of `sub` where `node` takes its low end (or its high end, `high`): each ranged
/// atom the value is monotone in fixed at the end its derivative points to, again over the
/// smaller box until no derivative changes its mind (design 2.4, the monotonicity
/// extension). With the value's bounds over it; `None` when no atom is fixed.
#[allow(clippy::too_many_arguments)]
fn face(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dual: &ad::Dual,
    high: bool,
    frozen: &Frozen,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Option<(AtomBox, Iv)> {
    let mut b = sub.clone();
    let mut dual = dual.clone();
    let mut fixed = false;
    for _ in 0..=sub.doms.len() {
        let mut moved = false;
        for (i, d) in b.doms.iter_mut().enumerate() {
            let Dom::Range(r) = d else { continue };
            if r.width() <= 0.0 || r.width().is_nan() {
                continue;
            }
            let g = dual.of(AtomId::new(i));
            let rises = g.lo >= 0.0;
            let falls = g.hi <= 0.0;
            if !(rises || falls) {
                continue;
            }
            // A value that rises is lowest at the atom's low end.
            let at = if rises == !high { r.lo } else { r.hi };
            if !at.is_finite() {
                continue;
            }
            *d = Dom::Range(Iv::point(at));
            moved = true;
        }
        if !moved {
            break;
        }
        fixed = true;
        let mut ctx = Ctx::new(graph, &b, dc, work);
        ctx.frozen = frozen.0.clone();
        dual = ad::walk(&mut ctx, node);
    }
    if !fixed {
        return None;
    }
    let mut ctx = Ctx::new(graph, &b, dc, work);
    ctx.frozen = frozen.0.clone();
    let v = ctx.over_box(node);
    let end = number(&v)?.outer;
    Some((b, end))
}
