//! Time (14 4.2; design 3.9): `up_at` and `time_at` over the power tree, from each source's
//! `rise`, each regulator's input, enable, `enable_delay` and `soft_start`; or not given, with
//! the reason a check that reads it is not evaluated for.
//!
//! - **A ramp.** Each net the power tree brings up starts to rise at a time and rises
//!   linearly over a duration to the voltage its supply holds it at (design 3.9). Each is a
//!   node over the atoms, so a time is a function of the stated ranges like any value (ADR
//!   0150): its bounds are exact by monotonicity and splitting, and two reads of one range are
//!   judged together.
//! - **`time_at(.p, v)`** is `start + rise * v / full` while `v` is at most `full`, and not
//!   given past it (the net never reaches it). **`up_at(.p)`** is `time_at(.p, min(full))`:
//!   when the net first reaches the low end of its voltage (14 2).
//! - **A source's pair** starts at power-on, time zero (14 4.2.1), and rises over its `rise:`
//!   (none: at once). A pair held from outside the board (open question 5) is up at zero too.
//! - **A regulator's or a load switch's output** starts at the later of its input's `up_at`
//!   and its enable's `time_at(enable, enable_threshold)` (its `up_at` with no threshold), plus
//!   its `enable_delay` (none: zero), and rises over its `soft_start` (none: not given, 14
//!   4.2.3) to its held value (a load switch: to its input's). An enable that nothing joins, or
//!   no `enable:` operand, follows the input (14 4.2.4); one an output pin drives is the
//!   firmware's time, not given.
//! - **A system's link** carries its other side's time.
//! - **Not given:** a pin pulled up through a resistor waits for `open`'s capacitance (open
//!   question 9), one pulled up from two nets is not given (14 4.2.3), and so is every net no
//!   DC statement brings up, the low side of a supply, and a ramp to a voltage that is not stated.
//!
//! [`build`] runs once the netlist is built, before the search: it fills `Graph::times` and
//! rewrites every `up_at` and `time_at` node the graph has into its formula, so the evaluator,
//! the search and the judge read time as they read any value. A node lowered later (the
//! judge's) goes through [`lower`]. A time not given stays its `Node::UpAt` or `Node::TimeAt`,
//! which the evaluator takes as not given (`Val::Absent`).
//!
//! Nothing here is timed: the work is the evaluator's, counted in `Work::work`.
//!
//! This file belongs to P7 (wave D).

use std::collections::BTreeMap;

use netsmith_elaborate::model::{Board, DcId, NetId, Operand, PinId, PinSource, SlotId};
use netsmith_semantics::Program;
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::ir::{AggKind, BinOp, DcElement, MathFn, PinKind, Value};

use crate::Cx;
use crate::Work;
use crate::dc::netlist::{ElemKind, HeldBy, Netlist, NodeIx, kind_of};
use crate::eval::exact::{self, BUDGET};
use crate::eval::expr;
use crate::graph::nodes::atoms_of;
use crate::messages;
use crate::model::{AtomBox, Graph, NoDc, Node, NodeId, QDef, TimeAnswer, TimeNode, Val};

/// What is known of a node's time while the power tree is walked.
#[derive(Debug, Clone)]
enum Up {
    Ramp {
        start: NodeId,
        rise: Option<NodeId>,
        full: Option<NodeId>,
    },
    NotGiven(String),
    /// No element, held pair or driven pin touches it: an enable here follows its input.
    Nothing,
    /// A pin drives it (07 4.2.8): its time is the firmware's.
    Driven(PinId),
}

/// Fills `graph.times` for every net of `board` from `netlist`, and rewrites the graph's
/// `up_at` and `time_at` nodes that are given into their formulas.
pub(crate) fn build(program: &Program, board: &Board, graph: &mut Graph, netlist: &Netlist) {
    let original = graph.nodes.len();
    let count = netlist.nodes.len();
    let mut walk = Walk {
        program,
        board,
        netlist,
        graph,
        memo: vec![None; count],
        visiting: vec![false; count],
        up_of: vec![None; count],
    };
    let mut times = BTreeMap::new();
    for net in 0..board.nets.len() {
        let id = NetId::new(net);
        let Some(&n) = netlist.node_of.get(net) else {
            continue;
        };
        let time = match walk.node_up(n) {
            Up::Ramp { start, rise, full } => {
                let up = match walk.up_of[n] {
                    Some(up) => up,
                    None => {
                        let up = up_formula(walk.graph, start, rise, full);
                        walk.up_of[n] = Some(up);
                        up
                    }
                };
                TimeNode::Ramp {
                    start,
                    rise,
                    full,
                    up,
                }
            }
            Up::NotGiven(why) => TimeNode::NotGiven(why),
            Up::Nothing => TimeNode::NotGiven(walk.nothing(id)),
            Up::Driven(pin) => TimeNode::NotGiven(walk.driven(id, pin)),
        };
        times.insert(id, time);
    }
    graph.times = times;
    for i in 0..original {
        let formula = match graph.nodes[i] {
            Node::UpAt(net) => match graph.times.get(&net) {
                Some(TimeNode::Ramp { up, .. }) => Some(*up),
                _ => None,
            },
            Node::TimeAt(net, v) => match graph.times.get(&net) {
                Some(TimeNode::Ramp { .. }) => Some(lower(graph, net, Some(v))),
                _ => None,
            },
            _ => None,
        };
        if let Some(f) = formula {
            graph.nodes[i] = graph.nodes[f.index()].clone();
        }
    }
    // A quantity that reads a time now reads its atoms.
    let nodes = &graph.nodes;
    for q in &mut graph.quantities {
        q.atoms = atoms_of(nodes, q.value);
    }
}

/// The node of `up_at(net)` (`v` none) or `time_at(net, v)`, added to `graph`: its formula
/// when the time is given, else the bare question, which is not given.
pub(crate) fn lower(graph: &mut Graph, net: NetId, v: Option<NodeId>) -> NodeId {
    match (graph.times.get(&net).cloned(), v) {
        (Some(TimeNode::Ramp { up, .. }), None) => up,
        (
            Some(TimeNode::Ramp {
                start, rise, full, ..
            }),
            Some(v),
        ) => at_formula(graph, start, rise, full, v),
        (_, None) => push(graph, Node::UpAt(net)),
        (_, Some(v)) => push(graph, Node::TimeAt(net, v)),
    }
}

/// Why the time of `net` is not given; `None` when it is given (or the graph has no times).
pub(crate) fn not_given(graph: &Graph, net: NetId) -> Option<&str> {
    match graph.times.get(&net) {
        Some(TimeNode::NotGiven(why)) => Some(why),
        _ => None,
    }
}

/// When each net is up over the picks' box `atoms` (`Resolved::times`).
pub(crate) fn times(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    atoms: &AtomBox,
) -> BTreeMap<NetId, TimeAnswer> {
    let program = cx.program();
    answers(program, board, graph, atoms, &mut cx.work)
}

/// [`times`] with the work counted in `work`: for this crate's tests.
pub fn answers(
    program: &Program,
    board: &Board,
    graph: &Graph,
    atoms: &AtomBox,
    work: &mut Work,
) -> BTreeMap<NetId, TimeAnswer> {
    // An atom the box leaves out (an order the search left with no row) has its domain.
    let full = AtomBox {
        doms: graph
            .atoms
            .iter()
            .enumerate()
            .map(|(i, a)| atoms.doms.get(i).cloned().unwrap_or_else(|| a.dom.clone()))
            .collect(),
    };
    let atoms = &full;
    graph
        .times
        .iter()
        .map(|(&net, t)| {
            let answer = match t {
                TimeNode::NotGiven(why) => TimeAnswer::NotGiven(why.clone()),
                TimeNode::Ramp { up, .. } => match expr::eval(graph, *up, atoms, &mut NoDc, work) {
                    Val::Num(_) | Val::Partial(_) => TimeAnswer::Given(exact::exact_bounds(
                        graph, *up, atoms, &mut NoDc, work, BUDGET,
                    )),
                    Val::NotEvaluated(slots) if !slots.is_empty() => {
                        TimeAnswer::NotGiven(waits(program, board, &slots))
                    }
                    _ => TimeAnswer::NotGiven(format!(
                        "a value the time of {} reads is not given",
                        net_name(program, board, net)
                    )),
                },
            };
            (net, answer)
        })
        .collect()
}

/// `` `.a` has no value``, `` `.a` and `.b` have no value``.
fn waits(program: &Program, board: &Board, slots: &[SlotId]) -> String {
    let paths: Vec<String> = slots
        .iter()
        .map(|&s| format!("`{}`", messages::slot_path(program, board, s)))
        .collect();
    match paths.split_last() {
        Some((last, [])) => format!("{last} has no value"),
        Some((last, rest)) => format!("{} and {last} have no value", rest.join(", ")),
        None => String::new(),
    }
}

/// A net as a message names it: by its first pin's path, `` `.reg.vout.pos` ``.
fn net_name(program: &Program, board: &Board, net: NetId) -> String {
    match board.net(net).pins.first() {
        Some(&pin) => format!("`{}`", messages::pin_path(program, board, pin)),
        None => format!("`{}`", board.net(net).name.text()),
    }
}

fn push(graph: &mut Graph, node: Node) -> NodeId {
    let id = NodeId::new(graph.nodes.len());
    graph.nodes.push(node);
    id
}

fn zero(graph: &mut Graph) -> NodeId {
    push(graph, Node::Const(Value::Range(ConstRange::single(0.0))))
}

/// `start + rise * min(full) / full`: when the ramp first reaches the low end of `full`.
fn up_formula(
    graph: &mut Graph,
    start: NodeId,
    rise: Option<NodeId>,
    full: Option<NodeId>,
) -> NodeId {
    match (rise, full) {
        (Some(rise), Some(full)) => {
            let low = push(graph, Node::Math(MathFn::Min, vec![full]));
            let share = push(graph, Node::Bin(BinOp::Div, low, full));
            let part = push(graph, Node::Bin(BinOp::Mul, rise, share));
            push(graph, Node::Bin(BinOp::Add, start, part))
        }
        _ => start,
    }
}

/// `start + rise * v / full` while `v <= full`, and not given past it.
fn at_formula(
    graph: &mut Graph,
    start: NodeId,
    rise: Option<NodeId>,
    full: Option<NodeId>,
    v: NodeId,
) -> NodeId {
    let body = match (rise, full) {
        (Some(rise), Some(full)) => {
            let share = push(graph, Node::Bin(BinOp::Div, v, full));
            let part = push(graph, Node::Bin(BinOp::Mul, rise, share));
            push(graph, Node::Bin(BinOp::Add, start, part))
        }
        _ => start,
    };
    match full {
        Some(full) => {
            let reaches = push(graph, Node::Bin(BinOp::Le, v, full));
            let never = push(graph, Node::Absent);
            push(graph, Node::If(reaches, body, never))
        }
        None => body,
    }
}

/// The walk over the power tree, one netlist node at a time.
struct Walk<'a> {
    program: &'a Program,
    board: &'a Board,
    netlist: &'a Netlist,
    graph: &'a mut Graph,
    memo: Vec<Option<Up>>,
    visiting: Vec<bool>,
    /// The `up_at` node of each node with a ramp, made once.
    up_of: Vec<Option<NodeId>>,
}

impl Walk<'_> {
    fn node_up(&mut self, n: NodeIx) -> Up {
        if let Some(u) = &self.memo[n] {
            return u.clone();
        }
        if self.visiting[n] {
            return Up::NotGiven(format!("{} comes up only after itself", self.node_name(n)));
        }
        self.visiting[n] = true;
        let u = self.compute(n);
        self.visiting[n] = false;
        self.memo[n] = Some(u.clone());
        u
    }

    fn node_name(&self, n: NodeIx) -> String {
        match self.netlist.nodes[n].nets.first() {
            Some(&net) => net_name(self.program, self.board, net),
            None => "a net".to_string(),
        }
    }

    fn nothing(&self, net: NetId) -> String {
        format!(
            "no DC statement brings {} up",
            net_name(self.program, self.board, net)
        )
    }

    fn driven(&self, net: NetId, pin: PinId) -> String {
        format!(
            "{} is driven by `{}`: its time is the firmware's",
            net_name(self.program, self.board, net),
            messages::pin_path(self.program, self.board, pin)
        )
    }

    fn pin_node(&self, pin: PinId) -> Option<NodeIx> {
        let net = self.board.pin(pin).net;
        self.netlist.node_of.get(net.index()).copied()
    }

    /// The value of a DC element's operand `name`, when it is given.
    fn operand_value(&self, dc: DcId, name: &str) -> Option<NodeId> {
        match self.board.dc[dc.index()].operands.get(name) {
            Some(Operand::Value(slot)) => {
                let q = &self.graph.quantities[self.graph.of_slot[slot.index()].index()];
                (q.def != QDef::Absent).then_some(q.value)
            }
            _ => None,
        }
    }

    /// A ramp, or not given when it rises over a time to a voltage that is not stated.
    fn ramp(&self, n: NodeIx, start: NodeId, rise: Option<NodeId>, full: Option<NodeId>) -> Up {
        if rise.is_some() && full.is_none() {
            return Up::NotGiven(format!(
                "the voltage of {} is not stated, so when it rises past a voltage is not known",
                self.node_name(n)
            ));
        }
        Up::Ramp { start, rise, full }
    }

    fn compute(&mut self, n: NodeIx) -> Up {
        let netlist = self.netlist;
        if let Some(h) = netlist.held.iter().find(|h| h.pos == n) {
            let full = netlist
                .params
                .get(h.value)
                .and_then(|p| p.q)
                .map(|q| self.graph.quantities[q.index()].value);
            return match h.by {
                HeldBy::Source(dc) => {
                    let start = zero(self.graph);
                    let rise = self.operand_value(dc, "rise");
                    self.ramp(n, start, rise, full)
                }
                HeldBy::Regulator(dc, _) => self.regulator(n, dc, full),
                HeldBy::Outside(_) => {
                    let start = zero(self.graph);
                    self.ramp(n, start, None, full)
                }
            };
        }
        if netlist.held.iter().any(|h| h.neg == n) {
            return Up::NotGiven(format!(
                "{} is the low side of its supply: it does not rise",
                self.node_name(n)
            ));
        }
        let board = self.board;
        for (i, d) in board.dc.iter().enumerate() {
            if d.element == DcElement::LoadSwitch
                && pos_pin(d.operands.get("output")).and_then(|p| self.pin_node(p)) == Some(n)
            {
                return self.regulator(n, DcId::new(i), None);
            }
        }
        for e in &netlist.elements {
            if let ElemKind::Link { a, b } = e.kind {
                if a == n && b != n {
                    return self.node_up(b);
                }
                if b == n && a != n {
                    return self.node_up(a);
                }
            }
        }
        if let Some(d) = netlist.driven.iter().find(|d| d.node == n) {
            return Up::Driven(d.pin);
        }
        // A pin that drives, which the netlist leaves out when it is alone with an operand
        // (an enable is an operand, not an element's terminal).
        for &net in &netlist.nodes[n].nets {
            for &p in &board.net(net).pins {
                if matches!(board.pin(p).source, PinSource::Row { .. })
                    && matches!(
                        kind_of(self.program, board, p),
                        Some(
                            PinKind::Output
                                | PinKind::Bidirectional
                                | PinKind::TriState
                                | PinKind::OpenDrain
                        )
                    )
                {
                    return Up::Driven(p);
                }
            }
        }
        let mut touched = false;
        let mut ups: Vec<(NodeIx, Option<DcId>)> = Vec::new();
        for e in &netlist.elements {
            if !e.kind.terminals().contains(&n) {
                continue;
            }
            touched = true;
            if let ElemKind::Resistor { a, b, .. } = e.kind {
                let other = if a == n { b } else { a };
                if other != n
                    && !ups.iter().any(|&(o, _)| o == other)
                    && matches!(self.node_up(other), Up::Ramp { .. })
                {
                    ups.push((other, e.dc));
                }
            }
        }
        match ups.as_slice() {
            [] if !touched => Up::Nothing,
            [] => Up::NotGiven(format!("no DC statement brings {} up", self.node_name(n))),
            [(_, by)] => {
                let through = by.map_or_else(
                    || "a resistor".to_string(),
                    |dc| {
                        let inst = self.board.dc[dc.index()].inst;
                        format!("`{}`", messages::inst_path(self.board, inst))
                    },
                );
                Up::NotGiven(format!(
                    "{} is pulled up through {through}, and its RC time needs the capacitance \
                     on it, which no DC statement gives",
                    self.node_name(n)
                ))
            }
            [(a, _), (b, _), ..] => Up::NotGiven(format!(
                "{} is pulled up from two nets, {} and {}",
                self.node_name(n),
                self.node_name(*a),
                self.node_name(*b)
            )),
        }
    }

    /// The output `n` of the regulator or load switch `dc`, held at `full` (a load switch's
    /// none: its input's).
    fn regulator(&mut self, n: NodeIx, dc: DcId, full: Option<NodeId>) -> Up {
        let board = self.board;
        let d = &board.dc[dc.index()];
        let inst = format!("`{}`", messages::inst_path(board, d.inst));
        let Some(input) = pos_pin(d.operands.get("input")).and_then(|p| self.pin_node(p)) else {
            return Up::NotGiven(format!("{inst} has no input"));
        };
        let (in_start, in_rise, in_full) = match self.node_up(input) {
            Up::Ramp { start, rise, full } => (start, rise, full),
            Up::NotGiven(why) => return Up::NotGiven(why),
            Up::Nothing => {
                return Up::NotGiven(format!(
                    "no DC statement brings {} up",
                    self.node_name(input)
                ));
            }
            Up::Driven(pin) => {
                let net = self.netlist.nodes[input].nets[0];
                return Up::NotGiven(self.driven(net, pin));
            }
        };
        let in_up = match self.up_of[input] {
            Some(up) => up,
            None => {
                let up = up_formula(self.graph, in_start, in_rise, in_full);
                self.up_of[input] = Some(up);
                up
            }
        };
        let enable = match d.operands.get("enable") {
            Some(Operand::Pin(p)) => match self.pin_node(*p) {
                Some(en) if en != input => match self.node_up(en) {
                    Up::Nothing => None,
                    Up::Driven(pin) => {
                        return Up::NotGiven(format!(
                            "the enable of {inst} is driven by `{}`: its time is the firmware's",
                            messages::pin_path(self.program, board, pin)
                        ));
                    }
                    Up::NotGiven(why) => return Up::NotGiven(why),
                    Up::Ramp { start, rise, full } => {
                        Some(match self.operand_value(dc, "enable_threshold") {
                            Some(v) => at_formula(self.graph, start, rise, full, v),
                            None => up_formula(self.graph, start, rise, full),
                        })
                    }
                },
                // Joined to its own input: the input's ramp.
                Some(_) => Some(match self.operand_value(dc, "enable_threshold") {
                    Some(v) => at_formula(self.graph, in_start, in_rise, in_full, v),
                    None => in_up,
                }),
                None => None,
            },
            Some(Operand::Pending(_)) => {
                return Up::NotGiven(format!(
                    "the enable of {inst} waits for its provider to be chosen"
                ));
            }
            _ => None,
        };
        let mut start = match enable {
            None => in_up,
            Some(en) => push(
                self.graph,
                Node::Agg {
                    kind: AggKind::Max,
                    terms: vec![in_up, en],
                    tail: None,
                },
            ),
        };
        if let Some(delay) = self.operand_value(dc, "enable_delay") {
            start = push(self.graph, Node::Bin(BinOp::Add, start, delay));
        }
        let Some(soft_start) = self.operand_value(dc, "soft_start") else {
            return Up::NotGiven(format!(
                "{inst} gives no soft_start, so when its output comes up is not known"
            ));
        };
        let full = if d.element == DcElement::LoadSwitch {
            in_full
        } else {
            full
        };
        self.ramp(n, start, Some(soft_start), full)
    }
}

/// The pin of a pin operand, or a rail's `pos`.
fn pos_pin(op: Option<&Operand>) -> Option<PinId> {
    match op {
        Some(Operand::Pin(p)) => Some(*p),
        Some(Operand::Rail { pos, .. }) => Some(*pos),
        _ => None,
    }
}

/// [`build`] for this crate's tests: fills `graph.times` and rewrites its time nodes.
pub fn build_times(program: &Program, board: &Board, graph: &mut Graph, netlist: &Netlist) {
    build(program, board, graph, netlist);
}
