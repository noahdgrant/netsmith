//! Quantities, their definitions and requirements, and the atoms they come from (04 4.1–4.5;
//! design 2.1). The graph builder (`graph/`) makes a [`Graph`]; the evaluator, DC and the
//! search read it.
//!
//! This file belongs to P0 (the types), then P2 (wave B).

use std::collections::BTreeMap;

use netsmith_elaborate::model::{
    CheckId, ClassId, CountId, DcId, LineId, NetId, OrderId, PinId, RelId, SlotId,
};
use netsmith_semantics::ids::EnumId;
use netsmith_semantics::ir::RelOp;

use super::{AtomId, DcQ, Dom, NodeId, QId};
use crate::model::nodes::Node;

/// The quantity graph of one elaborated board, with its lines assigned.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Graph {
    pub quantities: Vec<Quantity>,
    pub atoms: Vec<Atom>,
    pub nodes: Vec<Node>,
    /// Each slot's quantity, by `SlotId`.
    pub of_slot: Vec<QId>,
    /// What must hold: the relations that are not definitions, the requirements, the
    /// agreements of a quantity's other definitions, and the checks (design 4.4.1).
    pub constraints: Vec<Constraint>,
    /// The pairs whose voltage is an input to the DC analysis, not an output (07 4.2.7, gap
    /// 11): a source's `rail`, a regulator's `output`, and a board's own rail that nothing in
    /// the board holds (open question 5). By the pair's nets.
    pub held: Vec<Held>,
    /// The board's own rails that state no voltage and that a chain feeds from a held pair
    /// (a fuse, a resistor, a diode, a switch, a mate's contacts; 07 4.2.7): not held, their
    /// voltage is the DC analysis's, but they are rails. By the pair's nets, sorted.
    pub fed: Vec<(NetId, NetId)>,
    /// The quantity of each `voltage(a, b)` an alias names, by its nets (from `a` to `b`).
    pub voltages: BTreeMap<(NetId, NetId), QId>,
    /// The circles of equations (04 4.5.3; design 2.6), each its quantities: their values are
    /// `Node::Clip`s, solved as intervals from a narrowing, or unknown with none.
    pub circles: Vec<Vec<QId>>,
    /// When each net is up (14 4.2), as `time/` (P7) works it out over the power tree: its
    /// ramp, or why its time is not given. Empty until `time::build` runs.
    pub times: BTreeMap<NetId, TimeNode>,
    /// The node of `a - b` for each bound `a <= b` or `a >= b`, a constraint's or a check's
    /// comparison, by `(a, b)`: a bound is judged at each point on it, so an atom read on
    /// both sides cancels (04 4.3.1, the owner's decision of 2026-12-22). Filled by
    /// [`Graph::add_differences`].
    pub differences: BTreeMap<(NodeId, NodeId), NodeId>,
}

impl Graph {
    /// Adds the node `a - b` of every bound the graph has no difference for yet: each
    /// constraint `a <= b` or `a >= b`, and each comparison `<=`, `>=`, `<`, `>` of its nodes.
    pub(crate) fn add_differences(&mut self) {
        use netsmith_semantics::ir::BinOp;
        let mut pairs: Vec<(NodeId, NodeId)> = self
            .constraints
            .iter()
            .filter(|c| matches!(c.op, RelOp::AtMost | RelOp::AtLeast))
            .map(|c| (c.left, c.right))
            .collect();
        pairs.extend(self.nodes.iter().filter_map(|n| match n {
            Node::Bin(BinOp::Le | BinOp::Ge | BinOp::Lt | BinOp::Gt, a, b) => Some((*a, *b)),
            _ => None,
        }));
        // A difference the graph has already is that node: equal nodes are one.
        let made: BTreeMap<(NodeId, NodeId), NodeId> = self
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| match n {
                Node::Bin(BinOp::Sub, a, b) => Some(((*a, *b), NodeId::new(i))),
                _ => None,
            })
            .collect();
        for pair in pairs {
            if let Some(&d) = made.get(&pair) {
                self.differences.entry(pair).or_insert(d);
            } else {
                self.add_difference(pair.0, pair.1);
            }
        }
    }

    /// Adds the node `a - b` unless the graph has it.
    pub(crate) fn add_difference(&mut self, a: NodeId, b: NodeId) {
        use netsmith_semantics::ir::BinOp;
        if self.differences.contains_key(&(a, b)) {
            return;
        }
        // A bound of a node by itself (a rail's `.peak >= max(.voltage)` with `.peak ?=
        // max(.voltage)`) is judged on zero: at every point its two sides are one value, which
        // no bound over a box of a DC quantity's ranges can say.
        let same = if a == b {
            Node::Const(netsmith_semantics::ir::Value::Range(
                netsmith_semantics::consts::ConstRange::single(0.0),
            ))
        } else {
            Node::Bin(BinOp::Sub, a, b)
        };
        let d = match self.nodes.iter().rposition(|n| *n == same) {
            Some(i) => NodeId::new(i),
            None => {
                self.nodes.push(same);
                NodeId::new(self.nodes.len() - 1)
            }
        };
        self.differences.insert((a, b), d);
    }
}

/// When a net is up (14 4.2; design 3.9): a linear ramp, or why its time is not given.
#[derive(Debug, Clone, PartialEq)]
pub enum TimeNode {
    /// It starts to rise at `start` and rises linearly over `rise` (none: at once) to `full`,
    /// the voltage its supply holds it at (none: not stated, only when `rise` is none). `up`
    /// is its `up_at`: when it first reaches the low end of `full`.
    Ramp {
        start: NodeId,
        rise: Option<NodeId>,
        full: Option<NodeId>,
        up: NodeId,
    },
    /// Not given (14 4.2.3), with the reason a check that reads it is not evaluated for.
    NotGiven(String),
}

/// A pair of nets whose voltage something holds (design 3.3): the DC analysis takes it at the
/// value of `quantity`, which the aliases equate with `voltage(pos, neg)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub pos: NetId,
    pub neg: NetId,
    pub by: HeldBy,
    /// `None` when no alias names the pair: it is held at a value nothing states.
    pub quantity: Option<QId>,
}

/// What holds a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeldBy {
    /// A `source`'s `rail` or a regulator's `output`.
    Element(DcId),
    /// Nothing in the board: a rail the board declares itself, with both nets at its
    /// boundary, stated and held from outside (open question 5).
    Outside,
}

/// One thing that must hold, as nodes: `left op right`, where `guard` may be true.
#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub origin: ConstraintOf,
    pub op: RelOp,
    pub left: NodeId,
    pub right: NodeId,
    pub guard: Option<NodeId>,
}

/// What a constraint is.
#[derive(Debug, Clone, PartialEq)]
pub enum ConstraintOf {
    /// A relation `<=`, `>=`, or `==` that defines nothing.
    Relation(RelId),
    /// A narrowing or a default of a quantity with a definition, or of a slot an alias works
    /// out (04 4.1.3, 4.4.2): `left` is the quantity's value, `op` is `Narrow` (it must lie
    /// inside `right`, for a default too), and `right` the narrowing's value.
    Requirement(Req),
    /// A second definition of a quantity, whose range must share a value with the first's
    /// (04 4.2.1–4.2.2): `left` is the quantity's value, `right` what the other definition
    /// gives, and `op` is `Equate`. `rel` is the other definition's equation, `None` for one
    /// of the DC analysis, a port's sum or a cell. `graph::agreement_message` words it.
    Agreement { quantity: QId, rel: Option<RelId> },
    /// A check's condition, which must be true (09 4.1): `left` is the condition, and `right`
    /// the constant `true`.
    Check(CheckId),
}

/// Slots that are one value: the aliases of design 2.1 make them one.
#[derive(Debug, Clone, PartialEq)]
pub struct Quantity {
    pub slots: Vec<SlotId>,
    /// The slots an alias's left side names: their narrowings and defaults are requirements
    /// (04 4.1.3).
    pub worked_out: Vec<SlotId>,
    pub def: QDef,
    pub requirements: Vec<Req>,
    /// The atoms its value reads, in id order (not through `Node::Dc`, whose atoms are the
    /// DC analysis's).
    pub atoms: Vec<AtomId>,
    /// The node every read of it is (design 2.1).
    pub value: NodeId,
    /// The `voltage(a, b)` pairs an alias makes it, by their nets.
    pub voltages: Vec<(NetId, NetId)>,
}

/// What gives a quantity its value.
#[derive(Debug, Clone, PartialEq)]
pub enum QDef {
    /// A stated range, a cell or an either value: the atom is its value.
    Atom(AtomId),
    /// An equation `==` whose right side is not bare: the node of that side.
    Equation(RelId, NodeId),
    /// A quantity of the DC analysis.
    Dc(DcQ),
    /// Equations `==` in arms the solver decides (11 4.1.4), in `RelId` order: the node is
    /// the `If` over them, each where its guard holds, and not given (or unknown) where none
    /// does.
    Guarded(Vec<RelId>, NodeId),
    /// A port's `.current`: the sum of the part pins on its net inside the port's owner, or
    /// for a board's own bundle minus the sum of every part pin on its net (design 3.1;
    /// elaborate Q14). The node is the sum.
    PortSum(PinId, NodeId),
    /// A value the board fixes by its structure: a pin's `.net` (05 4.5) or a placed line's
    /// `.pin` (07b 7.2).
    Fixed(NodeId),
    /// A stated range whose ends read members (04 4.1.4), or a stated value chosen by arms
    /// the solver decides (11 4.1.4): the node of that range, or the `If` over the arms'
    /// atoms.
    Stated(NodeId),
    /// An `optional` member nothing states: not given (04 4.5.2).
    Absent,
    /// Nothing: what reads it is not evaluated (04 4.5.1).
    Unknown,
}

/// A narrowing or a default that a definition turns into a requirement (04 4.1.3, 4.4.2).
#[derive(Debug, Clone, PartialEq)]
pub struct Req {
    pub rel: RelId,
    /// The narrowed slot, whose path the message names.
    pub slot: SlotId,
}

/// A value that varies independently: what a box ranges over (design 2.1).
#[derive(Debug, Clone, PartialEq)]
pub struct Atom {
    pub kind: AtomKind,
    /// Its domain before any choice: the stated range, every state, or for a cell the hull of
    /// its order's rows.
    pub dom: Dom,
}

/// Where an atom comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum AtomKind {
    /// The stated range of a class nothing works out (04 4.1.2).
    Stated(ClassId),
    /// The cell of the order's picked row in a column (07 4.3.2).
    Cell { order: OrderId, column: usize },
    /// A curve's point `point` of the class's value: its y (11 4.4; design 2.7).
    CurvePoint { class: ClassId, point: usize },
    /// A count variable (page 02).
    Count(CountId),
    /// A `Bool` or an enum the design leaves either (the environment's `.life`, 11 4.1). The
    /// graph builder makes this kind for a `Bool` only (states 0 false and 1 true), and
    /// [`AtomKind::EitherOf`] for an enum.
    Either(ClassId),
    /// An enum the design leaves either, with its enum: its states are `VariantId`s.
    EitherOf(ClassId, EnumId),
    /// A driven pin's state, low or high (or released) (07 4.2.8).
    Driven(PinId),
    /// The pin a line is put on, by the line assignment (a `LineOn` reads it).
    Line(LineId),
}
