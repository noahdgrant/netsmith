//! Page 11's expressions and page 10's aggregates in the solver (P1; 11 4.1–4.4, 10 4.2):
//! three-valued truth, comparisons, `if` and `match`, curves read at a range and past their
//! ends, `given` and `else`, aggregates with a tail scaled by its count and over an empty
//! set, and the derivatives the monotonicity test reads.
//!
//! Awaiting the owner's review: this file reports no message of its own.

use std::collections::BTreeSet;

use netsmith_elaborate::model::{CountId, Mult, NetId, SlotId};
use netsmith_resolve::Work;
use netsmith_resolve::internals::{
    aggregate, breakpoints, compare, gradient, logic, may_hold, not, read, truth_of,
};
use netsmith_resolve::model::{Bounds, DcQ, Iv, NoDc, Node, Truth, Val};
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::ids::{EnumId, VariantId};
use netsmith_semantics::ir::{AggKind, BinOp, CurveKind, Value};

use crate::e01_numbers::{G, near, near_iv};

fn b(lo: f64, hi: f64) -> Bounds {
    Bounds {
        outer: Iv::new(lo, hi),
        inner: None,
    }
}

fn n(lo: f64, hi: f64) -> Val {
    Val::Num(b(lo, hi))
}

/// The outer bound of a number, or of one given over part of the box.
fn outer(v: &Val) -> Iv {
    match v {
        Val::Num(b) => b.outer,
        Val::Partial(v) => outer(v),
        v => panic!("not a number: {v:?}"),
    }
}

const T: Truth = Truth::True;
const F: Truth = Truth::False;
const E: Truth = Truth::Either;

#[test]
fn and_or_and_not_have_three_values() {
    // 11 4.1.2: `and` is false when either side is, true when both are, and either otherwise;
    // `or` the same with true and false swapped; `not` leaves either.
    for (a, b, and, or) in [
        (T, T, T, T),
        (T, F, F, T),
        (F, F, F, F),
        (T, E, E, T),
        (F, E, F, E),
        (E, E, E, E),
    ] {
        assert_eq!(logic(BinOp::And, a, b), and, "{a:?} and {b:?}");
        assert_eq!(logic(BinOp::And, b, a), and, "{b:?} and {a:?}");
        assert_eq!(logic(BinOp::Or, a, b), or, "{a:?} or {b:?}");
        assert_eq!(logic(BinOp::Or, b, a), or, "{b:?} or {a:?}");
    }
    assert_eq!(not(T), F);
    assert_eq!(not(F), T);
    assert_eq!(not(E), E);
    // 11 4.1.4: a relation inside `if c { ... }` holds where `c` may be true.
    assert!(may_hold(T) && may_hold(E) && !may_hold(F));
}

#[test]
fn a_bool_the_design_leaves_either_is_either() {
    let mut g = G::default();
    let flag = g.either(&[0, 1]);
    let yes = g.node(Node::Const(Value::Bool(true)));
    let no = g.node(Node::Const(Value::Bool(false)));
    let and_yes = g.bin(BinOp::And, flag, yes);
    let and_no = g.bin(BinOp::And, flag, no);
    let or_yes = g.bin(BinOp::Or, flag, yes);
    let negated = g.node(Node::Not(flag));
    assert_eq!(g.eval(flag), Val::Truth(E));
    assert_eq!(g.eval(and_yes), Val::Truth(E));
    assert_eq!(g.eval(and_no), Val::Truth(F));
    assert_eq!(g.eval(or_yes), Val::Truth(T));
    assert_eq!(g.eval(negated), Val::Truth(E));
    let stated = g.either(&[1]);
    assert_eq!(g.eval(stated), Val::Truth(T));
}

#[test]
fn a_comparison_is_true_for_every_value_false_for_none_or_either() {
    // 11 4.1.1, over the outer bounds.
    assert_eq!(compare(BinOp::Le, &b(1.0, 2.0), &b(3.0, 4.0)), T);
    assert_eq!(compare(BinOp::Le, &b(1.0, 3.0), &b(2.0, 4.0)), E);
    assert_eq!(compare(BinOp::Le, &b(3.0, 4.0), &b(1.0, 2.0)), F);
    assert_eq!(compare(BinOp::Le, &b(1.0, 2.0), &b(2.0, 3.0)), T);
    assert_eq!(compare(BinOp::Lt, &b(1.0, 2.0), &b(2.0, 3.0)), E);
    assert_eq!(compare(BinOp::Ge, &b(3.0, 4.0), &b(1.0, 3.0)), T);
    assert_eq!(compare(BinOp::Gt, &b(1.0, 2.0), &b(2.0, 3.0)), F);
    assert_eq!(compare(BinOp::Eq, &b(2.0, 2.0), &b(2.0, 2.0)), T);
    assert_eq!(compare(BinOp::Eq, &b(1.0, 2.0), &b(1.0, 2.0)), E);
    assert_eq!(compare(BinOp::Eq, &b(1.0, 2.0), &b(3.0, 4.0)), F);
    assert_eq!(compare(BinOp::Ne, &b(1.0, 2.0), &b(3.0, 4.0)), T);
    assert_eq!(compare(BinOp::In, &b(1.5, 2.0), &b(1.0, 2.0)), T);
    assert_eq!(compare(BinOp::In, &b(0.5, 2.0), &b(1.0, 2.0)), E);
    // An open end compares as an infinity: `0.15mm..` is never at most 1 m.
    let open = Bounds {
        outer: Iv::at_least(0.15e-3),
        inner: None,
    };
    assert_eq!(compare(BinOp::Le, &open, &b(1.0, 1.0)), E);
    assert_eq!(compare(BinOp::Ge, &open, &b(0.1e-3, 0.1e-3)), T);
}

/// 11 4.3.1–4.3.2: `if` takes the arm its condition decides and the range that covers both
/// when it is either; `match` the arms of the variants its value may be.
#[test]
fn if_and_match_take_their_arms() {
    let mut g = G::default();
    let x = g.atom(4.0, 6.0);
    let five = g.k(5.0);
    let two = g.k(2.0);
    let one = g.k(1.0);
    let above = g.bin(BinOp::Gt, x, five);
    let pick = g.node(Node::If(above, two, one));
    assert_eq!(outer(&g.eval(pick)), Iv::new(1.0, 2.0));
    let seven = g.k(7.0);
    let below = g.bin(BinOp::Lt, x, seven);
    let sure = g.node(Node::If(below, two, one));
    assert_eq!(outer(&g.eval(sure)), Iv::point(2.0));

    // `match .dielectric { C0G => 0%; {X5R, X7R} => 15% }` on an enum left either.
    let e = EnumId(0);
    let zero = g.k(0.0);
    let fifteen = g.k(0.15);
    let arms = vec![
        (vec![VariantId(0)], zero),
        (vec![VariantId(1), VariantId(2)], fifteen),
    ];
    let any = g.either(&[0, 1, 2]);
    let m = g.node(Node::Match(any, arms.clone()));
    assert_eq!(outer(&g.eval(m)), Iv::new(0.0, 0.15));
    let x7r = g.either(&[2]);
    let m2 = g.node(Node::Match(x7r, arms.clone()));
    assert_eq!(outer(&g.eval(m2)), Iv::point(0.15));
    let c0g = g.node(Node::Const(Value::Variant(e, VariantId(0))));
    let m3 = g.node(Node::Match(c0g, arms));
    assert_eq!(outer(&g.eval(m3)), Iv::point(0.0));
    // A comparison against a variant.
    let x5r = g.node(Node::Const(Value::Variant(e, VariantId(1))));
    let is_x5r = g.bin(BinOp::Eq, any, x5r);
    let is_not = g.bin(BinOp::Eq, x7r, x5r);
    assert_eq!(g.eval(is_x5r), Val::Truth(E));
    assert_eq!(g.eval(is_not), Val::Truth(F));
}

fn curve(kind: CurveKind, points: &[(f64, f64)]) -> Value {
    Value::Curve(
        kind,
        points
            .iter()
            .map(|&(x, y)| (ConstRange::single(x), ConstRange::single(y)))
            .collect(),
    )
}

fn pts(points: &[(f64, f64)]) -> Vec<(Bounds, Bounds)> {
    points
        .iter()
        .map(|&(x, y)| (b(x, x), b(y, y)))
        .collect()
}

/// 11 4.4.2: `steps { 70degC: 5.5V, 85degC: 4.2V }` is 5.5 V up to and at 70 °C, 4.2 V above
/// it up to 85 °C, and not given above.
#[test]
fn steps_are_read_at_a_range_and_not_given_past_the_end() {
    let (t70, t85) = (343.15, 358.15);
    let p = pts(&[(t70, 5.5), (t85, 4.2)]);
    assert_eq!(read(CurveKind::Steps, &p, &b(298.15, 298.15)), n(5.5, 5.5));
    assert_eq!(read(CurveKind::Steps, &p, &b(t70, t70)), n(5.5, 5.5));
    assert_eq!(read(CurveKind::Steps, &p, &b(333.15, 353.15)), n(4.2, 5.5));
    assert_eq!(read(CurveKind::Steps, &p, &b(348.15, t85)), n(4.2, 4.2));
    assert_eq!(read(CurveKind::Steps, &p, &b(363.15, 363.15)), Val::Absent);
    assert_eq!(
        read(CurveKind::Steps, &p, &b(353.15, 363.15)),
        Val::Partial(Box::new(n(4.2, 4.2)))
    );
}

/// 11 4.4.3: `linear { 0V: 1, 5V: 0.5 }` is the line between its points, and not given
/// below the first or above the last.
#[test]
fn linear_is_read_on_its_segments_and_not_given_past_its_ends() {
    let p = pts(&[(0.0, 1.0), (5.0, 0.5)]);
    let at = |lo: f64, hi: f64| read(CurveKind::Linear, &p, &b(lo, hi));
    assert!(near_iv(outer(&at(2.5, 2.5)), Iv::point(0.75)), "{:?}", at(2.5, 2.5));
    assert!(near_iv(outer(&at(0.0, 5.0)), Iv::new(0.5, 1.0)));
    assert!(near_iv(outer(&at(1.0, 2.0)), Iv::new(0.8, 0.9)), "{:?}", at(1.0, 2.0));
    assert_eq!(at(-2.0, -1.0), Val::Absent);
    let past = at(4.0, 6.0);
    assert!(matches!(past, Val::Partial(_)), "{past:?}");
    assert!(near_iv(outer(&past), Iv::new(0.5, 0.6)), "{past:?}");
    // Three points: the read at a range across the middle one is the hull of its segments.
    let p3 = pts(&[(0.0, 1.0), (5.0, 0.5), (10.0, 0.2)]);
    let v = read(CurveKind::Linear, &p3, &b(2.5, 7.5));
    assert!(near_iv(outer(&v), Iv::new(0.35, 0.75)), "{v:?}");
    // A split of the x range starts at the curve's points inside it.
    assert_eq!(breakpoints(&p3, &b(2.0, 8.0)), vec![5.0]);
    assert_eq!(breakpoints(&p3, &b(0.0, 10.0)), vec![5.0]);
    assert!(breakpoints(&p3, &b(6.0, 8.0)).is_empty());
}

/// A curve read in a graph, with `else` where it is not given (page 04) and `given`, and its
/// points' ys as atoms (11 4.4.5): the read at a fixed x is exact in them.
#[test]
fn a_curve_read_falls_back_with_else() {
    let mut g = G::default();
    let c = g.node(Node::Const(curve(CurveKind::Linear, &[(0.0, 1.0), (5.0, 0.5)])));
    let far = g.atom(4.0, 6.0);
    let r = g.node(Node::CurveRead(c, far));
    let three = g.k(0.3);
    let fb = g.node(Node::Else(r, three));
    let given = g.node(Node::Given(r));
    assert!(matches!(g.eval(r), Val::Partial(_)));
    assert!(near_iv(outer(&g.eval(fb)), Iv::new(0.3, 0.6)), "{:?}", g.eval(fb));
    assert_eq!(g.eval(given), Val::Truth(E));
    let beyond = g.atom(7.0, 8.0);
    let r2 = g.node(Node::CurveRead(c, beyond));
    let fb2 = g.node(Node::Else(r2, three));
    let given2 = g.node(Node::Given(r2));
    assert_eq!(g.eval(r2), Val::Absent);
    assert!(near_iv(outer(&g.eval(fb2)), Iv::point(0.3)));
    assert_eq!(g.eval(given2), Val::Truth(F));

    let x0 = g.k(0.0);
    let x1 = g.k(5.0);
    let y0 = g.atom(0.9, 1.0);
    let y1 = g.atom(0.4, 0.5);
    let pc = g.node(Node::Curve(CurveKind::Linear, vec![(x0, y0), (x1, y1)]));
    let mid = g.k(2.5);
    let read_mid = g.node(Node::CurveRead(pc, mid));
    let v = g.bounds(read_mid);
    assert!(near_iv(v.outer, Iv::new(0.65, 0.75)), "{v:?}");
    assert!(v.inner.is_some_and(|i| near_iv(i, v.outer)), "{v:?}");
}

#[test]
fn not_evaluated_waits_for_every_slot_it_reads() {
    let mut g = G::default();
    let a = g.node(Node::Unknown(vec![SlotId(3)]));
    let c = g.node(Node::Unknown(vec![SlotId(1)]));
    let one = g.k(1.0);
    let s = g.bin(BinOp::Add, a, one);
    let t = g.bin(BinOp::Mul, s, c);
    assert_eq!(g.eval(t), Val::NotEvaluated(vec![SlotId(1), SlotId(3)]));
    // `false and x` is false, whatever `x` is.
    let no = g.node(Node::Const(Value::Bool(false)));
    let lt = g.bin(BinOp::Lt, a, one);
    let and = g.bin(BinOp::And, no, lt);
    assert_eq!(g.eval(and), Val::Truth(F));
}

/// 10 4.2.5: over an empty set `sum` is zero, `count` 0, `any` false, `all` true, and `min`
/// and `max` are not given.
#[test]
fn aggregates_over_an_empty_set() {
    assert_eq!(aggregate(AggKind::Sum, &[], None), n(0.0, 0.0));
    assert_eq!(aggregate(AggKind::Count, &[], None), n(0.0, 0.0));
    assert_eq!(aggregate(AggKind::Any, &[], None), Val::Truth(F));
    assert_eq!(aggregate(AggKind::All, &[], None), Val::Truth(T));
    assert_eq!(aggregate(AggKind::Min, &[], None), Val::Absent);
    assert_eq!(aggregate(AggKind::Max, &[], None), Val::Absent);
    // A term a `where` leaves out is not in the set.
    assert_eq!(aggregate(AggKind::Min, &[Val::Absent], None), Val::Absent);
    // A tail of no members is no member.
    let none = b(0.0, 0.0);
    assert_eq!(aggregate(AggKind::Max, &[], Some((&none, &n(1.0, 2.0)))), Val::Absent);
    assert_eq!(aggregate(AggKind::Sum, &[], Some((&none, &n(1.0, 2.0)))), n(0.0, 0.0));
}

/// 10 4.2.3 and the tail of a group (design 2.8): `sum` adds the tail's term `m` times, and
/// `min` gives the least low end to the least high end.
#[test]
fn aggregates_scale_a_tail_by_its_count() {
    let terms = [n(1.0, 2.0), n(3.0, 4.0)];
    let m = b(0.0, 2.0);
    let tail = n(10.0, 10.0);
    assert_eq!(
        aggregate(AggKind::Sum, &terms, Some((&m, &tail))),
        n(4.0, 26.0)
    );
    assert_eq!(aggregate(AggKind::Min, &terms, None), n(1.0, 2.0));
    assert_eq!(aggregate(AggKind::Max, &terms, None), n(3.0, 4.0));
    // The tail is in the set only where `m > 0`: the min reaches the tail's or stays.
    let low_tail = n(0.5, 0.5);
    assert_eq!(
        aggregate(AggKind::Min, &terms, Some((&m, &low_tail))),
        n(0.5, 2.0)
    );
    let truths = [Val::Truth(T), Val::Truth(E), Val::Truth(F)];
    assert_eq!(
        aggregate(AggKind::Count, &truths, Some((&m, &Val::Truth(T)))),
        n(1.0, 4.0)
    );
    assert_eq!(aggregate(AggKind::Any, &truths, None), Val::Truth(T));
    assert_eq!(aggregate(AggKind::All, &truths, None), Val::Truth(F));
    // A term in the set over part of the box (a `where` left either).
    let maybe = [n(1.0, 1.0), Val::Partial(Box::new(n(2.0, 2.0)))];
    assert_eq!(aggregate(AggKind::Sum, &maybe, None), n(1.0, 3.0));
    // One term waits: the aggregate waits for it.
    let waits = [n(1.0, 1.0), Val::NotEvaluated(vec![SlotId(2)])];
    assert_eq!(
        aggregate(AggKind::Sum, &waits, None),
        Val::NotEvaluated(vec![SlotId(2)])
    );
}

/// A group `.caps: 1..4 x Capacitor` summed: the first member and the tail from 1 on, which
/// stands for `n - 1` members, in a graph with the count as an atom; the sum rises in the
/// count.
#[test]
fn a_sum_over_a_group_reads_its_count() {
    let mut g = G::default();
    let count = g.count(0, 1.0, 4.0);
    let first = g.atom(10e-6, 10e-6);
    let each = g.atom(22e-6, 22e-6);
    let agg = g.node(Node::Agg {
        kind: AggKind::Sum,
        terms: vec![first],
        tail: Some((Mult::tail(CountId(0), 1), each)),
    });
    let v = g.bounds(agg);
    assert!(near_iv(v.outer, Iv::new(10e-6, 76e-6)), "{v:?}");
    assert!(v.inner.is_some_and(|i| near_iv(i, v.outer)), "{v:?}");
    let d = gradient(&g.graph, agg, &g.sub(), &mut NoDc, &mut Work::default());
    let Node::Atom(c) = g.graph.nodes[count.index()] else {
        panic!("an atom")
    };
    assert!(d.of(c).lo > 0.0 && near(d.of(c).lo, 22e-6), "{d:?}");
}

/// Design 2.4: a DC node's derivatives are not known, so every ranged atom a value reads
/// through it is of unknown sign; an atom read only outside it keeps its own.
#[test]
fn a_dc_node_has_unknown_derivatives() {
    let mut g = G::default();
    let r = g.atom(1.0, 2.0);
    let v = g.node(Node::Dc(DcQ::Voltage(NetId(0), NetId(1))));
    let p = g.bin(BinOp::Mul, v, r);
    let d = gradient(&g.graph, p, &g.sub(), &mut NoDc, &mut Work::default());
    let Node::Atom(a) = g.graph.nodes[r.index()] else {
        panic!("an atom")
    };
    assert_eq!(d.of(a), Iv::ENTIRE);
    assert!(!d.monotone_in(a));
    // Not through DC: `r * r` rises in `r` over 1..2.
    let sq = g.bin(BinOp::Mul, r, r);
    let d = gradient(&g.graph, sq, &g.sub(), &mut NoDc, &mut Work::default());
    assert!(d.monotone_in(a) && d.of(a).lo >= 2.0, "{d:?}");
}

/// `abs`, `sqrt`, `ln` and `exp` are each monotone (on each side of zero for `abs`), and a
/// value through them reaches its exact range.
#[test]
fn math_functions_are_exact_through_monotone_pieces() {
    use netsmith_semantics::ir::MathFn;
    let mut g = G::default();
    let x = g.atom(-1.0, 2.0);
    let a = g.math(MathFn::Abs, x);
    let v = g.bounds(a);
    assert_eq!(v.outer, Iv::new(0.0, 2.0));
    let y = g.atom(1.0, 4.0);
    let s = g.math(MathFn::Sqrt, y);
    let v = g.bounds(s);
    assert_eq!(v.outer, Iv::new(1.0, 2.0));
    assert_eq!(v.inner, Some(Iv::new(1.0, 2.0)));
    let l = g.math(MathFn::Ln, y);
    let e = g.math(MathFn::Exp, l);
    let v = g.bounds(e);
    assert!(v.outer.contains(1.0) && v.outer.contains(4.0), "{v:?}");
    assert!(near_iv(v.outer, Iv::new(1.0, 4.0)), "{v:?}");
    let d = gradient(&g.graph, e, &g.sub(), &mut NoDc, &mut Work::default());
    let Node::Atom(ya) = g.graph.nodes[y.index()] else {
        panic!("an atom")
    };
    assert!(d.monotone_in(ya) && d.of(ya).lo > 0.0, "{d:?}");
}

/// Truth of a discrete atom's states, as a check reads it.
#[test]
fn states_zero_and_one_are_a_truth() {
    let s: BTreeSet<VariantId> = [VariantId(0), VariantId(1)].into();
    assert_eq!(
        truth_of(&Val::Variants(netsmith_resolve::internals::STATES, s)),
        Some(E)
    );
    assert_eq!(truth_of(&Val::Truth(T)), Some(T));
    assert_eq!(truth_of(&n(1.0, 1.0)), None);
}
