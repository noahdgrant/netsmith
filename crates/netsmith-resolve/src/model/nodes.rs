//! The nodes of the expression DAG (design 2.1): every `IExpr` of the board with each
//! `IExpr::Slot` replaced by its quantity's defining node, so a value is a function of atoms.
//! The graph builder (P2, `graph/nodes.rs`) makes them and shares equal ones; the evaluator
//! (P1, `eval/`) reads them.
//!
//! This file belongs to P0: it is the seam between P1 and P2, which are built side by side.

use netsmith_elaborate::model::{LineId, Mult, NetId, PinId, SlotId};
use netsmith_semantics::ids::VariantId;
use netsmith_semantics::ir::{AggKind, BinOp, CurveKind, MathFn, Value};

use super::{AtomId, DcQ, Iv, NodeId};

/// A node of the DAG. Its operands are earlier nodes.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// An atom's value.
    Atom(AtomId),
    Const(Value),
    Neg(NodeId),
    Not(NodeId),
    Bin(BinOp, NodeId, NodeId),
    /// `lo..hi`, an end open when `None`.
    Range(Option<NodeId>, Option<NodeId>),
    /// `nominal +/- tolerance`.
    Tolerance(NodeId, NodeId),
    Else(NodeId, NodeId),
    Given(NodeId),
    Math(MathFn, Vec<NodeId>),
    /// A curve whose points are nodes (11 4.4.5).
    Curve(CurveKind, Vec<(NodeId, NodeId)>),
    /// A curve read at a value.
    CurveRead(NodeId, NodeId),
    If(NodeId, NodeId, NodeId),
    Match(NodeId, Vec<(Vec<VariantId>, NodeId)>),
    /// An aggregate: its explicit terms, and a tail term with how many it stands for (see
    /// `IExpr::Agg`).
    Agg {
        kind: AggKind,
        terms: Vec<NodeId>,
        tail: Option<(Mult, NodeId)>,
    },
    /// A quantity of the DC analysis.
    Dc(DcQ),
    /// `up_at(.a)`, `time_at(.a, v)` (14 4.2).
    UpAt(NetId),
    TimeAt(NetId, NodeId),
    /// `connected(line, pin)`, by the line assignment.
    LineOn {
        line: LineId,
        pin: PinId,
    },
    /// A pin as a value.
    Pin(PinId),
    /// A member of a circle of equations, solved as an interval (design 2.6): it has lost its
    /// link to the atoms.
    Clip(Iv),
    /// Not given.
    Absent,
    /// It waits for these slots, which have no value (04 4.5.1).
    Unknown(Vec<SlotId>),
}
