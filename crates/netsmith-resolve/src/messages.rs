//! Paths, lines, values and expressions as the solver's messages write them, and the rule
//! codes of the rules-table rows (design 1.5).
//!
//! - A path is relative to the board and starts with a dot, `.reg.ic.en`, as elaboration's
//!   messages write it (`netsmith_elaborate::messages`); `{self}` is `Board.path`.
//! - A line is `(line 9)`, or `(src/power.nsm line 9)` in another file than the message's
//!   first statement.
//! - A range is printed as page 01 writes it, `3.135V..3.465V`, by `netsmith_semantics`'s
//!   `display`.
//! - [`expr`] prints an `IExpr` with board paths: `.r.drop * .r.current` (S2).
//!
//! This file belongs to P0; each package adds the wording of its own messages where it
//! reports them.

use netsmith_elaborate::messages as paths;
use netsmith_elaborate::model::{Board, IExpr, IPiece, InstId, PinId, SlotId};
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::ir::{AggKind, BinOp, CurveKind, MathFn, QTy, Ty, Value};
use netsmith_semantics::source::At;
use netsmith_semantics::{Program, Sources, display};

use crate::model::Iv;

/// S1 (04): `.out works out to 3.0V..3.6V, which is not inside 3.135V..3.465V` (P3).
pub const WORKS_OUT: &str = "04-works-out";
/// S2 (04): `.r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW`
/// (P3).
pub const BOUND: &str = "04-bound";
/// S3 (06): `no provider of BuckConverter works for .reg: ...` (P10).
pub const NO_PROVIDER: &str = "06-no-provider";
/// S4 (07): `no order code of Ldo9 fits: ...` (P8).
pub const NO_ORDER_CODE: &str = "07-no-order-code";
/// S5 (07b): ``the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ...`` (P5).
pub const POOL_SHORT: &str = "07b-pool-short";
/// S6 (08): `no row of led fits .led: the nearest, KT-0603R, fails because .led.current ...`
/// (P8).
pub const NO_ROW: &str = "08-no-row";
/// S7 (12): ``.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn``
/// (P5).
pub const NO_MPN: &str = "12-no-mpn";
/// A locked provider, row or pin that the build no longer keeps (13 4.6.3): a note, an error
/// with `locked: true` (P10; awaiting the owner's review).
pub const LOCK_MOVED: &str = "13-lock-moved";
/// J1 (07b), and every check that fails: its own message, at its own severity (P9).
pub const CHECK: &str = "09-check";

/// An instance's path, `.reg.ic`; the board's is `.`.
pub fn inst_path(board: &Board, inst: InstId) -> String {
    paths::inst_path(board, inst)
}

/// A pin node's path, `.reg.ic.en`.
pub fn pin_path(program: &Program, board: &Board, pin: PinId) -> String {
    paths::pin_path(program, board, pin)
}

/// A value slot's path, `.reg.vout.voltage`.
pub fn slot_path(program: &Program, board: &Board, slot: SlotId) -> String {
    paths::slot_path(program, board, slot)
}

/// `{self}` of a check of `inst`: `BuckSupply.reg.inductor`.
pub fn self_path(program: &Program, board: &Board, inst: InstId) -> String {
    paths::self_path(program, board, inst)
}

/// `(line 9)` for `at` in a message whose first statement is at `first`, or
/// `(src/power.nsm line 9)` when `at` is in another file.
pub fn line(sources: &Sources, first: At, at: At) -> String {
    paths::line(sources, first, at)
}

/// An interval of a quantity of type `q`, as page 01 writes a range: `3.135V..3.465V`, `0A..`,
/// `3.3V`. An infinite end is an open one.
pub fn range(iv: Iv, q: QTy) -> String {
    let end = |x: f64| x.is_finite().then_some(x);
    display::range(
        &ConstRange {
            lo: end(iv.lo),
            hi: end(iv.hi),
        },
        q,
    )
}

/// `e` with board paths, as a source would write it from the board: `.r.drop * .r.current`.
/// A constant takes the unit of the quantity it is added to or compared with.
pub fn expr(program: &Program, board: &Board, e: &IExpr) -> String {
    Printer { program, board }.expr(e, None, Prec::Fallback)
}

/// As [`expr`], with a constant that `e` is, or is added to, in the unit of `q`: one side of a
/// relation, whose other side says the unit (`.p <= 30mW`).
pub fn expr_as(program: &Program, board: &Board, e: &IExpr, q: Option<QTy>) -> String {
    Printer { program, board }.expr(e, q, Prec::Fallback)
}

/// The two sides of a relation, a constant on either in the unit the other says
/// (`sum(...) >= 22uF`).
pub fn sides(program: &Program, board: &Board, a: &IExpr, b: &IExpr) -> (String, String) {
    let p = Printer { program, board };
    let q = p.qty(a).or_else(|| p.qty(b));
    (p.expr(a, q, Prec::Fallback), p.expr(b, q, Prec::Fallback))
}

/// Page 11's levels, from the loosest (the parser's `Prec`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Prec {
    Fallback,
    Or,
    And,
    Not,
    Compare,
    Range,
    Sum,
    Product,
    Unary,
    Postfix,
}

fn binary(op: BinOp) -> Prec {
    match op {
        BinOp::Else => Prec::Fallback,
        BinOp::Or => Prec::Or,
        BinOp::And => Prec::And,
        BinOp::Eq | BinOp::Ne | BinOp::Le | BinOp::Ge | BinOp::Lt | BinOp::Gt | BinOp::In => {
            Prec::Compare
        }
        BinOp::Add | BinOp::Sub => Prec::Sum,
        BinOp::Mul | BinOp::Div => Prec::Product,
    }
}

struct Printer<'a> {
    program: &'a Program,
    board: &'a Board,
}

impl Printer<'_> {
    /// `e` at a place that takes `at` and tighter, with constants of type `q`.
    fn expr(&self, e: &IExpr, q: Option<QTy>, at: Prec) -> String {
        let (text, prec) = self.bare(e, q);
        if prec < at { format!("({text})") } else { text }
    }

    /// The quantity type of `e`, where it says.
    fn qty(&self, e: &IExpr) -> Option<QTy> {
        match e {
            IExpr::Slot(s) => match &self.board.slot(*s).ty {
                Ty::Quantity(q) => Some(*q),
                Ty::Optional(t) => match **t {
                    Ty::Quantity(q) => Some(q),
                    _ => None,
                },
                _ => None,
            },
            IExpr::Neg(a) | IExpr::Tolerance(a, _) => self.qty(a),
            IExpr::Bin(BinOp::Add | BinOp::Sub | BinOp::Else, a, b) | IExpr::Else(a, b) => {
                self.qty(a).or_else(|| self.qty(b))
            }
            IExpr::Math(MathFn::Min | MathFn::Max | MathFn::Nominal | MathFn::Abs, args) => {
                args.first().and_then(|a| self.qty(a))
            }
            IExpr::If(_, a, b) => self.qty(a).or_else(|| self.qty(b)),
            IExpr::Range(Some(a), _) => self.qty(a),
            IExpr::Range(None, Some(b)) => self.qty(b),
            // A sum, a least or a greatest is of its terms' type: `sum(...) >= 22uF`.
            IExpr::Agg {
                kind: AggKind::Sum | AggKind::Min | AggKind::Max,
                terms,
                tail,
            } => terms
                .iter()
                .chain(tail.iter().map(|(_, t)| &**t))
                .find_map(|t| self.qty(t)),
            _ => None,
        }
    }

    fn bare(&self, e: &IExpr, q: Option<QTy>) -> (String, Prec) {
        let p = Prec::Postfix;
        match e {
            IExpr::Const(v) => (self.value(v, q), p),
            IExpr::Slot(s) => (slot_path(self.program, self.board, *s), p),
            IExpr::Count(c) => {
                let var = &self.board.counts[c.index()];
                let owner = self.board.inst(var.owner);
                let name = &self.program.member(owner.def, var.member).name;
                (format!("count({})", owner.path.member(name).dotted()), p)
            }
            IExpr::Absent => ("(not given)".to_string(), p),
            IExpr::Pin(pin) => (pin_path(self.program, self.board, *pin), p),
            IExpr::Neg(a) => (format!("-{}", self.expr(a, q, Prec::Unary)), Prec::Unary),
            IExpr::Not(a) => (format!("not {}", self.expr(a, q, Prec::Not)), Prec::Not),
            IExpr::Bin(op, a, b) => {
                let prec = binary(*op);
                let q = match op {
                    BinOp::Mul | BinOp::Div => None,
                    _ => self.qty(a).or_else(|| self.qty(b)).or(q),
                };
                // Left-associative: the right operand of the same level is bracketed.
                let left = self.expr(a, q, prec);
                let right = self.expr(b, q, next(prec));
                (format!("{left} {} {right}", op.spelling()), prec)
            }
            IExpr::Range(lo, hi) => {
                let q = self.qty(e).or(q);
                let end = |x: &Option<Box<IExpr>>| {
                    x.as_ref()
                        .map(|x| self.expr(x, q, Prec::Sum))
                        .unwrap_or_default()
                };
                (format!("{}..{}", end(lo), end(hi)), Prec::Range)
            }
            IExpr::Tolerance(a, b) => {
                let q = self.qty(a).or(q);
                (
                    format!(
                        "{} +/- {}",
                        self.expr(a, q, Prec::Sum),
                        self.expr(b, None, Prec::Sum)
                    ),
                    Prec::Range,
                )
            }
            IExpr::Else(a, b) => {
                let q = self.qty(e).or(q);
                (
                    format!(
                        "{} else {}",
                        self.expr(a, q, Prec::Or),
                        self.expr(b, q, Prec::Fallback)
                    ),
                    Prec::Fallback,
                )
            }
            IExpr::Given(a) => (format!("given({})", self.expr(a, None, Prec::Fallback)), p),
            IExpr::Math(f, args) => {
                let name = match f {
                    MathFn::Min => "min",
                    MathFn::Max => "max",
                    MathFn::Nominal => "nominal",
                    MathFn::Abs => "abs",
                    MathFn::Sqrt => "sqrt",
                    MathFn::Ln => "ln",
                    MathFn::Exp => "exp",
                };
                (format!("{name}({})", self.list(args, q)), p)
            }
            IExpr::Curve(kind, points) => {
                let word = match kind {
                    CurveKind::Steps => "steps",
                    CurveKind::Linear => "linear",
                };
                let points: Vec<String> = points
                    .iter()
                    .map(|(x, y)| {
                        format!(
                            "{}: {}",
                            self.expr(x, None, Prec::Fallback),
                            self.expr(y, None, Prec::Fallback)
                        )
                    })
                    .collect();
                (format!("{word} {{ {} }}", points.join(", ")), p)
            }
            IExpr::CurveRead(c, x) => (
                format!(
                    "{}({})",
                    self.expr(c, None, Prec::Postfix),
                    self.expr(x, None, Prec::Fallback)
                ),
                p,
            ),
            IExpr::If(c, a, b) => (
                format!(
                    "if {} then {} else {}",
                    self.expr(c, None, Prec::Or),
                    self.expr(a, q, Prec::Or),
                    self.expr(b, q, Prec::Fallback)
                ),
                p,
            ),
            IExpr::Match(on, arms) => {
                let arms: Vec<String> = arms
                    .iter()
                    .map(|(_, value)| self.expr(value, q, Prec::Fallback))
                    .collect();
                (
                    format!(
                        "match {} {{ {} }}",
                        self.expr(on, None, Prec::Postfix),
                        arms.join(", ")
                    ),
                    p,
                )
            }
            IExpr::Agg { kind, terms, tail } => {
                let name = match kind {
                    AggKind::Count => "count",
                    AggKind::Sum => "sum",
                    AggKind::Min => "min",
                    AggKind::Max => "max",
                    AggKind::Any => "any",
                    AggKind::All => "all",
                };
                let mut parts: Vec<String> = terms
                    .iter()
                    .map(|t| self.expr(t, q, Prec::Fallback))
                    .collect();
                if let Some((_, t)) = tail {
                    parts.push(format!("{}...", self.expr(t, q, Prec::Fallback)));
                }
                (format!("{name}({{{}}})", parts.join(", ")), p)
            }
            IExpr::Voltage(a, b) => (format!("voltage({}, {})", self.net(*a), self.net(*b)), p),
            IExpr::UpAt(n) => (format!("up_at({})", self.net(*n)), p),
            IExpr::TimeAt(n, v) => (
                format!(
                    "time_at({}, {})",
                    self.net(*n),
                    self.expr(v, None, Prec::Fallback)
                ),
                p,
            ),
            IExpr::LineOn { line, pin } => {
                let node = self.board.lines[line.index()].node;
                (
                    format!(
                        "connected({}, {})",
                        pin_path(self.program, self.board, node),
                        pin_path(self.program, self.board, *pin)
                    ),
                    p,
                )
            }
            IExpr::Template(pieces) => {
                let text: String = pieces
                    .iter()
                    .map(|piece| match piece {
                        IPiece::Text(t) => t.clone(),
                        IPiece::Expr(e) => format!("{{{}}}", self.expr(e, None, Prec::Fallback)),
                        IPiece::SelfPath(_) => "{self}".to_string(),
                    })
                    .collect();
                (format!("{text:?}"), p)
            }
            IExpr::Pending(_) | IExpr::Unknown => ("(not known)".to_string(), p),
        }
    }

    fn list(&self, args: &[IExpr], q: Option<QTy>) -> String {
        args.iter()
            .map(|a| self.expr(a, q, Prec::Fallback))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// A net by its first pin's path.
    fn net(&self, net: netsmith_elaborate::model::NetId) -> String {
        match self.board.net(net).pins.first() {
            Some(&pin) => pin_path(self.program, self.board, pin),
            None => self.board.net(net).name.text().to_string(),
        }
    }

    fn value(&self, v: &Value, q: Option<QTy>) -> String {
        let ty = q.map_or(Ty::Error, Ty::Quantity);
        display::value(self.program, v, &ty)
    }
}

/// The next tighter level, for a left-associative operator's right operand.
fn next(p: Prec) -> Prec {
    match p {
        Prec::Fallback => Prec::Or,
        Prec::Or => Prec::And,
        Prec::And => Prec::Not,
        Prec::Not => Prec::Compare,
        Prec::Compare => Prec::Range,
        Prec::Range => Prec::Sum,
        Prec::Sum => Prec::Product,
        Prec::Product => Prec::Unary,
        Prec::Unary | Prec::Postfix => Prec::Postfix,
    }
}
