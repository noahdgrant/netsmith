//! The netlist (07 4.2; 05 4.2.3; 12 4.2; design 3.1–3.4): the board's nets as nodes, an
//! element per `IDc` scaled by its multiplicity, a system's links as zero-ohm branches, the
//! current balance and the pin currents it defines, the held pairs, the driven pins as
//! discrete atoms, and the islands cut at the held pairs.
//!
//! - **Nodes** are the board's nets, a net and the net of the physical pin a line is put on
//!   being one node (07b 4.2). Node order is the order of their lowest `NetId`.
//! - **Parameters** are what a point solve reads: each operand that is a value, each held
//!   value, each stated pin current, each count of a tail and each driven pin's state. Each
//!   is an atom of the graph, a quantity an equation defines (the caller works it out at the
//!   point: [`Param::Derived`]), a constant, or unknown. Two operands of one quantity are one
//!   parameter.
//! - **Elements** (design 3.2): a resistor (under [`MIN_RESISTANCE`], down to a zero-ohm
//!   bead, a branch with its own resistance), a diode and a MOS switch (each with an implicit
//!   state, on or off), a load switch (on in the base state: its resistance), a system's link
//!   (a zero-ohm branch; a mate's runs through its two contacts' part pins, which carry its
//!   current), and a regulator's input, which draws what its output gives
//!   (`linear`: the output current and the quiescent current; `switching`: the output power
//!   over the efficiency and the input voltage). A regulator's or a load switch's
//!   `reverse_drop` is a diode from its output to its input. `open` is no element: its pins
//!   carry nothing.
//! - **Catch diodes** (07 4.2.10): a diode across a switching regulator's output, its cathode
//!   on the output's positive net and its anode on its negative net, is the catch path of an
//!   asynchronous buck. It carries `(1 - D) x` what the output gives, `D` the output's voltage
//!   over the input's ([`Catch`]), into its anode and out of its cathode, on top of what the
//!   network's solve gives it (a blocking diode's nothing). The share is no branch of the
//!   network: what the output gives is the inductor's whole current still.
//! - **Held pairs** (07 4.2.7): a source's rail, a regulator's output, and a pair of boundary
//!   nets whose `voltage(a, b)` is a stated value that nothing in the board holds (held from
//!   outside, open question 5). The value is the quantity a relation `x == voltage(a, b)`
//!   equates with the pair, so `.voltage` is never named.
//! - **Fixed nodes.** The held pairs make components of nodes whose potentials differ by
//!   held values. In each galvanic network, the component with the lowest `NetId` is the
//!   reference: its lowest net is at 0 V and its nodes are fixed. Another component's pairs
//!   are branches of the islands they are in.
//! - **Islands** (design 3.6) are the components of the free nodes, joined by every element
//!   (a MOS switch's gate and a load switch's enable included, so a solve sees what controls
//!   it), every driven pin and every held pair that is not fixed. An element, an injection or
//!   a driven pin with no free node is an island of its own.
//! - **Pin currents** (12 4.2): each physical pin's `.current` (a part's pin with a row, and
//!   through it the line put on it) is a sum of what the elements, held pairs, injections
//!   and driven pins give it, positive into the part. A part's pin that no element names
//!   takes its `.current` from relations when that has a value (an injection), draws nothing
//!   when it is an `input` (open question 4b) or alone on its node, drives when its kind
//!   drives (07 4.2.8), and is otherwise unknown: what its island gives is not evaluated, and
//!   the island names it. A module's port is the sum of the part pins on its net inside the
//!   module; a board's boundary pin is minus the sum of the part pins on its net (the current
//!   it gives), or the current of the system's link it is joined by. An area's copper (P9 4.8)
//!   is a port of no pins: it carries no current (12 4.2 rule 6).
//! - **Late parameters** (07 4.2.7): the analysis and the relations are one system, so a
//!   parameter whose quantity reads the analysis's results (a header's pin stated as what a
//!   regulator draws, `.p1.current &= -.reg.vin.current`) is [`Param::Late`], worked out from
//!   the solve of what it reads (`range.rs`). One the analysis reads back while it works it
//!   out, through an island's solution, what a held pair gives or another late parameter, is a
//!   cycle ([`CYCLE`]): it is unknown, and what reads it waits.
//!
//! This file belongs to P4 (wave B).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::system::System;
use netsmith_elaborate::model::{
    Board, CountId, DcId, Design, IDc, IExpr, InstId, InstKind, Mult, NetId, Operand, PinId,
    PinSource, SlotId,
};
use netsmith_semantics::Program;
use netsmith_semantics::ir::{DcElement, PinKind, RelOp, Value};

use crate::Cx;
use crate::model::{AtomId, AtomKind, AtomPoint, DcQ, Graph, IslandId, Pins, QDef, QId};

/// The rule of a value that reads the DC analysis while the analysis reads it (07 4.2.7).
pub const CYCLE: &str = "07-dc-cycle";

/// The smallest resistance that is a conductance of the matrix, 1 mohm. A resistance under
/// it, down to zero (a ferrite bead), is a branch with its own resistance (ADR 0076).
pub const MIN_RESISTANCE: f64 = 1e-3;

/// An index into [`Netlist::nodes`].
pub type NodeIx = usize;
/// An index into [`Netlist::params`].
pub type ParamIx = usize;
/// An index into [`Netlist::elements`].
pub type ElemIx = usize;
/// An index into [`Netlist::held`].
pub type HeldIx = usize;
/// An index into [`Netlist::driven`].
pub type DrivenIx = usize;
/// An index into [`Netlist::injections`].
pub type InjIx = usize;
/// An index into [`Netlist::catches`].
pub type CatchIx = usize;

/// The DC network of a board: nodes, elements, held pairs, driven pins and islands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Netlist {
    /// Each net's node, by `NetId`.
    pub node_of: Vec<NodeIx>,
    pub nodes: Vec<NodeDef>,
    pub params: Vec<ParamDef>,
    pub elements: Vec<Element>,
    pub held: Vec<Held>,
    pub driven: Vec<Driven>,
    pub injections: Vec<Injection>,
    /// The switching regulators' catch diodes (07 4.2.10).
    pub catches: Vec<Catch>,
    pub islands: Vec<Island>,
    /// Each physical pin's current, as what gives it: `(what, coefficient)`, summed. A pin
    /// with no entry has no known current.
    pub terms: BTreeMap<PinId, Vec<(Contrib, f64)>>,
    /// Each line node put on a physical pin: its current is that pin's.
    pub lines: BTreeMap<PinId, PinId>,
    /// Each port of a module and each boundary pin of a board, and how its current is found.
    pub ports: Vec<Port>,
    /// The element each `IDc` is (a regulator's: its input), for its `current:` and `drop:`.
    pub of_dc: BTreeMap<DcId, ElemIx>,
    /// How a fixed node's potential is found: from its parent in the tree of held pairs, by
    /// the pair and its sign (`v = v(parent) + sign * value`); `None` for a reference node
    /// and every free node.
    pub tree: Vec<Option<(NodeIx, HeldIx, f64)>>,
    /// The held pairs that close a loop of held pairs: each must agree with the tree.
    pub loops: Vec<HeldIx>,
    /// Each node's galvanic network: two nodes of two networks have no voltage (10 4.3.3).
    pub galvanic: Vec<usize>,
    /// Each [`Param::Late`], with the DC quantities its value reads (07 4.2.7).
    pub late: BTreeMap<ParamIx, Vec<DcQ>>,
    /// The parameters that read the DC analysis while it reads them (07 4.2.7), each with the
    /// first quantity of the analysis it reads that reads it back: made [`Param::Unknown`],
    /// and an error ([`CYCLE`]).
    pub cycles: Vec<(ParamIx, DcQ)>,
}

/// A node: one net, or a line's net and its pin's.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeDef {
    pub nets: Vec<NetId>,
    /// How many nodes it stands for (the shared tails of its nets).
    pub mult: Mult,
    /// Its potential is known before a solve: a held pair of the reference holds it.
    pub fixed: bool,
    /// The island it is a free node of.
    pub island: Option<IslandId>,
}

/// What a point solve reads.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamDef {
    pub param: Param,
    /// The operand's slot, when it is one.
    pub slot: Option<SlotId>,
    /// Its quantity, when the graph has it.
    pub q: Option<QId>,
}

/// Where a parameter's value comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    /// An atom's value at the point (a driven pin's state is 0 low, 1 high or released; a
    /// count its value).
    Atom(AtomId),
    /// A quantity an equation defines: the caller works it out at the point.
    Derived(QId),
    /// A quantity that reads the DC analysis's results (07 4.2.7): the caller works it out
    /// from them, once what it reads is solved ([`Netlist::late`] has what it reads).
    Late(QId),
    Const(f64),
    /// No value: what reads it is not evaluated.
    Unknown,
}

/// A product of tails, `n - lo` each, as parameters: the count's and its `lo`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Weight(pub Vec<(ParamIx, u32)>);

impl Weight {
    /// Its value at `values`.
    pub fn at(&self, values: &[f64]) -> f64 {
        let mut w = 1.0;
        for &(p, lo) in &self.0 {
            w *= values.get(p).copied().unwrap_or(f64::NAN) - f64::from(lo);
        }
        w
    }
}

/// A DC element of the network.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// Its `IDc`; `None` for a system's link and a reverse diode.
    pub dc: Option<DcId>,
    pub kind: ElemKind,
    /// The weight of each terminal (`kind.terminals()`, in order): the copies of the element
    /// the node sees (a tail's elements in parallel).
    pub weights: Vec<Weight>,
    pub island: Option<IslandId>,
    /// For a reverse diode, the regulator or load switch it is of.
    pub reverse_of: Option<DcId>,
}

/// What an element is. Its current is from its first terminal to its second; a regulator's
/// is its input's, into `pos` and out of `neg`.
#[derive(Debug, Clone, PartialEq)]
pub enum ElemKind {
    Resistor {
        a: NodeIx,
        b: NodeIx,
        r: ParamIx,
    },
    Diode {
        a: NodeIx,
        k: NodeIx,
        vf: ParamIx,
    },
    Mos {
        p_channel: bool,
        drain: NodeIx,
        source: NodeIx,
        gate: NodeIx,
        threshold: ParamIx,
        r: ParamIx,
    },
    /// A load switch that is on: its `on_resistance` from its input to its output.
    Switch {
        a: NodeIx,
        b: NodeIx,
        r: ParamIx,
    },
    /// A system's link: zero ohm.
    Link {
        a: NodeIx,
        b: NodeIx,
    },
    /// A regulator's input, which draws what its held output gives.
    Regulator {
        pos: NodeIx,
        neg: NodeIx,
        output: HeldIx,
        draw: Draw,
    },
}

/// What a regulator's input draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Draw {
    /// The output current, and the quiescent current.
    Linear { quiescent: ParamIx },
    /// The output power over the efficiency and the input voltage.
    Switching { efficiency: ParamIx },
}

impl ElemKind {
    /// Its terminals: the two it carries current between, then a MOS switch's gate.
    pub fn terminals(&self) -> Vec<NodeIx> {
        match *self {
            ElemKind::Resistor { a, b, .. }
            | ElemKind::Switch { a, b, .. }
            | ElemKind::Link { a, b } => vec![a, b],
            ElemKind::Diode { a, k, .. } => vec![a, k],
            ElemKind::Mos {
                drain,
                source,
                gate,
                ..
            } => vec![drain, source, gate],
            ElemKind::Regulator { pos, neg, .. } => vec![pos, neg],
        }
    }

    /// Whether a solve finds its state (a diode, a MOS switch).
    pub fn is_implicit(&self) -> bool {
        matches!(self, ElemKind::Diode { .. } | ElemKind::Mos { .. })
    }
}

/// A pair of nodes held at a value (07 4.2.7).
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub pos: NodeIx,
    pub neg: NodeIx,
    /// `v(pos) - v(neg)`.
    pub value: ParamIx,
    pub by: HeldBy,
    /// A source's `on:` (the base state holds it; a case may not, 14 4.1).
    pub on: Option<ParamIx>,
    /// Solved as a branch of this island; `None` when its nodes are fixed.
    pub island: Option<IslandId>,
    /// The nodes on its `pos` side and on its `neg` side of the tree of held pairs, when it
    /// is an edge of the tree: what it gives is what the nodes of either side draw.
    pub sides: Option<(Vec<NodeIx>, Vec<NodeIx>)>,
}

/// What holds a pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeldBy {
    Source(DcId),
    /// A regulator's output; the element is its input.
    Regulator(DcId, ElemIx),
    /// Nothing in the board (open question 5): the slot whose stated value it is.
    Outside(SlotId),
}

/// A pin that drives (07 4.2.8): low or high (`PushPull`), or low or released (`OpenDrain`).
#[derive(Debug, Clone, PartialEq)]
pub struct Driven {
    /// The physical pin.
    pub pin: PinId,
    pub node: NodeIx,
    pub drive: Drive,
    /// 0 low, 1 high or released.
    pub state: ParamIx,
    /// The nodes of its part's `power` pins: low is the lowest of them, high the highest
    /// (open question 4a).
    pub refs: Vec<NodeIx>,
    /// The weight of the pin at its node.
    pub weight: Weight,
    pub island: Option<IslandId>,
}

/// How a pin drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Drive {
    PushPull,
    OpenDrain,
}

/// A pin current that relations give: the pin draws it from its node.
#[derive(Debug, Clone, PartialEq)]
pub struct Injection {
    pub pin: PinId,
    pub node: NodeIx,
    pub current: ParamIx,
    pub weight: Weight,
    pub island: Option<IslandId>,
}

/// A switching regulator's catch diode (07 4.2.10): while the switch is off it carries the
/// inductor's current, so over a period `(1 - D) x I`, `I` what the regulator's output gives and
/// `D = Vout / Vin` its duty cycle, the output's voltage over the input's (an ideal buck's; held
/// to `0..1`). It is no branch of the network: the output still gives the inductor's whole
/// current, as the switch pin carries it while the switch is on.
#[derive(Debug, Clone, PartialEq)]
pub struct Catch {
    /// The diode's element, whose `current:` the share is added to.
    pub diode: ElemIx,
    /// The regulator's element (its input).
    pub regulator: ElemIx,
    /// The regulator's output.
    pub output: HeldIx,
}

impl Catch {
    /// The diode's share at a point: `vin` and `vout` the regulator's input and output
    /// voltages, `gives` what its output gives. Not a number where one is not known.
    pub fn share(vin: f64, vout: f64, gives: f64) -> f64 {
        if vin.is_nan() || vout.is_nan() || gives.is_nan() {
            return f64::NAN;
        }
        let off = if vin > 0.0 {
            (1.0 - vout / vin).clamp(0.0, 1.0)
        } else {
            0.0
        };
        off * gives.max(0.0)
    }
}

/// What gives a physical pin its current.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Contrib {
    /// An element's current.
    Elem(ElemIx),
    /// What a held pair gives.
    Held(HeldIx),
    Inject(InjIx),
    Driven(DrivenIx),
    /// A catch diode's share (07 4.2.10).
    Catch(CatchIx),
}

/// A port of a module or a boundary pin of a board, and how its current is found.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
    pub pin: PinId,
    /// Physical pins, each with its weight and sign.
    pub pins: Vec<(PinId, Weight, f64)>,
    /// Links, each with its sign.
    pub links: Vec<(ElemIx, f64)>,
}

/// A galvanic piece of the network that a point solve takes alone (design 3.6).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Island {
    /// Its free nodes, in order.
    pub nodes: Vec<NodeIx>,
    /// The fixed nodes it touches, in order: their potentials are its inputs.
    pub fixed: Vec<NodeIx>,
    pub elements: Vec<ElemIx>,
    /// The held pairs it solves as branches.
    pub held: Vec<HeldIx>,
    pub driven: Vec<DrivenIx>,
    pub injections: Vec<InjIx>,
    /// Its diodes and MOS switches, whose states a solve finds, in order.
    pub implicit: Vec<ElemIx>,
    /// No fixed node: its first node is its reference, and its voltages are its own.
    pub floating: bool,
    /// The parameters it reads, in order.
    pub params: Vec<ParamIx>,
    /// What it waits for: a solve of it gives nothing until these have values.
    pub waits: Vec<Wait>,
}

/// What an island waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wait {
    /// A pin whose current nothing gives.
    Pin(PinId),
    /// An operand, or a held pair's value, with no value.
    Slot(SlotId),
    /// A held pair no relation gives a value: its two pins.
    Pair(PinId, PinId),
    /// A tail's count with no atom.
    Count(CountId),
}

impl Netlist {
    /// The node of `net`.
    pub fn node(&self, net: NetId) -> NodeIx {
        self.node_of[net.index()]
    }

    /// Each parameter's value at `point`; not a number where it is not an atom or a
    /// constant (a derived one is the caller's to fill).
    pub fn values_at(&self, point: &AtomPoint) -> Vec<f64> {
        self.params
            .iter()
            .map(|p| match p.param {
                Param::Atom(a) => point.values.get(a.index()).copied().unwrap_or(f64::NAN),
                Param::Const(c) => c,
                Param::Derived(_) | Param::Late(_) | Param::Unknown => f64::NAN,
            })
            .collect()
    }

    /// The parameter of the slot `slot`: the one it is, or one of its quantity.
    pub fn param_of_slot(&self, slot: SlotId, graph: &Graph) -> Option<ParamIx> {
        let q = graph.of_slot.get(slot.index()).copied();
        self.params
            .iter()
            .position(|p| p.slot == Some(slot) || (q.is_some() && p.q == q))
    }

    /// Each fixed node's potential at `values` (not a number for a free node, and for every
    /// node of a tree whose loops disagree or whose values are not known).
    pub fn potentials(&self, values: &[f64]) -> Vec<f64> {
        let mut v = vec![f64::NAN; self.nodes.len()];
        // The tree's parents come before their children in node order only by chance, so
        // walk from each node to its root.
        fn of(n: &Netlist, values: &[f64], v: &mut Vec<f64>, node: NodeIx) -> f64 {
            if !v[node].is_nan() {
                return v[node];
            }
            let x = match n.tree[node] {
                None => 0.0,
                Some((parent, held, sign)) => {
                    let base = of(n, values, v, parent);
                    let value = values.get(n.held[held].value).copied().unwrap_or(f64::NAN);
                    base + sign * value
                }
            };
            v[node] = x;
            x
        }
        for node in 0..self.nodes.len() {
            if self.nodes[node].fixed {
                of(self, values, &mut v, node);
            }
        }
        // A loop of held pairs must agree with the tree, or its network has no potentials.
        for &h in &self.loops {
            let held = &self.held[h];
            let want = values.get(held.value).copied().unwrap_or(f64::NAN);
            let have = v[held.pos] - v[held.neg];
            let slack = 1e-9 * (1.0 + want.abs());
            let agrees = (have - want).abs() <= slack;
            if !agrees {
                let g = self.galvanic[held.pos];
                for (node, x) in v.iter_mut().enumerate() {
                    if self.galvanic[node] == g {
                        *x = f64::NAN;
                    }
                }
            }
        }
        v
    }
}

/// The netlist of `board`, with its lines on `pins`; its operands are `graph`'s quantities.
pub(crate) fn build(
    cx: &mut Cx<'_>,
    board: &Board,
    system: Option<&System>,
    graph: &Graph,
    pins: &Pins,
) -> Netlist {
    let n = of(cx.program(), board, system, graph, pins);
    for &(p, q) in &n.cycles {
        report_cycle(cx, board, graph, &n, p, q);
    }
    n
}

/// Reports a value that reads the DC analysis while the analysis reads it (07 4.2.7):
/// `` `.hdr.p1.current` reads `.src.vbus.pos.current` of the DC analysis, which reads it
/// back ``.
fn report_cycle(cx: &mut Cx<'_>, board: &Board, graph: &Graph, n: &Netlist, p: ParamIx, q: DcQ) {
    let program = cx.program();
    let Some(slot) = n.params[p].slot else {
        return;
    };
    let path = crate::messages::slot_path(program, board, slot);
    let read = match q {
        DcQ::PinCurrent(pin) => format!(
            "`{}.current`",
            crate::messages::pin_path(program, board, pin)
        ),
        DcQ::Current(d) | DcQ::Drop(d) => {
            let what = if matches!(q, DcQ::Current(_)) {
                "current"
            } else {
                "drop"
            };
            match board.dc[d.index()].operands.get(what) {
                Some(Operand::Value(s)) => {
                    format!("`{}`", crate::messages::slot_path(program, board, *s))
                }
                _ => format!(
                    "the {what} of `{}`",
                    crate::messages::inst_path(board, board.dc[d.index()].inst)
                ),
            }
        }
        DcQ::Voltage(a, b) => format!(
            "`voltage({}, {})`",
            net_path(program, board, a),
            net_path(program, board, b)
        ),
    };
    // Where the value is stated: its equation, or its first narrowing.
    let at = n.params[p]
        .q
        .and_then(|q| match &graph.quantities[q.index()].def {
            QDef::Equation(r, _) => Some(*r),
            QDef::Guarded(rs, _) => rs.first().copied(),
            _ => None,
        })
        .or_else(|| {
            board
                .class(board.slot(slot).class)
                .narrowings
                .first()
                .copied()
        })
        .map_or(board.insts[0].declared, |r| {
            board.relations[r.index()].written.at
        });
    let message = format!("`{path}` reads {read} of the DC analysis, which reads it back");
    cx.report(netsmith_semantics::Diagnostic::error(CYCLE, at, message));
}

/// A net as a message names it: by the first pin on it.
fn net_path(program: &Program, board: &Board, net: NetId) -> String {
    board.net(net).pins.first().map_or_else(String::new, |&p| {
        crate::messages::pin_path(program, board, p)
    })
}

/// The netlist of `board` (and of a system's links), with its lines on `pins`; its operands
/// are `graph`'s quantities. Where the graph has no quantity for a slot, its parameter is
/// unknown, and a solve takes its value from the caller.
pub fn of(
    program: &Program,
    board: &Board,
    system: Option<&System>,
    graph: &Graph,
    pins: &Pins,
) -> Netlist {
    let mut b = Builder::new(program, board, graph, pins);
    b.elements();
    b.catches();
    if let Some(system) = system {
        b.links(system);
    }
    b.outside();
    b.pins();
    b.ports(system);
    b.fix();
    b.islands();
    b.late();
    b.n
}

/// The driven pins of `board` with its lines on `pins` (07 4.2.8): each physical pin no
/// element names whose kind drives, with its drive, that is not alone on its node. The graph
/// makes a discrete atom of each (`AtomKind::Driven`).
pub fn driven_pins(program: &Program, board: &Board, pins: &Pins) -> Vec<(PinId, Drive)> {
    let n = of(program, board, None, &Graph::default(), pins);
    n.driven.iter().map(|d| (d.pin, d.drive)).collect()
}

/// The pin `pin` is, through its aliases: a physical pin, or a pin of no row.
pub fn physical(board: &Board, pin: PinId) -> PinId {
    let mut p = pin;
    for _ in 0..board.pins.len() {
        match board.pin(p).source {
            PinSource::Alias(q) => p = q,
            _ => return p,
        }
    }
    p
}

/// The part pins behind each mate's two contacts, by the index of its link in `system`'s
/// (06 4.7.3; 12 4.3.2): `None` for a join of two ports, and for a mate whose contact has no
/// part pin with a row behind it. A mated contact carries the current through it, which the
/// DC analysis gives: the link's current goes into the left contact's part pin and out of the
/// right's, so the pin's `.current` (a header's `.p1.current`) is the current through it, and
/// a default on it (a header's `?= 0A`, no wires) gives way (`causal::define`).
pub(crate) fn mated(board: &Board, system: Option<&System>) -> Vec<Option<(PinId, PinId)>> {
    let Some(system) = system else {
        return Vec::new();
    };
    let row = |p: PinId| {
        let phys = physical(board, p);
        matches!(board.pin(phys).source, PinSource::Row { .. }).then_some(phys)
    };
    system
        .links
        .iter()
        .map(|link| {
            if !link.mate {
                return None;
            }
            match (row(link.left), row(link.right)) {
                (Some(l), Some(r)) if l != r => Some((l, r)),
                _ => None,
            }
        })
        .collect()
}

/// The catch diodes of `board`'s switching regulators (07 4.2.10), each as `(diode,
/// regulator)`: a `dc diode` whose cathode is on the net of a `dc switching_regulator`'s
/// output's positive pin and whose anode is on the net of its negative pin, the only such diode
/// of that output. Neither is in a tail: a catch diode is one part.
pub(crate) fn catch_diodes(board: &Board) -> Vec<(DcId, DcId)> {
    let net = |dc: &IDc, name: &str| match dc.operands.get(name) {
        Some(Operand::Pin(p)) => Some(board.pin(*p).net),
        _ => None,
    };
    let mut out = Vec::new();
    for (r, reg) in board.dc.iter().enumerate() {
        if reg.element != DcElement::SwitchingRegulator || !reg.mult.factors.is_empty() {
            continue;
        }
        let Some(Operand::Rail { pos, neg }) = reg.operands.get("output") else {
            continue;
        };
        let (pos, neg) = (board.pin(*pos).net, board.pin(*neg).net);
        let across: Vec<usize> = board
            .dc
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.element == DcElement::Diode
                    && net(d, "cathode") == Some(pos)
                    && net(d, "anode") == Some(neg)
            })
            .map(|(i, _)| i)
            .collect();
        if let [d] = across[..]
            && board.dc[d].mult.factors.is_empty()
        {
            out.push((DcId::new(d), DcId::new(r)));
        }
    }
    out
}

/// The part an instance is in: itself, or its nearest part above it.
fn part_of(board: &Board, inst: InstId) -> Option<InstId> {
    let mut i = inst;
    loop {
        if board.inst(i).kind == InstKind::Part {
            return Some(i);
        }
        i = board.inst(i).parent?.0;
    }
}

/// Whether `inst` is `outer` or inside it.
fn inside(board: &Board, inst: InstId, outer: InstId) -> bool {
    let mut i = inst;
    loop {
        if i == outer {
            return true;
        }
        match board.inst(i).parent {
            Some((p, _)) => i = p,
            None => return false,
        }
    }
}

/// A pin's effective kind (12 2.2): its `.kind` once the design gives it one variant, else
/// its row's, else its member's.
pub(crate) fn kind_of(program: &Program, board: &Board, pin: PinId) -> Option<PinKind> {
    let node = board.pin(pin);
    let class = board.class(board.slot(node.kind).class);
    let stated = match &class.design {
        Design::Known(v) => kind_value(program, v),
        _ => None,
    };
    if let Some(k) = stated.or_else(|| class.narrowed.as_ref().and_then(|v| kind_value(program, v)))
    {
        return Some(k);
    }
    let member = || {
        program
            .def(board.inst(node.owner).def)
            .members
            .get(node.member.index())
            .and_then(|m| m.pin.as_ref())
            .and_then(|f| f.kind)
    };
    match node.source {
        PinSource::Row { table, row, .. } => part_of(board, node.owner)
            .and_then(|part| {
                let def = program.def(board.inst(part).def);
                def.pins.get(table)?.rows.get(row)?.facts.kind
            })
            .or_else(member),
        _ => member(),
    }
}

/// A constant `PinKind` value as a kind: one variant, or a set of one.
fn kind_value(program: &Program, v: &Value) -> Option<PinKind> {
    let pin_kind = program.builtins.pin_kind?;
    let x = match v {
        Value::Variant(e, x) if *e == pin_kind => *x,
        Value::Variants(e, set) if *e == pin_kind && set.len() == 1 => *set.first()?,
        _ => return None,
    };
    let name = &program.enum_(pin_kind).variants.get(x.index())?.name;
    // The built-in variants are the kinds' words in upper camel case.
    let word: String = name
        .chars()
        .enumerate()
        .flat_map(|(i, c)| {
            let lower = c.to_ascii_lowercase();
            if c.is_ascii_uppercase() && i > 0 {
                vec!['_', lower]
            } else {
                vec![lower]
            }
        })
        .collect();
    PinKind::from_word(&word)
}

/// A union-find over indices, the lowest index the root.
struct Union(Vec<usize>);

impl Union {
    fn new(n: usize) -> Union {
        Union((0..n).collect())
    }

    fn find(&mut self, x: usize) -> usize {
        let mut root = x;
        while self.0[root] != root {
            root = self.0[root];
        }
        let mut at = x;
        while self.0[at] != root {
            let next = self.0[at];
            self.0[at] = root;
            at = next;
        }
        root
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[ra.max(rb)] = ra.min(rb);
        }
    }
}

/// What a parameter is keyed by, so two operands of one quantity are one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Atom(AtomId),
    Q(QId),
    Slot(SlotId),
    Count(CountId),
    Driven(PinId),
    /// A held pair's value that no relation gives, by its `pos` pin.
    Pair(PinId),
    /// An unknown pin's current.
    Pin(PinId),
    Const(u64),
}

/// How a physical pin no element names gets its current.
enum Free {
    Inject(ParamIx),
    Zero,
    Drive(Drive),
    Unknown,
}

struct Builder<'a> {
    program: &'a Program,
    board: &'a Board,
    graph: &'a Graph,
    n: Netlist,
    keys: BTreeMap<Key, ParamIx>,
    /// `voltage(a, b)` of each pair of nets a relation equates with a slot: the slot and the
    /// sign (`-1` when the relation's nets are the other way round).
    voltages: BTreeMap<(NetId, NetId), (SlotId, f64)>,
    /// Pins an element names whose currents it gives (the gate and an enable give zero).
    named: BTreeSet<PinId>,
    /// The line put on each physical pin.
    line_on: BTreeMap<PinId, PinId>,
    /// What waits, by the parameter that has no value.
    param_waits: BTreeMap<ParamIx, Wait>,
    /// Unknown pins, with their nodes.
    unknown: Vec<(PinId, NodeIx)>,
}

impl<'a> Builder<'a> {
    fn new(program: &'a Program, board: &'a Board, graph: &'a Graph, pins: &'a Pins) -> Self {
        // Nodes: a line's net and its pin's net are one.
        let mut u = Union::new(board.nets.len());
        let mut lines = BTreeMap::new();
        let mut line_on = BTreeMap::new();
        for (i, node) in board.pins.iter().enumerate() {
            if let PinSource::Line(l) = node.source
                && let Some(&p) = pins.get(&l)
            {
                u.join(node.net.index(), board.pin(p).net.index());
                lines.insert(PinId::new(i), p);
                line_on.insert(p, PinId::new(i));
            }
        }
        let mut node_of = vec![0; board.nets.len()];
        let mut roots: BTreeMap<usize, NodeIx> = BTreeMap::new();
        let mut nodes: Vec<NodeDef> = Vec::new();
        for (net, slot) in node_of.iter_mut().enumerate() {
            let root = u.find(net);
            let ix = *roots.entry(root).or_insert_with(|| {
                nodes.push(NodeDef {
                    nets: Vec::new(),
                    mult: board.nets[net].mult.clone(),
                    fixed: false,
                    island: None,
                });
                nodes.len() - 1
            });
            if !nodes[ix].nets.is_empty() {
                nodes[ix].mult = nodes[ix].mult.shared(&board.nets[net].mult);
            }
            nodes[ix].nets.push(NetId::new(net));
            *slot = ix;
        }
        let mut voltages = BTreeMap::new();
        // The orientation the aliases chose first (`alias::orientations`), so a held pair's
        // value is the slot its alias names; then the rest.
        let oriented = crate::graph::alias::orientations(board);
        for first in [true, false] {
            for r in &board.relations {
                if r.op != RelOp::Equate || r.case.is_some() || r.guard.is_some() {
                    continue;
                }
                let (slot, a, b) = match (&r.left, &r.right) {
                    (IExpr::Slot(s), IExpr::Voltage(a, b))
                    | (IExpr::Voltage(a, b), IExpr::Slot(s)) => (*s, *a, *b),
                    _ => continue,
                };
                if oriented.contains(&(a, b)) != first {
                    continue;
                }
                voltages.entry((a, b)).or_insert((slot, 1.0));
                voltages.entry((b, a)).or_insert((slot, -1.0));
            }
        }
        Builder {
            program,
            board,
            graph,
            n: Netlist {
                node_of,
                nodes,
                lines,
                ..Netlist::default()
            },
            keys: BTreeMap::new(),
            voltages,
            named: BTreeSet::new(),
            line_on,
            param_waits: BTreeMap::new(),
            unknown: Vec::new(),
        }
    }

    fn intern(&mut self, key: Key, def: ParamDef, wait: Option<Wait>) -> ParamIx {
        if let Some(&p) = self.keys.get(&key) {
            return p;
        }
        let p = self.n.params.len();
        if def.param == Param::Unknown
            && let Some(w) = wait
        {
            self.param_waits.insert(p, w);
        }
        self.n.params.push(def);
        self.keys.insert(key, p);
        p
    }

    fn constant(&mut self, x: f64) -> ParamIx {
        let def = ParamDef {
            param: Param::Const(x),
            slot: None,
            q: None,
        };
        self.intern(Key::Const(x.to_bits()), def, None)
    }

    /// The parameter of a slot: its atom, its derived quantity, or unknown.
    fn slot(&mut self, slot: SlotId) -> ParamIx {
        let q = self.graph.of_slot.get(slot.index()).copied();
        let def = q.and_then(|q| self.graph.quantities.get(q.index()).map(|d| (q, &d.def)));
        let (key, param) = match def {
            Some((_, QDef::Atom(a))) => (Key::Atom(*a), Param::Atom(*a)),
            Some((q, QDef::Equation(..) | QDef::Guarded(..) | QDef::Stated(_))) => {
                let node = self.graph.quantities[q.index()].value;
                if crate::graph::dc_of(&self.graph.nodes, node).is_empty() {
                    (Key::Q(q), Param::Derived(q))
                } else {
                    (Key::Q(q), Param::Late(q))
                }
            }
            _ => (Key::Slot(slot), Param::Unknown),
        };
        let def = ParamDef {
            param,
            slot: Some(slot),
            q,
        };
        self.intern(key, def, Some(Wait::Slot(slot)))
    }

    /// Whether a slot's quantity has a value from relations (an atom, an equation, arms the
    /// solver decides or a stated range that reads members), not from the DC analysis.
    fn has_value(&self, slot: SlotId) -> bool {
        let q = self.graph.of_slot.get(slot.index()).copied();
        q.and_then(|q| self.graph.quantities.get(q.index()))
            .is_some_and(|d| {
                matches!(
                    d.def,
                    QDef::Atom(_) | QDef::Equation(..) | QDef::Guarded(..) | QDef::Stated(_)
                )
            })
    }

    /// The atom of a graph's atom kind, when the graph has one.
    fn atom(&self, kind: &AtomKind) -> Option<AtomId> {
        self.graph
            .atoms
            .iter()
            .position(|a| a.kind == *kind)
            .map(AtomId::new)
    }

    fn count(&mut self, count: CountId) -> ParamIx {
        let count = self
            .board
            .counts
            .get(count.index())
            .and_then(|c| c.same_as)
            .unwrap_or(count);
        let param = self
            .atom(&AtomKind::Count(count))
            .map_or(Param::Unknown, Param::Atom);
        let def = ParamDef {
            param,
            slot: None,
            q: None,
        };
        self.intern(Key::Count(count), def, Some(Wait::Count(count)))
    }

    /// The weight of a thing of multiplicity `mult` at the node `node`.
    fn weight(&mut self, mult: &Mult, node: NodeIx) -> Weight {
        let within = mult.within(&self.n.nodes[node].mult);
        Weight(
            within
                .factors
                .iter()
                .map(|f| (self.count(f.count), f.lo))
                .collect(),
        )
    }

    fn pin_node(&self, pin: PinId) -> NodeIx {
        self.n.node(self.board.pin(pin).net)
    }

    fn push(&mut self, dc: Option<DcId>, kind: ElemKind, mult: &Mult) -> ElemIx {
        let weights = kind
            .terminals()
            .into_iter()
            .map(|t| self.weight(mult, t))
            .collect();
        self.n.elements.push(Element {
            dc,
            kind,
            weights,
            island: None,
            reverse_of: None,
        });
        self.n.elements.len() - 1
    }

    fn term(&mut self, pin: PinId, contrib: Option<(Contrib, f64)>) {
        let p = physical(self.board, pin);
        self.named.insert(p);
        let terms = self.n.terms.entry(p).or_default();
        if let Some(c) = contrib {
            terms.push(c);
        }
    }

    /// The held pair `pos`, `neg` (pins), held by `by`.
    fn hold(&mut self, pos: PinId, neg: PinId, by: HeldBy, on: Option<ParamIx>) -> HeldIx {
        let (pn, nn) = (self.board.pin(pos).net, self.board.pin(neg).net);
        // A rail's relation is `voltage(.pos, .neg)`; one the other way round would hold the
        // pair at the negative of its slot, which a parameter cannot say, so it is unknown.
        let value = match self.voltages.get(&(pn, nn)).copied() {
            Some((slot, sign)) if sign > 0.0 => self.slot(slot),
            found => {
                let def = ParamDef {
                    param: Param::Unknown,
                    slot: found.map(|(s, _)| s),
                    q: None,
                };
                self.intern(Key::Pair(pos), def, Some(Wait::Pair(pos, neg)))
            }
        };
        self.n.held.push(Held {
            pos: self.pin_node(pos),
            neg: self.pin_node(neg),
            value,
            by,
            on,
            island: None,
            sides: None,
        });
        self.n.held.len() - 1
    }

    /// Every `IDc` of the board, in order.
    fn elements(&mut self) {
        let board = self.board;
        for (i, dc) in board.dc.iter().enumerate() {
            let id = DcId::new(i);
            let pin = |name: &str| match dc.operands.get(name) {
                Some(Operand::Pin(p)) => Some(*p),
                Some(Operand::Rail { pos, .. }) => Some(*pos),
                _ => None,
            };
            let rail = |name: &str| match dc.operands.get(name) {
                Some(Operand::Rail { pos, neg }) => Some((*pos, Some(*neg))),
                Some(Operand::Pin(p)) => Some((*p, None)),
                _ => None,
            };
            let value = |name: &str| match dc.operands.get(name) {
                Some(Operand::Value(s)) => Some(*s),
                _ => None,
            };
            let mult = &dc.mult;
            match dc.element {
                DcElement::Resistor => {
                    let (Some(a), Some(b), Some(r)) = (pin("from"), pin("to"), value("resistance"))
                    else {
                        continue;
                    };
                    let kind = ElemKind::Resistor {
                        a: self.pin_node(a),
                        b: self.pin_node(b),
                        r: self.slot(r),
                    };
                    let e = self.push(Some(id), kind, mult);
                    self.n.of_dc.insert(id, e);
                    self.term(a, Some((Contrib::Elem(e), 1.0)));
                    self.term(b, Some((Contrib::Elem(e), -1.0)));
                }
                DcElement::Diode => {
                    let (Some(a), Some(k), Some(vf)) =
                        (pin("anode"), pin("cathode"), value("forward_voltage"))
                    else {
                        continue;
                    };
                    let kind = ElemKind::Diode {
                        a: self.pin_node(a),
                        k: self.pin_node(k),
                        vf: self.slot(vf),
                    };
                    let e = self.push(Some(id), kind, mult);
                    self.n.of_dc.insert(id, e);
                    self.term(a, Some((Contrib::Elem(e), 1.0)));
                    self.term(k, Some((Contrib::Elem(e), -1.0)));
                }
                DcElement::Nmos | DcElement::Pmos => {
                    let (Some(g), Some(d), Some(s), Some(th), Some(r)) = (
                        pin("gate"),
                        pin("drain"),
                        pin("source"),
                        value("threshold"),
                        value("on_resistance"),
                    ) else {
                        continue;
                    };
                    let kind = ElemKind::Mos {
                        p_channel: dc.element == DcElement::Pmos,
                        drain: self.pin_node(d),
                        source: self.pin_node(s),
                        gate: self.pin_node(g),
                        threshold: self.slot(th),
                        r: self.slot(r),
                    };
                    let e = self.push(Some(id), kind, mult);
                    self.n.of_dc.insert(id, e);
                    self.term(d, Some((Contrib::Elem(e), 1.0)));
                    self.term(s, Some((Contrib::Elem(e), -1.0)));
                    self.term(g, None);
                }
                DcElement::LinearRegulator | DcElement::SwitchingRegulator => {
                    let (Some((ip, Some(in_))), Some((op, Some(on)))) =
                        (rail("input"), rail("output"))
                    else {
                        continue;
                    };
                    let draw = if dc.element == DcElement::LinearRegulator {
                        let quiescent = match value("quiescent") {
                            Some(s) => self.slot(s),
                            None => self.constant(0.0),
                        };
                        Draw::Linear { quiescent }
                    } else {
                        let Some(eff) = value("efficiency") else {
                            continue;
                        };
                        Draw::Switching {
                            efficiency: self.slot(eff),
                        }
                    };
                    let e = self.n.elements.len();
                    let h = self.hold(op, on, HeldBy::Regulator(id, e), None);
                    let kind = ElemKind::Regulator {
                        pos: self.pin_node(ip),
                        neg: self.pin_node(in_),
                        output: h,
                        draw,
                    };
                    let e = self.push(Some(id), kind, mult);
                    self.n.of_dc.insert(id, e);
                    self.term(ip, Some((Contrib::Elem(e), 1.0)));
                    self.term(in_, Some((Contrib::Elem(e), -1.0)));
                    self.term(op, Some((Contrib::Held(h), -1.0)));
                    self.term(on, Some((Contrib::Held(h), 1.0)));
                    if let Some(en) = pin("enable") {
                        self.term(en, None);
                    }
                    self.reverse(id, op, ip, value("reverse_drop"), mult);
                }
                DcElement::LoadSwitch => {
                    let (Some((ip, in_)), Some((op, on)), Some(r)) =
                        (rail("input"), rail("output"), value("on_resistance"))
                    else {
                        continue;
                    };
                    let kind = ElemKind::Switch {
                        a: self.pin_node(ip),
                        b: self.pin_node(op),
                        r: self.slot(r),
                    };
                    let e = self.push(Some(id), kind, mult);
                    self.n.of_dc.insert(id, e);
                    self.term(ip, Some((Contrib::Elem(e), 1.0)));
                    self.term(op, Some((Contrib::Elem(e), -1.0)));
                    for p in [in_, on].into_iter().flatten() {
                        self.term(p, None);
                    }
                    if let Some(en) = pin("enable") {
                        self.term(en, None);
                    }
                    self.reverse(id, op, ip, value("reverse_drop"), mult);
                }
                DcElement::Source => {
                    let Some((pos, Some(neg))) = rail("rail") else {
                        continue;
                    };
                    let on = value("on").map(|s| self.slot(s));
                    let h = self.hold(pos, neg, HeldBy::Source(id), on);
                    self.term(pos, Some((Contrib::Held(h), -1.0)));
                    self.term(neg, Some((Contrib::Held(h), 1.0)));
                }
                DcElement::Open => {
                    for name in ["a", "b"] {
                        if let Some(p) = pin(name) {
                            self.term(p, None);
                        }
                    }
                }
            }
        }
    }

    /// The switching regulators' catch diodes (07 4.2.10), each with its share on its pins.
    fn catches(&mut self) {
        for (diode, regulator) in catch_diodes(self.board) {
            let (Some(&d), Some(&r)) = (self.n.of_dc.get(&diode), self.n.of_dc.get(&regulator))
            else {
                continue;
            };
            let ElemKind::Regulator { output, .. } = self.n.elements[r].kind else {
                continue;
            };
            let c = self.n.catches.len();
            self.n.catches.push(Catch {
                diode: d,
                regulator: r,
                output,
            });
            let dc = &self.board.dc[diode.index()];
            for (name, sign) in [("anode", 1.0), ("cathode", -1.0)] {
                if let Some(Operand::Pin(p)) = dc.operands.get(name) {
                    self.term(*p, Some((Contrib::Catch(c), sign)));
                }
            }
        }
    }

    /// The diode a `reverse_drop` makes, from the output `out` to the input `inp`.
    fn reverse(&mut self, of: DcId, out: PinId, inp: PinId, drop: Option<SlotId>, mult: &Mult) {
        let Some(drop) = drop else {
            return;
        };
        let kind = ElemKind::Diode {
            a: self.pin_node(out),
            k: self.pin_node(inp),
            vf: self.slot(drop),
        };
        let e = self.push(None, kind, mult);
        self.n.elements[e].reverse_of = Some(of);
        self.term(out, Some((Contrib::Elem(e), 1.0)));
        self.term(inp, Some((Contrib::Elem(e), -1.0)));
    }

    /// A system's links, each a zero-ohm branch between its two pins' nets (06 4.7.2). A
    /// mate's link runs through its two contacts ([`mated`]): its current goes into the one
    /// contact's part pin and out of the other's, so each contact carries it.
    fn links(&mut self, system: &System) {
        let mated = mated(self.board, Some(system));
        for (link, contacts) in system.links.iter().zip(mated) {
            let kind = ElemKind::Link {
                a: self.pin_node(link.left),
                b: self.pin_node(link.right),
            };
            let mult = self.board.pin(link.left).mult.clone();
            let e = self.push(None, kind, &mult);
            if let Some((left, right)) = contacts {
                self.term(left, Some((Contrib::Elem(e), 1.0)));
                self.term(right, Some((Contrib::Elem(e), -1.0)));
            }
        }
    }

    /// The pairs of boundary nets a stated value holds from outside (open question 5): a
    /// `voltage(a, b)` the quantity graph holds from outside, with no element of the netlist
    /// holding the pair. Two pairs a system's links join are one.
    fn outside(&mut self) {
        let board = self.board;
        let mut linked = Union::new(self.n.nodes.len());
        for e in &self.n.elements {
            if let ElemKind::Link { a, b } = e.kind {
                linked.join(a, b);
            }
        }
        let mut held: BTreeSet<(usize, usize)> = BTreeSet::new();
        for h in &self.n.held {
            held.insert((linked.find(h.pos), linked.find(h.neg)));
            held.insert((linked.find(h.neg), linked.find(h.pos)));
        }
        let pairs: Vec<((NetId, NetId), (SlotId, f64))> = self
            .voltages
            .iter()
            .filter(|(_, (_, sign))| *sign > 0.0)
            .map(|(k, v)| (*k, *v))
            .collect();
        for ((a, b), (slot, _)) in pairs {
            if !board.net(a).boundary || !board.net(b).boundary {
                continue;
            }
            let (na, nb) = (self.n.node(a), self.n.node(b));
            let key = (linked.find(na), linked.find(nb));
            if na == nb || held.contains(&key) {
                continue;
            }
            // The graph decides which pairs are held from outside (its `HeldBy::Outside`).
            let outside = self.graph.held.iter().any(|h| {
                h.by == crate::model::quantity::HeldBy::Outside
                    && ((h.pos, h.neg) == (a, b) || (h.pos, h.neg) == (b, a))
            });
            if !outside {
                continue;
            }
            held.insert(key);
            held.insert((key.1, key.0));
            let value = self.slot(slot);
            self.n.held.push(Held {
                pos: na,
                neg: nb,
                value,
                by: HeldBy::Outside(slot),
                on: None,
                island: None,
                sides: None,
            });
        }
    }

    /// The physical pins no element names: an injection, nothing, a driven pin or unknown.
    fn pins(&mut self) {
        let board = self.board;
        let program = self.program;
        let mut free: Vec<(PinId, Free)> = Vec::new();
        for (i, node) in board.pins.iter().enumerate() {
            let p = PinId::new(i);
            if !matches!(node.source, PinSource::Row { .. }) || self.named.contains(&p) {
                continue;
            }
            let line = self.line_on.get(&p).copied();
            let current = line
                .map(|l| board.pin(l).current)
                .filter(|&s| self.has_value(s))
                .or_else(|| Some(node.current).filter(|&s| self.has_value(s)));
            let kind = line
                .and_then(|l| kind_of(program, board, l))
                .or_else(|| kind_of(program, board, p));
            let how = match (current, kind) {
                (Some(s), _) => Free::Inject(self.slot(s)),
                (None, Some(PinKind::Input | PinKind::NoConnect)) => Free::Zero,
                (None, Some(PinKind::Output | PinKind::Bidirectional | PinKind::TriState)) => {
                    Free::Drive(Drive::PushPull)
                }
                (None, Some(PinKind::OpenDrain)) => Free::Drive(Drive::OpenDrain),
                _ => Free::Unknown,
            };
            free.push((p, how));
        }
        // What else is on each node: element terminals, held pairs and the other pins.
        let mut on_node = vec![0usize; self.n.nodes.len()];
        for e in &self.n.elements {
            for t in e.kind.terminals() {
                on_node[t] += 1;
            }
        }
        for h in &self.n.held {
            on_node[h.pos] += 1;
            on_node[h.neg] += 1;
        }
        for (p, _) in &free {
            on_node[self.pin_node(*p)] += 1;
        }
        for (p, how) in free {
            let node = self.pin_node(p);
            let alone = on_node[node] <= 1;
            let mult = board.pin(p).mult.clone();
            match how {
                Free::Inject(current) => {
                    let weight = self.weight(&mult, node);
                    let i = self.n.injections.len();
                    self.n.injections.push(Injection {
                        pin: p,
                        node,
                        current,
                        weight,
                        island: None,
                    });
                    self.n.terms.insert(p, vec![(Contrib::Inject(i), 1.0)]);
                }
                Free::Zero => {
                    self.n.terms.insert(p, Vec::new());
                }
                _ if alone => {
                    // Alone on its node, it carries nothing (05 4.2.3).
                    self.n.terms.insert(p, Vec::new());
                }
                Free::Drive(drive) => {
                    let refs = self.power_nodes(p);
                    let atom = self.atom(&AtomKind::Driven(p));
                    let def = ParamDef {
                        param: atom.map_or(Param::Unknown, Param::Atom),
                        slot: None,
                        q: None,
                    };
                    let state = self.intern(Key::Driven(p), def, Some(Wait::Pin(p)));
                    let weight = self.weight(&mult, node);
                    let d = self.n.driven.len();
                    self.n.driven.push(Driven {
                        pin: p,
                        node,
                        drive,
                        state,
                        refs,
                        weight,
                        island: None,
                    });
                    self.n.terms.insert(p, vec![(Contrib::Driven(d), 1.0)]);
                }
                Free::Unknown => self.unknown.push((p, node)),
            }
        }
    }

    /// The nodes of the `power` pins of the part `pin` is a pin of, in node order.
    fn power_nodes(&self, pin: PinId) -> Vec<NodeIx> {
        let board = self.board;
        let Some(part) = part_of(board, board.pin(pin).owner) else {
            return Vec::new();
        };
        let mut out: BTreeSet<NodeIx> = BTreeSet::new();
        for (i, node) in board.pins.iter().enumerate() {
            let p = PinId::new(i);
            if matches!(node.source, PinSource::Row { .. })
                && part_of(board, node.owner) == Some(part)
                && kind_of(self.program, board, p) == Some(PinKind::Power)
            {
                out.insert(self.pin_node(p));
            }
        }
        out.into_iter().collect()
    }

    /// The physical pins on `net`, each with the pin node that is its view there (itself, or
    /// a line put on it).
    fn physical_on(&self, net: NetId) -> Vec<(PinId, PinId)> {
        let board = self.board;
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for &p in &board.net(net).pins {
            let phys = match board.pin(p).source {
                PinSource::Row { .. } => p,
                PinSource::Line(_) => match self.n.lines.get(&p) {
                    Some(&q) => q,
                    None => continue,
                },
                _ => continue,
            };
            if seen.insert(phys) {
                out.push((phys, p));
            }
        }
        out
    }

    /// Each module's port and each board's boundary pin (12 4.2; elaborate Q14).
    fn ports(&mut self, system: Option<&System>) {
        let board = self.board;
        let mut links_of: BTreeMap<PinId, (ElemIx, f64)> = BTreeMap::new();
        let mut leaving: BTreeMap<NetId, Vec<(ElemIx, f64)>> = BTreeMap::new();
        if let Some(system) = system {
            let link_elems: Vec<ElemIx> = (0..self.n.elements.len())
                .filter(|&e| matches!(self.n.elements[e].kind, ElemKind::Link { .. }))
                .collect();
            let mated = mated(board, Some(system));
            for ((link, &e), contacts) in system.links.iter().zip(&link_elems).zip(mated) {
                links_of.insert(link.left, (e, 1.0));
                links_of.insert(link.right, (e, -1.0));
                // A mate's current is its contacts' part pins', which the sums count.
                if contacts.is_some() {
                    continue;
                }
                leaving
                    .entry(board.pin(link.left).net)
                    .or_default()
                    .push((e, 1.0));
                leaving
                    .entry(board.pin(link.right).net)
                    .or_default()
                    .push((e, -1.0));
            }
        }
        for (i, node) in board.pins.iter().enumerate() {
            let p = PinId::new(i);
            // An area's copper carries no current (12 4.2 rule 6): a port of no pins and no
            // links, whose current is 0, and no boundary of its net.
            if node.source == PinSource::Area {
                self.n.ports.push(Port {
                    pin: p,
                    pins: Vec::new(),
                    links: Vec::new(),
                });
                continue;
            }
            if node.source != PinSource::Port {
                continue;
            }
            // The module or the board the port is of: the first above its interfaces.
            let mut owner = node.owner;
            while board.inst(owner).kind == InstKind::Interface {
                match board.inst(owner).parent {
                    Some((up, _)) => owner = up,
                    None => break,
                }
            }
            let kind = board.inst(owner).kind;
            let mut port = Port {
                pin: p,
                pins: Vec::new(),
                links: Vec::new(),
            };
            match kind {
                InstKind::Module => {
                    for (phys, view) in self.physical_on(node.net) {
                        if inside(board, board.pin(view).owner, owner) {
                            let w = Weight(
                                board
                                    .pin(view)
                                    .mult
                                    .within(&node.mult)
                                    .factors
                                    .iter()
                                    .map(|f| (self.count(f.count), f.lo))
                                    .collect(),
                            );
                            port.pins.push((phys, w, 1.0));
                        }
                    }
                }
                InstKind::Board => {
                    if let Some(&(e, sign)) = links_of.get(&p) {
                        port.links.push((e, sign));
                    } else {
                        for (phys, view) in self.physical_on(node.net) {
                            let w = Weight(
                                board
                                    .pin(view)
                                    .mult
                                    .within(&node.mult)
                                    .factors
                                    .iter()
                                    .map(|f| (self.count(f.count), f.lo))
                                    .collect(),
                            );
                            port.pins.push((phys, w, -1.0));
                        }
                        for &(e, sign) in leaving.get(&node.net).into_iter().flatten() {
                            port.links.push((e, -sign));
                        }
                    }
                }
                _ => continue,
            }
            self.n.ports.push(port);
        }
    }

    /// The tree of held pairs, the reference of each galvanic network and its fixed nodes.
    fn fix(&mut self) {
        let count = self.n.nodes.len();
        // Galvanic networks: every element, held pair and driven pin joins its nodes.
        let mut g = Union::new(count);
        for e in &self.n.elements {
            let t = e.kind.terminals();
            for w in t.windows(2) {
                g.join(w[0], w[1]);
            }
        }
        for h in &self.n.held {
            g.join(h.pos, h.neg);
        }
        for d in &self.n.driven {
            for &r in &d.refs {
                g.join(d.node, r);
            }
        }
        self.n.galvanic = (0..count).map(|n| g.find(n)).collect();
        // Components of held pairs, each a tree from its lowest node, the pairs in order.
        let mut adj: Vec<Vec<(NodeIx, HeldIx, f64)>> = vec![Vec::new(); count];
        for (i, h) in self.n.held.iter().enumerate() {
            adj[h.pos].push((h.neg, i, -1.0));
            adj[h.neg].push((h.pos, i, 1.0));
        }
        self.n.tree = vec![None; count];
        let mut comp: Vec<Option<usize>> = vec![None; count];
        let mut in_tree = vec![false; self.n.held.len()];
        let mut comps: Vec<Vec<NodeIx>> = Vec::new();
        for start in 0..count {
            if comp[start].is_some() || adj[start].is_empty() {
                continue;
            }
            let c = comps.len();
            comp[start] = Some(c);
            let mut members = vec![start];
            let mut queue = std::collections::VecDeque::from([start]);
            while let Some(n) = queue.pop_front() {
                for &(m, h, sign) in &adj[n] {
                    if comp[m].is_none() {
                        comp[m] = Some(c);
                        // `v(m) = v(n) + sign * value`: from `neg` to `pos` adds the value.
                        self.n.tree[m] = Some((n, h, sign));
                        in_tree[h] = true;
                        members.push(m);
                        queue.push_back(m);
                    }
                }
            }
            members.sort_unstable();
            comps.push(members);
        }
        self.n.loops = (0..self.n.held.len()).filter(|&h| !in_tree[h]).collect();
        // The reference of each galvanic network: its component with the lowest node.
        let mut reference: BTreeMap<usize, usize> = BTreeMap::new();
        for (c, members) in comps.iter().enumerate() {
            reference.entry(self.n.galvanic[members[0]]).or_insert(c);
        }
        let fixed: BTreeSet<usize> = reference.values().copied().collect();
        for (c, members) in comps.iter().enumerate() {
            if fixed.contains(&c) {
                for &m in members {
                    self.n.nodes[m].fixed = true;
                }
            } else {
                for &m in members {
                    self.n.tree[m] = None;
                }
            }
        }
        self.n
            .loops
            .retain(|&h| self.n.nodes[self.n.held[h].pos].fixed);
        // Each fixed tree edge splits its component in two: the nodes on its `pos` side.
        for h in 0..self.n.held.len() {
            let held = &self.n.held[h];
            if !self.n.nodes[held.pos].fixed || !in_tree[h] {
                continue;
            }
            let child = if self.n.tree[held.pos].is_some_and(|(_, e, _)| e == h) {
                held.pos
            } else {
                held.neg
            };
            let Some(c) = comp[child] else { continue };
            let below: Vec<NodeIx> = comps[c]
                .iter()
                .copied()
                .filter(|&m| self.descends(m, child))
                .collect();
            let rest: Vec<NodeIx> = comps[c]
                .iter()
                .copied()
                .filter(|m| !below.contains(m))
                .collect();
            self.n.held[h].sides = Some(if child == held.pos {
                (below, rest)
            } else {
                (rest, below)
            });
        }
    }

    /// Whether `node` is `top` or below it in the tree of held pairs.
    fn descends(&self, node: NodeIx, top: NodeIx) -> bool {
        let mut n = node;
        for _ in 0..=self.n.nodes.len() {
            if n == top {
                return true;
            }
            match self.n.tree[n] {
                Some((parent, _, _)) => n = parent,
                None => return false,
            }
        }
        false
    }

    /// The islands: the components of the free nodes, and each thing with no free node alone.
    fn islands(&mut self) {
        let count = self.n.nodes.len();
        let fixed: Vec<bool> = self.n.nodes.iter().map(|n| n.fixed).collect();
        let mut u = Union::new(count);
        let join_free = |u: &mut Union, nodes: &[NodeIx]| {
            let free: Vec<NodeIx> = nodes.iter().copied().filter(|&n| !fixed[n]).collect();
            for w in free.windows(2) {
                u.join(w[0], w[1]);
            }
        };
        for e in &self.n.elements {
            join_free(&mut u, &e.kind.terminals());
        }
        for h in &self.n.held {
            join_free(&mut u, &[h.pos, h.neg]);
        }
        for d in &self.n.driven {
            let mut nodes = vec![d.node];
            nodes.extend(&d.refs);
            join_free(&mut u, &nodes);
        }
        // Unknown pins are injections with no value: their islands wait.
        for (pin, node) in std::mem::take(&mut self.unknown) {
            let def = ParamDef {
                param: Param::Unknown,
                slot: None,
                q: None,
            };
            let current = self.intern(Key::Pin(pin), def, Some(Wait::Pin(pin)));
            let i = self.n.injections.len();
            self.n.injections.push(Injection {
                pin,
                node,
                current,
                weight: Weight::default(),
                island: None,
            });
            self.n.terms.insert(pin, vec![(Contrib::Inject(i), 1.0)]);
        }
        // The components of the free nodes, in node order.
        let mut island_of_root: BTreeMap<usize, IslandId> = BTreeMap::new();
        let mut islands: Vec<Island> = Vec::new();
        for n in 0..count {
            if fixed[n] {
                continue;
            }
            let root = u.find(n);
            let id = *island_of_root.entry(root).or_insert_with(|| {
                islands.push(Island::default());
                IslandId::new(islands.len() - 1)
            });
            islands[id.index()].nodes.push(n);
            self.n.nodes[n].island = Some(id);
        }
        let first_free =
            |nodes: &[NodeIx], n: &Netlist| nodes.iter().find_map(|&x| n.nodes[x].island);
        let alone = |islands: &mut Vec<Island>| {
            islands.push(Island::default());
            IslandId::new(islands.len() - 1)
        };
        for e in 0..self.n.elements.len() {
            let t = self.n.elements[e].kind.terminals();
            let id = first_free(&t, &self.n).unwrap_or_else(|| alone(&mut islands));
            self.n.elements[e].island = Some(id);
            islands[id.index()].elements.push(e);
        }
        for h in 0..self.n.held.len() {
            let held = &self.n.held[h];
            if fixed[held.pos] {
                continue;
            }
            let id =
                first_free(&[held.pos, held.neg], &self.n).unwrap_or_else(|| alone(&mut islands));
            self.n.held[h].island = Some(id);
            islands[id.index()].held.push(h);
        }
        for d in 0..self.n.driven.len() {
            let mut nodes = vec![self.n.driven[d].node];
            nodes.extend(&self.n.driven[d].refs);
            let id = first_free(&nodes, &self.n).unwrap_or_else(|| alone(&mut islands));
            self.n.driven[d].island = Some(id);
            islands[id.index()].driven.push(d);
        }
        for i in 0..self.n.injections.len() {
            let node = self.n.injections[i].node;
            let id = first_free(&[node], &self.n).unwrap_or_else(|| alone(&mut islands));
            self.n.injections[i].island = Some(id);
            islands[id.index()].injections.push(i);
        }
        // What each island touches and reads.
        for island in &mut islands {
            let mut touched: BTreeSet<NodeIx> = BTreeSet::new();
            let mut params: BTreeSet<ParamIx> = BTreeSet::new();
            for &e in &island.elements {
                let el = &self.n.elements[e];
                touched.extend(el.kind.terminals());
                for w in &el.weights {
                    params.extend(w.0.iter().map(|&(p, _)| p));
                }
                match el.kind {
                    ElemKind::Resistor { r, .. } | ElemKind::Switch { r, .. } => {
                        params.insert(r);
                    }
                    ElemKind::Diode { vf, .. } => {
                        params.insert(vf);
                    }
                    ElemKind::Mos { threshold, r, .. } => {
                        params.extend([threshold, r]);
                    }
                    ElemKind::Link { .. } => {}
                    ElemKind::Regulator { output, draw, .. } => {
                        params.insert(self.n.held[output].value);
                        params.insert(match draw {
                            Draw::Linear { quiescent } => quiescent,
                            Draw::Switching { efficiency } => efficiency,
                        });
                    }
                }
                if el.kind.is_implicit() {
                    island.implicit.push(e);
                }
            }
            for &h in &island.held {
                touched.extend([self.n.held[h].pos, self.n.held[h].neg]);
                params.insert(self.n.held[h].value);
            }
            for &d in &island.driven {
                let dr = &self.n.driven[d];
                touched.insert(dr.node);
                touched.extend(&dr.refs);
                params.insert(dr.state);
                params.extend(dr.weight.0.iter().map(|&(p, _)| p));
            }
            for &i in &island.injections {
                let inj = &self.n.injections[i];
                touched.insert(inj.node);
                params.insert(inj.current);
                params.extend(inj.weight.0.iter().map(|&(p, _)| p));
            }
            island.fixed = touched.into_iter().filter(|&n| fixed[n]).collect();
            // The held values of the fixed nodes it touches are its inputs too.
            let mut fixed_params = BTreeSet::new();
            for &n in &island.fixed {
                let mut at = n;
                while let Some((parent, h, _)) = self.n.tree[at] {
                    fixed_params.insert(self.n.held[h].value);
                    at = parent;
                }
            }
            params.extend(fixed_params);
            island.floating = island.fixed.is_empty();
            island.waits = params
                .iter()
                .filter_map(|p| self.param_waits.get(p).copied())
                .collect::<BTreeSet<Wait>>()
                .into_iter()
                .collect();
            island.params = params.into_iter().collect();
        }
        self.n.islands = islands;
    }
}

/// A thing of the DC analysis whose value another's reads (07 4.2.7): an island's solution,
/// what a held pair gives, or a [`Param::Late`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Read {
    Island(usize),
    Held(HeldIx),
    Param(ParamIx),
}

impl Netlist {
    /// What a DC quantity's value reads of the analysis: the islands whose solutions give
    /// it, the held pairs whose currents it sums, and the late parameters of the fixed
    /// potentials it reads.
    fn reads_of(&self, q: DcQ) -> Vec<Read> {
        let mut out = Vec::new();
        let node_reads = |node: NodeIx, out: &mut Vec<Read>| match self.nodes[node].island {
            Some(i) => out.push(Read::Island(i.index())),
            None => {
                let mut at = node;
                while let Some((parent, h, _)) = self.tree[at] {
                    out.push(Read::Param(self.held[h].value));
                    at = parent;
                }
            }
        };
        let catch = |k: CatchIx, out: &mut Vec<Read>| {
            let c = &self.catches[k];
            out.push(Read::Held(c.output));
            let out_pair = &self.held[c.output];
            let mut nodes = vec![out_pair.pos, out_pair.neg];
            if let ElemKind::Regulator { pos, neg, .. } = self.elements[c.regulator].kind {
                nodes.extend([pos, neg]);
            }
            for node in nodes {
                node_reads(node, out);
            }
        };
        match q {
            DcQ::Voltage(a, b) => {
                node_reads(self.node(a), &mut out);
                node_reads(self.node(b), &mut out);
            }
            DcQ::Current(dc) | DcQ::Drop(dc) => {
                if let Some(&e) = self.of_dc.get(&dc) {
                    out.extend(self.elements[e].island.map(|i| Read::Island(i.index())));
                    for t in self.elements[e].kind.terminals() {
                        node_reads(t, &mut out);
                    }
                    if let Some(k) = self.catches.iter().position(|c| c.diode == e) {
                        catch(k, &mut out);
                    }
                }
            }
            DcQ::PinCurrent(pin) => {
                let phys = self.lines.get(&pin).copied().unwrap_or(pin);
                if let Some(terms) = self.terms.get(&phys) {
                    for &(c, _) in terms {
                        let island = match c {
                            Contrib::Elem(e) => self.elements[e].island,
                            Contrib::Inject(j) => self.injections[j].island,
                            Contrib::Driven(d) => self.driven[d].island,
                            Contrib::Held(h) => {
                                out.push(Read::Held(h));
                                None
                            }
                            Contrib::Catch(k) => {
                                catch(k, &mut out);
                                None
                            }
                        };
                        out.extend(island.map(|i| Read::Island(i.index())));
                    }
                } else if let Some(port) = self.ports.iter().find(|p| p.pin == pin) {
                    for (p, _, _) in &port.pins {
                        out.extend(self.reads_of(DcQ::PinCurrent(*p)));
                    }
                    for &(e, _) in &port.links {
                        out.extend(self.elements[e].island.map(|i| Read::Island(i.index())));
                    }
                }
            }
        }
        out
    }

    /// What `r`'s value reads: an island its parameters and its regulators' loads, a held
    /// pair the islands on its side, a late parameter the DC quantities it reads.
    fn reads(&self, r: Read, touching: &[Vec<usize>]) -> Vec<Read> {
        match r {
            Read::Island(i) => {
                let isl = &self.islands[i];
                let mut out: Vec<Read> = isl.params.iter().map(|&p| Read::Param(p)).collect();
                for &e in &isl.elements {
                    if let ElemKind::Regulator { output, .. } = self.elements[e].kind {
                        out.push(Read::Held(output));
                    }
                }
                out
            }
            Read::Held(h) => {
                let held = &self.held[h];
                let mut out = vec![Read::Param(held.value)];
                if let Some(i) = held.island {
                    out.push(Read::Island(i.index()));
                } else if let Some((pos, _)) = &held.sides {
                    // What the `pos` side draws, as a solve takes it (`point::board`).
                    for &n in pos {
                        out.extend(touching[n].iter().map(|&i| Read::Island(i)));
                    }
                }
                out
            }
            Read::Param(p) => self
                .late
                .get(&p)
                .into_iter()
                .flatten()
                .flat_map(|&q| self.reads_of(q))
                .collect(),
        }
    }

    /// The first DC quantity late parameter `p` reads that reads `p` back, if one does. An
    /// island that waits (a pin whose current nothing gives) has no value to read, so no
    /// cycle runs through it: what reads it is not evaluated, as before (`Island::waits`).
    fn cycle_of(&self, p: ParamIx, touching: &[Vec<usize>]) -> Option<DcQ> {
        for &q in self.late.get(&p)? {
            let mut seen = BTreeSet::new();
            let mut todo = self.reads_of(q);
            while let Some(r) = todo.pop() {
                if r == Read::Param(p) {
                    return Some(q);
                }
                if let Read::Island(i) = r
                    && !self.islands[i].waits.is_empty()
                {
                    continue;
                }
                if seen.insert(r) {
                    todo.extend(self.reads(r, touching));
                }
            }
        }
        None
    }
}

impl Builder<'_> {
    /// The parameters that read the DC analysis (07 4.2.7), with what they read; one the
    /// analysis reads back is a cycle, made unknown, and what reads it waits for its slot.
    fn late(&mut self) {
        for (p, def) in self.n.params.iter().enumerate() {
            if let Param::Late(q) = def.param {
                let node = self.graph.quantities[q.index()].value;
                self.n
                    .late
                    .insert(p, crate::graph::dc_of(&self.graph.nodes, node));
            }
        }
        if self.n.late.is_empty() {
            return;
        }
        let mut touching = vec![Vec::new(); self.n.nodes.len()];
        for (i, isl) in self.n.islands.iter().enumerate() {
            for &n in &isl.fixed {
                touching[n].push(i);
            }
        }
        let late: Vec<ParamIx> = self.n.late.keys().copied().collect();
        let cycles: Vec<(ParamIx, DcQ)> = late
            .into_iter()
            .filter_map(|p| self.n.cycle_of(p, &touching).map(|q| (p, q)))
            .collect();
        for &(p, _) in &cycles {
            self.n.late.remove(&p);
            let def = &mut self.n.params[p];
            def.param = Param::Unknown;
            if let Some(slot) = def.slot {
                for isl in &mut self.n.islands {
                    if isl.params.contains(&p) && !isl.waits.contains(&Wait::Slot(slot)) {
                        isl.waits.push(Wait::Slot(slot));
                        isl.waits.sort();
                    }
                }
            }
        }
        self.n.cycles = cycles;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weight_multiplies_its_tails() {
        let w = Weight(vec![(0, 1), (1, 2)]);
        assert_eq!(w.at(&[4.0, 5.0]), 9.0);
        assert_eq!(Weight::default().at(&[]), 1.0);
    }
}
