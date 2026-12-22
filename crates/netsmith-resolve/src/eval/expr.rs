//! A node's value over a box (01 4.1–4.4; 11 4.1–4.4; 10 4.2; design 2.2–2.3): its outer
//! bound by interval arithmetic and its inner bound from the box's vertices, through the
//! operators, `min`, `max`, `nominal`, `abs`, `sqrt`, `ln` and `exp`, `else` and `given`,
//! curves, aggregates, `if` and `match`, and the DC analysis by its [`DcOracle`].
//!
//! - **The outer bound** is the natural interval extension, rounded outward
//!   (`num/interval.rs`): sound, and exact where every atom is read once.
//! - **The inner bound** is the hull of the value at points of the box, each a value the
//!   design takes. The points are chosen by the interval derivatives over the box
//!   (`num/ad.rs`): an atom in which the value rises is taken at its low end for the low point
//!   and its high end for the high point, one in which it falls the other way round, and one
//!   whose derivative changes sign at its ends too; a third point is the box's centre. A value
//!   monotone in every atom is exact from its two points (design 2.4). A discrete atom is
//!   taken at its first state for the low point and its last for the high one. The inner
//!   bound is only of the value asked for: a part of it is worked out over the box alone.
//!   At a point, a range value (`0A .. .max_current`) is every value of it. A member of a
//!   circle (`Node::Clip`) is its interval, a range of uncertainty: unless it is one value, a
//!   point that reads it does not count towards the inner bound (design 2.6). A `Dc` node
//!   alone takes the DC analysis's own bounds.
//! - **Splitting** a box (P3): `min`, `max` and `nominal` are worked out over the box `eval`
//!   is given, so a split that must keep them at the whole box's value evaluates them there
//!   first.
//! - **`min(x)`, `max(x)` and `nominal(x)`** cut the link to the atoms: each is worked out from
//!   `x` over the whole box given, as a range that holds the true end, `min(x)` in
//!   `outer.lo..inner.lo` (design 2.8). At a point it keeps that value; when it is a range
//!   (`x` widened), no point that reads it counts towards the inner bound.
//! - **Not given and not evaluated** pass through the operators: a value read past a curve's
//!   end is `Val::Absent`, given over part of the box it is `Val::Partial`, `else` takes its
//!   right side where its left is not given, and `given` is `false`, either or `true`. A value
//!   that waits for slots is `Val::NotEvaluated`, with every slot it waits for.
//! - **`if` and `match`** take the arm their condition decides, and the hull of the arms it
//!   leaves either (11 4.3.1): no splitting here (that is `eval/exact.rs`). An `if` whose
//!   condition is not given takes neither arm: it is not evaluated, and so is everything that
//!   reads it (`board(Environment).life == Life::End` on a board with no environment; the
//!   owner's decision of 2026-12-22).
//! - **A number read as a curve** (a row's `.bias_ratio` of `1` where others publish a
//!   curve) is that number at every x.
//! - **A divisor that holds zero** has no quotient: the value is every number, and the divisor
//!   is noted with its range, for the message `the divisor 0A..1A includes zero` (01 4.5,
//!   [`divisor_message`]).
//! - **A discrete atom** (a `Bool` or an enum the design leaves either) is a set of states.
//!   Its kind is not in the graph, so it is read by where it is used: as a truth in a
//!   condition (state 0 `false`, 1 `true`), as variants in a `match` or against a variant.
//!   Alone, as the whole value, a set of states 0 and 1 is a truth, and any other set is
//!   `Val::Variants` of [`STATES`].
//!
//! Each node computed counts one unit of `Work::work`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use netsmith_elaborate::model::{CountId, Mult, SlotId};
use netsmith_semantics::consts::{ConstRange, RULE_DIVISOR_ZERO};
use netsmith_semantics::ids::EnumId;
use netsmith_semantics::ir::{AggKind, BinOp, MathFn, QTy, Value};

use super::{agg, bool3, curves};
use crate::Work;
use crate::messages;
use crate::model::{
    AtomBox, AtomId, AtomKind, AtomPoint, Bounds, DcOracle, Dom, Graph, Iv, Node, NodeId, Truth,
    Val,
};
use crate::num::ad::{self, Dual};

/// The enum of a discrete atom's states read as variants, where the graph does not say which
/// enum it is: each variant is the state's index.
pub const STATES: EnumId = EnumId(u32::MAX);

/// The rule of a divisor that holds zero: the checker's (01 4.5), for a range worked out
/// from members.
pub const DIVISOR_ZERO: &str = RULE_DIVISOR_ZERO;

/// A divisor whose range holds zero, found while evaluating.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZeroDivisor {
    /// The divisor's node.
    pub node: NodeId,
    /// Its range over the box.
    pub divisor: Iv,
}

/// `the divisor 0A..1A includes zero` (01 4.5), for a divisor of type `q`.
pub fn divisor_message(divisor: Iv, q: QTy) -> String {
    format!("the divisor {} includes zero", messages::range(divisor, q))
}

/// The value of `node` over `sub`, with no splitting (exactness is P3's `eval/exact.rs`).
pub fn eval(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Val {
    eval_noting(graph, node, sub, dc, work).0
}

/// As [`eval`], with the divisors that hold zero over `sub`, by node.
pub fn eval_noting(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> (Val, Vec<ZeroDivisor>) {
    let mut cx = Ctx::new(graph, sub, dc, work);
    let value = cx.bounds(node);
    let zero = cx
        .zero
        .iter()
        .map(|(&node, &divisor)| ZeroDivisor { node, divisor })
        .collect();
    (value, zero)
}

/// `v` as a truth: a `Bool`, or a discrete atom's states 0 and 1. `None` for anything else.
pub fn truth_of(v: &Val) -> Option<Truth> {
    match v {
        Val::Truth(t) => Some(*t),
        Val::Variants(e, s) if *e == STATES => states_truth(s),
        _ => None,
    }
}

fn states_truth(s: &BTreeSet<netsmith_semantics::ids::VariantId>) -> Option<Truth> {
    let f = s.iter().any(|v| v.0 == 0);
    let t = s.iter().any(|v| v.0 == 1);
    if s.iter().any(|v| v.0 > 1) {
        return None;
    }
    match (f, t) {
        (true, true) => Some(Truth::Either),
        (true, false) => Some(Truth::False),
        (false, true) => Some(Truth::True),
        (false, false) => None,
    }
}

/// A point of the box, as a box of one value per atom, with its own values.
struct Point {
    doms: AtomBox,
    at: AtomPoint,
    memo: HashMap<NodeId, Val>,
    /// Something at this point has no value (a DC point not solved, a divisor of zero) or
    /// is a range of uncertainty (a widened `min`): the point says nothing of the inner bound.
    spoiled: bool,
}

impl Point {
    fn new(at: AtomPoint, sub: &AtomBox) -> Point {
        let doms = at
            .values
            .iter()
            .zip(&sub.doms)
            .map(|(&x, d)| match d {
                Dom::Range(_) => Dom::Range(Iv::point(x)),
                Dom::States(_) => Dom::States(BTreeSet::from([x as u32])),
            })
            .collect();
        Point {
            doms: AtomBox { doms },
            at,
            memo: HashMap::new(),
            spoiled: false,
        }
    }
}

/// One evaluation over a box: the box's values of the nodes, the frozen ends of `min`, `max`
/// and `nominal`, the atoms each node reads and the derivatives (`num/ad.rs`).
pub(crate) struct Ctx<'a> {
    pub graph: &'a Graph,
    pub sub: &'a AtomBox,
    pub dc: &'a mut dyn DcOracle,
    pub work: &'a mut Work,
    /// The divisors that hold zero, by node.
    pub zero: BTreeMap<NodeId, Iv>,
    memo: HashMap<NodeId, Val>,
    /// The values of `min`, `max` and `nominal` nodes, worked out over the whole box: a split
    /// (`eval/exact.rs`) sets them from the box it splits.
    pub(crate) frozen: HashMap<NodeId, Val>,
    reads: HashMap<NodeId, Rc<BTreeSet<AtomId>>>,
    pub(crate) duals: HashMap<NodeId, Dual>,
    counts: Option<BTreeMap<CountId, AtomId>>,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(
        graph: &'a Graph,
        sub: &'a AtomBox,
        dc: &'a mut dyn DcOracle,
        work: &'a mut Work,
    ) -> Ctx<'a> {
        Ctx {
            graph,
            sub,
            dc,
            work,
            zero: BTreeMap::new(),
            memo: HashMap::new(),
            frozen: HashMap::new(),
            reads: HashMap::new(),
            duals: HashMap::new(),
            counts: None,
        }
    }

    /// The value of `id` over the box with its inner bound.
    pub(crate) fn bounds(&mut self, id: NodeId) -> Val {
        let v = self.val(id, &mut None);
        if matches!(self.graph.nodes[id.index()], Node::Dc(_)) {
            // The DC analysis gives its own inner bound, from its vertices.
            return v;
        }
        let v = match v {
            Val::Num(b) => Val::Num(self.inner(id, b)),
            Val::Partial(p) => match *p {
                Val::Num(b) => Val::Partial(Box::new(Val::Num(self.inner(id, b)))),
                other => Val::Partial(Box::new(other)),
            },
            other => other,
        };
        alone(v)
    }

    /// The value of `id` at the point `at` of the box; `None` when the point says nothing of
    /// the inner bound (a DC point not solved, a divisor of zero, a widened `min`). For the
    /// splitting of `eval/exact.rs`.
    pub(crate) fn at_point(&mut self, id: NodeId, at: AtomPoint) -> Option<Val> {
        let mut pt = Some(Point::new(at, self.sub));
        let v = self.val(id, &mut pt);
        if pt.is_some_and(|p| p.spoiled) {
            None
        } else {
            Some(v)
        }
    }

    /// The value of `id` over the box, its outer bound.
    pub(crate) fn over_box(&mut self, id: NodeId) -> Val {
        self.val(id, &mut None)
    }

    /// `b` with the inner bound of `id`: the hull of its values at the points the derivatives
    /// choose.
    fn inner(&mut self, id: NodeId, b: Bounds) -> Bounds {
        let dual = ad::walk(self, id);
        let mut inner: Option<Iv> = None;
        for at in self.points(&dual) {
            let mut pt = Some(Point::new(at, self.sub));
            let v = self.val(id, &mut pt);
            let spoiled = pt.as_ref().is_some_and(|p| p.spoiled);
            let x = match v {
                Val::Num(x) => x.outer,
                Val::Partial(p) => match *p {
                    Val::Num(x) => x.outer,
                    _ => continue,
                },
                _ => continue,
            };
            if spoiled || x.lo.is_nan() || x.hi.is_nan() {
                continue;
            }
            inner = Some(inner.map_or(x, |i| i.hull(x)));
        }
        Bounds {
            outer: b.outer,
            inner: inner.and_then(|i| i.intersect(b.outer)),
        }
    }

    /// The low point, the high point and the centre, by the signs of `dual`'s derivatives.
    fn points(&self, dual: &Dual) -> Vec<AtomPoint> {
        let grad: BTreeMap<AtomId, Iv> = dual.grad.iter().copied().collect();
        let mut lo = Vec::with_capacity(self.sub.doms.len());
        let mut hi = Vec::with_capacity(self.sub.doms.len());
        let mut mid = Vec::with_capacity(self.sub.doms.len());
        for (i, d) in self.sub.doms.iter().enumerate() {
            match d {
                Dom::Range(r) => {
                    let (l, h) = match grad.get(&AtomId::new(i)) {
                        None => (r.mid(), r.mid()),
                        Some(g) if g.hi <= 0.0 && g.lo < 0.0 => (r.hi, r.lo),
                        Some(_) => (r.lo, r.hi),
                    };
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
        [lo, hi, mid]
            .into_iter()
            .map(|values| AtomPoint { values })
            .collect()
    }

    /// The domain of atom `a` here: at the point, or over the box.
    fn dom<'p>(&'p self, a: AtomId, pt: &'p Option<Point>) -> Option<&'p Dom> {
        let doms = pt.as_ref().map_or(self.sub, |p| &p.doms);
        doms.doms.get(a.index())
    }

    /// The atom of count variable `c`.
    pub(crate) fn count_atom(&mut self, c: CountId) -> Option<AtomId> {
        let graph = self.graph;
        let counts = self.counts.get_or_insert_with(|| {
            graph
                .atoms
                .iter()
                .enumerate()
                .filter_map(|(i, a)| match a.kind {
                    AtomKind::Count(c) => Some((c, AtomId::new(i))),
                    _ => None,
                })
                .collect()
        });
        counts.get(&c).copied()
    }

    /// The atoms `id` reads; for a node of the DC analysis those its oracle says it depends
    /// on, and every ranged atom of the box for one the oracle does not say. A time is its
    /// formula (`time::build`), and one not given reads nothing.
    pub(crate) fn reads(&mut self, id: NodeId) -> Rc<BTreeSet<AtomId>> {
        if let Some(r) = self.reads.get(&id) {
            return r.clone();
        }
        let graph = self.graph;
        let node = &graph.nodes[id.index()];
        let mut set = BTreeSet::new();
        match node {
            Node::Atom(a) => {
                set.insert(*a);
            }
            Node::Dc(q) => match self.dc.depends(*q) {
                Some(atoms) => set.extend(atoms),
                None => set.extend(
                    self.sub
                        .doms
                        .iter()
                        .enumerate()
                        .filter(|(_, d)| matches!(d, Dom::Range(_)))
                        .map(|(i, _)| AtomId::new(i)),
                ),
            },
            Node::Agg {
                tail: Some((mult, _)),
                ..
            } => {
                let mult = mult.clone();
                for f in &mult.factors {
                    set.extend(self.count_atom(f.count));
                }
            }
            Node::LineOn { line, .. } => {
                set.extend(graph.atoms.iter().enumerate().filter_map(|(i, a)| {
                    (a.kind == AtomKind::Line(*line)).then_some(AtomId::new(i))
                }));
            }
            _ => {}
        }
        for c in children(node) {
            set.extend(self.reads(c).iter().copied());
        }
        let r = Rc::new(set);
        self.reads.insert(id, r.clone());
        r
    }

    /// The value of `id` over the box (`pt` `None`) or at a point.
    fn val(&mut self, id: NodeId, pt: &mut Option<Point>) -> Val {
        let known = match pt {
            Some(p) => p.memo.get(&id),
            None => self.memo.get(&id),
        };
        if let Some(v) = known {
            return v.clone();
        }
        self.work.work += 1;
        let v = self.compute(id, pt);
        match pt {
            Some(p) => p.memo.insert(id, v.clone()),
            None => self.memo.insert(id, v.clone()),
        };
        v
    }

    fn compute(&mut self, id: NodeId, pt: &mut Option<Point>) -> Val {
        let graph = self.graph;
        match &graph.nodes[id.index()] {
            Node::Atom(a) => match self.dom(*a, pt) {
                Some(Dom::Range(iv)) => num(*iv),
                Some(Dom::States(s)) => Val::Variants(
                    STATES,
                    s.iter()
                        .map(|&x| netsmith_semantics::ids::VariantId(x))
                        .collect(),
                ),
                None => Val::NotEvaluated(Vec::new()),
            },
            Node::Const(v) => constant(v),
            Node::Neg(a) => {
                let a = self.val(*a, pt);
                lift(a, |a| match a {
                    Val::Num(b) => num(-b.outer),
                    _ => mistyped(),
                })
            }
            Node::Not(a) => {
                let a = self.val(*a, pt);
                lift(a, |a| match truth_of(&a) {
                    Some(t) => Val::Truth(bool3::not(t)),
                    None => mistyped(),
                })
            }
            Node::Bin(BinOp::Else, a, b) | Node::Else(a, b) => self.fallback(*a, *b, pt),
            Node::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
                let left = self.val(*a, pt);
                // `false and x` is false and `true or x` true, whatever `x` is.
                let decides = if *op == BinOp::And {
                    Truth::False
                } else {
                    Truth::True
                };
                if truth_of(&left) == Some(decides) {
                    return left;
                }
                let right = self.val(*b, pt);
                if truth_of(&right) == Some(decides) {
                    return right;
                }
                lift2(left, right, |l, r| match (truth_of(&l), truth_of(&r)) {
                    (Some(l), Some(r)) => Val::Truth(bool3::logic(*op, l, r)),
                    _ => mistyped(),
                })
            }
            Node::Bin(op, a, b) => {
                let (an, bn) = (*a, *b);
                let a = self.val(an, pt);
                let b = self.val(bn, pt);
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                        self.arith(*op, a, b, bn, pt)
                    }
                    _ => lift2(a, b, |a, b| comparison(*op, &a, &b)),
                }
            }
            Node::Range(lo, hi) => {
                let lo = lo.map_or(num(Iv::ENTIRE), |n| self.val(n, pt));
                let hi = hi.map_or(num(Iv::ENTIRE), |n| self.val(n, pt));
                lift2(lo, hi, |lo, hi| match (lo, hi) {
                    // An end that is itself a range counts at its widest (01 4.3).
                    (Val::Num(l), Val::Num(h)) => {
                        let (l, h) = (l.outer.lo, h.outer.hi);
                        num(Iv::new(l.min(h), l.max(h)))
                    }
                    _ => mistyped(),
                })
            }
            Node::Tolerance(x, t) => {
                let x = self.val(*x, pt);
                let t = self.val(*t, pt);
                lift2(x, t, |x, t| match (x, t) {
                    (Val::Num(x), Val::Num(t)) => num(tolerance(x.outer, t.outer)),
                    _ => mistyped(),
                })
            }
            Node::Given(a) => match self.val(*a, pt) {
                Val::Absent => Val::Truth(Truth::False),
                Val::Partial(_) => Val::Truth(Truth::Either),
                v @ Val::NotEvaluated(_) => v,
                _ => Val::Truth(Truth::True),
            },
            Node::Math(f @ (MathFn::Min | MathFn::Max | MathFn::Nominal), args) => {
                let v = self.frozen(id, *f, args);
                if let Some(p) = pt.as_mut()
                    && !narrow(&v)
                {
                    p.spoiled = true;
                }
                v
            }
            Node::Math(f, args) => {
                let Some(&a) = args.first() else {
                    return mistyped();
                };
                let a = self.val(a, pt);
                let f = *f;
                let mut no_value = false;
                let v = lift(a, |a| match a {
                    Val::Num(b) => {
                        let x = b.outer;
                        let y = match f {
                            MathFn::Abs => Some(x.abs()),
                            MathFn::Sqrt => x.sqrt(),
                            MathFn::Ln => x.ln(),
                            MathFn::Exp => Some(x.exp()),
                            _ => None,
                        };
                        no_value = y.is_none();
                        num(y.unwrap_or(Iv::ENTIRE))
                    }
                    _ => mistyped(),
                });
                if no_value && let Some(p) = pt.as_mut() {
                    p.spoiled = true;
                }
                v
            }
            Node::Curve(kind, points) => {
                let mut out = Vec::with_capacity(points.len());
                for &(x, y) in points {
                    let x = self.val(x, pt);
                    let y = self.val(y, pt);
                    match (x, y) {
                        (Val::Num(x), Val::Num(y)) => out.push((outer(x), outer(y))),
                        (Val::NotEvaluated(a), Val::NotEvaluated(b)) => {
                            return Val::NotEvaluated(union(a, b));
                        }
                        (v @ Val::NotEvaluated(_), _) | (_, v @ Val::NotEvaluated(_)) => return v,
                        _ => return mistyped(),
                    }
                }
                Val::Curve(*kind, out)
            }
            Node::CurveRead(c, x) => {
                let c = self.val(*c, pt);
                let x = self.val(*x, pt);
                lift2(c, x, |c, x| match (c, x) {
                    (Val::Curve(kind, points), Val::Num(x)) => curves::read(kind, &points, &x),
                    // A number where a curve is read is the same at every x: a row that
                    // publishes no curve (`.bias_ratio ?= 1`).
                    (c @ Val::Num(_), Val::Num(_)) => c,
                    _ => mistyped(),
                })
            }
            Node::If(c, a, b) => {
                let c = self.val(*c, pt);
                match c {
                    // A condition that is not given decides no arm (`board(Environment).life
                    // == Life::End` on a board with no environment): everything that reads
                    // the `if` is not evaluated.
                    Val::Absent => Val::NotEvaluated(Vec::new()),
                    Val::NotEvaluated(_) => c,
                    Val::Partial(c) => {
                        let v = self.branch(truth_of(&c), *a, *b, pt);
                        partial(v)
                    }
                    c => self.branch(truth_of(&c), *a, *b, pt),
                }
            }
            Node::Match(x, arms) => {
                let x = self.val(*x, pt);
                let (x, part) = match x {
                    Val::NotEvaluated(_) | Val::Absent => return x,
                    Val::Partial(x) => (*x, true),
                    x => (x, false),
                };
                let Val::Variants(_, set) = x else {
                    return mistyped();
                };
                let mut out: Option<Val> = None;
                for (variants, arm) in arms {
                    if variants.iter().any(|v| set.contains(v)) {
                        let v = self.val(*arm, pt);
                        out = Some(match out {
                            None => v,
                            Some(o) => join(o, v),
                        });
                    }
                }
                let v = out.unwrap_or_else(mistyped);
                if part { partial(v) } else { v }
            }
            Node::Agg { kind, terms, tail } => self.aggregate(*kind, terms, tail.as_ref(), pt),
            Node::Dc(q) => match pt {
                None => Val::Num(self.dc.bounds(*q, self.sub)),
                Some(p) => {
                    let x = self.dc.at(*q, &p.at);
                    if x.is_nan() {
                        p.spoiled = true;
                        Val::Num(Bounds::UNKNOWN)
                    } else {
                        num(Iv::point(x))
                    }
                }
            },
            // A time that is given is its formula (`time::build`, `time::lower`): a question
            // left is one whose time is not given (14 4.2.3).
            Node::UpAt(_) | Node::TimeAt(..) => Val::Absent,
            Node::LineOn { line, pin } => {
                let atom = graph
                    .atoms
                    .iter()
                    .position(|a| a.kind == AtomKind::Line(*line))
                    .map(AtomId::new);
                let truth = match atom.and_then(|a| self.dom(a, pt)) {
                    Some(Dom::States(s)) => {
                        if !s.contains(&pin.0) {
                            Truth::False
                        } else if s.len() == 1 {
                            Truth::True
                        } else {
                            Truth::Either
                        }
                    }
                    _ => Truth::Either,
                };
                Val::Truth(truth)
            }
            Node::Pin(p) => Val::Pin(*p),
            // A circle's member is a range of uncertainty: no point of the box reaches every
            // value of it, so a point that reads it says nothing of the inner bound unless the
            // circle has settled on one value (design 2.6).
            Node::Clip(iv) => {
                let v = num(*iv);
                if let Some(p) = pt.as_mut()
                    && !narrow(&v)
                {
                    p.spoiled = true;
                }
                v
            }
            Node::Absent => Val::Absent,
            Node::Unknown(slots) => Val::NotEvaluated(slots.clone()),
        }
    }

    /// `a op b` for an arithmetic `op`; `divisor` is `b`'s node, noted when it holds zero.
    fn arith(&mut self, op: BinOp, a: Val, b: Val, divisor: NodeId, pt: &mut Option<Point>) -> Val {
        let mut zero: Option<Iv> = None;
        let v = lift2(a, b, |a, b| match (a, b) {
            (Val::Num(a), Val::Num(b)) => {
                let (a, b) = (a.outer, b.outer);
                num(match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a * b,
                    _ => match a.checked_div(b) {
                        Some(q) => q,
                        None => {
                            zero = Some(b);
                            Iv::ENTIRE
                        }
                    },
                })
            }
            _ => mistyped(),
        });
        if let Some(z) = zero {
            match pt {
                Some(p) => p.spoiled = true,
                None => {
                    self.zero.insert(divisor, z);
                }
            }
        }
        v
    }

    /// `a else b`: `a` where it is given, `b` where it is not.
    fn fallback(&mut self, a: NodeId, b: NodeId, pt: &mut Option<Point>) -> Val {
        match self.val(a, pt) {
            Val::Absent => self.val(b, pt),
            Val::Partial(given) => {
                let other = self.val(b, pt);
                join(*given, other)
            }
            v => v,
        }
    }

    /// The arm of `if` its condition decides, or the hull of both.
    fn branch(&mut self, c: Option<Truth>, a: NodeId, b: NodeId, pt: &mut Option<Point>) -> Val {
        match c {
            Some(Truth::True) => self.val(a, pt),
            Some(Truth::False) => self.val(b, pt),
            Some(Truth::Either) => {
                let a = self.val(a, pt);
                let b = self.val(b, pt);
                join(a, b)
            }
            None => mistyped(),
        }
    }

    /// How many a tail of multiplicity `mult` stands for: the product of `n - lo` over its
    /// factors, each `n` its count atom's value, never below zero.
    fn multiplicity(&mut self, mult: &Mult, pt: &Option<Point>) -> Option<Iv> {
        let mut m = Iv::point(1.0);
        for f in &mult.factors {
            let atom = self.count_atom(f.count)?;
            let n = match self.dom(atom, pt)? {
                Dom::Range(iv) => *iv,
                Dom::States(s) => Iv::new(*s.first()? as f64, *s.last()? as f64),
            };
            let k = (n - Iv::point(f.lo as f64))
                .intersect(Iv::at_least(0.0))
                .unwrap_or(Iv::point(0.0));
            m = m * k;
            self.work.work += 1;
        }
        Some(m)
    }

    fn aggregate(
        &mut self,
        kind: AggKind,
        terms: &[NodeId],
        tail: Option<&(Mult, NodeId)>,
        pt: &mut Option<Point>,
    ) -> Val {
        let terms: Vec<Val> = terms.iter().map(|&t| self.val(t, pt)).collect();
        let tail = match tail {
            None => None,
            Some((mult, t)) => {
                let Some(m) = self.multiplicity(mult, pt) else {
                    return Val::NotEvaluated(Vec::new());
                };
                Some((num_bounds(m), self.val(*t, pt)))
            }
        };
        agg::aggregate(kind, &terms, tail.as_ref().map(|(m, v)| (m, v)))
    }

    /// `min`, `max` or `nominal` of `args`, over the whole box: a range that holds the end
    /// (or the centre), from the argument's outer and inner bounds.
    fn frozen(&mut self, id: NodeId, f: MathFn, args: &[NodeId]) -> Val {
        if let Some(v) = self.frozen.get(&id) {
            return v.clone();
        }
        let mut out: Option<Val> = None;
        if f == MathFn::Nominal && args.len() != 1 {
            return mistyped();
        }
        for &a in args {
            let v = self.bounds(a);
            let v = lift(v, |v| match v {
                Val::Num(b) => num(end_of(f, b)),
                _ => mistyped(),
            });
            out = Some(match out {
                None => v,
                Some(o) => lift2(o, v, |o, v| match (o, v) {
                    (Val::Num(o), Val::Num(v)) => num(if f == MathFn::Min {
                        o.outer.min_of(v.outer)
                    } else {
                        o.outer.max_of(v.outer)
                    }),
                    _ => mistyped(),
                }),
            });
        }
        let v = out.unwrap_or_else(mistyped);
        self.frozen.insert(id, v.clone());
        v
    }
}

/// The nodes `node` reads.
pub(crate) fn children(node: &Node) -> Vec<NodeId> {
    match node {
        Node::Neg(a) | Node::Not(a) | Node::Given(a) | Node::TimeAt(_, a) => vec![*a],
        Node::Bin(_, a, b) | Node::Tolerance(a, b) | Node::Else(a, b) | Node::CurveRead(a, b) => {
            vec![*a, *b]
        }
        Node::Range(a, b) => a.iter().chain(b.iter()).copied().collect(),
        Node::Math(_, args) => args.clone(),
        Node::Curve(_, points) => points.iter().flat_map(|&(x, y)| [x, y]).collect(),
        Node::If(c, a, b) => vec![*c, *a, *b],
        Node::Match(x, arms) => std::iter::once(*x)
            .chain(arms.iter().map(|(_, a)| *a))
            .collect(),
        Node::Agg { terms, tail, .. } => terms
            .iter()
            .copied()
            .chain(tail.iter().map(|(_, t)| *t))
            .collect(),
        Node::Atom(_)
        | Node::Const(_)
        | Node::Dc(_)
        | Node::UpAt(_)
        | Node::LineOn { .. }
        | Node::Pin(_)
        | Node::Clip(_)
        | Node::Absent
        | Node::Unknown(_) => Vec::new(),
    }
}

/// The range that holds `f`'s end of a value with bounds `b`: `min(x)` is in
/// `outer.lo..inner.lo`, `max(x)` in `inner.hi..outer.hi`, and `nominal(x)`, the centre of
/// the exact range, between the centres of those ends.
fn end_of(f: MathFn, b: Bounds) -> Iv {
    let o = b.outer;
    match (f, b.inner) {
        (MathFn::Min, Some(i)) => Iv::new(o.lo, i.lo),
        (MathFn::Max, Some(i)) => Iv::new(i.hi, o.hi),
        (MathFn::Nominal, Some(i)) => {
            let half = Iv::point(0.5);
            let lo = (Iv::point(o.lo) + Iv::point(i.hi)) * half;
            let hi = (Iv::point(i.lo) + Iv::point(o.hi)) * half;
            Iv::new(lo.lo, hi.hi)
        }
        // Reached nowhere: the end is anywhere in the outer bound.
        _ => o,
    }
}

/// `x +/- t`. The checker folds every tolerance to a constant, since both sides must be
/// numbers (01 4.3), so a board's graph has none, and the node's type, which says whether `t`
/// is a fraction or of `x`'s dimension, is not here: the value covers both readings,
/// `x * (1 - t)..x * (1 + t)` and `x - t..x + t`.
fn tolerance(x: Iv, t: Iv) -> Iv {
    let w = t.lo.abs().max(t.hi.abs());
    let spread = Iv::new(-w, w);
    let relative = x * (Iv::point(1.0) + spread);
    let absolute = x + spread;
    relative.hull(absolute)
}

/// Whether a value is one number, to within its rounding: a range of uncertainty is not.
fn narrow(v: &Val) -> bool {
    match v {
        Val::Num(b) => {
            let o = b.outer;
            let scale = o.lo.abs().max(o.hi.abs());
            o.lo.is_finite() && o.hi.is_finite() && (o.hi - o.lo) <= 1e-12 * scale + 1e-300
        }
        Val::Partial(v) => narrow(v),
        _ => true,
    }
}

fn num(outer: Iv) -> Val {
    Val::Num(num_bounds(outer))
}

fn num_bounds(outer: Iv) -> Bounds {
    Bounds { outer, inner: None }
}

/// A part's bounds, its outer bound alone.
fn outer(b: Bounds) -> Bounds {
    num_bounds(b.outer)
}

/// A value of a type the operator does not take: the checker refuses it, so it cannot reach
/// the solver, and it is not evaluated.
fn mistyped() -> Val {
    Val::NotEvaluated(Vec::new())
}

fn union(a: Vec<SlotId>, b: Vec<SlotId>) -> Vec<SlotId> {
    let set: BTreeSet<SlotId> = a.into_iter().chain(b).collect();
    set.into_iter().collect()
}

/// `v` given over part of the box.
fn partial(v: Val) -> Val {
    match v {
        Val::Absent | Val::Partial(_) | Val::NotEvaluated(_) => v,
        v => Val::Partial(Box::new(v)),
    }
}

/// `f` of a value that is given, with not given and not evaluated passed through.
fn lift(a: Val, f: impl FnOnce(Val) -> Val) -> Val {
    match a {
        Val::NotEvaluated(_) | Val::Absent => a,
        Val::Partial(a) => partial(f(*a)),
        a => f(a),
    }
}

/// `f` of two values that are given: not evaluated wins, with the slots of both; then not
/// given; a value given over part of the box gives one given over part of it.
fn lift2(a: Val, b: Val, f: impl FnOnce(Val, Val) -> Val) -> Val {
    match (a, b) {
        (Val::NotEvaluated(a), Val::NotEvaluated(b)) => Val::NotEvaluated(union(a, b)),
        (a @ Val::NotEvaluated(_), _) | (_, a @ Val::NotEvaluated(_)) => a,
        (Val::Absent, _) | (_, Val::Absent) => Val::Absent,
        (Val::Partial(a), Val::Partial(b)) => partial(f(*a, *b)),
        (Val::Partial(a), b) => partial(f(*a, b)),
        (a, Val::Partial(b)) => partial(f(a, *b)),
        (a, b) => f(a, b),
    }
}

/// The value that covers both `a` and `b` (an `if` left either, a `match` of several
/// variants, `else` over part of the box).
pub(crate) fn join(a: Val, b: Val) -> Val {
    match (a, b) {
        (Val::NotEvaluated(a), Val::NotEvaluated(b)) => Val::NotEvaluated(union(a, b)),
        (a @ Val::NotEvaluated(_), _) | (_, a @ Val::NotEvaluated(_)) => a,
        (Val::Absent, Val::Absent) => Val::Absent,
        (Val::Absent, v) | (v, Val::Absent) => partial(v),
        (Val::Partial(a), Val::Partial(b)) => partial(join(*a, *b)),
        (Val::Partial(a), b) | (b, Val::Partial(a)) => partial(join(*a, b)),
        (Val::Num(a), Val::Num(b)) => num(a.outer.hull(b.outer)),
        (Val::Variants(e, a), Val::Variants(_, b)) => {
            Val::Variants(e, a.union(&b).copied().collect())
        }
        (a, b) if truth_of(&a).is_some() && truth_of(&b).is_some() => {
            let (a, b) = (truth_of(&a), truth_of(&b));
            Val::Truth(if a == b {
                a.unwrap_or(Truth::Either)
            } else {
                Truth::Either
            })
        }
        (Val::Text(a), Val::Text(b)) => Val::Text(if a == b { a } else { None }),
        (Val::Curve(k, a), Val::Curve(l, b)) if k == l && a.len() == b.len() => Val::Curve(
            k,
            a.iter()
                .zip(&b)
                .map(|((ax, ay), (bx, by))| {
                    (
                        num_bounds(ax.outer.hull(bx.outer)),
                        num_bounds(ay.outer.hull(by.outer)),
                    )
                })
                .collect(),
        ),
        (Val::Pin(a), Val::Pin(b)) if a == b => Val::Pin(a),
        _ => mistyped(),
    }
}

/// `a op b` for a comparison (`==`, `!=`, `<=`, `>=`, `<`, `>`, `in`), of two given values.
fn comparison(op: BinOp, a: &Val, b: &Val) -> Val {
    let truth = match (a, b) {
        (Val::Num(a), Val::Num(b)) => bool3::compare(op, a, b),
        (Val::Variants(_, a), Val::Variants(_, b)) => sets(op, a, b),
        (Val::Text(a), Val::Text(b)) => match (a, b) {
            (Some(a), Some(b)) => eq_ne(op, a == b),
            _ => Truth::Either,
        },
        (Val::Pin(a), Val::Pin(b)) => eq_ne(op, a == b),
        (a, b) => match (truth_of(a), truth_of(b)) {
            (Some(Truth::Either), Some(_)) | (Some(_), Some(Truth::Either)) => Truth::Either,
            (Some(a), Some(b)) => eq_ne(op, a == b),
            _ => return mistyped(),
        },
    };
    Val::Truth(truth)
}

/// `==` (or `!=`) of two values each known to be one value, equal or not.
fn eq_ne(op: BinOp, equal: bool) -> Truth {
    let t = match op {
        BinOp::Eq => equal,
        BinOp::Ne => !equal,
        _ => return Truth::Either,
    };
    if t { Truth::True } else { Truth::False }
}

/// A comparison of two sets of variants (or of states): `==` is true when both are the same
/// one variant and false when they share none; `in` is true when every variant of `a` is in
/// `b`.
fn sets<T: Ord>(op: BinOp, a: &BTreeSet<T>, b: &BTreeSet<T>) -> Truth {
    let disjoint = a.is_disjoint(b);
    let same_one = a.len() == 1 && a == b;
    let eq = if same_one {
        Truth::True
    } else if disjoint {
        Truth::False
    } else {
        Truth::Either
    };
    match op {
        BinOp::Eq => eq,
        BinOp::Ne => bool3::not(eq),
        BinOp::In => {
            if a.is_subset(b) {
                Truth::True
            } else if disjoint {
                Truth::False
            } else {
                Truth::Either
            }
        }
        _ => Truth::Either,
    }
}

/// A value alone, as the whole answer: a discrete atom's states 0 and 1 are a truth.
fn alone(v: Val) -> Val {
    match v {
        Val::Variants(e, s) if e == STATES => match states_truth(&s) {
            Some(t) => Val::Truth(t),
            None => Val::Variants(e, s),
        },
        Val::Partial(v) => partial(alone(*v)),
        v => v,
    }
}

/// A constant's value.
pub(crate) fn constant(v: &Value) -> Val {
    match v {
        Value::Range(r) => num(const_iv(r)),
        Value::Bool(b) => Val::Truth(if *b { Truth::True } else { Truth::False }),
        Value::Text(t) => Val::Text(Some(t.clone())),
        Value::Variant(e, v) => Val::Variants(*e, BTreeSet::from([*v])),
        Value::Variants(e, s) => Val::Variants(*e, s.clone()),
        Value::Curve(kind, points) => Val::Curve(
            *kind,
            points
                .iter()
                .map(|(x, y)| (num_bounds(const_iv(x)), num_bounds(const_iv(y))))
                .collect(),
        ),
    }
}

/// A constant range as an interval, an open end an infinity.
pub(crate) fn const_iv(r: &ConstRange) -> Iv {
    Iv::new(
        r.lo.unwrap_or(f64::NEG_INFINITY),
        r.hi.unwrap_or(f64::INFINITY),
    )
}
