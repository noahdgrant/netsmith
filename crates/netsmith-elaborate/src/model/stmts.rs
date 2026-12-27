//! The instantiated statements: relations, checks, accepts, cases, DC elements and orders,
//! with every place resolved (04; 07 4.2–4.3; 09; 14 4.1). This file belongs to EP0, then EP4
//! (wave C).
//!
//! An expression is the statement's with every place resolved, every user function inlined
//! (11 4.5.2) and every aggregate expanded over its set (10 4.2); `lower.rs` makes them. A
//! read of an enum's field (`.dielectric.temp_min`, page 03) is a `Match` over the variants,
//! each arm the variant's value of the field (`Absent` where the variant gives none).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_semantics::Severity;
use netsmith_semantics::ids::{DefId, VariantId};
use netsmith_semantics::ir::{AggKind, BinOp, CurveKind, DcElement, MathFn, RelOp, Value};
use netsmith_semantics::source::At;

use super::{
    CaseId, CheckId, CountId, InstId, InstPath, LineId, Mult, NetId, PinId, RelId, SlotId,
};
use crate::choices::ChoiceKey;

/// A relation of one instance: `left op right`.
#[derive(Debug, Clone, PartialEq)]
pub struct IRelation {
    pub op: RelOp,
    pub left: IExpr,
    pub right: IExpr,
    /// It holds while this is true: the condition of an arm the flow left to the solver (11
    /// 4.1.4), and for a default that narrowings in such arms may replace, the negation of
    /// theirs (`Yields::Unless`).
    pub guard: Option<IExpr>,
    /// A case's narrowing, kept out of the base flow (14 4.1.2).
    pub case: Option<CaseId>,
    /// For a default (`?=`), whether it is in force (04 4.4.1–2); `None` for every other
    /// relation.
    pub default: Option<Yields>,
    pub written: Written,
}

/// Whether a default holds, by the narrowings of its class outside cases (04 4.4.2: any
/// `&=` on a slot of the class states it, constant or reading members).
#[derive(Debug, Clone, PartialEq)]
pub enum Yields {
    /// Nothing states its class: it holds wherever its own `guard` does.
    InForce,
    /// A narrowing that holds on every solve states its class: the default holds nowhere,
    /// and the solver drops it.
    GaveWay,
    /// Only narrowings in arms left to the solver state its class: it holds where none of
    /// them does, which its `guard` already says (the negation of their guards, with its
    /// own).
    Unless(Vec<RelId>),
}

/// Where a statement is written, for messages.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub at: At,
    /// The source text.
    pub text: String,
    /// The instance whose statement it is.
    pub scope: InstId,
}

/// An expression with every place resolved.
#[derive(Debug, Clone, PartialEq)]
pub enum IExpr {
    Const(Value),
    Slot(SlotId),
    Count(CountId),
    /// An optional member that is not given (an IC with no `.en`), or a member declared only
    /// in arms decided not taken. As a term of an `Agg`, a term left out (a `where` that is
    /// false). Never a member that is not decided yet: one whose arm waits for a choice is
    /// `Pending`, one whose arm the solver decides is `Unknown`.
    Absent,
    /// A pin as a value: the right side of a line's `.pin &= .u.pa5` (07b 7.2).
    Pin(PinId),
    Neg(Box<IExpr>),
    Not(Box<IExpr>),
    Bin(BinOp, Box<IExpr>, Box<IExpr>),
    Range(Option<Box<IExpr>>, Option<Box<IExpr>>),
    Tolerance(Box<IExpr>, Box<IExpr>),
    Else(Box<IExpr>, Box<IExpr>),
    Given(Box<IExpr>),
    Math(MathFn, Vec<IExpr>),
    Curve(CurveKind, Vec<(IExpr, IExpr)>),
    CurveRead(Box<IExpr>, Box<IExpr>),
    If(Box<IExpr>, Box<IExpr>, Box<IExpr>),
    Match(Box<IExpr>, Vec<(Vec<VariantId>, IExpr)>),
    /// An aggregate over a set (10 4.2): a term per element that is one, and the term of an
    /// element that stands for several with how many, as the set's owner sees it (its
    /// [`Mult`] seen from the instance the set is of, or from the asker of a question): a
    /// group's tail is one factor, and a part `parts_on` finds inside two tails is two. Where
    /// `m` is the product of `n - lo` over its factors, `sum` adds the tail's term `m` times,
    /// `count` counts it `m` times, and `min`, `max`, `any` and `all` take it only when
    /// `m > 0`. A `where` wraps a term in `If(filter, term, Absent)`, and an `Absent` term is
    /// left out. A set with two such elements (`{.a, .b}` of two groups) has the second as a
    /// term, an `Agg` of its own. With no term and no tail it is the empty set's (10 4.2.5).
    Agg {
        kind: AggKind,
        terms: Vec<IExpr>,
        tail: Option<(Mult, Box<IExpr>)>,
    },
    /// `voltage(.a, .b)`: a node of the DC analysis over two nets.
    Voltage(NetId, NetId),
    /// `up_at(.a)`, `time_at(.a, v)`: nodes of the time engine (14 4.2).
    UpAt(NetId),
    TimeAt(NetId, Box<IExpr>),
    /// `connected(line, pin)`, which waits for the line's assignment.
    LineOn {
        line: LineId,
        pin: PinId,
    },
    /// A text with `{expr}` parts.
    Template(Vec<IPiece>),
    /// Waits for these choices (the contract view). Never empty in a finished run.
    Pending(Vec<ChoiceKey>),
    /// Elaboration has nothing to say of it: what it reads did not resolve (an error is
    /// reported), or the statement waits for a member with no value yet and is on the
    /// not-evaluated list (02 rule 7).
    Unknown,
}

/// A check of one instance (page 09).
#[derive(Debug, Clone, PartialEq)]
pub struct ICheck {
    /// The instance it is of, for `{self}`.
    pub inst: InstId,
    /// The definition whose `checks` it indexes, and the index.
    pub def: DefId,
    pub index: usize,
    pub name: Option<String>,
    pub severity: Severity,
    pub cond: IExpr,
    pub guard: Option<IExpr>,
    pub message: Vec<IPiece>,
    pub at: At,
}

/// A piece of a check's message or a template.
#[derive(Debug, Clone, PartialEq)]
pub enum IPiece {
    Text(String),
    Expr(IExpr),
    /// `{self}`: `Board.path` (09 4.5.2).
    SelfPath(InstPath),
}

/// `accept .reg.no_dcr_limit "reason"`, resolved to the check instances it names.
#[derive(Debug, Clone, PartialEq)]
pub struct IAccept {
    pub checks: Vec<CheckId>,
    pub reason: String,
    /// It accepts while this is true: the condition of an arm around it that the flow left
    /// to the solver (11 4.1.4). `None`: it accepts on every solve.
    pub guard: Option<IExpr>,
    pub at: At,
}

/// `case unplugged { ... }` of one instance: its narrowings, kept out of the base flow (14
/// 4.1.2).
#[derive(Debug, Clone, PartialEq)]
pub struct ICase {
    pub name: String,
    /// The instance whose definition declares it.
    pub inst: InstId,
    /// The board it is on: the root for a board elaborated alone, the member board's
    /// instance in a system, where two boards may each have a case of one name.
    pub board: InstId,
    pub narrowings: Vec<super::RelId>,
    pub at: At,
}

/// A DC element of one part instance, or of a group's representative (07 4.2).
#[derive(Debug, Clone, PartialEq)]
pub struct IDc {
    pub inst: InstId,
    pub element: DcElement,
    /// By the operand's name.
    pub operands: BTreeMap<&'static str, Operand>,
    pub mult: Mult,
    pub at: At,
}

/// An operand of a DC element, resolved.
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Pin(PinId),
    /// A rail, as its two pins by declaration order (checker open question 4).
    Rail {
        pos: PinId,
        neg: PinId,
    },
    Value(SlotId),
    /// A part: a switching regulator's catch diode (07 4.2.3).
    Part(InstId),
    /// An optional operand that is not given.
    Absent,
    /// An optional pin of an open generic (the contract view): a provider may lack it, so
    /// whether it is given waits for these choices.
    Pending(Vec<ChoiceKey>),
}

/// What can be ordered for a part instance or a group (07 4.3; 08).
#[derive(Debug, Clone, PartialEq)]
pub struct IOrder {
    /// The instances one row is picked for: one part, or every member of a group (02 rule 5).
    pub insts: Vec<InstId>,
    /// The definition whose order table it is.
    pub table_of: DefId,
    /// The column slots of each instance, `columns[k]` for `insts[k]`, each by the table's
    /// columns (`None` where a column names no value of that instance). The row picked sets
    /// every instance's cell of a column alike: a group's members are one row (02 rule 5),
    /// and each column slot's class has `from_order` (open question 10).
    pub columns: Vec<Vec<Option<SlotId>>>,
    pub rows: OrderRowsRef,
    /// The pins that exist only in some packages, with those packages (07 4.1.3).
    pub pin_packages: Vec<(PinId, BTreeSet<String>)>,
}

/// Where an order's rows are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderRowsRef {
    /// The rows of `table_of`'s own `order` table.
    Inline,
    /// A family catalog (page 08).
    Catalog(String),
}
