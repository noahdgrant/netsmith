//! Page 01's numbers in the solver (P1; 01 4.1–4.4; ADR 0150): intervals rounded outward, open
//! ends, a divisor that holds zero, temperatures, and the two bounds of a value over a box.
//!
//! Awaiting the owner's review: none of this file's messages is new. A divisor worked out
//! from members that holds zero reuses page 01's `the divisor 0A..1A includes zero`, with the
//! worked-out range (design 1.5, duty 01).
//!
//! [`G`] builds a quantity graph by hand, for this file and `e11_eval`.

use std::collections::BTreeSet;

use netsmith_elaborate::model::{ClassId, CountId};
use netsmith_resolve::Work;
use netsmith_resolve::internals::{DIVISOR_ZERO, divisor_message, eval, eval_noting, gradient};
use netsmith_resolve::model::{
    Atom, AtomBox, AtomId, AtomKind, Bounds, Dom, Graph, Iv, NoDc, Node, NodeId, Val,
};
use netsmith_semantics::consts::{ConstRange, RULE_DIVISOR_ZERO};
use netsmith_semantics::ir::{BinOp, MathFn, QTy, Value};
use netsmith_semantics::units::Dim;

use crate::common::{BOARDS, mine, with_resolved};

/// A graph built by hand: its atoms' domains are the box.
#[derive(Default)]
pub struct G {
    pub graph: Graph,
    pub doms: Vec<Dom>,
}

impl G {
    pub fn node(&mut self, n: Node) -> NodeId {
        self.graph.nodes.push(n);
        NodeId::new(self.graph.nodes.len() - 1)
    }

    fn add_atom(&mut self, kind: AtomKind, dom: Dom) -> NodeId {
        let id = AtomId::new(self.graph.atoms.len());
        self.graph.atoms.push(Atom {
            kind,
            dom: dom.clone(),
        });
        self.doms.push(dom);
        self.node(Node::Atom(id))
    }

    /// A stated range `lo..hi`.
    pub fn atom(&mut self, lo: f64, hi: f64) -> NodeId {
        let class = ClassId::new(self.graph.atoms.len());
        self.add_atom(AtomKind::Stated(class), Dom::Range(Iv::new(lo, hi)))
    }

    /// A value `x +/- tol` (a fraction).
    pub fn tol(&mut self, x: f64, tol: f64) -> NodeId {
        self.atom(x * (1.0 - tol), x * (1.0 + tol))
    }

    /// A `Bool` or an enum the design leaves either: its states.
    pub fn either(&mut self, states: &[u32]) -> NodeId {
        let class = ClassId::new(self.graph.atoms.len());
        let set: BTreeSet<u32> = states.iter().copied().collect();
        self.add_atom(AtomKind::Either(class), Dom::States(set))
    }

    /// Count variable `c`, from `lo` to `hi`.
    pub fn count(&mut self, c: u32, lo: f64, hi: f64) -> NodeId {
        self.add_atom(AtomKind::Count(CountId(c)), Dom::Range(Iv::new(lo, hi)))
    }

    /// A constant `lo..hi`, an end open when infinite.
    pub fn c(&mut self, lo: f64, hi: f64) -> NodeId {
        let end = |x: f64| x.is_finite().then_some(x);
        self.node(Node::Const(Value::Range(ConstRange::new(end(lo), end(hi)))))
    }

    /// The constant `x`.
    pub fn k(&mut self, x: f64) -> NodeId {
        self.c(x, x)
    }

    pub fn bin(&mut self, op: BinOp, a: NodeId, b: NodeId) -> NodeId {
        self.node(Node::Bin(op, a, b))
    }

    pub fn math(&mut self, f: MathFn, a: NodeId) -> NodeId {
        self.node(Node::Math(f, vec![a]))
    }

    pub fn sub(&self) -> AtomBox {
        AtomBox {
            doms: self.doms.clone(),
        }
    }

    /// `n` over the box.
    pub fn eval(&self, n: NodeId) -> Val {
        eval(&self.graph, n, &self.sub(), &mut NoDc, &mut Work::default())
    }

    /// `n`'s bounds over the box: it must be a number.
    pub fn bounds(&self, n: NodeId) -> Bounds {
        match self.eval(n) {
            Val::Num(b) => b,
            v => panic!("not a number: {v:?}"),
        }
    }
}

/// Whether `iv` holds `x` and is at most `ulps` units in the last place from it at each end.
pub fn tight(iv: Iv, x: f64, ulps: u32) -> bool {
    let mut lo = x;
    let mut hi = x;
    for _ in 0..ulps {
        lo = lo.next_down();
        hi = hi.next_up();
    }
    iv.lo <= x && x <= iv.hi && lo <= iv.lo && iv.hi <= hi
}

/// Whether `a` and `b` are the same to a relative `1e-12`.
pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1e-300)
}

/// Whether two intervals are the same to a relative `1e-12` at each end.
pub fn near_iv(a: Iv, b: Iv) -> bool {
    near(a.lo, b.lo) && near(a.hi, b.hi)
}

#[test]
fn a_sum_holds_the_exact_value() {
    // 0.1 + 0.2 is 0.30000000000000004 in floating point, and the exact sum of the two
    // numbers is a little below it: the interval holds both, and 0.3.
    let s = Iv::point(0.1) + Iv::point(0.2);
    assert!(s.lo < s.hi, "{s:?}");
    assert!(s.contains(0.1 + 0.2), "{s:?}");
    assert!(s.contains(0.3), "{s:?}");
    assert!(tight(s, 0.1 + 0.2, 1), "{s:?}");
}

#[test]
fn every_operation_rounds_outward_by_one_ulp_at_most() {
    let third = Iv::point(1.0).checked_div(Iv::point(3.0)).unwrap();
    assert!(third.lo < third.hi && tight(third, 1.0 / 3.0, 1), "{third:?}");
    let p = Iv::point(0.1) * Iv::point(3.0);
    assert!(p.contains(0.1 * 3.0) && p.lo < p.hi && tight(p, 0.1 * 3.0, 1), "{p:?}");
    let r = Iv::point(2.0).sqrt().unwrap();
    assert!(tight(r, std::f64::consts::SQRT_2, 1), "{r:?}");
    // Subtraction is a sum of the negation.
    let d = Iv::point(0.3) - Iv::point(0.1);
    assert!(d.contains(0.3 - 0.1) && tight(d, 0.3 - 0.1, 1), "{d:?}");
}

#[test]
fn an_exact_operation_stays_exact() {
    assert_eq!(Iv::point(1.0) + Iv::point(2.0), Iv::point(3.0));
    assert_eq!(Iv::point(2.0) * Iv::point(3.0), Iv::point(6.0));
    assert_eq!(
        Iv::point(1.0).checked_div(Iv::point(4.0)),
        Some(Iv::point(0.25))
    );
    assert_eq!(Iv::point(4.0).sqrt(), Some(Iv::point(2.0)));
    assert_eq!(-Iv::new(1.0, 2.0), Iv::new(-2.0, -1.0));
    assert_eq!(
        Iv::new(1.0, 2.0) * Iv::new(-3.0, 4.0),
        Iv::new(-6.0, 8.0)
    );
}

#[test]
fn ln_and_exp_round_out_by_four_ulps() {
    let e = Iv::point(1.0).exp();
    assert!(e.contains(std::f64::consts::E), "{e:?}");
    assert!(tight(e, 1f64.exp(), 4), "{e:?}");
    assert!(!tight(e, 1f64.exp(), 3), "four ulps, not fewer: {e:?}");
    let l = Iv::point(std::f64::consts::E).ln().unwrap();
    assert!(l.contains(1.0) && tight(l, std::f64::consts::E.ln(), 4), "{l:?}");
    // `exp` is never below zero, and `ln` of a range that reaches zero has an open low end.
    assert_eq!(Iv::at_most(-1000.0).exp().lo, 0.0);
    assert_eq!(Iv::new(0.0, 1.0).ln().unwrap().lo, f64::NEG_INFINITY);
    assert_eq!(Iv::new(-2.0, -1.0).ln(), None);
}

#[test]
fn arithmetic_keeps_an_end_open() {
    // `(1V..) + 2V` is `3V..`, and `6V - (1V..)` is `..5V` (01 4.2).
    assert_eq!(Iv::at_least(1.0) + Iv::point(2.0), Iv::at_least(3.0));
    assert_eq!(Iv::point(6.0) - Iv::at_least(1.0), Iv::at_most(5.0));
    // A quotient by an open end reaches zero, and an open end stays open through a product.
    assert_eq!(
        Iv::point(1.0).checked_div(Iv::at_least(2.0)),
        Some(Iv::new(0.0, 0.5))
    );
    assert_eq!(
        Iv::at_least(1.0) * Iv::point(2.0),
        Iv::at_least(2.0)
    );
    // An end that overflows is not an open end.
    let big = Iv::point(f64::MAX) + Iv::point(f64::MAX);
    assert_eq!(big.lo, f64::MAX);
    assert_eq!(big.hi, f64::INFINITY);
}

#[test]
fn zero_times_an_open_end_is_zero() {
    assert_eq!(Iv::point(0.0) * Iv::at_least(1.0), Iv::point(0.0));
    assert_eq!(Iv::ENTIRE * Iv::point(0.0), Iv::point(0.0));
    // As a node: `0 * (1V..)`.
    let mut g = G::default();
    let zero = g.k(0.0);
    let open = g.c(1.0, f64::INFINITY);
    let p = g.bin(BinOp::Mul, zero, open);
    assert_eq!(g.bounds(p).outer, Iv::point(0.0));
}

#[test]
fn a_divisor_that_holds_zero_has_no_quotient() {
    assert_eq!(Iv::point(1.0).checked_div(Iv::new(0.0, 1.0)), None);
    assert_eq!(Iv::point(1.0).checked_div(Iv::at_most(1.0)), None);
    assert_eq!(Iv::point(1.0).checked_div(Iv::point(0.0)), None);
    assert!(Iv::point(1.0).checked_div(Iv::new(0.5, 1.0)).is_some());
}

/// 01's divisor row, for a divisor worked out from members: `1V / (.a - .b)` with `.a` from
/// 1A to 2A and `.b` 1A. The value is not known, and the divisor is noted with its range.
#[test]
fn a_member_divisor_that_holds_zero_reports_its_range() {
    let mut g = G::default();
    let one = g.k(1.0);
    let a = g.atom(1.0, 2.0);
    let b = g.k(1.0);
    let divisor = g.bin(BinOp::Sub, a, b);
    let q = g.bin(BinOp::Div, one, divisor);
    let (v, zero) = eval_noting(&g.graph, q, &g.sub(), &mut NoDc, &mut Work::default());
    // Every number may be the quotient; the points where the divisor is not zero are
    // still reached (`1V / 1A` at `.a` = 2A).
    let Val::Num(b) = v else { panic!("{v:?}") };
    assert_eq!(b.outer, Iv::ENTIRE);
    assert!(b.inner.is_some_and(|i| i.contains(1.0)), "{b:?}");
    assert_eq!(zero.len(), 1, "{zero:?}");
    assert_eq!(zero[0].node, divisor);
    assert_eq!(zero[0].divisor, Iv::new(0.0, 1.0));
    let amps = QTy::of(Dim::AMPERE);
    assert_eq!(
        divisor_message(zero[0].divisor, amps),
        "the divisor 0A..1A includes zero"
    );
    // The checker's rule, for a range worked out from members.
    assert_eq!(DIVISOR_ZERO, RULE_DIVISOR_ZERO);
    // A divisor clear of zero is quiet.
    let c = g.atom(2.0, 4.0);
    let q2 = g.bin(BinOp::Div, one, c);
    let (v, zero) = eval_noting(&g.graph, q2, &g.sub(), &mut NoDc, &mut Work::default());
    assert!(zero.is_empty());
    let Val::Num(b) = v else { panic!("{v:?}") };
    assert_eq!(b.outer, Iv::new(0.25, 0.5));
    assert_eq!(b.inner, Some(Iv::new(0.25, 0.5)));
}

/// 01 4.4: a temperature is kelvin inside the solver, so `85degC + (-5K..5K)` is 353.15 K to
/// 363.15 K (80 °C to 90 °C), and a temperature minus a temperature is a difference.
#[test]
fn temperatures_are_kelvin_and_their_difference_is_a_difference() {
    let mut g = G::default();
    let t = g.k(358.15);
    let spread = g.c(-5.0, 5.0);
    let sum = g.bin(BinOp::Add, t, spread);
    let b = g.bounds(sum).outer;
    assert!(tight(b, 353.15, 0) || near(b.lo, 353.15), "{b:?}");
    assert!(near(b.hi, 363.15), "{b:?}");
    assert!(b.contains(358.15 - 5.0) && b.contains(358.15 + 5.0));
    let t2 = g.k(298.15);
    let diff = g.bin(BinOp::Sub, t, t2);
    let d = g.bounds(diff).outer;
    assert!(d.contains(358.15 - 298.15) && near(d.lo, 60.0) && near(d.hi, 60.0), "{d:?}");
    // A message prints a temperature in kelvin and Celsius, and a difference in kelvin.
    let kelvin = QTy::TEMPERATURE;
    assert_eq!(
        netsmith_resolve::messages::range(Iv::new(353.15, 363.15), kelvin),
        "353.15K..363.15K (80degC..90degC)"
    );
    assert_eq!(
        netsmith_resolve::messages::range(Iv::point(60.0), QTy::TEMPERATURE_DIFFERENCE),
        "60K"
    );
}

/// 01 4.1: a member read twice is one value. Interval arithmetic gives `.x - .x` twice the
/// width, the outer bound; the inner bound, at the points the derivatives choose, is `0`.
#[test]
fn x_minus_x_has_the_inner_bound_zero() {
    let mut g = G::default();
    let x = g.atom(1.0, 2.0);
    let d = g.bin(BinOp::Sub, x, x);
    let b = g.bounds(d);
    assert_eq!(b.outer, Iv::new(-1.0, 1.0));
    assert_eq!(b.inner, Some(Iv::point(0.0)));
}

/// ADR 0076's divider, `10V * R2 / (R1 + R2)` with 1 % resistors of 1 kohm: plain intervals
/// give 4.90 V..5.10 V; the value falls in R1 and rises in R2, so its two points reach
/// 4.95 V and 5.05 V, the exact range.
#[test]
fn a_divider_reaches_its_exact_range_at_two_points() {
    let mut g = G::default();
    let ten = g.k(10.0);
    let r1 = g.tol(1000.0, 0.01);
    let r2 = g.tol(1000.0, 0.01);
    let top = g.bin(BinOp::Mul, ten, r2);
    let sum = g.bin(BinOp::Add, r1, r2);
    let v = g.bin(BinOp::Div, top, sum);
    let b = g.bounds(v);
    assert!(near(b.outer.lo, 9900.0 / 2020.0), "{b:?}");
    assert!(near(b.outer.hi, 10100.0 / 1980.0), "{b:?}");
    let inner = b.inner.expect("an inner bound");
    assert!(near_iv(inner, Iv::new(4.95, 5.05)), "{inner:?}");
    // The derivatives say why: falling in R1, rising in R2.
    let d = gradient(&g.graph, v, &g.sub(), &mut NoDc, &mut Work::default());
    let (Node::Atom(a1), Node::Atom(a2)) = (&g.graph.nodes[r1.index()], &g.graph.nodes[r2.index()])
    else {
        panic!("atoms")
    };
    assert!(d.of(*a1).hi < 0.0, "{d:?}");
    assert!(d.of(*a2).lo > 0.0, "{d:?}");
}

/// A value over a box is sound: its outer bound holds the value at every point of a grid over
/// the box, and its inner bound is inside the outer one.
#[test]
fn the_outer_bound_holds_every_point() {
    let mut g = G::default();
    let vin = g.atom(10.8, 13.2);
    let vout = g.atom(3.2, 3.4);
    let l = g.atom(4.0e-6, 5.6e-6);
    let f = g.k(500e3);
    // The buck ripple, `Vout * (Vin - Vout) / (Vin * L * f)`: Vin three times.
    let diff = g.bin(BinOp::Sub, vin, vout);
    let num = g.bin(BinOp::Mul, vout, diff);
    let vl = g.bin(BinOp::Mul, vin, l);
    let den = g.bin(BinOp::Mul, vl, f);
    let ripple = g.bin(BinOp::Div, num, den);
    let b = g.bounds(ripple);
    let inner = b.inner.expect("an inner bound");
    assert!(b.outer.encloses(inner), "{b:?}");
    let steps = 6;
    for i in 0..=steps {
        for j in 0..=steps {
            for k in 0..=steps {
                let at = |lo: f64, hi: f64, n: usize| lo + (hi - lo) * n as f64 / steps as f64;
                let (vi, vo, li) = (at(10.8, 13.2, i), at(3.2, 3.4, j), at(4.0e-6, 5.6e-6, k));
                let r = vo * (vi - vo) / (vi * li * 500e3);
                assert!(b.outer.contains(r), "{r} outside {b:?}");
            }
        }
    }
    // The ripple rises in Vin and Vout and falls in L here (design 2.4), so its two points
    // are the exact ends.
    let lo = 3.2 * (10.8 - 3.2) / (10.8 * 5.6e-6 * 500e3);
    let hi = 3.4 * (13.2 - 3.4) / (13.2 * 4.0e-6 * 500e3);
    assert!(near_iv(inner, Iv::new(lo, hi)), "{inner:?}");
}

/// `nominal(3.3V +/- 5%)` is 3.3 V (11 4.2.2), and `min` and `max` of an exact value are its
/// ends.
#[test]
fn min_max_and_nominal_of_an_exact_value() {
    let mut g = G::default();
    let x = g.tol(3.3, 0.05);
    let n = g.math(MathFn::Nominal, x);
    let lo = g.math(MathFn::Min, x);
    let hi = g.math(MathFn::Max, x);
    assert!(near_iv(g.bounds(n).outer, Iv::point(3.3)), "{:?}", g.bounds(n));
    assert!(near_iv(g.bounds(lo).outer, Iv::point(3.135)), "{:?}", g.bounds(lo));
    assert!(near_iv(g.bounds(hi).outer, Iv::point(3.465)), "{:?}", g.bounds(hi));
    // Of a widened value, `min` is a range that holds the true low end: `.x - .x` has the
    // outer bound -1..1 and reaches 0, so its low end is in -1..0.
    let y = g.atom(1.0, 2.0);
    let d = g.bin(BinOp::Sub, y, y);
    let m = g.math(MathFn::Min, d);
    assert_eq!(g.bounds(m).outer, Iv::new(-1.0, 0.0));
}

/// The work of an evaluation is counted, one unit per node, never timed.
#[test]
fn an_evaluation_counts_its_work() {
    let mut g = G::default();
    let a = g.atom(1.0, 2.0);
    let b = g.atom(3.0, 4.0);
    let s = g.bin(BinOp::Add, a, b);
    let mut one = Work::default();
    eval(&g.graph, s, &g.sub(), &mut NoDc, &mut one);
    assert!(one.work > 0);
    // A sum of two such sums reads twice the nodes.
    let s2 = g.bin(BinOp::Add, a, b);
    let t = g.bin(BinOp::Add, s, s2);
    let mut two = Work::default();
    eval(&g.graph, t, &g.sub(), &mut NoDc, &mut two);
    assert!(two.work > one.work, "{one:?} {two:?}");
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for (module, name) in BOARDS {
        let found = with_resolved(module, name, |done| mine(done, &[DIVISOR_ZERO]));
        assert_eq!(found, [], "{name}");
    }
}
