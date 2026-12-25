//! DC over ranges (design 3.6): with its states fixed, a node voltage or branch current is
//! monotone in each resistance or source, so its range over a box is the hull over the box's
//! vertices; an implicit state is kept unless every vertex rules it out, and the hull over
//! the kept states is sound. A budget of vertices per island, counted, never timed.
//!
//! - **Two bounds.** The inner bound of a quantity is the hull of its values at the vertices
//!   of the atoms it depends on, each a point solve of the whole board (`point::board`, which
//!   finds each island's state and a switching regulator's fixed point at the point): every
//!   one a value the design takes. The outer bound is the island's, cut at its held pairs
//!   (design 3.6): its parameters, the loads its regulators' outputs give and the currents
//!   its switching inputs draw are taken as independent ranges, and the hull is over their
//!   vertices, for each state of its diodes and switches that the vertices do not rule out.
//!   A quantity of two islands is the sum of their hulls. Each cut only widens, so the outer
//!   bound is sound; where it is wider than the inner, the gap is a widening the evaluator
//!   reports (or closes by splitting the atoms [`Ranges::depends`] names).
//! - **What a quantity depends on** ([`DcOracle::depends`]): the atoms of the parameters of
//!   its islands (a parameter worked out from an equation brings its quantity's atoms), and of
//!   the islands downstream of their regulators. A quantity of an island that waits (07
//!   4.2.4), or is fed by one that does, depends on none: no point gives it a value, so the
//!   evaluator splits nothing for it (a driven pin's states, a rail's range), where splitting
//!   spent the whole budget of every value and relation that read it.
//! - **Parameters read twice.** A resistance one island reads through two elements is not
//!   monotone in its value alone, so the outer bound takes each use as its own range.
//! - **States.** A state is dropped when one of its conditions fails at every vertex: a
//!   conducting diode's current below zero, a blocking one's drop above its forward
//!   voltage, or a MOS switch's gate drive on the wrong side of its threshold (a gate on a
//!   held rail of its own, issue 1901). Each condition is a quantity of the state's linear
//!   network, monotone in each parameter, so it then fails everywhere in the box. A MOS
//!   switch whose gate nothing sets keeps both states.
//! - **Discrete atoms** (a driven pin's low and high, an either `Bool`) are vertices of every
//!   state they may be in, and a count each of its whole values.
//! - **A catch diode's share** (07 4.2.10) is `(1 - Vout / Vin) x` what its regulator's output
//!   gives, each of the three over the box: it depends on the islands that say what the output
//!   gives and on the input's and the output's voltages, not on the regulator's efficiency.
//! - **Late parameters** (07 4.2.7): a parameter that reads the analysis's results is worked
//!   out from them. At a point the board is solved, each late parameter worked out from that
//!   solve, and the islands that read one solved again (`point::board_again`), until none
//!   changes; over a box its range is its value over the outer bounds of what it reads.
//! - **Outer bounds only** ([`Ranges::outer_only`]): the search's sound refusal reads a
//!   bound's outer end alone, so it is given no inner one, which would cost a point solve at
//!   every vertex of what the quantity depends on.
//! - **The power tree** ([`power`]): the islands downstream of a regulator are solved first,
//!   and a switching input's current is an interval fixed point over the box.
//! - **The budget**: an island whose vertices and states pass `2^16` is not evaluated, with a
//!   note naming it; a regulator whose input falls to nothing at a vertex is an error (a
//!   collapse). Both are reported by [`operating_point`] and by the cases, for the picks' box.
//!   Every point solve counts in `Work::dc_solves`, which [`Ranges::drain`] hands to the
//!   resolve.
//!
//! Awaiting the owner's review: the wording of the budget note (rule [`BUDGET`]) and of the
//! collapse (rule [`COLLAPSE`]).
//!
//! This file belongs to P6 (wave C). [`Ranges`] is the evaluator's [`DcOracle`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use netsmith_elaborate::model::{Board, NetId, PinId};
use netsmith_semantics::Diagnostic;
use netsmith_semantics::Severity;
use netsmith_semantics::ir::{Dim, QTy};

use super::netlist::{
    Contrib, Draw, ElemIx, ElemKind, HeldIx, InjIx, Netlist, NodeIx, Param, ParamDef, ParamIx,
};
use super::point::{self, BoardPoint, CURRENT_SLACK, Inputs, Solution};
use super::power;
use crate::model::{
    AtomBox, AtomId, AtomKind, AtomPoint, Bounds, DcOracle, DcQ, DcResult, Dom, Graph, IslandId,
    Iv, NoDc, Node, Truth, Val,
};
use crate::{Cx, Work, messages};

/// The rule of an island past its vertex budget (a note).
pub const BUDGET: &str = "07-dc-budget";
/// The rule of a source that cannot give what a regulator asks (an error, design 3.7).
pub const COLLAPSE: &str = "07-collapse";

/// The vertex budget of one island, as a power of two: its vertices times its states.
pub const VERTEX_BITS: u32 = 16;

/// The outer bound of a hull of point solves is widened by this, relative, for the rounding
/// of the solves.
const OUTWARD: f64 = 1e-12;

/// The DC analysis over ranges of one board, in the base state or in a case.
pub struct Ranges<'a> {
    board: Shared<'a, Board>,
    graph: &'a Graph,
    netlist: Shared<'a, Netlist>,
    /// The vertex budget, as a power of two.
    bits: u32,
    /// The islands that touch each fixed node.
    touching: Vec<Vec<usize>>,
    prepared: HashMap<usize, Rc<Prepared>>,
    runs: HashMap<(usize, Vec<u64>), Option<Rc<Run>>>,
    bounds: HashMap<(DcQ, Vec<u64>), Bounds>,
    points: HashMap<Vec<u64>, Rc<BoardPoint>>,
    deps: HashMap<DcQ, Rc<Vec<AtomId>>>,
    island_atoms: HashMap<usize, Rc<Vec<AtomId>>>,
    /// The islands a run or a dependency walk is inside: a loop of regulators has no answer.
    visiting: BTreeSet<usize>,
    /// The late parameters (07 4.2.7) being worked out over a box.
    late_busy: BTreeSet<ParamIx>,
    /// A bound is its outer one only, with no point solves for an inner one: for a reader
    /// that reads the outer bound alone (the search's sound refusal).
    outer_only: bool,
    /// Whether what is found (a budget passed, a collapse) is reported: only for the picks'
    /// box, never for the boxes the search and the splitting try.
    noting: bool,
    notes: Vec<Diagnostic>,
    /// The islands and regulators noted already.
    noted: BTreeSet<(bool, usize)>,
    work: Work,
}

impl<'a> Ranges<'a> {
    pub fn new(board: &'a Board, graph: &'a Graph, netlist: &'a Netlist) -> Ranges<'a> {
        Ranges::of(Shared::Ref(board), graph, Shared::Ref(netlist))
    }

    /// Over a board and a netlist of its own (a case's).
    pub(crate) fn owned(board: Board, graph: &'a Graph, netlist: Netlist) -> Ranges<'a> {
        Ranges::of(
            Shared::Own(Rc::new(board)),
            graph,
            Shared::Own(Rc::new(netlist)),
        )
    }

    fn of(board: Shared<'a, Board>, graph: &'a Graph, netlist: Shared<'a, Netlist>) -> Ranges<'a> {
        let mut touching = vec![Vec::new(); netlist.nodes.len()];
        for (i, isl) in netlist.islands.iter().enumerate() {
            for &n in &isl.fixed {
                touching[n].push(i);
            }
        }
        Ranges {
            board,
            graph,
            netlist,
            bits: VERTEX_BITS,
            touching,
            prepared: HashMap::new(),
            runs: HashMap::new(),
            bounds: HashMap::new(),
            points: HashMap::new(),
            deps: HashMap::new(),
            island_atoms: HashMap::new(),
            visiting: BTreeSet::new(),
            late_busy: BTreeSet::new(),
            outer_only: false,
            noting: false,
            notes: Vec::new(),
            noted: BTreeSet::new(),
            work: Work::default(),
        }
    }

    /// With a vertex budget of `2^bits` per island.
    pub fn with_budget(mut self, bits: u32) -> Ranges<'a> {
        self.bits = bits;
        self
    }

    /// Whether [`DcOracle::bounds`] gives the outer bound only, with no inner one: for a
    /// reader that reads nothing else, which then costs no point solves. Such a bound is not
    /// kept for a later reader.
    pub(crate) fn outer_only(&mut self, on: bool) {
        self.outer_only = on;
    }

    /// What the analysis has counted since the last drain.
    pub fn work(&self) -> Work {
        self.work
    }

    /// What the analysis has counted since the last drain, taken.
    pub(crate) fn take_work(&mut self) -> Work {
        std::mem::take(&mut self.work)
    }

    /// The notes and errors found while noting, and taken.
    pub fn take_notes(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.notes)
    }

    /// Hands what was counted and found to the resolve.
    pub(crate) fn drain(&mut self, cx: &mut Cx<'_>) {
        add(&mut cx.work, std::mem::take(&mut self.work));
        for d in self.take_notes() {
            cx.report(d);
        }
    }

    /// The operating point over `atoms`, reporting what it finds: every voltage the board
    /// reads, every pin's current, and no net off.
    pub fn result(&mut self, atoms: &AtomBox) -> DcResult {
        self.noting = true;
        for i in power::order(&self.netlist) {
            self.run(i.index(), atoms);
        }
        let mut voltages = BTreeMap::new();
        for pair in pairs(self.graph) {
            let b = self.bounds(DcQ::Voltage(pair.0, pair.1), atoms);
            voltages.insert(pair, b);
        }
        let mut pins: BTreeSet<PinId> = self.netlist.terms.keys().copied().collect();
        pins.extend(self.netlist.lines.keys().copied());
        pins.extend(self.netlist.ports.iter().map(|p| p.pin));
        let mut pin_currents = BTreeMap::new();
        for pin in pins {
            let b = self.bounds(DcQ::PinCurrent(pin), atoms);
            pin_currents.insert(pin, b);
        }
        self.noting = false;
        DcResult {
            voltages,
            pin_currents,
            off_nets: BTreeSet::new(),
            held: Vec::new(),
            held_alike: Vec::new(),
            fed: Vec::new(),
        }
    }

    /// The atoms `q` depends on, in id order (design 3.6).
    pub fn depends_on(&mut self, q: DcQ) -> Rc<Vec<AtomId>> {
        if let Some(d) = self.deps.get(&q) {
            return d.clone();
        }
        let n = self.netlist.clone();
        let mut islands: BTreeSet<usize> = BTreeSet::new();
        let mut params: BTreeSet<ParamIx> = BTreeSet::new();
        match q {
            DcQ::Voltage(a, b) => {
                for node in [n.node(a), n.node(b)] {
                    match n.nodes[node].island {
                        Some(i) => {
                            islands.insert(i.index());
                        }
                        None => params.extend(tree_params(&n, node)),
                    }
                }
            }
            DcQ::Current(dc) | DcQ::Drop(dc) => {
                if let Some(&e) = n.of_dc.get(&dc)
                    && let Some(i) = n.elements[e].island
                {
                    islands.insert(i.index());
                }
                if let (DcQ::Current(_), Some(&e)) = (q, n.of_dc.get(&dc))
                    && let Some(k) = n.catches.iter().position(|c| c.diode == e)
                {
                    islands.extend(self.catch_islands(k));
                    params.extend(catch_params(&n, k));
                }
            }
            DcQ::PinCurrent(pin) => {
                islands.extend(self.pin_islands(pin));
                let phys = n.lines.get(&pin).copied().unwrap_or(pin);
                for &(c, _) in n.terms.get(&phys).into_iter().flatten() {
                    if let Contrib::Catch(k) = c {
                        params.extend(catch_params(&n, k));
                    }
                }
            }
        }
        let mut set = BTreeSet::new();
        // A quantity of an island that never gives a value has none at any point.
        if !islands.iter().any(|&i| self.dead(i)) {
            for p in params {
                set.extend(self.param_atoms(p));
            }
            for i in islands {
                set.extend(self.island_atoms(i).iter().copied());
            }
        }
        let d = Rc::new(set.into_iter().collect::<Vec<_>>());
        self.deps.insert(q, d.clone());
        d
    }

    // --- The islands and what they read ---

    /// The parameters island `i` reads, in the base netlist's indices.
    fn island_params(&self, i: usize) -> Vec<ParamIx> {
        let n = &*self.netlist;
        let isl = &n.islands[i];
        let mut set: BTreeSet<ParamIx> = isl.params.iter().copied().collect();
        for &e in &isl.elements {
            let el = &n.elements[e];
            match el.kind {
                ElemKind::Resistor { r, .. } | ElemKind::Switch { r, .. } => {
                    set.insert(r);
                }
                ElemKind::Diode { vf, .. } => {
                    set.insert(vf);
                }
                ElemKind::Mos { threshold, r, .. } => {
                    set.extend([threshold, r]);
                }
                ElemKind::Link { .. } => {}
                ElemKind::Regulator { output, draw, .. } => match draw {
                    Draw::Linear { quiescent } => {
                        set.insert(quiescent);
                    }
                    Draw::Switching { efficiency } => {
                        set.extend([efficiency, n.held[output].value]);
                    }
                },
            }
            for w in &el.weights {
                set.extend(w.0.iter().map(|&(p, _)| p));
            }
        }
        for &h in &isl.held {
            set.insert(n.held[h].value);
        }
        for &d in &isl.driven {
            set.insert(n.driven[d].state);
            set.extend(n.driven[d].weight.0.iter().map(|&(p, _)| p));
            for &r in &n.driven[d].refs {
                set.extend(tree_params(n, r));
            }
        }
        for &j in &isl.injections {
            set.insert(n.injections[j].current);
            set.extend(n.injections[j].weight.0.iter().map(|&(p, _)| p));
        }
        for &f in &isl.fixed {
            set.extend(tree_params(n, f));
        }
        // A loop of held pairs must agree with the tree, or the network has no potentials.
        let nets: BTreeSet<usize> = isl.fixed.iter().map(|&f| n.galvanic[f]).collect();
        for &h in &n.loops {
            if nets.contains(&n.galvanic[n.held[h].pos]) {
                set.insert(n.held[h].value);
            }
        }
        set.into_iter().collect()
    }

    /// The atoms of parameter `p`: a late one's (07 4.2.7) with those of the DC quantities
    /// it reads.
    fn param_atoms(&mut self, p: ParamIx) -> Vec<AtomId> {
        match self.netlist.params.get(p).map(|d| d.param.clone()) {
            Some(Param::Atom(a)) => vec![a],
            Some(Param::Derived(q)) => self.graph.quantities[q.index()].atoms.clone(),
            Some(Param::Late(q)) => {
                let mut set: BTreeSet<AtomId> = self.graph.quantities[q.index()]
                    .atoms
                    .iter()
                    .copied()
                    .collect();
                let reads = self.netlist.late.get(&p).cloned().unwrap_or_default();
                for dq in reads {
                    set.extend(self.depends_on(dq).iter().copied());
                }
                set.into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// Whether island `i` never gives a value: it waits (a pin whose current nothing states,
    /// a slot with no value), or an island its regulators' outputs feed does. No point of any
    /// box solves it, so it depends on no atom, and no split of one gives it a value.
    fn dead(&self, i: usize) -> bool {
        let mut seen = BTreeSet::new();
        let mut todo = vec![i];
        while let Some(i) = todo.pop() {
            if !seen.insert(i) {
                continue;
            }
            if !self.netlist.islands[i].waits.is_empty() {
                return true;
            }
            for h in self.regulated(i) {
                todo.extend(self.gives_islands(h));
            }
        }
        false
    }

    /// The atoms island `i` depends on: its parameters', and those of the islands its
    /// regulators' outputs feed; none when it never gives a value ([`Self::dead`]).
    fn island_atoms(&mut self, i: usize) -> Rc<Vec<AtomId>> {
        if let Some(a) = self.island_atoms.get(&i) {
            return a.clone();
        }
        if self.dead(i) {
            let none = Rc::new(Vec::new());
            self.island_atoms.insert(i, none.clone());
            return none;
        }
        if !self.visiting.insert(i) {
            return Rc::new(Vec::new());
        }
        let mut set = BTreeSet::new();
        for p in self.island_params(i) {
            set.extend(self.param_atoms(p));
        }
        for h in self.regulated(i) {
            for j in self.gives_islands(h) {
                set.extend(self.island_atoms(j).iter().copied());
            }
        }
        self.visiting.remove(&i);
        let a = Rc::new(set.into_iter().collect::<Vec<_>>());
        self.island_atoms.insert(i, a.clone());
        a
    }

    /// The outputs of the regulators whose inputs island `i` has.
    fn regulated(&self, i: usize) -> Vec<HeldIx> {
        let n = &*self.netlist;
        n.islands[i]
            .elements
            .iter()
            .filter_map(|&e| match n.elements[e].kind {
                ElemKind::Regulator { output, .. } => Some(output),
                _ => None,
            })
            .collect()
    }

    /// The islands whose solutions say what held pair `h` gives.
    fn gives_islands(&self, h: HeldIx) -> Vec<usize> {
        let held = &self.netlist.held[h];
        if let Some(i) = held.island {
            return vec![i.index()];
        }
        let mut out = BTreeSet::new();
        if let Some((pos, _)) = &held.sides {
            for &n in pos {
                out.extend(self.touching[n].iter().copied());
            }
        }
        out.into_iter().collect()
    }

    /// The islands whose solutions give catch diode `k` its share (07 4.2.10): those that say
    /// what its regulator's output gives, and those of the input's and the output's nodes that
    /// are free ([`catch_params`] has the fixed ones').
    fn catch_islands(&self, k: usize) -> Vec<usize> {
        let n = &*self.netlist;
        let mut out: BTreeSet<usize> = self
            .gives_islands(n.catches[k].output)
            .into_iter()
            .collect();
        for node in catch_nodes(n, k) {
            out.extend(n.nodes[node].island.map(|i| i.index()));
        }
        out.into_iter().collect()
    }

    /// Catch diode `k`'s share over `sub` (07 4.2.10): `(1 - Vout / Vin) x` what its
    /// regulator's output gives, the off fraction held to `0..1` and the current to no less
    /// than zero.
    fn catch_share(&mut self, k: usize, sub: &AtomBox) -> Option<Iv> {
        let n = self.netlist.clone();
        let c = &n.catches[k];
        let ElemKind::Regulator { pos, neg, .. } = n.elements[c.regulator].kind else {
            return None;
        };
        let out = &n.held[c.output];
        let vin = self.across(pos, neg, sub)?;
        let vout = self.across(out.pos, out.neg, sub)?;
        let gives = self.gives(c.output, sub)?;
        let unit = |x: f64| x.clamp(0.0, 1.0);
        let off = match vout.checked_div(vin) {
            Some(d) if vin.lo > 0.0 => {
                let f = Iv::point(1.0) - d;
                Iv::new(unit(f.lo), unit(f.hi))
            }
            _ => Iv::new(0.0, 1.0),
        };
        Some(off * gives.max_of(Iv::point(0.0)))
    }

    /// The islands whose solutions give pin `pin` its current.
    fn pin_islands(&self, pin: PinId) -> Vec<usize> {
        let n = &*self.netlist;
        let phys = n.lines.get(&pin).copied().unwrap_or(pin);
        let mut out = BTreeSet::new();
        if let Some(terms) = n.terms.get(&phys) {
            for &(c, _) in terms {
                match c {
                    Contrib::Elem(e) => out.extend(n.elements[e].island.map(|i| i.index())),
                    Contrib::Held(h) => out.extend(self.gives_islands(h)),
                    Contrib::Inject(j) => out.extend(n.injections[j].island.map(|i| i.index())),
                    Contrib::Driven(d) => out.extend(n.driven[d].island.map(|i| i.index())),
                    Contrib::Catch(k) => out.extend(self.catch_islands(k)),
                }
            }
        } else if let Some(port) = n.ports.iter().find(|p| p.pin == pin) {
            for (p, _, _) in &port.pins {
                out.extend(self.pin_islands(*p));
            }
            for &(e, _) in &port.links {
                out.extend(n.elements[e].island.map(|i| i.index()));
            }
        }
        out.into_iter().collect()
    }

    // --- Values of parameters over a box and at a point ---

    /// The values parameter `p` takes at the vertices of `sub`; `None` when it is not known.
    fn param_choices(&mut self, p: ParamIx, sub: &AtomBox) -> Option<Vec<f64>> {
        match self.netlist.params.get(p)?.param.clone() {
            Param::Atom(a) => {
                let count = matches!(
                    self.graph.atoms.get(a.index()).map(|x| &x.kind),
                    Some(AtomKind::Count(_))
                );
                choices(sub.doms.get(a.index())?, count)
            }
            Param::Derived(q) => {
                let iv = self.derived_over(q, sub)?;
                Some(ends(iv))
            }
            Param::Late(q) => {
                let iv = self.late_over(p, q, sub)?;
                Some(ends(iv))
            }
            Param::Const(c) => Some(vec![c]),
            Param::Unknown => None,
        }
    }

    /// The range of parameter `p` over `sub`.
    pub(crate) fn param_iv(&mut self, p: ParamIx, sub: &AtomBox) -> Option<Iv> {
        let c = self.param_choices(p, sub)?;
        let lo = c.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = c.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (lo <= hi).then(|| Iv::new(lo, hi))
    }

    /// The outer bound of quantity `q`'s value over `sub` (a parameter an equation works
    /// out; it reads no DC quantity).
    fn derived_over(&mut self, q: crate::model::QId, sub: &AtomBox) -> Option<Iv> {
        let node = self.graph.quantities.get(q.index())?.value;
        let v = crate::eval::expr::eval(self.graph, node, sub, &mut NoDc, &mut self.work);
        match v {
            Val::Num(b) if b.outer.lo.is_finite() && b.outer.hi.is_finite() => Some(b.outer),
            Val::Truth(t) => Some(match t {
                Truth::False => Iv::point(0.0),
                Truth::True => Iv::point(1.0),
                Truth::Either => Iv::new(0.0, 1.0),
            }),
            _ => None,
        }
    }

    /// The outer bound of late parameter `p`'s quantity `q` over `sub` (07 4.2.7): its value
    /// with the analysis's bounds of what it reads over the box. The netlist refuses a late
    /// parameter the analysis reads back (`netlist::CYCLE`), so this never reads itself.
    fn late_over(&mut self, p: ParamIx, q: crate::model::QId, sub: &AtomBox) -> Option<Iv> {
        if !self.late_busy.insert(p) {
            return None;
        }
        let node = self.graph.quantities.get(q.index())?.value;
        let graph = self.graph;
        let mut work = Work::default();
        // A run needs the parameter's outer bound only: what it reads is read at its outer
        // bound too, with no point solves for an inner one.
        let v = crate::eval::expr::eval(graph, node, sub, &mut Outer(self), &mut work);
        add(&mut self.work, work);
        self.late_busy.remove(&p);
        match v {
            Val::Num(b) if b.outer.lo.is_finite() && b.outer.hi.is_finite() => Some(b.outer),
            _ => None,
        }
    }

    /// Each parameter's value at `point`, a derived one worked out there; not a number where
    /// it is not known (a late one, which [`Self::board_at`] works out from the solve).
    fn values_at(&mut self, point: &AtomPoint) -> Vec<f64> {
        let mut values = self.netlist.values_at(point);
        let derived: Vec<(usize, crate::model::QId)> = self
            .netlist
            .params
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match p.param {
                Param::Derived(q) => Some((i, q)),
                _ => None,
            })
            .collect();
        if derived.is_empty() {
            return values;
        }
        let at = point_box(self.graph, point);
        for (i, q) in derived {
            values[i] = match self.derived_over(q, &at) {
                Some(iv) if iv.is_point() || iv.width() <= 1e-12 * iv.lo.abs().max(1.0) => iv.mid(),
                _ => f64::NAN,
            };
        }
        values
    }

    // --- Point solves of the whole board: the inner bound ---

    /// The board at `point`, solved once: and again with each late parameter (07 4.2.7)
    /// worked out from the solve before, until none changes. What a late parameter reads
    /// does not read it (`netlist::CYCLE`), so each solve settles at least one more of them,
    /// and there are at most one more solves than late parameters.
    fn board_at(&mut self, point: &AtomPoint) -> Rc<BoardPoint> {
        let mut values = self.values_at(point);
        let key: Vec<u64> = values.iter().map(|x| x.to_bits()).collect();
        if let Some(p) = self.points.get(&key) {
            return p.clone();
        }
        let mut at = Rc::new(point::board(&self.netlist, &values, &mut self.work));
        let late: Vec<(ParamIx, crate::model::QId)> = self
            .netlist
            .params
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match p.param {
                Param::Late(q) => Some((i, q)),
                _ => None,
            })
            .collect();
        for _ in 0..late.len() {
            let mut changed = Vec::new();
            let doms = point_box(self.graph, point);
            for &(p, q) in &late {
                let node = self.graph.quantities[q.index()].value;
                let mut oracle = AtPoint {
                    at: &at,
                    netlist: &self.netlist,
                };
                let v =
                    crate::eval::expr::eval(self.graph, node, &doms, &mut oracle, &mut self.work);
                let x = match v {
                    Val::Num(b)
                        if b.outer.is_point()
                            || b.outer.width() <= 1e-12 * b.outer.lo.abs().max(1.0) =>
                    {
                        b.outer.mid()
                    }
                    _ => f64::NAN,
                };
                if x.to_bits() != values[p].to_bits() {
                    values[p] = x;
                    changed.push(p);
                }
            }
            if changed.is_empty() {
                break;
            }
            let again = Some((&*at, &changed[..]));
            at = Rc::new(point::board_again(
                &self.netlist,
                &values,
                again,
                &mut self.work,
            ));
        }
        if self.noting {
            self.note_collapses(&at, &values);
        }
        bounded(&mut self.points);
        self.points.insert(key, at.clone());
        at
    }

    /// Reports each regulator whose input fell to nothing at a point.
    fn note_collapses(&mut self, at: &BoardPoint, values: &[f64]) {
        for (i, s) in at.islands.iter().enumerate() {
            let Some((e, _)) = s.as_ref().and_then(|s| s.collapse) else {
                continue;
            };
            if !self.noted.insert((true, e)) {
                continue;
            }
            let ElemKind::Regulator {
                pos, neg, output, ..
            } = self.netlist.elements[e].kind
            else {
                continue;
            };
            let iout = at.held.get(output).copied().unwrap_or(f64::NAN);
            let vin = self.open_input(i, values, &at.held, pos, neg);
            let Some(dc) = self.netlist.elements[e].dc else {
                continue;
            };
            let idc = &self.board.dc[dc.index()];
            let path = messages::inst_path(&self.board, idc.inst);
            let volts = |x: f64| messages::range(Iv::point(x), QTy::of(Dim::VOLT));
            let amps = |x: f64| messages::range(Iv::point(x), QTy::of(Dim::AMPERE));
            let message = format!(
                "the supply of `{path}` cannot give what it asks: at {} in and {} out its \
                 input falls to nothing",
                volts(vin),
                amps(iout),
            );
            self.notes
                .push(Diagnostic::error(COLLAPSE, idc.at, message));
        }
    }

    /// The input voltage of the regulator with input nodes `pos`, `neg` in island `i` at
    /// `values`, with nothing drawn by the island's switching inputs.
    fn open_input(
        &mut self,
        i: usize,
        values: &[f64],
        loads: &[f64],
        pos: NodeIx,
        neg: NodeIx,
    ) -> f64 {
        let prep = self.prepare(i);
        let mut wv = vec![f64::NAN; prep.netlist.params.len()];
        for (w, p) in prep.netlist.params.iter().enumerate() {
            wv[w] = match p.param {
                Param::Const(c) => c,
                _ => values.get(prep.from[w]).copied().unwrap_or(f64::NAN),
            };
        }
        let mut loads = loads.to_vec();
        for sw in &prep.switching {
            loads[sw.output] = 0.0;
        }
        let potentials = prep.netlist.potentials(&wv);
        let inputs = Inputs {
            values: &wv,
            potentials: &potentials,
            loads: &loads,
        };
        let Some(s) = point::solve_island(&prep.netlist, IslandId::new(i), &inputs, &mut self.work)
        else {
            return f64::NAN;
        };
        let isl = &prep.netlist.islands[i];
        let v = |n: NodeIx| {
            if prep.netlist.nodes[n].fixed {
                potentials[n]
            } else {
                isl.nodes
                    .iter()
                    .position(|&x| x == n)
                    .map_or(f64::NAN, |k| s.voltages[k])
            }
        };
        v(pos) - v(neg)
    }

    /// The hull of `q`'s values at the vertices of the atoms it depends on.
    fn inner(&mut self, q: DcQ, sub: &AtomBox) -> Option<Iv> {
        let deps = self.depends_on(q);
        let mut dims: Vec<(usize, Vec<f64>)> = Vec::new();
        let mut bits = 0.0f64;
        for &a in deps.iter() {
            let dom = sub.doms.get(a.index())?;
            // A count's vertices are its ends here: any point the design takes will do.
            let c = choices(dom, false)?;
            bits += (c.len() as f64).log2();
            dims.push((a.index(), c));
        }
        if bits > f64::from(self.bits) {
            return None;
        }
        let mut base = centre(sub)?;
        let mut out: Option<Iv> = None;
        for_each_vertex(&dims.iter().map(|d| d.1.len()).collect::<Vec<_>>(), |ix| {
            for (k, (a, c)) in dims.iter().enumerate() {
                base.values[*a] = c[ix[k]];
            }
            let at = self.board_at(&base);
            let x = read(&at, &self.netlist, q);
            let collapsed = at
                .islands
                .iter()
                .any(|s| s.as_ref().is_some_and(|s| s.collapse.is_some()));
            if let Some(x) = x
                && !x.is_nan()
                && !collapsed
            {
                out = Some(out.map_or(Iv::point(x), |o| o.hull(Iv::point(x))));
            }
        });
        out
    }

    // --- Island runs: the outer bound ---

    /// Island `i` prepared for its runs.
    fn prepare(&mut self, i: usize) -> Rc<Prepared> {
        if let Some(p) = self.prepared.get(&i) {
            return p.clone();
        }
        let p = Rc::new(Prepared::new(&self.netlist, i, &self.island_params(i)));
        self.prepared.insert(i, p.clone());
        p
    }

    /// Island `i` solved at every vertex of `sub`, in every state the vertices keep.
    fn run(&mut self, i: usize, sub: &AtomBox) -> Option<Rc<Run>> {
        let atoms = self.island_atoms(i);
        let key = (i, box_key(&atoms, sub));
        if let Some(r) = self.runs.get(&key) {
            return r.clone();
        }
        if !self.visiting.insert(i) {
            return None;
        }
        let r = self.compute_run(i, sub).map(Rc::new);
        self.visiting.remove(&i);
        bounded(&mut self.runs);
        self.runs.insert(key, r.clone());
        r
    }

    fn compute_run(&mut self, i: usize, sub: &AtomBox) -> Option<Run> {
        if !self.netlist.islands[i].waits.is_empty() {
            return None;
        }
        let prep = self.prepare(i);
        let mut dims: Vec<Vec<f64>> = Vec::with_capacity(prep.dims.len());
        for src in &prep.dims {
            dims.push(match *src {
                Src::Param(p) => self.param_choices(prep.from[p], sub)?,
                Src::Pin(p) => self.param_choices(prep.from[p], sub)?[..1].to_vec(),
                Src::Load(h) => ends(self.gives(h, sub)?),
                Src::Draw(_) => Vec::new(),
            });
        }
        if !prep.switching.is_empty() {
            let mut p = Vec::new();
            let mut eff = Vec::new();
            for sw in &prep.switching {
                let vout = self.param_iv(sw.vout, sub)?;
                let load = self.gives(sw.output, sub)?;
                p.push(vout * load);
                eff.push(self.param_iv(sw.efficiency, sub)?);
            }
            let draws = {
                let mut vin = |d: &[f64]| -> Option<Vec<Iv>> {
                    let mut pinned = dims.clone();
                    for (k, src) in prep.dims.iter().enumerate() {
                        if let Src::Draw(j) = *src {
                            pinned[k] = vec![d[j]];
                        }
                    }
                    let run = self.enumerate(i, &prep, &pinned)?;
                    prep.switching
                        .iter()
                        .map(|sw| run.hull(|s| s.node(&prep, i, sw.pos) - s.node(&prep, i, sw.neg)))
                        .collect::<Option<Vec<Iv>>>()
                };
                power::fixed_point(&p, &eff, &mut vin)?
            };
            for (k, src) in prep.dims.iter().enumerate() {
                if let Src::Draw(j) = *src {
                    dims[k] = ends(draws[j]);
                }
            }
        }
        self.enumerate(i, &prep, &dims)
    }

    /// Island `i` at every vertex of `dims`, in each state of its implicit elements and with
    /// each reference of its driven pins, with the states every vertex rules out dropped.
    ///
    /// A driven pin's reference is the highest (high) or the lowest (low) of its part's power
    /// nets, and which one that is may change inside the box: the network is linear only with
    /// the reference fixed. So each reference is a state of its own, kept unless the vertices
    /// rule it out: against each other power net, the difference of their potentials is a sum
    /// of held values, linear in them, so a reference that is the highest somewhere in the box
    /// is no lower than each other one at some vertex. A reference on a net the island solves
    /// is never ruled out.
    fn enumerate(&mut self, i: usize, prep: &Prepared, dims: &[Vec<f64>]) -> Option<Run> {
        let w = &prep.netlist;
        let isl = &w.islands[i];
        let k = isl.implicit.len();
        let ref_sizes: Vec<usize> = isl
            .driven
            .iter()
            .map(|&d| w.driven[d].refs.len().max(1))
            .collect();
        let bits: f64 = dims
            .iter()
            .map(|c| (c.len().max(1) as f64).log2())
            .sum::<f64>()
            + ref_sizes.iter().map(|&n| (n as f64).log2()).sum::<f64>()
            + k as f64;
        if bits > f64::from(self.bits) || k >= 63 {
            self.note_budget(i, bits.ceil() as u64);
            return None;
        }
        let mut base = vec![f64::NAN; w.params.len()];
        for (p, d) in w.params.iter().enumerate() {
            if let Param::Const(c) = d.param {
                base[p] = c;
            }
        }
        let mut loads = vec![0.0; w.held.len()];
        let sizes: Vec<usize> = dims.iter().map(Vec::len).collect();
        let mut ref_choices: Vec<Vec<usize>> = Vec::new();
        for_each_vertex(&ref_sizes, |ix| ref_choices.push(ix.to_vec()));
        let mut kept = Vec::new();
        for combination in 0..(1u64 << k) {
            let states: Vec<bool> = (0..k).map(|j| combination >> j & 1 == 1).collect();
            for refs in &ref_choices {
                let mut samples = Vec::new();
                // For each implicit element, whether its condition failed at every vertex.
                let mut failing = vec![true; k];
                // For each driven pin and each other power net, whether the reference chosen
                // lost to it at every vertex.
                let mut losing: Vec<Vec<bool>> = isl
                    .driven
                    .iter()
                    .map(|&d| vec![true; w.driven[d].refs.len()])
                    .collect();
                for_each_vertex(&sizes, |ix| {
                    let mut values = base.clone();
                    for (d, src) in prep.dims.iter().enumerate() {
                        let x = dims[d][ix[d]];
                        match *src {
                            Src::Param(p) | Src::Pin(p) => values[p] = x,
                            Src::Load(h) => loads[h] = x,
                            Src::Draw(j) => loads[prep.switching[j].output] = x,
                        }
                    }
                    let potentials = w.potentials(&values);
                    let inputs = Inputs {
                        values: &values,
                        potentials: &potentials,
                        loads: &loads,
                    };
                    let Some(a) = point::solve_driven(
                        w,
                        IslandId::new(i),
                        &inputs,
                        &states,
                        refs,
                        &mut self.work,
                    ) else {
                        return;
                    };
                    for (j, &d) in isl.driven.iter().enumerate() {
                        let dr = &w.driven[d];
                        let state = values.get(dr.state).copied().unwrap_or(f64::NAN);
                        let high = state >= 0.5;
                        let released = dr.drive == super::netlist::Drive::OpenDrain && high;
                        let potential = |n: NodeIx| {
                            if w.nodes[n].fixed {
                                potentials[n]
                            } else {
                                f64::NAN
                            }
                        };
                        let mine = potential(dr.refs.get(refs[j]).copied().unwrap_or(dr.node));
                        for (o, &other) in dr.refs.iter().enumerate() {
                            let theirs = potential(other);
                            let wins = released
                                || mine.is_nan()
                                || theirs.is_nan()
                                || if high {
                                    mine >= theirs - point::VOLTAGE_SLACK
                                } else {
                                    mine <= theirs + point::VOLTAGE_SLACK
                                };
                            if wins {
                                losing[j][o] = false;
                            }
                        }
                    }
                    let sample = Sample {
                        values: Rc::new(values),
                        potentials: Rc::new(potentials),
                        solution: a.solution,
                    };
                    for (j, &e) in isl.implicit.iter().enumerate() {
                        if !sample.fails(prep, i, e, states[j]) {
                            failing[j] = false;
                        }
                    }
                    samples.push(sample);
                });
                if samples.is_empty()
                    || failing.iter().any(|&f| f)
                    || losing.iter().flatten().any(|&l| l)
                {
                    continue;
                }
                kept.push(samples);
            }
        }
        (!kept.is_empty()).then_some(Run { kept })
    }

    /// Notes that island `i` is past its budget, with `bits` values with ranges.
    fn note_budget(&mut self, i: usize, bits: u64) {
        if !self.noting || !self.noted.insert((false, i)) {
            return;
        }
        let n = &*self.netlist;
        let isl = &n.islands[i];
        let dc = isl
            .elements
            .iter()
            .find_map(|&e| n.elements[e].dc)
            .or_else(|| {
                n.held
                    .iter()
                    .filter(|h| h.island == Some(IslandId::new(i)))
                    .find_map(|h| match h.by {
                        super::netlist::HeldBy::Source(d)
                        | super::netlist::HeldBy::Regulator(d, _) => Some(d),
                        super::netlist::HeldBy::Outside(_) => None,
                    })
            });
        let (path, at) = match dc {
            Some(d) => {
                let idc = &self.board.dc[d.index()];
                (messages::inst_path(&self.board, idc.inst), idc.at)
            }
            None => {
                let at = self.board.insts[0].declared;
                (".".to_string(), at)
            }
        };
        let message = format!(
            "the DC network of `{path}` has {bits} values with ranges, more than {}; state \
             some of them, or the checks that read it are not evaluated",
            self.bits
        );
        self.notes.push(Diagnostic {
            severity: Severity::Note,
            at,
            message,
            related: Vec::new(),
            rule: BUDGET,
        });
    }

    /// What held pair `h` gives out of its `pos` over `sub`: its island's branch, or what
    /// the islands on its `pos` side of the tree of held pairs draw.
    fn gives(&mut self, h: HeldIx, sub: &AtomBox) -> Option<Iv> {
        let mut lin = Linear::default();
        self.gives_terms(h, 1.0, &mut lin)?;
        self.sum_of(&lin, sub)
    }

    /// [`Self::gives`] times `coef`, as terms of the islands' solutions, into `lin`.
    fn gives_terms(&self, h: HeldIx, coef: f64, lin: &mut Linear) -> Option<()> {
        let n = self.netlist.clone();
        let held = &n.held[h];
        if let Some(i) = held.island {
            let i = i.index();
            let k = n.islands[i].held.iter().position(|&x| x == h)?;
            lin.add(i, Term::Held(k), coef);
            return Some(());
        }
        let Some((pos, _)) = &held.sides else {
            return Some(());
        };
        for &node in pos {
            for &i in &self.touching[node] {
                let k = n.islands[i].fixed.iter().position(|&f| f == node)?;
                lin.add(i, Term::Draw(k), coef);
            }
        }
        Some(())
    }

    /// The range of `lin` over `sub`: the terms of one island summed at each of its
    /// solutions, so that two currents of one island that cancel cancel at every vertex, and
    /// the islands' hulls and the rest added.
    fn sum_of(&mut self, lin: &Linear, sub: &AtomBox) -> Option<Iv> {
        let n = self.netlist.clone();
        let mut sum = lin.rest;
        for (&i, terms) in &lin.terms {
            let run = self.run(i, sub)?;
            sum = sum
                + run.hull(|s| {
                    terms
                        .iter()
                        .map(|&(t, coef)| {
                            coef * match t {
                                Term::Current(k) => s.solution.currents[k],
                                Term::Driven(k) => s.solution.driven[k],
                                Term::Held(k) => s.solution.held[k],
                                Term::Draw(k) => s.solution.draws[k],
                                Term::Inject(j) => s
                                    .values
                                    .get(n.injections[j].current)
                                    .copied()
                                    .unwrap_or(f64::NAN),
                            }
                        })
                        .sum()
                })?;
        }
        Some(sum)
    }

    /// The outer bound of `q` over `sub`.
    fn outer(&mut self, q: DcQ, sub: &AtomBox) -> Option<Iv> {
        let n = self.netlist.clone();
        match q {
            DcQ::Voltage(a, b) => self.across(n.node(a), n.node(b), sub),
            DcQ::Drop(dc) => {
                let e = *n.of_dc.get(&dc)?;
                let t = n.elements[e].kind.terminals();
                self.across(t[0], t[1], sub)
            }
            DcQ::Current(dc) => {
                let e = *n.of_dc.get(&dc)?;
                let i = n.elements[e].island?.index();
                let k = n.islands[i].elements.iter().position(|&x| x == e)?;
                let run = self.run(i, sub)?;
                let own = run.hull(|s| s.solution.currents[k])?;
                match n.catches.iter().position(|c| c.diode == e) {
                    Some(c) => Some(own + self.catch_share(c, sub)?),
                    None => Some(own),
                }
            }
            DcQ::PinCurrent(pin) => self.pin_current(pin, sub),
        }
    }

    /// `v(a) - v(b)` over `sub`.
    fn across(&mut self, a: NodeIx, b: NodeIx, sub: &AtomBox) -> Option<Iv> {
        let n = self.netlist.clone();
        if n.galvanic[a] != n.galvanic[b] {
            return None;
        }
        if a == b {
            return Some(Iv::point(0.0));
        }
        let floats = |x: NodeIx| {
            n.nodes[x]
                .island
                .is_some_and(|i| n.islands[i.index()].floating)
        };
        let (ia, ib) = (n.nodes[a].island, n.nodes[b].island);
        if (floats(a) || floats(b)) && ia != ib {
            return None;
        }
        match (ia, ib) {
            (None, None) => {
                // Both are held: the sum of the held values on the tree's path between them.
                let mut coef: BTreeMap<ParamIx, f64> = BTreeMap::new();
                for (node, sign) in [(a, 1.0), (b, -1.0)] {
                    for (p, s) in tree_path(&n, node) {
                        *coef.entry(p).or_insert(0.0) += sign * s;
                    }
                }
                let mut sum = Iv::point(0.0);
                for (p, c) in coef {
                    if c != 0.0 {
                        sum = sum + Iv::point(c) * self.param_iv(p, sub)?;
                    }
                }
                Some(sum)
            }
            (Some(i), None) => self.across_to_held(i.index(), a, b, sub),
            (None, Some(i)) => Some(-self.across_to_held(i.index(), b, a, sub)?),
            (Some(i), Some(j)) if i == j => self.across_in(i.index(), a, b, sub),
            (Some(i), Some(j)) => {
                let va = self.potential(i.index(), a, sub)?;
                let vb = self.potential(j.index(), b, sub)?;
                Some(va - vb)
            }
        }
    }

    /// `v(a) - v(b)` over `sub`, `a` a node of island `i` and `b` a fixed node. A fixed node
    /// the island does not touch (a rail's ground that only a stated pin current reaches) has
    /// no potential in its solves, which set only the held values on the paths to the nodes it
    /// touches: so the voltage is the island's to a fixed node it touches of `b`'s network,
    /// plus the held values from there to `b`. What a path of held values shares with the
    /// island's cancels in neither sum, so the sum of the two ranges only widens: it is sound,
    /// and exact where the held values to `b` are ones the island does not read.
    fn across_to_held(&mut self, i: usize, a: NodeIx, b: NodeIx, sub: &AtomBox) -> Option<Iv> {
        let n = self.netlist.clone();
        let isl = &n.islands[i];
        if isl.fixed.contains(&b) {
            return self.across_in(i, a, b, sub);
        }
        let Some(&f) = isl.fixed.iter().find(|&&f| n.galvanic[f] == n.galvanic[b]) else {
            return self.across_in(i, a, b, sub);
        };
        Some(self.across_in(i, a, f, sub)? + self.across(f, b, sub)?)
    }

    fn across_in(&mut self, i: usize, a: NodeIx, b: NodeIx, sub: &AtomBox) -> Option<Iv> {
        let prep = self.prepare(i);
        let run = self.run(i, sub)?;
        run.hull(|s| s.node(&prep, i, a) - s.node(&prep, i, b))
    }

    fn potential(&mut self, i: usize, a: NodeIx, sub: &AtomBox) -> Option<Iv> {
        let prep = self.prepare(i);
        let run = self.run(i, sub)?;
        run.hull(|s| s.node(&prep, i, a))
    }

    /// A pin's current over `sub`: what gives it, island by island, summed.
    ///
    /// A bundle pin's current is the sum of its part pins' (12 4.2.5), and those are summed
    /// as terms of the islands' solutions, not as ranges: on a board of a system, what the
    /// board's regulator gives and what its connector carries to the other board are one
    /// island's currents, and they cancel at every vertex, where the sum of their two ranges
    /// would not.
    fn pin_current(&mut self, pin: PinId, sub: &AtomBox) -> Option<Iv> {
        let mut lin = Linear::default();
        self.pin_terms(pin, 1.0, sub, &mut lin)?;
        self.sum_of(&lin, sub)
    }

    /// [`Self::pin_current`] times `coef`, as terms of the islands' solutions, into `lin`.
    fn pin_terms(&mut self, pin: PinId, coef: f64, sub: &AtomBox, lin: &mut Linear) -> Option<()> {
        let n = self.netlist.clone();
        let phys = n.lines.get(&pin).copied().unwrap_or(pin);
        if let Some(terms) = n.terms.get(&phys) {
            for &(c, k) in terms {
                let coef = coef * k;
                match c {
                    Contrib::Elem(e) => {
                        let i = n.elements[e].island?.index();
                        let k = n.islands[i].elements.iter().position(|&x| x == e)?;
                        lin.add(i, Term::Current(k), coef);
                    }
                    Contrib::Driven(d) => {
                        let i = n.driven[d].island?.index();
                        let k = n.islands[i].driven.iter().position(|&x| x == d)?;
                        lin.add(i, Term::Driven(k), coef);
                    }
                    Contrib::Inject(j) => {
                        let i = n.injections[j].island?.index();
                        lin.add(i, Term::Inject(j), coef);
                    }
                    Contrib::Held(h) => self.gives_terms(h, coef, lin)?,
                    Contrib::Catch(k) => {
                        lin.rest = lin.rest + Iv::point(coef) * self.catch_share(k, sub)?;
                    }
                }
            }
            return Some(());
        }
        let port = n.ports.iter().find(|p| p.pin == pin)?;
        for (p, w, sign) in &port.pins {
            let mut weight = Iv::point(1.0);
            for &(c, lo) in &w.0 {
                weight = weight * (self.param_iv(c, sub)? - Iv::point(f64::from(lo)));
            }
            if weight.lo == weight.hi {
                self.pin_terms(*p, coef * sign * weight.lo, sub, lin)?;
            } else {
                // A weight over a range multiplies the pin's range: the two are not one
                // island's.
                lin.rest =
                    lin.rest + Iv::point(coef * sign) * (weight * self.pin_current(*p, sub)?);
            }
        }
        for &(e, sign) in &port.links {
            let i = n.elements[e].island?.index();
            let k = n.islands[i].elements.iter().position(|&x| x == e)?;
            lin.add(i, Term::Current(k), coef * sign);
        }
        Some(())
    }
}

/// A term of a current that one island's solution gives, by its index in the island.
#[derive(Debug, Clone, Copy)]
enum Term {
    /// An element's branch current.
    Current(usize),
    /// A driven pin's current.
    Driven(usize),
    /// A held pair's branch.
    Held(usize),
    /// What the island draws from a fixed node.
    Draw(usize),
    /// An injection's current.
    Inject(InjIx),
}

/// A current as terms of the islands' solutions, each with its coefficient, by island, and
/// the rest as a range.
#[derive(Debug)]
struct Linear {
    terms: BTreeMap<usize, Vec<(Term, f64)>>,
    rest: Iv,
}

impl Default for Linear {
    fn default() -> Linear {
        Linear {
            terms: BTreeMap::new(),
            rest: Iv::point(0.0),
        }
    }
}

impl Linear {
    fn add(&mut self, island: usize, term: Term, coef: f64) {
        self.terms.entry(island).or_default().push((term, coef));
    }
}

impl DcOracle for Ranges<'_> {
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> Bounds {
        let key = (q, box_key(&self.depends_on(q), sub));
        if let Some(b) = self.bounds.get(&key) {
            return *b;
        }
        if self.outer_only {
            return match self.outer(q, sub) {
                None => Bounds::UNKNOWN,
                Some(outer) => Bounds {
                    outer: outward(outer),
                    inner: None,
                },
            };
        }
        let b = match self.outer(q, sub) {
            None => Bounds::UNKNOWN,
            Some(outer) => {
                let inner = self.inner(q, sub);
                // Every inner point is a value the design takes: the outer bound holds it.
                let outer = inner.map_or(outer, |i| outer.hull(i));
                Bounds {
                    outer: outward(outer),
                    inner,
                }
            }
        };
        bounded(&mut self.bounds);
        self.bounds.insert(key, b);
        b
    }

    fn at(&mut self, q: DcQ, point: &AtomPoint) -> f64 {
        let at = self.board_at(point);
        read(&at, &self.netlist, q).unwrap_or(f64::NAN)
    }

    fn depends(&mut self, q: DcQ) -> Option<Vec<AtomId>> {
        Some(self.depends_on(q).to_vec())
    }

    fn spent(&self) -> u64 {
        self.work.work
    }
}

/// The base state's operating point over the picks' box `atoms`: every voltage the board
/// reads and every physical pin's current.
pub(crate) fn operating_point(
    cx: &mut Cx<'_>,
    ranges: &mut Ranges<'_>,
    atoms: &AtomBox,
) -> DcResult {
    let r = ranges.result(atoms);
    ranges.drain(cx);
    r
}

/// The most entries a cache of [`Ranges`] keyed by a box or a point holds: a search tries
/// many boxes, and each solve is cheap to do again, so a full cache is emptied.
pub const CACHE_BOUND: usize = 20_000;

/// Empties `cache` when it is full ([`CACHE_BOUND`]).
fn bounded<K, V>(cache: &mut HashMap<K, V>) {
    if cache.len() >= CACHE_BOUND {
        cache.clear();
    }
}

/// Adds `b`'s counts to `a`'s.
pub(crate) fn add(a: &mut Work, b: Work) {
    a.trials += b.trials;
    a.work += b.work;
    a.elaborations += b.elaborations;
    a.dc_solves += b.dc_solves;
    a.splits += b.splits;
    a.matchings += b.matchings;
}

/// Every pair of nets whose voltage the board reads: the pairs the aliases name and the DC
/// nodes of its expressions.
fn pairs(graph: &Graph) -> BTreeSet<(NetId, NetId)> {
    let mut out: BTreeSet<(NetId, NetId)> = graph.voltages.keys().copied().collect();
    for n in &graph.nodes {
        if let Node::Dc(DcQ::Voltage(a, b)) = n {
            out.insert((*a, *b));
        }
    }
    out
}

/// `q` at a point of the board.
fn read(at: &BoardPoint, netlist: &Netlist, q: DcQ) -> Option<f64> {
    match q {
        DcQ::Voltage(a, b) => at.voltage(netlist, a, b),
        DcQ::PinCurrent(p) => at.pins.get(&p).copied(),
        DcQ::Current(dc) => at.current(netlist, dc),
        DcQ::Drop(dc) => at.drop(netlist, dc),
    }
}

/// The box of one point.
fn point_box(graph: &Graph, point: &AtomPoint) -> AtomBox {
    let doms = point
        .values
        .iter()
        .enumerate()
        .map(|(i, &x)| match graph.atoms.get(i).map(|a| &a.dom) {
            Some(Dom::States(_)) => Dom::States(BTreeSet::from([x as u32])),
            _ => Dom::Range(Iv::point(x)),
        })
        .collect();
    AtomBox { doms }
}

/// The DC analysis over a box at its outer bounds only, for a late parameter's range in a run
/// (07 4.2.7).
struct Outer<'r, 'a>(&'r mut Ranges<'a>);

impl DcOracle for Outer<'_, '_> {
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> Bounds {
        match self.0.outer(q, sub) {
            Some(outer) => Bounds {
                outer: outward(outer),
                inner: None,
            },
            None => Bounds::UNKNOWN,
        }
    }

    fn at(&mut self, q: DcQ, point: &AtomPoint) -> f64 {
        self.0.at(q, point)
    }

    fn depends(&mut self, q: DcQ) -> Option<Vec<AtomId>> {
        self.0.depends(q)
    }

    fn spent(&self) -> u64 {
        self.0.spent()
    }
}

/// The DC analysis at one solved point, for a late parameter's value there (07 4.2.7): what
/// the solve gives, and nothing where it gives nothing.
struct AtPoint<'b> {
    at: &'b BoardPoint,
    netlist: &'b Netlist,
}

impl DcOracle for AtPoint<'_> {
    fn bounds(&mut self, q: DcQ, _: &AtomBox) -> Bounds {
        match read(self.at, self.netlist, q) {
            Some(x) => Bounds {
                outer: Iv::point(x),
                inner: Some(Iv::point(x)),
            },
            None => Bounds::UNKNOWN,
        }
    }

    fn at(&mut self, q: DcQ, _: &AtomPoint) -> f64 {
        read(self.at, self.netlist, q).unwrap_or(f64::NAN)
    }
}

/// The input's and the output's nodes of catch diode `k`'s regulator (07 4.2.10): the share
/// reads the voltages between them.
fn catch_nodes(n: &Netlist, k: usize) -> Vec<NodeIx> {
    let c = &n.catches[k];
    let out = &n.held[c.output];
    let mut nodes = vec![out.pos, out.neg];
    if let ElemKind::Regulator { pos, neg, .. } = n.elements[c.regulator].kind {
        nodes.extend([pos, neg]);
    }
    nodes
}

/// The held values that give catch diode `k`'s fixed nodes their potentials.
fn catch_params(n: &Netlist, k: usize) -> Vec<ParamIx> {
    catch_nodes(n, k)
        .into_iter()
        .filter(|&node| n.nodes[node].island.is_none())
        .flat_map(|node| tree_params(n, node))
        .collect()
}

/// The held values on the tree's path from `node` to its root, each with its sign.
fn tree_path(n: &Netlist, mut node: NodeIx) -> Vec<(ParamIx, f64)> {
    let mut out = Vec::new();
    let mut guard = 0;
    while let Some(Some((parent, held, sign))) = n.tree.get(node).copied() {
        out.push((n.held[held].value, sign));
        node = parent;
        guard += 1;
        if guard > n.nodes.len() {
            break;
        }
    }
    out
}

fn tree_params(n: &Netlist, node: NodeIx) -> Vec<ParamIx> {
    tree_path(n, node).into_iter().map(|(p, _)| p).collect()
}

/// The values a domain takes at its vertices: a range's ends (a count's every whole value),
/// a set's states; `None` for an open end or an empty set.
fn choices(dom: &Dom, count: bool) -> Option<Vec<f64>> {
    match dom {
        Dom::Range(iv) => {
            if !(iv.lo.is_finite() && iv.hi.is_finite()) || iv.lo > iv.hi {
                return None;
            }
            if iv.lo == iv.hi {
                return Some(vec![iv.lo]);
            }
            if count && iv.hi - iv.lo <= 64.0 {
                let lo = iv.lo.ceil() as i64;
                let hi = iv.hi.floor() as i64;
                return (lo <= hi).then(|| (lo..=hi).map(|x| x as f64).collect());
            }
            Some(vec![iv.lo, iv.hi])
        }
        Dom::States(s) => (!s.is_empty()).then(|| s.iter().map(|&x| f64::from(x)).collect()),
    }
}

fn ends(iv: Iv) -> Vec<f64> {
    if iv.lo == iv.hi {
        vec![iv.lo]
    } else {
        vec![iv.lo, iv.hi]
    }
}

/// A point of `sub`: each range's centre and each set's first state; `None` when a range is
/// open at both ends and has no centre.
fn centre(sub: &AtomBox) -> Option<AtomPoint> {
    let values = sub
        .doms
        .iter()
        .map(|d| match d {
            Dom::Range(iv) if iv.lo.is_finite() && iv.hi.is_finite() => iv.mid(),
            Dom::Range(iv) if iv.lo.is_finite() => iv.lo,
            Dom::Range(iv) if iv.hi.is_finite() => iv.hi,
            Dom::Range(_) => f64::NAN,
            Dom::States(s) => s.first().map_or(f64::NAN, |&x| f64::from(x)),
        })
        .collect();
    Some(AtomPoint { values })
}

/// Calls `f` with each combination of indices below `sizes`, the first fastest, in order.
fn for_each_vertex(sizes: &[usize], mut f: impl FnMut(&[usize])) {
    if sizes.contains(&0) {
        return;
    }
    let mut ix = vec![0usize; sizes.len()];
    loop {
        f(&ix);
        let mut d = 0;
        loop {
            if d == sizes.len() {
                return;
            }
            ix[d] += 1;
            if ix[d] < sizes[d] {
                break;
            }
            ix[d] = 0;
            d += 1;
        }
    }
}

/// The key of `sub` over `atoms`: the bits of their domains.
fn box_key(atoms: &[AtomId], sub: &AtomBox) -> Vec<u64> {
    let mut key = Vec::with_capacity(atoms.len() * 2);
    for a in atoms {
        match sub.doms.get(a.index()) {
            Some(Dom::Range(iv)) => key.extend([iv.lo.to_bits(), iv.hi.to_bits()]),
            Some(Dom::States(s)) => {
                key.push(u64::MAX - 1);
                key.extend(s.iter().map(|&x| u64::from(x)));
                key.push(u64::MAX - 2);
            }
            None => key.push(u64::MAX),
        }
    }
    key
}

/// `iv` widened by the rounding of the point solves it is the hull of. The margin of each end
/// is [`OUTWARD`] of the larger finite end, not of its own: a solve's error scales with the
/// terms it sums, so an end at or near zero (a current that cancels, a bridge's voltage) gets
/// an absolute margin. An end the solves give as exactly zero (an open element's current, two
/// equal potentials) is taken as zero.
fn outward(iv: Iv) -> Iv {
    let scale = [iv.lo, iv.hi]
        .into_iter()
        .filter(|x| x.is_finite())
        .map(f64::abs)
        .fold(0.0, f64::max);
    let margin = |x: f64| if x == 0.0 { 0.0 } else { scale * OUTWARD };
    Iv {
        lo: iv.lo - margin(iv.lo),
        hi: iv.hi + margin(iv.hi),
    }
}

/// What a dimension of an island's vertices sets.
#[derive(Debug, Clone, Copy)]
enum Src {
    /// A parameter of the island's working netlist.
    Param(ParamIx),
    /// A parameter only a switching input reads, whose draw is the dimension: any one value
    /// of it (the island's solve asks for every parameter it lists).
    Pin(ParamIx),
    /// What a linear regulator's output gives, its input's load.
    Load(HeldIx),
    /// What the `j`th switching input draws.
    Draw(usize),
}

/// A switching input, drawing a given current in the working netlist.
#[derive(Debug, Clone)]
struct Switching {
    output: HeldIx,
    /// Its output voltage and efficiency, in the base netlist.
    vout: ParamIx,
    efficiency: ParamIx,
    pos: NodeIx,
    neg: NodeIx,
}

/// An island ready for its runs: a working netlist in which each use of a resistance the
/// island reads twice is its own parameter and each switching input draws a given current,
/// and the dimensions of its vertices.
#[derive(Debug)]
struct Prepared {
    netlist: Netlist,
    /// Each working parameter's parameter of the base netlist.
    from: Vec<ParamIx>,
    dims: Vec<Src>,
    switching: Vec<Switching>,
}

impl Prepared {
    fn new(base: &Netlist, i: usize, params: &[ParamIx]) -> Prepared {
        let mut w = base.clone();
        let mut from: Vec<ParamIx> = (0..w.params.len()).collect();
        let mut dims: Vec<Src> = Vec::new();
        let mut switching = Vec::new();
        let mut skip: BTreeSet<ParamIx> = BTreeSet::new();
        let zero = w.params.len();
        w.params.push(ParamDef {
            param: Param::Const(0.0),
            slot: None,
            q: None,
        });
        from.push(zero);
        let mut used: BTreeSet<ParamIx> = BTreeSet::new();
        let elements = w.islands[i].elements.clone();
        for e in elements {
            let mut dup = |r: &mut ParamIx, w: &mut Netlist, from: &mut Vec<ParamIx>| {
                if !used.insert(*r) {
                    let def = w.params[*r].clone();
                    w.params.push(def);
                    from.push(from[*r]);
                    *r = w.params.len() - 1;
                    dims.push(Src::Param(*r));
                }
            };
            let mut kind = w.elements[e].kind.clone();
            match &mut kind {
                ElemKind::Resistor { r, .. }
                | ElemKind::Switch { r, .. }
                | ElemKind::Mos { r, .. } => dup(r, &mut w, &mut from),
                ElemKind::Regulator {
                    pos,
                    neg,
                    output,
                    draw,
                } => {
                    if let Draw::Switching { efficiency } = *draw {
                        switching.push(Switching {
                            output: *output,
                            vout: base.held[*output].value,
                            efficiency,
                            pos: *pos,
                            neg: *neg,
                        });
                        dims.push(Src::Draw(switching.len() - 1));
                        skip.insert(efficiency);
                        skip.insert(base.held[*output].value);
                        *draw = Draw::Linear { quiescent: zero };
                    } else {
                        dims.push(Src::Load(*output));
                    }
                }
                _ => {}
            }
            w.elements[e].kind = kind;
        }
        // A switching input's output voltage and efficiency set its draw, which is the
        // dimension; the solve still reads them, so they are pinned, unless the potentials
        // or a held branch of the island read them too.
        let isl = &base.islands[i];
        for &f in &isl.fixed {
            for p in tree_params(base, f) {
                skip.remove(&p);
            }
        }
        for &h in &isl.held {
            skip.remove(&base.held[h].value);
        }
        // The island's base parameters: those pinned take one value, each other is a
        // dimension.
        let mut out: Vec<Src> = params
            .iter()
            .map(|&p| {
                if skip.contains(&p) {
                    Src::Pin(p)
                } else {
                    Src::Param(p)
                }
            })
            .collect();
        out.extend(dims);
        Prepared {
            netlist: w,
            from,
            dims: out,
            switching,
        }
    }
}

/// An island solved at the vertices of a box: for each state kept, its solutions.
#[derive(Debug)]
struct Run {
    kept: Vec<Vec<Sample>>,
}

impl Run {
    /// The hull of `f` over every solution kept; `None` when no value is a number.
    fn hull(&self, f: impl Fn(&Sample) -> f64) -> Option<Iv> {
        let mut out: Option<Iv> = None;
        for s in self.kept.iter().flatten() {
            let x = f(s);
            if x.is_nan() {
                return None;
            }
            out = Some(out.map_or(Iv::point(x), |o| o.hull(Iv::point(x))));
        }
        out
    }
}

/// One solution of an island at a vertex, in one state.
#[derive(Debug)]
struct Sample {
    values: Rc<Vec<f64>>,
    potentials: Rc<Vec<f64>>,
    solution: Solution,
}

impl Sample {
    /// The potential of node `n`.
    fn node(&self, prep: &Prepared, i: usize, n: NodeIx) -> f64 {
        if prep.netlist.nodes[n].fixed {
            return self.potentials[n];
        }
        prep.netlist.islands[i]
            .nodes
            .iter()
            .position(|&x| x == n)
            .map_or(f64::NAN, |k| self.solution.voltages[k])
    }

    /// Whether implicit element `e`, `on` or not, breaks its condition here.
    fn fails(&self, prep: &Prepared, i: usize, e: ElemIx, on: bool) -> bool {
        let w = &prep.netlist;
        let isl = &w.islands[i];
        match w.elements[e].kind {
            ElemKind::Diode { a, k, vf } => {
                if on {
                    let idx = isl.elements.iter().position(|&x| x == e);
                    idx.is_some_and(|idx| self.solution.currents[idx] < -CURRENT_SLACK)
                } else {
                    let drop = self.node(prep, i, a) - self.node(prep, i, k);
                    let vf = self.values.get(vf).copied().unwrap_or(f64::NAN);
                    drop > vf + point::VOLTAGE_SLACK
                }
            }
            // A MOS switch's gate drive against its threshold, as the point solve judges it:
            // a quantity of the state's network less a parameter, monotone in each, so a
            // state it breaks at every vertex is broken everywhere in the box. A gate that
            // nothing sets agrees with both states.
            ElemKind::Mos { .. } => isl
                .implicit
                .iter()
                .position(|&x| x == e)
                .is_some_and(|j| !self.solution.agrees.get(j).copied().unwrap_or(true)),
            _ => false,
        }
    }
}

/// A board or a netlist, borrowed from the resolve or owned by a case.
enum Shared<'a, T> {
    Ref(&'a T),
    Own(Rc<T>),
}

impl<T> Clone for Shared<'_, T> {
    fn clone(&self) -> Self {
        match self {
            Shared::Ref(r) => Shared::Ref(r),
            Shared::Own(r) => Shared::Own(r.clone()),
        }
    }
}

impl<T> std::ops::Deref for Shared<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self {
            Shared::Ref(r) => r,
            Shared::Own(r) => r,
        }
    }
}
