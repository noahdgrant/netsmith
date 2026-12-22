//! Rendering (09 4.5; 12 4.1.5): `{expr}` as its range with units, or `(not known)`; `{self}`
//! as `Board.path`; and every part's `.label` over its picked row.
//!
//! - **A value** prints as page 01 writes it (`3.135V..3.465V`), a variant as
//!   `Dielectric::X5R`, a text as it is, a truth as `true` or `false` (`true or false` while
//!   either), a pin by its path. A value with none prints `(not known)`, an optional member
//!   not given `(not given)`.
//! - **A cell of a picked row** prints the row's cell; a text cell whose order has no pick yet
//!   prints its text when one row is left.
//! - **`.label`** is the part's built-in member (12 2.1): the narrowing of it, else the default
//!   in force, else the built-in default `"{.mpn}"`.
//!
//! This file belongs to P9.

use std::collections::BTreeMap;

use netsmith_elaborate::model::{
    Board, Design, IExpr, IPiece, InstId, InstKind, SlotId, Slotted, Yields,
};
use netsmith_semantics::ir::{BinOp, MathFn, Origin, QTy, RelOp, Ty, Value};
use netsmith_semantics::units::{Dim, TempKind};
use netsmith_semantics::{Program, display};

use super::lower::{self, Lower};
use crate::Cx;
use crate::eval::expr::STATES;
use crate::model::{AtomBox, AtomKind, DcOracle, Dom, Graph, Iv, NoDc, QDef, Truth, Val};
use crate::search::dfs::Found;
use crate::search::domains::Domains;
use crate::{Work, messages};

/// What `{expr}` prints for a value with none.
pub const NOT_KNOWN: &str = "(not known)";
/// What `{expr}` prints for an optional member that is not given.
pub const NOT_GIVEN: &str = "(not given)";

/// Each part's `.label`, rendered over what the search found.
pub(crate) fn labels(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    domains: &Domains,
    found: &Found,
) -> BTreeMap<InstId, String> {
    let program = cx.program();
    labels_with(program, board, graph, domains, found, &mut cx.work)
}

/// [`labels`] with its work counted in `work`.
pub(crate) fn labels_with(
    program: &Program,
    board: &Board,
    graph: &Graph,
    domains: &Domains,
    found: &Found,
    work: &mut Work,
) -> BTreeMap<InstId, String> {
    let sub = lower::full_box(graph, &found.atoms);
    let mut lower = Lower::new(board, graph, None);
    let mut out = BTreeMap::new();
    for (i, inst) in board.insts.iter().enumerate() {
        if inst.kind != InstKind::Part {
            continue;
        }
        let Some(label) = builtin_slot(program, board, InstId::new(i), "label") else {
            continue;
        };
        let pieces = match label_text(board, label) {
            Some(pieces) => pieces,
            // The built-in default, `"{.mpn}"` (12 2.1).
            None => match builtin_slot(program, board, InstId::new(i), "mpn") {
                Some(mpn) => vec![IPiece::Expr(IExpr::Slot(mpn))],
                None => continue,
            },
        };
        let text = pieces
            .iter()
            .map(|p| match p {
                IPiece::Text(t) => t.clone(),
                IPiece::SelfPath(_) => messages::self_path(program, board, InstId::new(i)),
                IPiece::Expr(e) => {
                    let mut dc = NoDc;
                    let r = Reader {
                        program,
                        domains: Some(domains),
                        found: Some(found),
                    };
                    r.expr(&mut lower, e, &sub, &mut dc, work)
                }
            })
            .collect();
        out.insert(InstId::new(i), text);
    }
    out
}

/// The slot of the built-in member `name` of the part `inst` (12 2.1).
pub(crate) fn builtin_slot(
    program: &Program,
    board: &Board,
    inst: InstId,
    name: &str,
) -> Option<SlotId> {
    let i = board.inst(inst);
    let def = program.def(i.def);
    let m = def.members.iter().position(|m| {
        m.name == name
            && match m.origin {
                Origin::BuiltIn => true,
                Origin::Inherited { from, .. } => Some(from) == program.builtins.part,
                _ => false,
            }
    })?;
    match i.members.get(m)? {
        Slotted::Value(s) => Some(*s),
        _ => None,
    }
}

/// The text a `.label` is given: its narrowing, else its default in force, as pieces.
fn label_text(board: &Board, label: SlotId) -> Option<Vec<IPiece>> {
    let class = &board.class(board.slot(label).class).slots;
    let of = |op: RelOp| {
        board.relations.iter().find_map(|r| {
            let IExpr::Slot(s) = r.left else { return None };
            if r.op != op
                || r.case.is_some()
                || r.guard.is_some()
                || !class.contains(&s)
                || matches!(r.default, Some(Yields::GaveWay))
            {
                return None;
            }
            match &r.right {
                IExpr::Template(pieces) => Some(pieces.clone()),
                IExpr::Const(Value::Text(t)) => Some(vec![IPiece::Text(t.clone())]),
                _ => None,
            }
        })
    };
    of(RelOp::Narrow).or_else(|| of(RelOp::Default))
}

/// What reads a value for a message: the program, and for a label the rows picked.
pub(crate) struct Reader<'a> {
    pub program: &'a Program,
    pub domains: Option<&'a Domains>,
    pub found: Option<&'a Found>,
}

impl Reader<'_> {
    /// `{e}` over `sub`.
    pub fn expr(
        &self,
        lower: &mut Lower<'_>,
        e: &IExpr,
        sub: &AtomBox,
        dc: &mut dyn DcOracle,
        work: &mut Work,
    ) -> String {
        let board = lower.board();
        if let IExpr::Slot(s) = e
            && let Some(text) = self.known(lower, *s, sub)
        {
            return text;
        }
        let node = lower.expr(e);
        let v = lower::value(&lower.graph, node, sub, dc, work);
        val_text(self.program, board, &v, qty(board, e))
    }

    /// A slot's value where the design or a row says it outright: a constant the design
    /// knows, or a cell of a row.
    fn known(&self, lower: &Lower<'_>, s: SlotId, sub: &AtomBox) -> Option<String> {
        let board = lower.board();
        let slot = board.slot(s);
        let ty = match &slot.ty {
            Ty::Optional(t) => (**t).clone(),
            t => t.clone(),
        };
        if let Design::Known(v) = &board.class(slot.class).design {
            return Some(value_text(self.program, v, &ty));
        }
        let graph = &lower.graph;
        let q = &graph.quantities[graph.of_slot[s.index()].index()];
        let QDef::Atom(a) = q.def else { return None };
        let AtomKind::Cell { order, column } = graph.atoms[a.index()].kind else {
            return None;
        };
        let domain = self.domains?.orders.iter().find(|d| d.order == order)?;
        if let Some(pick) = self.found?.picks.iter().find(|p| p.order == order)
            && let Some(row) = domain.rows.iter().find(|r| r.at == pick.row)
        {
            return match row.cells.get(column)? {
                Some(v) => Some(value_text(self.program, v, &ty)),
                None => Some(NOT_GIVEN.to_string()),
            };
        }
        // No pick yet: a text cell with one row left.
        match sub.doms.get(a.index())? {
            Dom::States(s) if s.len() == 1 => {
                let state = *s.first()? as usize;
                domain.texts.get(column)?.get(state).cloned()
            }
            _ => None,
        }
    }
}

/// A constant of type `ty`, as a message prints it: a text as it is.
fn value_text(program: &Program, v: &Value, ty: &Ty) -> String {
    match v {
        Value::Text(t) => t.clone(),
        v => display::value(program, v, ty),
    }
}

/// A value over a box as a message prints it, a number in the unit of `q`.
pub(crate) fn val_text(program: &Program, board: &Board, v: &Val, q: Option<QTy>) -> String {
    match v {
        Val::Num(b) => {
            if b.outer == Iv::ENTIRE {
                return NOT_KNOWN.to_string();
            }
            messages::range(b.outer, q.unwrap_or(QTy::NUMBER))
        }
        Val::Truth(Truth::True) => "true".to_string(),
        Val::Truth(Truth::False) => "false".to_string(),
        Val::Truth(Truth::Either) => "true or false".to_string(),
        Val::Variants(e, s) if *e == STATES || s.is_empty() => NOT_KNOWN.to_string(),
        Val::Variants(e, s) => {
            let v = if s.len() == 1 {
                Value::Variant(*e, *s.first().expect("one variant"))
            } else {
                Value::Variants(*e, s.clone())
            };
            display::value(program, &v, &Ty::Error)
        }
        Val::Text(Some(t)) => t.clone(),
        Val::Text(None) | Val::NotEvaluated(_) => NOT_KNOWN.to_string(),
        Val::Curve(..) => "(a curve)".to_string(),
        Val::Pin(p) => messages::pin_path(program, board, *p),
        Val::Absent => NOT_GIVEN.to_string(),
        Val::Partial(v) => val_text(program, board, v, q),
    }
}

/// The quantity type of `e`, where its members say it.
pub(crate) fn qty(board: &Board, e: &IExpr) -> Option<QTy> {
    let of = |d: Dim| QTy {
        dim: d,
        temp: TempKind::None,
    };
    match e {
        IExpr::Slot(s) => match &board.slot(*s).ty {
            Ty::Quantity(q) => Some(*q),
            Ty::Optional(t) => match **t {
                Ty::Quantity(q) => Some(q),
                _ => None,
            },
            _ => None,
        },
        IExpr::Const(Value::Range(_)) => None,
        IExpr::Voltage(..) => Some(of(Dim::VOLT)),
        IExpr::UpAt(_) | IExpr::TimeAt(..) => Some(of(Dim::SECOND)),
        IExpr::Neg(a) | IExpr::Tolerance(a, _) => qty(board, a),
        IExpr::Bin(BinOp::Add | BinOp::Sub | BinOp::Else, a, b) | IExpr::Else(a, b) => {
            qty(board, a).or_else(|| qty(board, b))
        }
        IExpr::Bin(BinOp::Mul, a, b) => {
            let (x, y) = (qty(board, a)?, qty(board, b)?);
            Some(of(x.dim.checked_mul(y.dim)?))
        }
        IExpr::Bin(BinOp::Div, a, b) => {
            let (x, y) = (qty(board, a)?, qty(board, b)?);
            Some(of(x.dim.checked_div(y.dim)?))
        }
        IExpr::Math(MathFn::Min | MathFn::Max | MathFn::Nominal | MathFn::Abs, args) => {
            args.first().and_then(|a| qty(board, a))
        }
        IExpr::Math(MathFn::Sqrt, args) => {
            let x = qty(board, args.first()?)?;
            Some(of(x.dim.half()?))
        }
        IExpr::If(_, a, b) => qty(board, a).or_else(|| qty(board, b)),
        IExpr::Range(Some(a), _) | IExpr::Range(None, Some(a)) => qty(board, a),
        IExpr::Agg { terms, tail, .. } => terms
            .iter()
            .chain(tail.iter().map(|(_, t)| &**t))
            .find_map(|t| qty(board, t)),
        _ => None,
    }
}
