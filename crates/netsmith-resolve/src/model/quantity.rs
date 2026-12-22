//! Quantities, their definitions and requirements, and the atoms they come from (04 4.1–4.5;
//! design 2.1). The graph builder (`graph/`) makes a [`Graph`]; the evaluator, DC and the
//! search read it.
//!
//! This file belongs to P0 (the types), then P2 (wave B).

use netsmith_elaborate::model::{CheckId, ClassId, CountId, LineId, OrderId, PinId, RelId, SlotId};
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
    /// A narrowing or a default of a quantity with a definition (04 4.1.3).
    Requirement(Req),
    /// A second definition of a quantity, whose range must share a value with the first's
    /// (04 4.2.1–4.2.2).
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
    /// The atoms its value reads.
    pub atoms: Vec<AtomId>,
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
    /// A `Bool` or an enum the design leaves either (the environment's `.life`, 11 4.1).
    Either(ClassId),
    /// A driven pin's state, low or high (or released) (07 4.2.8).
    Driven(PinId),
    /// The pin a line is put on, by the line assignment (a `LineOn` reads it).
    Line(LineId),
}
