//! Forward-mode differentiation in interval arithmetic (design 2.4): a value over a box with
//! an interval that holds its derivative in each atom it reads, so the evaluator can see in
//! which atoms it is monotone.
//!
//! - Only the box's ranged atoms have derivatives; a discrete atom is split, never
//!   differentiated (design 2.5). An atom the value does not read has none listed: it is `0`.
//! - Each derivative holds every slope of the value over the box, so an atom whose derivative
//!   keeps one sign is one in which the value is monotone. Where the value jumps (an `if` or
//!   a `where` left either, a step of a curve, a value given over part of the box) or where
//!   nothing is known (the DC analysis, design 2.4), the atoms it reads have the
//!   derivative [`Iv::ENTIRE`].
//! - A value at a kink (`abs`, the corner of a `linear` curve, `min` of a set) has the hull of
//!   the slopes on each side, which holds every slope near it.
//! - `min(x)`, `max(x)` and `nominal(x)` are constants over the box: they cut the link to the
//!   atoms (design 2.8).
//! - The value of an arithmetic node is worked out with its derivatives; that of any other is
//!   the evaluator's outer bound (`eval/expr.rs`).

use std::collections::BTreeMap;

use netsmith_semantics::ir::{AggKind, BinOp, CurveKind, MathFn, Value};

use crate::Work;
use crate::eval::expr::{self, Ctx, truth_of};
use crate::model::{AtomBox, AtomId, DcOracle, Dom, Graph, Iv, Node, NodeId, Truth, Val};

/// An interval value and an interval gradient: for each atom it reads, by id, an interval
/// that holds the derivative over the box.
#[derive(Debug, Clone, PartialEq)]
pub struct Dual {
    pub value: Iv,
    /// Rising by atom; an atom not listed has the derivative `0`.
    pub grad: Vec<(AtomId, Iv)>,
}

impl Dual {
    /// A value that reads no atom.
    pub fn constant(value: Iv) -> Dual {
        Dual {
            value,
            grad: Vec::new(),
        }
    }

    /// Atom `a`, of range `value`: its derivative in itself is `1`.
    pub fn atom(a: AtomId, value: Iv) -> Dual {
        Dual {
            value,
            grad: vec![(a, Iv::point(1.0))],
        }
    }

    /// The derivative in atom `a`.
    pub fn of(&self, a: AtomId) -> Iv {
        self.grad
            .binary_search_by_key(&a, |&(b, _)| b)
            .map_or(Iv::point(0.0), |i| self.grad[i].1)
    }

    /// Whether the value is monotone in `a` over the box: its derivative keeps one sign.
    pub fn monotone_in(&self, a: AtomId) -> bool {
        let d = self.of(a);
        d.lo >= 0.0 || d.hi <= 0.0
    }

    /// The derivatives, each times `factor`.
    fn scaled(&self, factor: Iv, value: Iv) -> Dual {
        Dual {
            value,
            grad: self.grad.iter().map(|&(a, d)| (a, d * factor)).collect(),
        }
    }

    fn neg(&self) -> Dual {
        Dual {
            value: -self.value,
            grad: self.grad.iter().map(|&(a, d)| (a, -d)).collect(),
        }
    }

    fn add(&self, other: &Dual) -> Dual {
        Dual {
            value: self.value + other.value,
            grad: merge(&self.grad, &other.grad, |a, b| a + b),
        }
    }

    fn mul(&self, other: &Dual) -> Dual {
        let left = self.scaled(other.value, self.value);
        let right = other.scaled(self.value, other.value);
        Dual {
            value: self.value * other.value,
            grad: merge(&left.grad, &right.grad, |a, b| a + b),
        }
    }

    /// `self / other`: `(self' - q * other') / other`; `None` when `other` holds zero.
    fn div(&self, other: &Dual) -> Option<Dual> {
        let q = self.value.checked_div(other.value)?;
        let num = self.add(&other.scaled(-q, other.value));
        let grad = num
            .grad
            .iter()
            .map(|&(a, d)| (a, d.checked_div(other.value).unwrap_or(Iv::ENTIRE)))
            .collect();
        Some(Dual { value: q, grad })
    }

    /// The hull of two values and of their derivatives, each atom's taken from both (an atom
    /// one does not read has `0` there).
    fn hull(&self, other: &Dual) -> Dual {
        Dual {
            value: self.value.hull(other.value),
            grad: merge(&self.grad, &other.grad, |a, b| a.hull(b)),
        }
    }

    /// The same value, with the derivative in each atom of `atoms` every number.
    fn unknown_in(mut self, atoms: impl IntoIterator<Item = AtomId>) -> Dual {
        let mut grad: BTreeMap<AtomId, Iv> = self.grad.into_iter().collect();
        for a in atoms {
            grad.insert(a, Iv::ENTIRE);
        }
        self.grad = grad.into_iter().collect();
        self
    }
}

/// The derivatives of `a` and `b` merged by atom: `both` where each lists it, and where only
/// one does, `both` with `0` for the other.
fn merge(a: &[(AtomId, Iv)], b: &[(AtomId, Iv)], both: impl Fn(Iv, Iv) -> Iv) -> Vec<(AtomId, Iv)> {
    let zero = Iv::point(0.0);
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        match (a.get(i), b.get(j)) {
            (Some(&(x, dx)), Some(&(y, dy))) if x == y => {
                out.push((x, both(dx, dy)));
                i += 1;
                j += 1;
            }
            (Some(&(x, dx)), Some(&(y, _))) if x < y => {
                out.push((x, both(dx, zero)));
                i += 1;
            }
            (Some(_), Some(&(y, dy))) => {
                out.push((y, both(zero, dy)));
                j += 1;
            }
            (Some(&(x, dx)), None) => {
                out.push((x, both(dx, zero)));
                i += 1;
            }
            (None, Some(&(y, dy))) => {
                out.push((y, both(zero, dy)));
                j += 1;
            }
            (None, None) => break,
        }
    }
    out
}

/// The value of `node` over `sub` and its derivatives. A DC node's derivatives are not known:
/// each is [`Iv::ENTIRE`] (design 2.4).
pub fn gradient(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Dual {
    let mut cx = Ctx::new(graph, sub, dc, work);
    walk(&mut cx, node)
}

/// The ranged atoms of the box among `atoms`.
fn ranged(cx: &Ctx<'_>, atoms: &std::collections::BTreeSet<AtomId>) -> Vec<AtomId> {
    atoms
        .iter()
        .copied()
        .filter(|a| matches!(cx.sub.doms.get(a.index()), Some(Dom::Range(_))))
        .collect()
}

/// The outer bound of a value, or every number.
fn outer_of(v: &Val) -> Iv {
    match v {
        Val::Num(b) => b.outer,
        Val::Partial(v) => outer_of(v),
        _ => Iv::ENTIRE,
    }
}

/// The evaluator's value of `id`, with every atom it reads of unknown derivative.
fn opaque(cx: &mut Ctx<'_>, id: NodeId) -> Dual {
    let value = outer_of(&cx.over_box(id));
    let reads = cx.reads(id);
    let atoms = ranged(cx, &reads);
    Dual::constant(value).unknown_in(atoms)
}

/// The value of `id` over the box of `cx` and its derivatives.
pub(crate) fn walk(cx: &mut Ctx<'_>, id: NodeId) -> Dual {
    if let Some(d) = cx.duals.get(&id) {
        return d.clone();
    }
    cx.work.work += 1;
    let d = compute(cx, id);
    cx.duals.insert(id, d.clone());
    d
}

fn compute(cx: &mut Ctx<'_>, id: NodeId) -> Dual {
    let graph = cx.graph;
    match &graph.nodes[id.index()] {
        Node::Atom(a) => match cx.sub.doms.get(a.index()) {
            Some(Dom::Range(iv)) => Dual::atom(*a, *iv),
            _ => Dual::constant(outer_of(&cx.over_box(id))),
        },
        Node::Const(Value::Range(r)) => Dual::constant(expr::const_iv(r)),
        Node::Clip(iv) => Dual::constant(*iv),
        Node::Neg(a) => walk(cx, *a).neg(),
        Node::Bin(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), a, b) => {
            let (a, b) = (walk(cx, *a), walk(cx, *b));
            match op {
                BinOp::Add => a.add(&b),
                BinOp::Sub => a.add(&b.neg()),
                BinOp::Mul => a.mul(&b),
                _ => match a.div(&b) {
                    Some(q) => q,
                    None => opaque(cx, id),
                },
            }
        }
        Node::Bin(BinOp::Else, a, b) | Node::Else(a, b) => match cx.over_box(*a) {
            Val::Absent => walk(cx, *b),
            Val::Partial(_) => {
                // Where `a` stops being given the value jumps to `b`.
                let both = walk(cx, *a).hull(&walk(cx, *b));
                let reads = cx.reads(*a);
                let atoms = ranged(cx, &reads);
                both.unknown_in(atoms)
            }
            _ => walk(cx, *a),
        },
        Node::Range(lo, hi) => {
            let lo = lo.map(|n| walk(cx, n));
            let hi = hi.map(|n| walk(cx, n));
            let value = outer_of(&cx.over_box(id));
            let grads = match (lo, hi) {
                (Some(l), Some(h)) => l.hull(&h).grad,
                (Some(d), None) | (None, Some(d)) => d.grad,
                (None, None) => Vec::new(),
            };
            Dual { value, grad: grads }
        }
        Node::Math(MathFn::Min | MathFn::Max | MathFn::Nominal, _) => {
            Dual::constant(outer_of(&cx.over_box(id)))
        }
        Node::Math(f, args) if args.len() == 1 => {
            let u = walk(cx, args[0]);
            let x = u.value;
            let (value, factor) = match f {
                MathFn::Abs => {
                    let sign = if x.lo >= 0.0 {
                        Iv::point(1.0)
                    } else if x.hi <= 0.0 {
                        Iv::point(-1.0)
                    } else {
                        Iv::new(-1.0, 1.0)
                    };
                    (x.abs(), sign)
                }
                MathFn::Sqrt => {
                    let v = x.sqrt().unwrap_or(Iv::ENTIRE);
                    let factor = if x.lo > 0.0 {
                        Iv::point(1.0)
                            .checked_div(Iv::point(2.0) * v)
                            .unwrap_or(Iv::at_least(0.0))
                    } else {
                        Iv::at_least(0.0)
                    };
                    (v, factor)
                }
                MathFn::Ln => {
                    let v = x.ln().unwrap_or(Iv::ENTIRE);
                    let factor = if x.lo > 0.0 {
                        Iv::point(1.0).checked_div(x).unwrap_or(Iv::at_least(0.0))
                    } else {
                        Iv::at_least(0.0)
                    };
                    (v, factor)
                }
                _ => {
                    let v = x.exp();
                    (v, v)
                }
            };
            u.scaled(factor, value)
        }
        Node::CurveRead(c, x) => curve_read(cx, id, *c, *x),
        Node::If(c, a, b) => {
            let c_val = cx.over_box(*c);
            match truth_of(&c_val) {
                Some(Truth::True) => walk(cx, *a),
                Some(Truth::False) => walk(cx, *b),
                _ if matches!(c_val, Val::Absent) => walk(cx, *b),
                _ => {
                    // Where the condition turns, the value jumps from one arm to the other.
                    let both = walk(cx, *a).hull(&walk(cx, *b));
                    let reads = cx.reads(*c);
                    let atoms = ranged(cx, &reads);
                    Dual {
                        value: outer_of(&cx.over_box(id)),
                        ..both.unknown_in(atoms)
                    }
                }
            }
        }
        Node::Match(x, arms) => {
            let Val::Variants(_, set) = cx.over_box(*x) else {
                return opaque(cx, id);
            };
            let mut out: Option<Dual> = None;
            for (variants, arm) in arms {
                if variants.iter().any(|v| set.contains(v)) {
                    let d = walk(cx, *arm);
                    out = Some(out.map_or(d.clone(), |o| o.hull(&d)));
                }
            }
            let reads = cx.reads(*x);
            let atoms = ranged(cx, &reads);
            match out {
                Some(d) => Dual {
                    value: outer_of(&cx.over_box(id)),
                    ..d.unknown_in(atoms)
                },
                None => opaque(cx, id),
            }
        }
        Node::Agg { kind, terms, tail } => {
            aggregate(cx, id, *kind, terms, tail.as_ref().map(|(m, t)| (m, *t)))
        }
        _ => opaque(cx, id),
    }
}

/// A curve read at `x`: on each segment of a `linear` curve the line through its points, on a
/// `steps` curve the step's y; the hull over the segments or steps `x` touches.
fn curve_read(cx: &mut Ctx<'_>, id: NodeId, c: NodeId, x: NodeId) -> Dual {
    let graph = cx.graph;
    let (kind, points): (CurveKind, Vec<(Dual, Dual)>) = match &graph.nodes[c.index()] {
        Node::Curve(kind, points) => (
            *kind,
            points
                .iter()
                .map(|&(px, py)| (walk(cx, px), walk(cx, py)))
                .collect(),
        ),
        Node::Const(Value::Curve(kind, points)) => (
            *kind,
            points
                .iter()
                .map(|(px, py)| {
                    (
                        Dual::constant(expr::const_iv(px)),
                        Dual::constant(expr::const_iv(py)),
                    )
                })
                .collect(),
        ),
        // A number read as a curve is the same at every x.
        _ if matches!(cx.over_box(c), Val::Num(_)) => return walk(cx, c),
        _ => return opaque(cx, id),
    };
    // A point whose x moves has no fixed segment.
    if points.is_empty()
        || points
            .iter()
            .any(|(px, _)| !px.grad.is_empty() || !px.value.is_point())
    {
        return opaque(cx, id);
    }
    let value = outer_of(&cx.over_box(id));
    let xd = walk(cx, x);
    let xv = xd.value;
    let mut out: Option<Dual> = None;
    let mut touched = 0;
    match kind {
        CurveKind::Linear if points.len() > 1 => {
            for pair in points.windows(2) {
                let ((x1, y1), (x2, y2)) = (&pair[0], &pair[1]);
                let (x1v, x2v) = (x1.value.lo, x2.value.lo);
                let Some(part) = xv.intersect(Iv::new(x1v, x2v)) else {
                    continue;
                };
                touched += 1;
                // `y1 + (y2 - y1) * (x - x1) / (x2 - x1)`, with `x` inside the segment.
                let xs = Dual {
                    value: part,
                    grad: xd.grad.clone(),
                };
                let t = xs
                    .add(&x1.neg())
                    .div(&x2.add(&x1.neg()))
                    .unwrap_or_else(|| Dual::constant(Iv::new(0.0, 1.0)));
                let line = y1.add(&y2.add(&y1.neg()).mul(&t));
                out = Some(out.map_or(line.clone(), |o| o.hull(&line)));
            }
        }
        CurveKind::Linear => {
            touched = 1;
            out = Some(points[0].1.clone());
        }
        CurveKind::Steps => {
            for (i, (xi, yi)) in points.iter().enumerate() {
                let above_prev = i == 0 || xv.hi > points[i - 1].0.value.lo;
                if above_prev && xv.lo <= xi.value.hi {
                    touched += 1;
                    out = Some(out.map_or(yi.clone(), |o| o.hull(yi)));
                }
            }
        }
    }
    let Some(d) = out else {
        return Dual::constant(value);
    };
    let d = Dual { value, ..d };
    if kind == CurveKind::Steps && touched > 1 {
        // Between two steps the value jumps.
        let reads = cx.reads(x);
        let atoms = ranged(cx, &reads);
        return d.unknown_in(atoms);
    }
    d
}

/// An aggregate's derivatives: a `sum` adds its terms', a tail's times its count; a `count`
/// counts a tail's count; `min` and `max` take the hull of their terms'. A term that may be
/// out of the set, by a `where` left either, jumps in and out: the atoms its filter reads
/// are of unknown derivative.
fn aggregate(
    cx: &mut Ctx<'_>,
    id: NodeId,
    kind: AggKind,
    terms: &[NodeId],
    tail: Option<(&netsmith_elaborate::model::Mult, NodeId)>,
) -> Dual {
    if matches!(kind, AggKind::Any | AggKind::All) {
        return opaque(cx, id);
    }
    let value = outer_of(&cx.over_box(id));
    let mut jumps: Vec<AtomId> = Vec::new();
    let mut parts: Vec<Dual> = Vec::new();
    for &t in terms {
        let v = cx.over_box(t);
        if matches!(v, Val::Absent) {
            continue;
        }
        let mut d = match kind {
            AggKind::Count => Dual::constant(match truth_of(&v) {
                Some(Truth::True) => Iv::point(1.0),
                Some(Truth::False) => Iv::point(0.0),
                _ => Iv::new(0.0, 1.0),
            }),
            _ => walk(cx, t),
        };
        let unsure = matches!(v, Val::Partial(_))
            || (kind == AggKind::Count && truth_of(&v) != Some(Truth::True));
        if unsure {
            let reads = cx.reads(t);
            jumps.extend(ranged(cx, &reads));
            if kind != AggKind::Count {
                d = d.hull(&Dual::constant(Iv::point(0.0)));
            }
        }
        parts.push(d);
    }
    if let Some((mult, t)) = tail {
        let v = cx.over_box(t);
        let each = match kind {
            AggKind::Count => Dual::constant(match truth_of(&v) {
                Some(Truth::True) => Iv::point(1.0),
                Some(Truth::False) => Iv::point(0.0),
                _ => Iv::new(0.0, 1.0),
            }),
            _ => walk(cx, t),
        };
        if matches!(v, Val::Partial(_))
            || (kind == AggKind::Count && truth_of(&v) == Some(Truth::Either))
        {
            let reads = cx.reads(t);
            jumps.extend(ranged(cx, &reads));
        }
        // How many the tail stands for: the product of `n - lo` over its factors.
        let mut m = Dual::constant(Iv::point(1.0));
        let mut counts = Vec::new();
        for f in &mult.factors {
            let Some(a) = cx.count_atom(f.count) else {
                return opaque(cx, id);
            };
            counts.push(a);
            let n = match cx.sub.doms.get(a.index()) {
                Some(Dom::Range(iv)) => Dual::atom(a, *iv),
                Some(Dom::States(s)) => Dual::constant(Iv::new(
                    s.first().copied().unwrap_or(0) as f64,
                    s.last().copied().unwrap_or(0) as f64,
                )),
                None => return opaque(cx, id),
            };
            m = m.mul(&n.add(&Dual::constant(Iv::point(-(f.lo as f64)))));
        }
        match kind {
            AggKind::Sum | AggKind::Count => parts.push(each.mul(&m)),
            _ => {
                if m.value.holds_zero() {
                    // The tail is in the set only where `m > 0`.
                    jumps.extend(counts);
                }
                parts.push(each);
            }
        }
    }
    let mut out = match kind {
        AggKind::Sum | AggKind::Count => parts
            .iter()
            .fold(Dual::constant(Iv::point(0.0)), |acc, d| acc.add(d)),
        _ => match parts.split_first() {
            None => Dual::constant(value),
            Some((first, rest)) => rest.iter().fold(first.clone(), |acc, d| acc.hull(d)),
        },
    };
    out.value = value;
    let mut by_atom: BTreeMap<AtomId, ()> = BTreeMap::new();
    for a in jumps {
        by_atom.insert(a, ());
    }
    out.unknown_in(by_atom.into_keys())
}
