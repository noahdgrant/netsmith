//! What the judge reads beside the graph's constraints: a check's condition again in a case,
//! the `{expr}` parts of a message or a label, the values a condition reads and an accept's
//! guard, as nodes added to a copy of the graph (design 1.4).
//!
//! - **In the base state** an expression is lowered as the graph builder lowers it: a slot is
//!   its quantity's value, and `voltage(a, b)` the quantity an alias makes it, or the DC
//!   analysis's.
//! - **In a case** (14 4.1.4) `voltage(a, b)` is the DC analysis's whenever the case's
//!   operating point gives it, so it takes the case's value even where an alias makes it a
//!   quantity; a pin's `.current` is the DC analysis's already. Every other value is the base
//!   state's. [`CaseDc`] answers the DC questions from the case's operating point.
//!
//! This file belongs to P9.

use netsmith_elaborate::model::{Board, IExpr, NetId, SlotId};
use netsmith_semantics::ir::Value;

use crate::Work;
use crate::eval::exact::{self, BUDGET};
use crate::model::{
    AtomBox, AtomKind, AtomPoint, Bounds, DcOracle, DcQ, DcResult, Graph, Node, NodeId, Val,
};

/// A copy of the graph that the judge adds nodes to.
pub(crate) struct Lower<'a> {
    pub graph: Graph,
    board: &'a Board,
    /// The case's operating point, in a case.
    case: Option<&'a DcResult>,
}

impl<'a> Lower<'a> {
    pub fn new(board: &'a Board, graph: &Graph, case: Option<&'a DcResult>) -> Lower<'a> {
        Lower {
            graph: graph.clone(),
            board,
            case,
        }
    }

    fn push(&mut self, node: Node) -> NodeId {
        let id = NodeId::new(self.graph.nodes.len());
        let bound = match node {
            Node::Bin(
                netsmith_semantics::ir::BinOp::Le
                | netsmith_semantics::ir::BinOp::Ge
                | netsmith_semantics::ir::BinOp::Lt
                | netsmith_semantics::ir::BinOp::Gt,
                a,
                b,
            ) => Some((a, b)),
            _ => None,
        };
        self.graph.nodes.push(node);
        // A comparison is judged on its difference (04 4.3.1).
        if let Some((a, b)) = bound {
            self.graph.add_difference(a, b);
        }
        id
    }

    /// The node of a slot's value.
    pub fn slot(&mut self, s: SlotId) -> NodeId {
        let q = self.graph.of_slot[s.index()];
        let v = self.graph.quantities[q.index()].value;
        if matches!(self.graph.nodes[v.index()], Node::Unknown(_)) {
            self.push(Node::Unknown(vec![s]))
        } else {
            v
        }
    }

    /// The node of `e`.
    pub fn expr(&mut self, e: &IExpr) -> NodeId {
        let node = match e {
            IExpr::Const(v) => Node::Const(v.clone()),
            IExpr::Slot(s) => return self.slot(*s),
            IExpr::Count(c) => match self
                .graph
                .atoms
                .iter()
                .position(|a| a.kind == AtomKind::Count(*c))
            {
                Some(a) => Node::Atom(crate::model::AtomId::new(a)),
                None => Node::Unknown(Vec::new()),
            },
            IExpr::Absent => Node::Absent,
            IExpr::Pin(p) => Node::Pin(*p),
            IExpr::Neg(a) => Node::Neg(self.expr(a)),
            IExpr::Not(a) => Node::Not(self.expr(a)),
            IExpr::Bin(op, a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                Node::Bin(*op, a, b)
            }
            IExpr::Range(a, b) => {
                let a = a.as_ref().map(|x| self.expr(x));
                let b = b.as_ref().map(|x| self.expr(x));
                Node::Range(a, b)
            }
            IExpr::Tolerance(a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                Node::Tolerance(a, b)
            }
            IExpr::Else(a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                Node::Else(a, b)
            }
            IExpr::Given(a) => Node::Given(self.expr(a)),
            IExpr::Math(f, args) => Node::Math(*f, args.iter().map(|a| self.expr(a)).collect()),
            IExpr::Curve(kind, points) => Node::Curve(
                *kind,
                points
                    .iter()
                    .map(|(x, y)| (self.expr(x), self.expr(y)))
                    .collect(),
            ),
            IExpr::CurveRead(c, x) => {
                let (c, x) = (self.expr(c), self.expr(x));
                Node::CurveRead(c, x)
            }
            IExpr::If(c, a, b) => {
                let (c, a, b) = (self.expr(c), self.expr(a), self.expr(b));
                Node::If(c, a, b)
            }
            IExpr::Match(on, arms) => {
                let on = self.expr(on);
                let arms = arms
                    .iter()
                    .map(|(vs, a)| (vs.clone(), self.expr(a)))
                    .collect();
                Node::Match(on, arms)
            }
            IExpr::Agg { kind, terms, tail } => {
                let terms = terms.iter().map(|t| self.expr(t)).collect();
                let tail = tail.as_ref().map(|(m, t)| (m.clone(), self.expr(t)));
                Node::Agg {
                    kind: *kind,
                    terms,
                    tail,
                }
            }
            IExpr::Voltage(a, b) => return self.voltage(*a, *b),
            // A time is its formula over the power tree (P7).
            IExpr::UpAt(n) => return crate::time::lower(&mut self.graph, *n, None),
            IExpr::TimeAt(n, v) => {
                let v = self.expr(v);
                return crate::time::lower(&mut self.graph, *n, Some(v));
            }
            IExpr::LineOn { line, pin } => Node::LineOn {
                line: *line,
                pin: *pin,
            },
            // A text with parts is rendered, never evaluated (`render.rs`).
            IExpr::Template(_) | IExpr::Pending(_) | IExpr::Unknown => Node::Unknown(Vec::new()),
        };
        self.push(node)
    }

    /// `voltage(a, b)`: the case's where it gives it, else the quantity an alias makes it, else
    /// the DC analysis's.
    fn voltage(&mut self, a: NetId, b: NetId) -> NodeId {
        if let Some(case) = self.case
            && (case.voltages.contains_key(&(a, b)) || case.voltages.contains_key(&(b, a)))
        {
            return self.push(Node::Dc(DcQ::Voltage(a, b)));
        }
        if let Some(&q) = self.graph.voltages.get(&(a, b)) {
            return self.graph.quantities[q.index()].value;
        }
        if let Some(&q) = self.graph.voltages.get(&(b, a)) {
            let v = self.graph.quantities[q.index()].value;
            return self.push(Node::Neg(v));
        }
        self.push(Node::Dc(DcQ::Voltage(a, b)))
    }

    /// The constant `true`.
    pub fn yes(&mut self) -> NodeId {
        self.push(Node::Const(Value::Bool(true)))
    }

    /// The board this lowers for.
    pub fn board(&self) -> &'a Board {
        self.board
    }
}

/// The value of `node` over `sub`, its bounds closed within the budget of one value.
pub(crate) fn value(
    graph: &Graph,
    node: NodeId,
    sub: &AtomBox,
    dc: &mut dyn DcOracle,
    work: &mut Work,
) -> Val {
    let frozen = exact::freeze(graph, &[node], sub, dc, work);
    let until = exact::used(work, dc).saturating_add(BUDGET);
    exact::refine(graph, node, sub, &frozen, dc, work, until)
}

/// The box the judge works over: the picks' box, and each atom the search left out at its own
/// domain (an order with no pick keeps the hull of its rows).
pub(crate) fn full_box(graph: &Graph, atoms: &AtomBox) -> AtomBox {
    AtomBox {
        doms: graph
            .atoms
            .iter()
            .enumerate()
            .map(|(i, a)| atoms.doms.get(i).cloned().unwrap_or_else(|| a.dom.clone()))
            .collect(),
    }
}

/// The DC questions of one case: `voltage(...)` and a pin's `.current` from the case's
/// operating point, every other from the base state's analysis (14 4.1.4). With the case's
/// analysis (`dc::cases::CaseAnalysis`) a case's value is asked over each part of the box, so
/// a split on a driven pin's state judges each state alone; without it (a case's operating
/// point given whole), it is its range over the whole box, which a split does not move.
pub(crate) struct CaseDc<'a> {
    pub case: &'a DcResult,
    pub analysis: Option<&'a mut dyn DcOracle>,
    pub base: &'a mut dyn DcOracle,
}

impl CaseDc<'_> {
    fn of_case(&self, q: DcQ) -> Option<Bounds> {
        match q {
            DcQ::Voltage(a, b) => self.case.voltages.get(&(a, b)).copied().or_else(|| {
                self.case.voltages.get(&(b, a)).map(|v| Bounds {
                    outer: -v.outer,
                    inner: v.inner.map(|i| -i),
                })
            }),
            DcQ::PinCurrent(p) => self.case.pin_currents.get(&p).copied(),
            DcQ::Current(_) | DcQ::Drop(_) => None,
        }
    }
}

impl DcOracle for CaseDc<'_> {
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> Bounds {
        match (self.of_case(q), self.analysis.as_mut()) {
            (Some(_), Some(a)) => a.bounds(q, sub),
            (Some(b), None) => b,
            (None, _) => self.base.bounds(q, sub),
        }
    }

    fn at(&mut self, q: DcQ, point: &AtomPoint) -> f64 {
        match self.of_case(q) {
            Some(_) => f64::NAN,
            None => self.base.at(q, point),
        }
    }

    /// With no analysis, a case's value is one range over the whole box: a split of the box
    /// does not move it.
    fn depends(&mut self, q: DcQ) -> Option<Vec<crate::model::AtomId>> {
        match (self.of_case(q), self.analysis.as_mut()) {
            (Some(_), Some(a)) => a.depends(q),
            (Some(_), None) => Some(Vec::new()),
            (None, _) => self.base.depends(q),
        }
    }

    fn spent(&self) -> u64 {
        self.base.spent() + self.analysis.as_ref().map_or(0, |a| a.spent())
    }
}
