//! What the solver works with and gives: ids, the interval and the two bounds of a range, a
//! box of atoms, what an expression is over a box, the DC questions and the [`DcOracle`] that
//! answers them, and the rows a pick is made from. The design is sections 2 and 5 of
//! `docs/research/resolve-design.md`.
//!
//! Every table is a `Vec` and every reference into one is an id, as in the elaborator's
//! model. This file belongs to P0 (and `Pick`'s row fields to the seam's R0), and so does
//! `nodes.rs`; each other `model/` file belongs
//! to the package that fills its area (`quantity.rs` P2, `judged.rs` P9, `lock.rs` P10;
//! `solved.rs` P0).

use std::collections::BTreeSet;

use netsmith_elaborate::model::{DcId, NetId, OrderId, PinId, SlotId};
use netsmith_semantics::FileId;
use netsmith_semantics::ids::{EnumId, VariantId};
use netsmith_semantics::ir::{CurveKind, Supplier, Value};
use netsmith_semantics::source::At;

pub mod judged;
pub mod lock;
pub mod nodes;
pub mod quantity;
pub mod solved;

pub use judged::{Finding, Judged, Origin, Outcome};
pub use lock::{BoardLock, LockedFootprint, LockedPick, SourceLock};
pub use nodes::Node;
pub use quantity::{
    Atom, AtomKind, Constraint, ConstraintOf, Graph, QDef, Quantity, Req, TimeNode,
};
pub use solved::{CaseResult, DcResult, Resolved, TimeAnswer};

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);

        impl $name {
            pub fn new(index: usize) -> Self {
                Self(index as u32)
            }

            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

id!(
    /// A quantity, the slots the aliases of design 2.1 make one: an index into
    /// `Graph::quantities`.
    QId
);
id!(
    /// A stated range, a row's cell, a curve's point, a count, an either value or a driven
    /// pin's state (design 2.1): an index into `Graph::atoms` and into an [`AtomBox`].
    AtomId
);
id!(
    /// A node of the hash-consed DAG of expressions: an index into `Graph::nodes`.
    NodeId
);
id!(
    /// A galvanic network of the DC analysis, cut at its held pairs (design 3.6).
    IslandId
);

/// The line assignment: the physical pin each line of a used offer is put on (07b 4.2).
pub type Pins = std::collections::BTreeMap<netsmith_elaborate::model::LineId, PinId>;

/// A closed interval of reals, `lo..hi`, with an open end as an infinity. Its arithmetic,
/// rounded outward, is `num/interval.rs` (P1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Iv {
    pub lo: f64,
    pub hi: f64,
}

impl Iv {
    /// Every real: what is sure to hold a value nothing bounds.
    pub const ENTIRE: Iv = Iv {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    };
}

/// A value's range over a box of atoms (design 2.2): `outer` is sure to hold every value it
/// takes, and `inner`, the hull of the values it takes at points of the box, is reached. The
/// range is exact when they meet; the gap is the widening 01 4.1 reports.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub outer: Iv,
    /// `None`: no point was evaluated (not evaluated).
    pub inner: Option<Iv>,
}

impl Bounds {
    /// What is known of a value nothing bounds: every real, reached nowhere.
    pub const UNKNOWN: Bounds = Bounds {
        outer: Iv::ENTIRE,
        inner: None,
    };
}

/// A truth over a box, three-valued (11 4.1): true for every point, false for every point,
/// or either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Truth {
    False,
    Either,
    True,
}

/// What an expression is over a box (the evaluator's answer, `eval/expr.rs`).
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    /// A quantity or a number.
    Num(Bounds),
    Truth(Truth),
    /// An enum: the variants it may be.
    Variants(EnumId, BTreeSet<VariantId>),
    /// A text; `None` when it is not known.
    Text(Option<String>),
    /// A curve, each point's x and y.
    Curve(CurveKind, Vec<(Bounds, Bounds)>),
    /// A pin as a value (a line's `.pin`).
    Pin(PinId),
    /// Not given: an optional member with no value, a curve read past its end (11 4.4.3).
    Absent,
    /// Given over part of the box and not given over the rest (design 2.7).
    Partial(Box<Val>),
    /// It waits for these slots, which have no value (04 4.5.1).
    NotEvaluated(Vec<SlotId>),
}

/// The gap between the outer and the inner bound of a value, when it decides a result (01
/// 4.1; design 2.9).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Widening {
    pub outer: Iv,
    pub inner: Iv,
}

/// A relation over a box (design 2.9).
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// The outer bounds satisfy it.
    Holds,
    /// The inner bounds already break it.
    Fails,
    /// The outer bounds break it and the inner bounds do not: it fails, and says by how much
    /// the range was widened.
    Widened(Widening),
    /// It reads a value that has none (04 4.5.1).
    NotEvaluated(Vec<SlotId>),
}

/// What an atom may be in a box: an interval, or for a discrete atom the states left (each an
/// index: a `Bool` is 0 false and 1 true, an enum its `VariantId`, a driven pin 0 low and 1
/// high or released).
#[derive(Debug, Clone, PartialEq)]
pub enum Dom {
    Range(Iv),
    States(BTreeSet<u32>),
}

/// A box: each atom's domain, by [`AtomId`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AtomBox {
    pub doms: Vec<Dom>,
}

/// A point of a box: each atom's value, by [`AtomId`]; a discrete atom's is its state's index.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AtomPoint {
    pub values: Vec<f64>,
}

/// A quantity the DC analysis answers (design 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DcQ {
    /// `voltage(.a, .b)`: from the first net to the second.
    Voltage(NetId, NetId),
    /// A physical pin's `.current`, positive into the part (12 2.2).
    PinCurrent(PinId),
    /// An element's `current:` operand.
    Current(DcId),
    /// An element's `drop:` operand.
    Drop(DcId),
}

/// What the evaluator asks the DC analysis (design 5): P6 answers over ranges; until then
/// [`NoDc`] knows nothing. It is here so that the evaluator (P1, P3) and DC (P4, P6) are built
/// side by side.
pub trait DcOracle {
    /// `q` over the box `sub`.
    fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> Bounds;
    /// `q` at one point of the box.
    fn at(&mut self, q: DcQ, point: &AtomPoint) -> f64;
    /// The atoms `q` depends on, in id order; `None` when not known, and then the evaluator
    /// takes it to read every ranged atom of the box (design 2.4). P6 says which (design
    /// 3.6), so the monotonicity test and the splitting see an atom no DC quantity reads.
    fn depends(&mut self, _q: DcQ) -> Option<Vec<AtomId>> {
        None
    }
    /// The work units the oracle has done so far (its point solves): a value's budget counts
    /// them with the evaluator's own (`eval::exact`), so a value read through DC keeps it.
    fn spent(&self) -> u64 {
        0
    }
}

/// A DC oracle that knows nothing: every quantity is [`Bounds::UNKNOWN`], and every point
/// value is not a number. For the evaluator's tests before P6.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDc;

impl DcOracle for NoDc {
    fn bounds(&mut self, _: DcQ, _: &AtomBox) -> Bounds {
        Bounds::UNKNOWN
    }

    fn at(&mut self, _: DcQ, _: &AtomPoint) -> f64 {
        f64::NAN
    }
}

/// Where a row is: in its order table, or in a catalog file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowRef {
    /// The `i`th row of the order table of the order's `table_of`.
    Inline(usize),
    /// A row of a catalog file, by the file and its 1-based line.
    Catalog { file: FileId, line: usize },
}

/// A row an order may pick (07 4.3; 08 4.1): its cells by the table's columns (`None` for an
/// empty cell), its source and its offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub at: RowRef,
    pub cells: Vec<Option<Value>>,
    pub source: String,
    pub suppliers: Vec<Supplier>,
    /// Where it is written, for an inline row.
    pub written: Option<At>,
}

/// The row picked for an order, with its identity (manufacturer and `.mpn`, as the lock keeps
/// it), and what the design stage reads of the row: its cells, its source and its offers.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub order: OrderId,
    pub row: RowRef,
    pub manufacturer: Option<String>,
    pub mpn: String,
    /// The row's cells by the table's columns (`IOrder::columns`), `None` for an empty cell.
    pub cells: Vec<Option<Value>>,
    /// The row's recorded source (`data/jlcpcb/README.md`; 08 4.1).
    pub source: String,
    /// The row's offers, in the row's order (page 08).
    pub suppliers: Vec<Supplier>,
}
