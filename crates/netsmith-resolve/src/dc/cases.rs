//! Cases (14 4.1; design 3.8): each case's narrowings over a copy of the box, its sources
//! off, its regulators regulating, tracking or off, the reverse paths, the operating point
//! again, and the nets no source that is on reaches.
//!
//! - **The box.** A case's narrowing of a stated range states its class (04 4.4.1): it replaces
//!   a default in force and is intersected with the class's narrowings; one of a value an
//!   equation works out is a range of its own the case's netlist reads.
//! - **Sources.** A `source` whose `on:` the case makes false holds nothing: its pins carry
//!   nothing. An `on:` that may be either is two states (the owner's decision of
//!   2026-12-22), in the base state, in each case that leaves it either, and in the value
//!   search: [`either_off`] is the off state's analysis, and [`BothStates`] (or
//!   [`SearchDc`], for the search) answers the hull of the two, so values and checks are
//!   judged over both, and a case's operating point is the hull of its two.
//! - **Regulators.** A regulator is fed when a source that is on reaches its input through
//!   conducting elements, its own reverse path left out (resistors, switches and links either
//!   way, a diode from its anode, a fed regulator from its input to its output). A regulator
//!   that is not fed is off: its output is held by nothing, and its `reverse_drop` is a diode
//!   from its output to its input. A fed one regulates while its input is sure to reach its
//!   output's value; where it may not, it is tracking, its output anywhere from 0 V to the
//!   lower of its value and its input (open question 15, with no `dropout:` operand). A load
//!   switch stays on.
//! - **The netlist is rebuilt** for the case from the board with those elements changed, so
//!   its held pairs, its tree and its islands are the case's.
//! - **Off nets** (14 4.1.5): a net is off when nothing that is on reaches it: the two nets of
//!   each held pair of the case, and from them through conducting elements, a diode only from
//!   its anode (so a reverse path lights its regulator's input), a regulator from its input to
//!   its output.
//!
//! This file belongs to P6 (wave C).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::system::System;
use netsmith_elaborate::model::{Board, CaseId, IDc, IExpr, LineId, Operand};
use netsmith_semantics::ir::{DcElement, RelOp, Value};
use netsmith_semantics::{Diagnostic, Program};

use super::netlist::{self, ElemKind, HeldBy, Netlist, NodeIx, Param, ParamDef, ParamIx};
use super::range::{Ranges, add};
use crate::model::quantity::QDef;
use crate::model::{
    AtomBox, AtomId, CaseResult, DcQ, DcResult, Dom, Graph, Iv, NoDc, Pins, QId, Truth, Val,
};
use crate::{Cx, Work};

/// Each case's operating point over the picks' box `atoms`, in the order of `Board::cases`.
pub(crate) fn solve(
    cx: &mut Cx<'_>,
    board: &Board,
    system: Option<&System>,
    graph: &Graph,
    netlist: &Netlist,
    atoms: &AtomBox,
) -> Vec<CaseResult> {
    let program = cx.program();
    let mut out = Vec::with_capacity(board.cases.len());
    for c in 0..board.cases.len() {
        let case = CaseId::new(c);
        let (dc, notes, work) = case_point(program, board, system, graph, netlist, atoms, case);
        add(&mut cx.work, work);
        for d in notes {
            cx.report(d);
        }
        out.push(CaseResult { case, dc });
    }
    out
}

/// The operating point of case `case` over the picks' box `atoms`, with what it found and
/// counted.
pub fn case_point(
    program: &Program,
    board: &Board,
    system: Option<&System>,
    graph: &Graph,
    netlist: &Netlist,
    atoms: &AtomBox,
    case: CaseId,
) -> (DcResult, Vec<Diagnostic>, Work) {
    let (mut analysis, off_nets, mut work) =
        analysis(program, board, system, graph, netlist, atoms, case);
    let sub = analysis.sub.clone();
    let ranges = &mut analysis.ranges;
    let mut dc = ranges.result(&sub);
    dc.off_nets = off_nets;
    add(&mut work, ranges.work());
    // A source whose `on:` the case leaves either is on and off: the hull of the two (the
    // owner's decision of 2026-12-22). The nets off are those off with it on.
    if let Some((mut off, w)) =
        either_off(program, board, system, graph, netlist, atoms, Some(case))
    {
        add(&mut work, w);
        let off_dc = off.result();
        add(&mut work, off.work());
        dc = hull_result(dc, &off_dc);
    }
    (dc, ranges.take_notes(), work)
}

/// The DC analysis of one case, for the judge: the case's [`Ranges`] over its own box, asked
/// over a part of the picks' box. The atoms the case narrows keep the case's domain, the
/// atoms the case adds (a value worked out that it narrows, a tracking output) theirs, and
/// every other takes the part's: so a split of the picks' box (a driven pin's state, a range
/// halved) moves the case's values as it moves the base state's.
pub(crate) struct CaseAnalysis<'a> {
    ranges: Ranges<'a>,
    /// The case's box: the picks' box with the case's narrowings, then the atoms it adds.
    sub: AtomBox,
    /// The graph's atoms the case narrows.
    replaced: BTreeSet<usize>,
    /// The number of the graph's atoms.
    base: usize,
}

impl CaseAnalysis<'_> {
    /// The case's box over the part `part` of the picks' box.
    fn over(&self, part: &AtomBox) -> AtomBox {
        let mut sub = self.sub.clone();
        for (i, d) in part.doms.iter().enumerate().take(self.base) {
            if !self.replaced.contains(&i) {
                sub.doms[i] = d.clone();
            }
        }
        sub
    }

    /// What the analysis counted since the last drain.
    pub(crate) fn work(&self) -> Work {
        self.ranges.work()
    }
}

impl crate::model::DcOracle for CaseAnalysis<'_> {
    fn bounds(&mut self, q: DcQ, part: &AtomBox) -> crate::model::Bounds {
        let sub = self.over(part);
        crate::model::DcOracle::bounds(&mut self.ranges, q, &sub)
    }

    /// A point of the picks' box sets no atom the case adds: it says nothing of the case.
    fn at(&mut self, _q: DcQ, _point: &crate::model::AtomPoint) -> f64 {
        f64::NAN
    }

    /// The atoms of the picks' box the case's value reads: none the case narrows.
    fn depends(&mut self, q: DcQ) -> Option<Vec<AtomId>> {
        let deps = self.ranges.depends_on(q);
        Some(
            deps.iter()
                .copied()
                .filter(|a| a.index() < self.base && !self.replaced.contains(&a.index()))
                .collect(),
        )
    }
}

/// The analysis of case `case` over the picks' box `atoms`, with the nets that are off in it
/// and what building it counted.
pub(crate) fn analysis<'a>(
    program: &Program,
    board: &Board,
    system: Option<&System>,
    graph: &'a Graph,
    netlist: &Netlist,
    atoms: &AtomBox,
    case: CaseId,
) -> (
    CaseAnalysis<'a>,
    BTreeSet<netsmith_elaborate::model::NetId>,
    Work,
) {
    analysis_with(
        program,
        board,
        system,
        graph,
        netlist,
        atoms,
        Some(case),
        false,
    )
}

/// The analysis of case `case` (none: the base state) with every source whose `on:` may be
/// either there off, over the picks' box `atoms`: the off state of a two-state `on:` (the
/// owner's decision of 2026-12-22), with what building it counted. `None` when no source's
/// `on:` may be either there.
#[allow(clippy::too_many_arguments)]
pub(crate) fn either_off<'a>(
    program: &Program,
    board: &Board,
    system: Option<&System>,
    graph: &'a Graph,
    netlist: &Netlist,
    atoms: &AtomBox,
    case: Option<CaseId>,
) -> Option<(CaseAnalysis<'a>, Work)> {
    let mut work = Work::default();
    either_atoms(board, netlist, graph, atoms, case, &mut work)?;
    let (analysis, _, w) = analysis_with(program, board, system, graph, netlist, atoms, case, true);
    add(&mut work, w);
    Some((analysis, work))
}

/// The box and the narrowings of case `case` over `atoms` (none: the base state's, with the
/// graph's own domains past the end of `atoms`).
fn case_box(
    board: &Board,
    graph: &Graph,
    atoms: &AtomBox,
    case: Option<CaseId>,
) -> (AtomBox, BTreeMap<QId, Dom>) {
    let mut sub = atoms.clone();
    let have = sub.doms.len();
    sub.doms
        .extend(graph.atoms.iter().skip(have).map(|a| a.dom.clone()));
    let narrowed = match case {
        Some(case) => narrow(board, graph, case, &mut sub),
        None => BTreeMap::new(),
    };
    (sub, narrowed)
}

/// [`analysis`] of case `case` (none: the base state), with every source whose `on:` may be
/// either off when `either_off`.
#[allow(clippy::too_many_arguments)]
fn analysis_with<'a>(
    program: &Program,
    board: &Board,
    system: Option<&System>,
    graph: &'a Graph,
    netlist: &Netlist,
    atoms: &AtomBox,
    case: Option<CaseId>,
    either_off: bool,
) -> (
    CaseAnalysis<'a>,
    BTreeSet<netsmith_elaborate::model::NetId>,
    Work,
) {
    let mut work = Work::default();
    let mut sub = atoms.clone();
    // A box shorter than the graph's atoms takes their own domains for the rest.
    let have = sub.doms.len();
    sub.doms
        .extend(graph.atoms.iter().skip(have).map(|a| a.dom.clone()));
    let before = sub.clone();
    let narrowed = match case {
        Some(case) => narrow(board, graph, case, &mut sub),
        None => BTreeMap::new(),
    };
    let either = |p, sub: &AtomBox, work: &mut Work| {
        may_be_either(board, netlist, graph, p, sub, &narrowed, work)
    };
    let replaced: BTreeSet<usize> = (0..graph.atoms.len())
        .filter(|&i| sub.doms[i] != before.doms[i])
        .collect();
    // The sources the case turns off.
    let mut off: BTreeSet<netsmith_elaborate::model::DcId> = BTreeSet::new();
    let mut on_params: BTreeSet<ParamIx> = BTreeSet::new();
    for held in &netlist.held {
        if let (HeldBy::Source(dc), Some(p)) = (held.by, held.on) {
            on_params.insert(p);
            if !is_on(netlist, graph, p, &sub, &narrowed, &mut work)
                || (either_off && either(p, &sub, &mut work))
            {
                off.insert(dc);
            }
        }
    }
    let fed = fed(netlist, &off);
    // The board with the case's elements, and its netlist.
    let mut changed = board.clone();
    let mut extra: Vec<IDc> = Vec::new();
    for (i, dc) in board.dc.iter().enumerate() {
        let id = netsmith_elaborate::model::DcId::new(i);
        match dc.element {
            DcElement::Source if off.contains(&id) => {
                if let Some(Operand::Rail { pos, neg }) = dc.operands.get("rail") {
                    changed.dc[i] = open(dc, &[*pos, *neg]);
                }
            }
            DcElement::LinearRegulator | DcElement::SwitchingRegulator if !fed.contains(&id) => {
                let (
                    Some(Operand::Rail { pos: ip, neg: in_ }),
                    Some(Operand::Rail { pos: op, neg: on }),
                ) = (dc.operands.get("input"), dc.operands.get("output"))
                else {
                    continue;
                };
                changed.dc[i] = open(dc, &[*ip, *in_]);
                extra.push(open(dc, &[*op, *on]));
                if let Some(Operand::Pin(en)) = dc.operands.get("enable") {
                    extra.push(open(dc, &[*en]));
                }
                if let Some(Operand::Value(drop)) = dc.operands.get("reverse_drop") {
                    let mut d = dc.clone();
                    d.element = DcElement::Diode;
                    d.operands = BTreeMap::from([
                        ("anode", Operand::Pin(*op)),
                        ("cathode", Operand::Pin(*ip)),
                        ("forward_voltage", Operand::Value(*drop)),
                    ]);
                    extra.push(d);
                }
            }
            _ => {}
        }
    }
    changed.dc.extend(extra);
    let pins: Pins = board
        .lines
        .iter()
        .enumerate()
        .filter_map(|(l, line)| netlist.lines.get(&line.node).map(|&p| (LineId::new(l), p)))
        .collect();
    let mut n = netlist::of(program, &changed, system, graph, &pins);
    // A value the case narrows that the netlist reads as worked out is the case's range.
    for p in 0..n.params.len() {
        if on_params.contains(&p) {
            continue;
        }
        if let Some(q) = n.params[p].q
            && let Some(dom) = narrowed.get(&q)
        {
            n.params[p].param = Param::Atom(synthetic(&mut sub, dom.clone()));
        }
    }
    // A fed regulator whose input may fall below its output's value is tracking.
    let mut tracking = Vec::new();
    {
        let mut ranges = Ranges::owned(changed.clone(), graph, n.clone());
        for (h, held) in n.held.iter().enumerate() {
            let HeldBy::Regulator(_, e) = held.by else {
                continue;
            };
            let ElemKind::Regulator { pos, neg, .. } = n.elements[e].kind else {
                continue;
            };
            let q = DcQ::Voltage(n.nodes[pos].nets[0], n.nodes[neg].nets[0]);
            let vin = crate::model::DcOracle::bounds(&mut ranges, q, &sub).outer;
            let Some(vset) = ranges.param_iv(held.value, &sub) else {
                continue;
            };
            if vin.lo.is_finite() && vin.hi.is_finite() && vin.lo < vset.hi {
                tracking.push((h, Iv::new(0.0, vset.hi.min(vin.hi).max(0.0))));
            }
        }
        add(&mut work, ranges.work());
    }
    for (h, iv) in tracking {
        let a = synthetic(&mut sub, Dom::Range(iv));
        n.params.push(ParamDef {
            param: Param::Atom(a),
            slot: None,
            q: None,
        });
        n.held[h].value = n.params.len() - 1;
    }
    let off_nets = off_nets(&n);
    let ranges = Ranges::owned(changed, graph, n);
    let analysis = CaseAnalysis {
        ranges,
        sub,
        replaced,
        base: graph.atoms.len(),
    };
    (analysis, off_nets, work)
}

/// An `open` of `dc`'s instance over `pins`, two at a time: they carry nothing.
fn open(dc: &IDc, pins: &[netsmith_elaborate::model::PinId]) -> IDc {
    let mut d = dc.clone();
    d.element = DcElement::Open;
    d.operands = BTreeMap::new();
    for (name, &p) in ["a", "b"].into_iter().zip(pins) {
        d.operands.insert(name, Operand::Pin(p));
    }
    d
}

/// A new atom of `sub` with domain `dom`.
fn synthetic(sub: &mut AtomBox, dom: Dom) -> AtomId {
    sub.doms.push(dom);
    AtomId::new(sub.doms.len() - 1)
}

/// Applies case `case`'s narrowings to `sub`: a stated range is narrowed in place; every
/// other quantity's narrowing is returned, by quantity.
///
/// A case's narrowing states its class (04 4.4.1): where the stated range is a default in
/// force (no narrowing outside the cases), it replaces it; where it is narrowings, it is
/// intersected with them. Two narrowings of one class in the case are intersected.
fn narrow(board: &Board, graph: &Graph, case: CaseId, sub: &mut AtomBox) -> BTreeMap<QId, Dom> {
    let mut out = BTreeMap::new();
    let mut stated: BTreeSet<AtomId> = BTreeSet::new();
    for &rel in &board.cases[case.index()].narrowings {
        let r = &board.relations[rel.index()];
        if !matches!(r.op, RelOp::Narrow | RelOp::Default) {
            continue;
        }
        let IExpr::Slot(s) = r.left else {
            continue;
        };
        let (Some(&q), Some(dom)) = (graph.of_slot.get(s.index()), const_dom(&r.right)) else {
            continue;
        };
        match graph.quantities[q.index()].def {
            QDef::Atom(a) => {
                let narrowed = graph.quantities[q.index()]
                    .slots
                    .iter()
                    .any(|&s| !board.class(board.slot(s).class).narrowings.is_empty());
                if let Some(d) = sub.doms.get_mut(a.index()) {
                    // The first of the case's narrowings meets the base domain only when that
                    // is narrowings; a default gives way to it.
                    *d = if stated.insert(a) && !narrowed {
                        dom
                    } else {
                        meet(d, dom)
                    };
                }
            }
            _ => {
                out.insert(q, dom);
            }
        }
    }
    out
}

/// `a` narrowed by `b`; `b` alone where they share nothing.
fn meet(a: &Dom, b: Dom) -> Dom {
    match (a, &b) {
        (Dom::Range(x), Dom::Range(y)) => x.intersect(*y).map_or(b, Dom::Range),
        (Dom::States(x), Dom::States(y)) => {
            let both: BTreeSet<u32> = x.intersection(y).copied().collect();
            if both.is_empty() {
                b
            } else {
                Dom::States(both)
            }
        }
        _ => b,
    }
}

/// A constant narrowing's domain.
fn const_dom(e: &IExpr) -> Option<Dom> {
    match e {
        IExpr::Const(Value::Bool(b)) => Some(Dom::States(BTreeSet::from([u32::from(*b)]))),
        IExpr::Const(Value::Range(r)) => Some(Dom::Range(crate::eval::expr::const_iv(r))),
        IExpr::Const(Value::Variant(_, v)) => Some(Dom::States(BTreeSet::from([v.0]))),
        IExpr::Const(Value::Variants(_, vs)) => Some(Dom::States(vs.iter().map(|v| v.0).collect())),
        _ => None,
    }
}

/// Whether the `on:` parameter `p` may be true and false over `sub`, with a case's
/// narrowings `narrowed`: a `Bool` left either, a two-state atom (the owner's decision of
/// 2026-12-22).
fn may_be_either(
    board: &Board,
    netlist: &Netlist,
    graph: &Graph,
    p: ParamIx,
    sub: &AtomBox,
    narrowed: &BTreeMap<QId, Dom>,
    work: &mut Work,
) -> bool {
    if let Some(d) = netlist.params[p].q.and_then(|q| narrowed.get(&q)) {
        return match d {
            Dom::States(s) => s.contains(&0) && s.contains(&1),
            Dom::Range(iv) => iv.lo < 0.5 && iv.hi >= 0.5,
        };
    }
    match netlist.params[p].param {
        Param::Const(_) => false,
        // A `Bool` nothing states is either value (03 4.3).
        Param::Unknown => netlist.params[p]
            .slot
            .is_some_and(|s| matches!(board.slot(s).ty, netsmith_semantics::ir::Ty::Bool)),
        Param::Atom(a) => match sub.doms.get(a.index()) {
            Some(Dom::States(s)) => s.contains(&0) && s.contains(&1),
            Some(Dom::Range(iv)) => iv.lo < 0.5 && iv.hi >= 0.5,
            None => false,
        },
        // A late `on:` (07 4.2.7) is judged by what it reads of no DC: either.
        Param::Derived(q) | Param::Late(q) => {
            let node = graph.quantities[q.index()].value;
            let v = crate::eval::expr::eval(graph, node, sub, &mut NoDc, work);
            matches!(crate::eval::expr::truth_of(&v), Some(Truth::Either))
        }
    }
}

/// The DC analysis of a board with a source whose `on:` may be either (the owner's decision
/// of 2026-12-22): over a box, the hull of the on state's value and the off state's; at a
/// point, the on state's when the point sets every such `on:` true, else no value (a point
/// with a source off says nothing of the inner bound).
pub(crate) struct BothStates<'r, 'a> {
    pub on: &'r mut dyn crate::model::DcOracle,
    pub off: &'r mut CaseAnalysis<'a>,
    /// The atoms of the `on:`s that may be either.
    pub either: &'r [AtomId],
}

impl crate::model::DcOracle for BothStates<'_, '_> {
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> crate::model::Bounds {
        // A box that sets every such `on:` true is the on state's alone; one that sets one
        // false is the off state's.
        let state = |v: u32| {
            self.either.iter().all(|a| {
                matches!(sub.doms.get(a.index()), Some(Dom::States(s)) if s.len() == 1 && s.contains(&v))
            })
        };
        if !self.either.is_empty() && state(1) {
            return self.on.bounds(q, sub);
        }
        let any_off = self.either.iter().any(|a| {
            matches!(sub.doms.get(a.index()), Some(Dom::States(s)) if s.len() == 1 && s.contains(&0))
        });
        let off = self.off.bounds(q, sub);
        if any_off {
            return off;
        }
        hull_bounds(self.on.bounds(q, sub), off)
    }

    fn at(&mut self, q: DcQ, point: &crate::model::AtomPoint) -> f64 {
        let on = self
            .either
            .iter()
            .all(|a| point.values.get(a.index()).is_some_and(|&v| v >= 0.5));
        if on { self.on.at(q, point) } else { f64::NAN }
    }

    fn depends(&mut self, q: DcQ) -> Option<Vec<AtomId>> {
        let mut deps: BTreeSet<AtomId> = self.on.depends(q)?.into_iter().collect();
        deps.extend(self.off.depends(q)?);
        deps.extend(self.either.iter().copied());
        Some(deps.into_iter().collect())
    }

    fn spent(&self) -> u64 {
        self.on.spent()
    }
}

/// The hull of two bounds: every value either takes, and every value either reaches.
pub(crate) fn hull_bounds(
    a: crate::model::Bounds,
    b: crate::model::Bounds,
) -> crate::model::Bounds {
    crate::model::Bounds {
        outer: a.outer.hull(b.outer),
        inner: match (a.inner, b.inner) {
            (Some(x), Some(y)) => Some(x.hull(y)),
            (x, y) => x.or(y),
        },
    }
}

/// The atoms of the sources' `on:`s that may be either over `atoms` in case `case` (none:
/// the base state); `None` when no source's `on:` may be either there.
pub(crate) fn either_atoms(
    board: &Board,
    netlist: &Netlist,
    graph: &Graph,
    atoms: &AtomBox,
    case: Option<CaseId>,
    work: &mut Work,
) -> Option<Vec<AtomId>> {
    let (sub, narrowed) = case_box(board, graph, atoms, case);
    let mut any = false;
    let mut out = Vec::new();
    for held in &netlist.held {
        if let (HeldBy::Source(_), Some(p)) = (held.by, held.on)
            && may_be_either(board, netlist, graph, p, &sub, &narrowed, work)
        {
            any = true;
            if let Param::Atom(a) = netlist.params[p].param {
                out.push(a);
            }
        }
    }
    any.then_some(out)
}

/// The hull of two operating points, entry by entry: what either state gives. The nets off
/// are `a`'s.
pub(crate) fn hull_result(a: DcResult, b: &DcResult) -> DcResult {
    let mut out = a;
    for (k, v) in &mut out.voltages {
        if let Some(w) = b.voltages.get(k) {
            *v = hull_bounds(*v, *w);
        }
    }
    for (k, v) in &mut out.pin_currents {
        if let Some(w) = b.pin_currents.get(k) {
            *v = hull_bounds(*v, *w);
        }
    }
    out
}

/// The DC analysis the value search reads (the owner's decision of 2026-12-22): the base
/// state's, and where a source's `on:` may be either, the hull of it on and off, as
/// [`BothStates`] answers the judge.
pub(crate) struct SearchDc<'a> {
    pub on: Ranges<'a>,
    off: Option<(CaseAnalysis<'a>, Vec<AtomId>)>,
    /// What building the off state counted, not yet drained.
    built: Work,
}

impl<'a> SearchDc<'a> {
    /// The analysis of `board` over `graph`, with its off state when a source's `on:` may be
    /// either over `atoms`.
    pub(crate) fn new(
        program: &Program,
        board: &'a Board,
        system: Option<&System>,
        graph: &'a Graph,
        netlist: &'a Netlist,
        atoms: &AtomBox,
    ) -> SearchDc<'a> {
        let mut built = Work::default();
        let either = either_atoms(board, netlist, graph, atoms, None, &mut built);
        let off = either.and_then(|either| {
            let (analysis, w) = either_off(program, board, system, graph, netlist, atoms, None)?;
            add(&mut built, w);
            Some((analysis, either))
        });
        SearchDc {
            on: Ranges::new(board, graph, netlist),
            off,
            built,
        }
    }

    /// What the analysis has counted since the last drain.
    pub(crate) fn work(&self) -> Work {
        let mut w = self.on.work();
        add(&mut w, self.built);
        if let Some((off, _)) = &self.off {
            add(&mut w, off.work());
        }
        w
    }

    /// Hands what was counted and found to the resolve: the off state's work, and the on
    /// state's work and notes.
    pub(crate) fn drain(&mut self, cx: &mut Cx<'_>) {
        add(&mut cx.work, std::mem::take(&mut self.built));
        if let Some((off, _)) = &mut self.off {
            add(&mut cx.work, off.ranges.take_work());
        }
        self.on.drain(cx);
    }

    /// Whether a bound is its outer one only, with no inner one (`Ranges::outer_only`).
    pub(crate) fn outer_only(&mut self, on: bool) {
        self.on.outer_only(on);
        if let Some((off, _)) = &mut self.off {
            off.ranges.outer_only(on);
        }
    }

    /// The oracle over both states, or the on state's alone.
    fn oracle(&mut self) -> (&mut Ranges<'a>, Option<(&mut CaseAnalysis<'a>, &[AtomId])>) {
        let off = self.off.as_mut().map(|(a, e)| (a, e.as_slice()));
        (&mut self.on, off)
    }
}

impl crate::model::DcOracle for SearchDc<'_> {
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> crate::model::Bounds {
        match self.oracle() {
            (on, Some((off, either))) => BothStates { on, off, either }.bounds(q, sub),
            (on, None) => on.bounds(q, sub),
        }
    }

    fn at(&mut self, q: DcQ, point: &crate::model::AtomPoint) -> f64 {
        match self.oracle() {
            (on, Some((off, either))) => BothStates { on, off, either }.at(q, point),
            (on, None) => on.at(q, point),
        }
    }

    fn depends(&mut self, q: DcQ) -> Option<Vec<AtomId>> {
        match self.oracle() {
            (on, Some((off, either))) => BothStates { on, off, either }.depends(q),
            (on, None) => on.depends(q),
        }
    }

    fn spent(&self) -> u64 {
        let off = self.off.as_ref().map_or(0, |(a, _)| a.work().work);
        self.on.spent() + off
    }
}

impl CaseAnalysis<'_> {
    /// The operating point of the analysis over its own box.
    pub(crate) fn result(&mut self) -> DcResult {
        let sub = self.sub.clone();
        self.ranges.result(&sub)
    }
}

/// Whether the `on:` parameter `p` is true in the case: its narrowing, else its value over
/// the box; either is on.
fn is_on(
    netlist: &Netlist,
    graph: &Graph,
    p: ParamIx,
    sub: &AtomBox,
    narrowed: &BTreeMap<QId, Dom>,
    work: &mut Work,
) -> bool {
    let def = &netlist.params[p];
    let truth = |d: &Dom| match d {
        Dom::States(s) => s.contains(&1) || s.is_empty(),
        Dom::Range(iv) => iv.hi >= 0.5,
    };
    if let Some(d) = def.q.and_then(|q| narrowed.get(&q)) {
        return truth(d);
    }
    match def.param {
        Param::Const(c) => c >= 0.5,
        Param::Atom(a) => sub.doms.get(a.index()).is_none_or(truth),
        // A late `on:` (07 4.2.7) is judged by what it reads of no DC: either.
        Param::Derived(q) | Param::Late(q) => {
            let node = graph.quantities[q.index()].value;
            let v = crate::eval::expr::eval(graph, node, sub, &mut NoDc, work);
            !matches!(crate::eval::expr::truth_of(&v), Some(Truth::False))
                && !matches!(v, Val::Num(b) if b.outer.hi < 0.5)
        }
        Param::Unknown => true,
    }
}

/// The nodes reached from `seeds`: resistors, switches, links and MOS switches either way, a
/// diode from its anode (not the reverse path of `skip`), and a regulator of `regulating`
/// from its input to its output (its `pos`, and its `neg` too when `both`).
fn reach(
    n: &Netlist,
    seeds: &[NodeIx],
    skip: Option<netsmith_elaborate::model::DcId>,
    regulating: &dyn Fn(Option<netsmith_elaborate::model::DcId>) -> bool,
    both: bool,
) -> Vec<bool> {
    let mut on = vec![false; n.nodes.len()];
    for &s in seeds {
        on[s] = true;
    }
    loop {
        let mut changed = false;
        let mut set = |on: &mut Vec<bool>, x: NodeIx| {
            if !on[x] {
                on[x] = true;
                changed = true;
            }
        };
        for el in &n.elements {
            match el.kind {
                ElemKind::Resistor { a, b, .. }
                | ElemKind::Switch { a, b, .. }
                | ElemKind::Link { a, b }
                | ElemKind::Mos {
                    drain: a,
                    source: b,
                    ..
                } => {
                    if on[a] || on[b] {
                        set(&mut on, a);
                        set(&mut on, b);
                    }
                }
                ElemKind::Diode { a, k, .. } => {
                    if skip.is_some() && el.reverse_of == skip {
                        continue;
                    }
                    if on[a] {
                        set(&mut on, k);
                    }
                }
                ElemKind::Regulator { pos, output, .. } => {
                    if on[pos] && regulating(el.dc) {
                        set(&mut on, n.held[output].pos);
                        if both {
                            set(&mut on, n.held[output].neg);
                        }
                    }
                }
            }
        }
        if !changed {
            return on;
        }
    }
}

/// The regulators a source that is on feeds, with the sources `off` off.
fn fed(
    n: &Netlist,
    off: &BTreeSet<netsmith_elaborate::model::DcId>,
) -> BTreeSet<netsmith_elaborate::model::DcId> {
    let seeds: Vec<NodeIx> = n
        .held
        .iter()
        .filter(|h| match h.by {
            HeldBy::Source(dc) => !off.contains(&dc),
            HeldBy::Outside(_) => true,
            HeldBy::Regulator(..) => false,
        })
        .map(|h| h.pos)
        .collect();
    let regulators: Vec<(netsmith_elaborate::model::DcId, NodeIx)> = n
        .elements
        .iter()
        .filter_map(|el| match (el.kind.clone(), el.dc) {
            (ElemKind::Regulator { pos, .. }, Some(dc)) => Some((dc, pos)),
            _ => None,
        })
        .collect();
    let mut fed = BTreeSet::new();
    loop {
        let mut changed = false;
        for &(dc, pos) in &regulators {
            if fed.contains(&dc) {
                continue;
            }
            let on = reach(
                n,
                &seeds,
                Some(dc),
                &|d| d.is_some_and(|d| fed.contains(&d)),
                false,
            );
            if on[pos] {
                fed.insert(dc);
                changed = true;
            }
        }
        if !changed {
            return fed;
        }
    }
}

/// The nets nothing that is on reaches in the case's netlist `n`.
fn off_nets(n: &Netlist) -> BTreeSet<netsmith_elaborate::model::NetId> {
    let seeds: Vec<NodeIx> = n
        .held
        .iter()
        .filter(|h| !matches!(h.by, HeldBy::Regulator(..)))
        .flat_map(|h| [h.pos, h.neg])
        .collect();
    let on = reach(n, &seeds, None, &|_| true, true);
    n.nodes
        .iter()
        .enumerate()
        .filter(|(i, _)| !on[*i])
        .flat_map(|(_, node)| node.nets.iter().copied())
        .collect()
}
