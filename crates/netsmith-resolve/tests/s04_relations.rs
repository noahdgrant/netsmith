//! P3: exactness and relations (01 4.1; 04 4.1–4.3; 11 4.1.4, 4.3.1; ADR 0150; design
//! 2.4–2.5, 2.9). A value monotone in every atom is exact from two points, one that is not is
//! split under a counted budget, discrete atoms first; a relation holds on its outer bounds,
//! fails on its inner ones and fails widened between, and a guarded one is judged where its
//! guard holds. Rows S1 and S2.
//!
//! Messages of this package that await the owner's review (no rules-table row):
//! - the widening clause, `; the range was widened by 41.6667mW (it reaches at least 25mW)`, and
//!   for a low end `(it reaches at most ...)`;
//! - `04-equal`: `.a + .b must equal .c, but 1V..2V and 3V..4V share no value`.
//!
//! Open question 1: row S1 writes `3.0V`, and `display` prints `3V` (one spelling per value).
//! The test asserts the row's text as the solver prints it.

use netsmith_elaborate::model::{Board, RelId, SlotId};
use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::Work;
use netsmith_resolve::internals::{
    BUDGET, EQUAL, RELATION_BUDGET, exact_bounds, initial_box, is_static, quantity_graph,
    relation_verdict, report_all, report_with, truth_verdict,
};
use netsmith_resolve::messages::{BOUND, WORKS_OUT, slot_path};
use netsmith_resolve::model::{
    AtomBox, AtomId, AtomPoint, Bounds, Constraint, ConstraintOf, DcOracle, DcQ, Dom, Graph, Iv,
    NoDc, Node, Pins, QDef, Verdict,
};
use netsmith_semantics::ir::{BinOp, RelOp, Value};
use netsmith_semantics::{Checked, Diagnostic};

use crate::common::{BOARDS, check_fixtures, def, project, with};
use crate::e01_numbers::{G, near, near_iv};

/// This package's rule codes, and the agreement's, which it words with the graph's words.
const RULES: &[&str] = &[WORKS_OUT, BOUND, EQUAL, "04-agree"];

/// Row S1, as the rules table writes it and the solver prints it.
const S1: &str = ".out works out to 3V..3.6V, which is not inside 3.135V..3.465V";
/// Row S2.
const S2: &str = r#".r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW"#;

/// Elaborates the board `name` of the inline module `fx::t`, which must check clean.
fn inline(src: &str, name: &str) -> (Checked, Elaborated) {
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = elaborate(&checked, def(&checked, "fx::t", name), &Choices::none());
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    (checked, done)
}

fn graph_of(checked: &Checked, done: &Elaborated) -> Graph {
    quantity_graph(&project(checked), done, &Pins::new()).0
}

fn mine(diagnostics: &[Diagnostic]) -> Vec<(String, &'static str)> {
    diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn slot(checked: &Checked, board: &Board, path: &str) -> SlotId {
    (0..board.slots.len())
        .map(SlotId::new)
        .find(|&s| slot_path(&checked.program, board, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"))
}

/// The atom a stated slot's quantity is.
fn atom_of(checked: &Checked, done: &Elaborated, graph: &Graph, path: &str) -> AtomId {
    let s = slot(checked, &done.board, path);
    match graph.quantities[graph.of_slot[s.index()].index()].def {
        QDef::Atom(a) => a,
        ref d => panic!("{path} is no atom: {d:?}"),
    }
}

/// Every constraint of a board judged over its atoms' own domains, with `dc`: the messages of
/// this package's rules.
fn judged(
    checked: &Checked,
    done: &Elaborated,
    dc: &mut dyn DcOracle,
    budget: u64,
) -> Vec<(String, &'static str)> {
    let graph = graph_of(checked, done);
    let sub = initial_box(&graph);
    let (_, diagnostics) = report_all(
        &checked.program,
        &checked.sources,
        &done.board,
        &graph,
        &sub,
        dc,
        &mut Work::default(),
        budget,
    );
    mine(&diagnostics)
}

#[test]
fn s1_a_requirement_on_a_member_an_equation_works_out() {
    let src = "\
board T {
    .a: Voltage
    .out: Voltage
    .a &= 3V..3.6V
    .out == .a
    .out &= 3.3V +/- 5%
}
";
    let (checked, done) = inline(src, "T");
    let found = judged(&checked, &done, &mut NoDc, RELATION_BUDGET);
    assert_eq!(found, vec![(S1.to_string(), WORKS_OUT)]);
    // The row's own spelling differs only in `3.0V` (open question 1).
}

#[test]
fn a_requirement_inside_its_narrowing_holds() {
    let src = "\
board T {
    .a: Voltage
    .out: Voltage
    .a &= 3.2V..3.4V
    .out == .a
    .out &= 3.3V +/- 5%
}
";
    let (checked, done) = inline(src, "T");
    assert_eq!(judged(&checked, &done, &mut NoDc, RELATION_BUDGET), vec![]);
}

const S2_SRC: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

board T {
    .s: Rail { .voltage &= 12V }
    .r: Zres {
        .resistance &= 1.2kohm
        .max_power &= 100mW
        .mpn &= "ZRES-1"
        .manufacturer &= "invented"
    }
    .s.pos ~> .r ~> .s.neg
}
"#;

/// A DC analysis of one resistor across a rail, until P6: the drop is the rail's voltage and
/// the current the drop over the resistance.
struct Resistor {
    volts: AtomId,
    ohms: AtomId,
}

impl Resistor {
    fn iv(sub: &AtomBox, a: AtomId) -> Iv {
        match &sub.doms[a.index()] {
            Dom::Range(r) => *r,
            Dom::States(_) => Iv::ENTIRE,
        }
    }
}

impl DcOracle for Resistor {
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> Bounds {
        let v = Resistor::iv(sub, self.volts);
        let r = Resistor::iv(sub, self.ohms);
        let x = match q {
            DcQ::Drop(_) => v,
            DcQ::Current(_) => v.checked_div(r).unwrap_or(Iv::ENTIRE),
            _ => return Bounds::UNKNOWN,
        };
        Bounds {
            outer: x,
            inner: Some(x),
        }
    }

    fn at(&mut self, q: DcQ, point: &AtomPoint) -> f64 {
        let v = point.values[self.volts.index()];
        let r = point.values[self.ohms.index()];
        match q {
            DcQ::Drop(_) => v,
            DcQ::Current(_) => v / r,
            _ => f64::NAN,
        }
    }
}

#[test]
fn s2_a_bound_that_fails() {
    let (checked, done) = inline(S2_SRC, "T");
    let graph = graph_of(&checked, &done);
    let mut dc = Resistor {
        volts: atom_of(&checked, &done, &graph, ".s.voltage"),
        ohms: atom_of(&checked, &done, &graph, ".r.resistance"),
    };
    let found = judged(&checked, &done, &mut dc, RELATION_BUDGET);
    assert_eq!(found, vec![(S2.to_string(), BOUND)]);
    // It reads no row: it is static, judged once before the search (design 4.4.1).
    let c = graph
        .constraints
        .iter()
        .find(|c| matches!(c.origin, ConstraintOf::Relation(_)))
        .expect("the bound");
    assert!(is_static(&graph, c, &initial_box(&graph), &mut dc));
    // With no DC analysis, it waits: not evaluated, and no message.
    assert_eq!(judged(&checked, &done, &mut NoDc, RELATION_BUDGET), vec![]);
}

/// 04 4.3.1, the owner's decision of 2026-12-22: a bound is judged at each point, on `a - b`,
/// so an atom read on both sides cancels; with independent atoms it is judged as before.
#[test]
fn a_bound_is_judged_at_each_point_so_a_shared_atom_cancels() {
    let src = "\
board T {
    .x: Voltage
    .y: Voltage
    .x &= 0V..10V
    .y &= 0V..10V
    .x <= .x + 1V
    .x * 2 >= .x
    check .x < .x + 1V else error \"{self}: .x is not below itself and a volt\"
}
";
    let (checked, done) = inline(src, "T");
    assert_eq!(judged(&checked, &done, &mut NoDc, RELATION_BUDGET), vec![]);
    let graph = graph_of(&checked, &done);
    let sub = initial_box(&graph);
    for c in &graph.constraints {
        // `Board`'s note on a board with no environment (06 4.6.5) is not this test's.
        if let ConstraintOf::Check(id) = c.origin
            && checked.program.def(done.board.checks[id.index()].def).name == "Board"
        {
            continue;
        }
        let v = relation_verdict(&graph, c, &sub, &mut NoDc, &mut Work::default(), RELATION_BUDGET);
        assert_eq!(v, Verdict::Holds, "{c:?}");
    }
    // Independent atoms: the sides' ranges, and S2's words, as before.
    let src = "\
board T {
    .x: Voltage
    .y: Voltage
    .x &= 0V..10V
    .y &= 0V..10V
    .x <= .y + 1V
}
";
    let (checked, done) = inline(src, "T");
    assert_eq!(
        judged(&checked, &done, &mut NoDc, RELATION_BUDGET),
        vec![(
            ".x must be at most .y + 1V, but 10V can be above 1V".to_string(),
            BOUND
        )]
    );
}

/// 01 4.1: a member read twice is one value: `.x - .x` is exactly `0`, by monotonicity (its
/// derivative is `0`), with no split.
#[test]
fn x_minus_x_is_exactly_zero() {
    let mut g = G::default();
    let x = g.atom(1.0, 2.0);
    let d = g.bin(BinOp::Sub, x, x);
    let mut work = Work::default();
    let b = exact_bounds(&g.graph, d, &g.sub(), &mut NoDc, &mut work, BUDGET);
    assert_eq!(b.outer, Iv::point(0.0));
    assert_eq!(b.inner, Some(Iv::point(0.0)));
    assert_eq!(work.splits, 0);
}

/// ADR 0076's divider, `10V * R2 / (R1 + R2)` with 1 % resistors of 1 kohm: 4.95 V..5.05 V,
/// exact, where plain intervals give 4.90 V..5.10 V.
#[test]
fn the_divider_is_exact() {
    let mut g = G::default();
    let ten = g.k(10.0);
    let r1 = g.tol(1000.0, 0.01);
    let r2 = g.tol(1000.0, 0.01);
    let top = g.bin(BinOp::Mul, ten, r2);
    let sum = g.bin(BinOp::Add, r1, r2);
    let v = g.bin(BinOp::Div, top, sum);
    assert!(g.bounds(v).outer.lo < 4.91);
    let mut work = Work::default();
    let b = exact_bounds(&g.graph, v, &g.sub(), &mut NoDc, &mut work, BUDGET);
    assert!(near_iv(b.outer, Iv::new(4.95, 5.05)), "{b:?}");
    assert!(near_iv(b.inner.expect("reached"), b.outer), "{b:?}");
    assert_eq!(work.splits, 0);
}

/// The buck's ripple, `(Vin - Vout) * Vout / (Vin * L * f)`, reads `Vin` twice and `Vout`
/// twice, and rises in both while `Vin > 2 Vout`: exact by monotonicity, with no split.
#[test]
fn the_buck_ripple_is_exact_by_monotonicity() {
    let mut g = G::default();
    let vin = g.tol(12.0, 0.1);
    let vout = g.tol(3.3, 0.03);
    let l = g.tol(10e-6, 0.2);
    let f = g.tol(500e3, 0.1);
    let diff = g.bin(BinOp::Sub, vin, vout);
    let num = g.bin(BinOp::Mul, diff, vout);
    let vl = g.bin(BinOp::Mul, vin, l);
    let den = g.bin(BinOp::Mul, vl, f);
    let ripple = g.bin(BinOp::Div, num, den);
    let mut work = Work::default();
    let b = exact_bounds(&g.graph, ripple, &g.sub(), &mut NoDc, &mut work, BUDGET);
    let at = |vin: f64, vout: f64, l: f64, f: f64| (vin - vout) * vout / (vin * l * f);
    let lo = at(10.8, 3.3 * 0.97, 12e-6, 550e3);
    let hi = at(13.2, 3.3 * 1.03, 8e-6, 450e3);
    assert!(near(b.outer.lo, lo) && near(b.outer.hi, hi), "{b:?} {lo} {hi}");
    assert!(near_iv(b.inner.expect("reached"), b.outer), "{b:?}");
    assert_eq!(work.splits, 0);
    // Plain intervals are wider.
    assert!(g.bounds(ripple).outer.hi > hi * 1.1);
}

/// The power in R1 of a divider across 10 V, `100V² * R1 / (R1 + R2)²`, with R1 from 500 to
/// 1500 ohm and R2 = 1 kohm, peaks at 25 mW where R1 = R2, inside the range: not monotone,
/// so the outer bound comes down to it by splitting.
fn power_in_r1(g: &mut G) -> netsmith_resolve::model::NodeId {
    let r1 = g.atom(500.0, 1500.0);
    let r2 = g.k(1000.0);
    let v2 = g.k(100.0);
    let top = g.bin(BinOp::Mul, v2, r1);
    let sum = g.bin(BinOp::Add, r1, r2);
    let sq = g.bin(BinOp::Mul, sum, sum);
    g.bin(BinOp::Div, top, sq)
}

#[test]
fn a_value_that_peaks_inside_its_box_reaches_the_peak_by_splitting() {
    let mut g = G::default();
    let p = power_in_r1(&mut g);
    assert!(g.bounds(p).outer.hi > 0.06);
    let mut work = Work::default();
    let b = exact_bounds(&g.graph, p, &g.sub(), &mut NoDc, &mut work, BUDGET);
    let inner = b.inner.expect("reached");
    assert!(near(inner.hi, 0.025), "{b:?}");
    assert!((b.outer.hi - 0.025).abs() <= 1e-8, "{b:?}");
    assert!(near(b.outer.lo, 100.0 * 500.0 / 1500.0 / 1500.0), "{b:?}");
    assert!(work.splits > 0);
    // The same value, the same work.
    let mut again = Work::default();
    assert_eq!(
        exact_bounds(&g.graph, p, &g.sub(), &mut NoDc, &mut again, BUDGET),
        b
    );
    assert_eq!(again, work);
    // With no budget the outer bound stands.
    let mut none = Work::default();
    let wide = exact_bounds(&g.graph, p, &g.sub(), &mut NoDc, &mut none, 0);
    assert_eq!(none.splits, 0);
    assert!(wide.outer.hi > 0.06, "{wide:?}");
}

const WIDE_SRC: &str = "\
board W {
    .r1: Resistance
    .r1 &= 500ohm..1500ohm
    .p: Power
    .p == 10V * 10V * .r1 / ((.r1 + 1kohm) * (.r1 + 1kohm))
    .p <= 30mW
}
";

/// 01 4.1: a widening never passes. With no budget to split, the bound fails widened, and the
/// message says by how much; with the budget it holds.
#[test]
fn a_bound_with_no_budget_fails_widened_and_says_by_how_much() {
    let (checked, done) = inline(WIDE_SRC, "W");
    assert_eq!(judged(&checked, &done, &mut NoDc, RELATION_BUDGET), vec![]);
    let found = judged(&checked, &done, &mut NoDc, 0);
    assert_eq!(found.len(), 1, "{found:?}");
    let (message, rule) = &found[0];
    assert_eq!(*rule, BOUND);
    assert_eq!(
        message,
        ".p must be at most 30mW, but 66.6667mW can be above 30mW; the range was widened by \
         41.6667mW (it reaches at least 25mW)"
    );
    let graph = graph_of(&checked, &done);
    let c = graph
        .constraints
        .iter()
        .find(|c| matches!(c.origin, ConstraintOf::Relation(_)))
        .expect("the bound");
    let v = relation_verdict(&graph, c, &initial_box(&graph), &mut NoDc, &mut Work::default(), 0);
    let Verdict::Widened(w) = v else {
        panic!("{v:?}")
    };
    assert!(near(w.inner.hi, 0.025), "{w:?}");
    // The diagnostic is where the bound is written.
    let (_, d) = report_with(
        &checked.program,
        &checked.sources,
        &done.board,
        &graph,
        c,
        &initial_box(&graph),
        &mut NoDc,
        &mut Work::default(),
        0,
    );
    let d = d.expect("a message");
    assert_eq!(checked.sources.line_col(d.at).0, 6);
}

fn relation(op: RelOp, left: netsmith_resolve::model::NodeId, right: netsmith_resolve::model::NodeId, guard: Option<netsmith_resolve::model::NodeId>) -> Constraint {
    Constraint {
        origin: ConstraintOf::Relation(RelId::new(0)),
        op,
        left,
        right,
        guard,
    }
}

fn verdict(g: &G, c: &Constraint) -> Verdict {
    relation_verdict(&g.graph, c, &g.sub(), &mut NoDc, &mut Work::default(), RELATION_BUDGET)
}

/// 11 4.1.4 (open question 3): `if c { rel }` is judged where `c` holds, pointwise.
#[test]
fn a_guarded_relation_is_judged_only_where_its_guard_holds() {
    let mut g = G::default();
    let x = g.atom(0.0, 10.0);
    let five = g.k(5.0);
    let four = g.k(4.0);
    let above = g.bin(BinOp::Gt, x, five);
    assert_eq!(verdict(&g, &relation(RelOp::AtLeast, x, four, Some(above))), Verdict::Holds);
    assert_eq!(verdict(&g, &relation(RelOp::AtLeast, x, four, None)), Verdict::Fails);
    // A guard that holds nowhere claims nothing.
    let ten = g.k(20.0);
    let never = g.bin(BinOp::Gt, x, ten);
    let big = g.k(100.0);
    assert_eq!(verdict(&g, &relation(RelOp::AtLeast, x, big, Some(never))), Verdict::Holds);
    // A `Bool` the design leaves either: in the state where it is true.
    let flag = g.either(&[0, 1]);
    let one = g.k(1.0);
    let lots = g.k(10.0);
    let v = g.node(Node::If(flag, one, lots));
    assert_eq!(verdict(&g, &relation(RelOp::AtMost, v, five, Some(flag))), Verdict::Holds);
    assert_eq!(verdict(&g, &relation(RelOp::AtMost, v, five, None)), Verdict::Fails);
}

/// Design 2.5: a discrete atom is split first, so a relation is judged in each state, where
/// the hull over the states would fail it.
#[test]
fn a_relation_is_judged_in_each_state_of_an_either_value() {
    let mut g = G::default();
    let flag = g.either(&[0, 1]);
    let (one, two, three, four) = (g.k(1.0), g.k(2.0), g.k(3.0), g.k(4.0));
    let a = g.node(Node::If(flag, one, three));
    let b = g.node(Node::If(flag, two, four));
    assert_eq!(verdict(&g, &relation(RelOp::AtMost, a, b, None)), Verdict::Holds);
    // 14's logic check: `v <= 1 or v >= 2` holds in each state of a pin driven low or high.
    let (low, high) = (g.k(0.5), g.k(2.5));
    let v = g.node(Node::If(flag, high, low));
    let le = g.bin(BinOp::Le, v, one);
    let ge = g.bin(BinOp::Ge, v, two);
    let logic = g.bin(BinOp::Or, le, ge);
    let t = truth_verdict(&g.graph, logic, &g.sub(), &mut NoDc, &mut Work::default(), RELATION_BUDGET);
    assert_eq!(t, Verdict::Holds);
    let mid = g.k(1.5);
    let wrong = g.bin(BinOp::Le, v, mid);
    let t = truth_verdict(&g.graph, wrong, &g.sub(), &mut NoDc, &mut Work::default(), RELATION_BUDGET);
    assert_eq!(t, Verdict::Fails);
}

/// A comparison in a check is decided from the whole box first: `x * (10 - x) <= 200` holds on
/// the unsplit bounds (0..100), so nothing is split, while `<= 30` needs the splitting that
/// finds the peak of 25 (P8b's shortcut, for checks).
#[test]
fn a_comparison_in_a_check_is_decided_before_it_is_split() {
    let mut g = G::default();
    let x = g.atom(0.0, 10.0);
    let ten = g.k(10.0);
    let rest = g.bin(BinOp::Sub, ten, x);
    let p = g.bin(BinOp::Mul, x, rest);
    let (lots, some) = (g.k(200.0), g.k(30.0));
    let easy = g.bin(BinOp::Le, p, lots);
    let mut work = Work::default();
    let t = truth_verdict(&g.graph, easy, &g.sub(), &mut NoDc, &mut work, RELATION_BUDGET);
    assert_eq!((t, work.splits), (Verdict::Holds, 0));
    let close = g.bin(BinOp::Le, p, some);
    let mut work = Work::default();
    let t = truth_verdict(&g.graph, close, &g.sub(), &mut NoDc, &mut work, RELATION_BUDGET);
    assert_eq!(t, Verdict::Holds);
    assert!(work.splits > 0, "{work:?}");
}

/// 04 4.3.1: `a <= b` compares the highest value of `a` with the lowest of `b`; between the
/// bounds it fails widened, and a side with no value leaves it not evaluated.
#[test]
fn a_bound_holds_fails_or_is_widened() {
    let mut g = G::default();
    let a = g.atom(1.0, 2.0);
    let (two, three, onehalf) = (g.k(2.0), g.k(3.0), g.k(1.5));
    assert_eq!(verdict(&g, &relation(RelOp::AtMost, a, two, None)), Verdict::Holds);
    assert_eq!(verdict(&g, &relation(RelOp::AtLeast, three, a, None)), Verdict::Holds);
    assert_eq!(verdict(&g, &relation(RelOp::AtMost, a, onehalf, None)), Verdict::Fails);
    let p = power_in_r1(&mut g);
    let limit = g.k(0.03);
    let c = relation(RelOp::AtMost, p, limit, None);
    assert_eq!(verdict(&g, &c), Verdict::Holds);
    let v = relation_verdict(&g.graph, &c, &g.sub(), &mut NoDc, &mut Work::default(), 0);
    assert!(matches!(v, Verdict::Widened(_)), "{v:?}");
    let unknown = g.node(Node::Unknown(vec![SlotId::new(7)]));
    assert_eq!(
        verdict(&g, &relation(RelOp::AtMost, unknown, two, None)),
        Verdict::NotEvaluated(vec![SlotId::new(7)])
    );
    // `==` between numbers: they must share a value (04 4.2.1).
    let b = g.atom(1.5, 3.0);
    assert_eq!(verdict(&g, &relation(RelOp::Equate, a, b, None)), Verdict::Holds);
    assert_eq!(verdict(&g, &relation(RelOp::Equate, a, three, None)), Verdict::Fails);
    // A text inside its narrowing, and one that is not.
    let t = g.node(Node::Const(Value::Text("0603".into())));
    let u = g.node(Node::Const(Value::Text("0805".into())));
    assert_eq!(verdict(&g, &relation(RelOp::Narrow, t, t, None)), Verdict::Holds);
    assert_eq!(verdict(&g, &relation(RelOp::Narrow, t, u, None)), Verdict::Fails);
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for (module, name) in BOARDS {
        let done = elaborate(&checked, def(&checked, module, name), &Choices::none());
        let graph = graph_of(&checked, &done);
        let sub = initial_box(&graph);
        let mut work = Work::default();
        let mut found = Vec::new();
        for c in &graph.constraints {
            // The static constraints: what is judged before the search, over the stated
            // ranges alone (design 4.4.1). Checks are the judge's (P9).
            if matches!(c.origin, ConstraintOf::Check(_)) || !is_static(&graph, c, &sub, &mut NoDc)
            {
                continue;
            }
            let (_, d) = report_with(
                &checked.program,
                &checked.sources,
                &done.board,
                &graph,
                c,
                &sub,
                &mut NoDc,
                &mut work,
                RELATION_BUDGET,
            );
            found.extend(d);
        }
        assert_eq!(mine(&found), vec![], "{module}::{name}");
    }
}


#[test]
fn a_bound_broken_by_less_than_a_billionth_fails() {
    let (checked, done) = inline(
        "\
board T {
    .a: Voltage
    .a &= 1V..1.0000000005V
    .a <= 1V
}
",
        "T",
    );
    let found = judged(&checked, &done, &mut NoDc, RELATION_BUDGET);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, BOUND);
}

#[test]
fn a_requirement_broken_by_less_than_a_billionth_fails() {
    let (checked, done) = inline(
        "\
board T {
    .a: Voltage
    .out: Voltage
    .a &= 3.3V..3.4650000003V
    .out == .a
    .out &= 3.3V +/- 5%
}
",
        "T",
    );
    let found = judged(&checked, &done, &mut NoDc, RELATION_BUDGET);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, WORKS_OUT);
}

#[test]
fn min_of_a_circles_member_is_no_narrower_than_its_interval() {
    // The circle holds only at `.a = 2V`; its intervals do not contract from 1V..3V, so
    // `min(.a)` is somewhere in 1V..3V, never the clip's end alone: both bounds fail widened.
    for bound in ["min(.a) <= 1.5V", "max(.a) >= 2.5V"] {
        let src = format!(
            "\
board T {{
    .a: Voltage
    .b: Voltage
    .a == .b * 2 - 2V
    .b == .a * 1
    .a &= 1V..3V
    {bound}
}}
"
        );
        let (checked, done) = inline(&src, "T");
        let found = judged(&checked, &done, &mut NoDc, RELATION_BUDGET);
        assert_eq!(found.len(), 1, "{bound}: {found:?}");
        assert_eq!(found[0].1, BOUND, "{bound}");
    }
}

/// A board of `body`, resolved: its bound and requirement messages.
fn resolved_bounds(body: &str) -> Vec<(String, &'static str)> {
    let src = format!("board T {{\n{body}\n}}\n");
    let (_, done) = crate::common::resolve_with(&src, "T");
    mine(&done.diagnostics)
}

#[test]
fn a_bound_whose_side_has_no_end_says_so() {
    // Issue #1900: an end with no bound printed as `..`, and the widening clause as `by ..`.
    assert_eq!(
        resolved_bounds("    .x: Voltage\n    .x &= 1V..\n    .x <= 5V"),
        vec![(
            ".x must be at most 5V, but it has no upper bound".to_string(),
            BOUND
        )]
    );
    assert_eq!(
        resolved_bounds("    .x: Voltage\n    .x &= ..5V\n    .x >= 1V"),
        vec![(
            ".x must be at least 1V, but it has no lower bound".to_string(),
            BOUND
        )]
    );
    // The other side's end.
    assert_eq!(
        resolved_bounds(
            "    .x: Voltage\n    .x &= 6V\n    .y: Voltage\n    .y &= 5V..\n    .x >= .y"
        ),
        vec![(
            ".x must be at least .y, but .y has no upper bound".to_string(),
            BOUND
        )]
    );
}
