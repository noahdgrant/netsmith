//! Cases (14 4.1; design 3.8): each case's narrowings over a copy of the box, its sources
//! off, its regulators regulating, tracking or off, the reverse paths, the operating point
//! again, and the nets no source that is on reaches.
//!
//! - **The box.** A case's narrowing of a stated range replaces it (04 4.4.1: it states its
//!   class); one of a value an equation works out, or a default, is a range of its own the
//!   case's netlist reads.
//! - **Sources.** A `source` whose `on:` the case makes false holds nothing: its pins carry
//!   nothing. An `on:` left either is taken as on.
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
    let mut work = Work::default();
    let mut sub = atoms.clone();
    // A box shorter than the graph's atoms takes their own domains for the rest.
    let have = sub.doms.len();
    sub.doms
        .extend(graph.atoms.iter().skip(have).map(|a| a.dom.clone()));
    let narrowed = narrow(board, graph, case, &mut sub);
    // The sources the case turns off.
    let mut off: BTreeSet<netsmith_elaborate::model::DcId> = BTreeSet::new();
    let mut on_params: BTreeSet<ParamIx> = BTreeSet::new();
    for held in &netlist.held {
        if let (HeldBy::Source(dc), Some(p)) = (held.by, held.on) {
            on_params.insert(p);
            if !is_on(netlist, graph, p, &sub, &narrowed, &mut work) {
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
    let mut ranges = Ranges::owned(changed, graph, n);
    let mut dc = ranges.result(&sub);
    dc.off_nets = off_nets;
    add(&mut work, ranges.work());
    (dc, ranges.take_notes(), work)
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
fn narrow(board: &Board, graph: &Graph, case: CaseId, sub: &mut AtomBox) -> BTreeMap<QId, Dom> {
    let mut out = BTreeMap::new();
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
                if let Some(d) = sub.doms.get_mut(a.index()) {
                    *d = meet(d, dom);
                }
            }
            _ => {
                out.insert(q, dom);
            }
        }
    }
    out
}

/// `a` narrowed by `b`; `b` alone where they share nothing (it replaces a default).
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
        Param::Derived(q) => {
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
