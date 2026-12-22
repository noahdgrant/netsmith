//! The elaborated board: its instance tree, and the tables the other `model/` files define.
//!
//! Every table is a `Vec` and every reference into one is an id, as in the checker's IR. The
//! design is section 2 of `docs/research/elaborate-design.md`. This file belongs to EP0, then
//! EP1 (wave B); each other `model/` file belongs to the package that fills its area.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use netsmith_semantics::ids::{BranchId, DefId, MemberId};
use netsmith_semantics::ir::{Arm, Place, Ty};
use netsmith_semantics::source::At;

pub mod choices;
pub mod nets;
pub mod questions;
pub mod stmts;
pub mod system;
pub mod values;

pub use nets::{Net, NetName, PinNode, PinSource};
pub use questions::{Answer, ChainLink, IChain, ILine, IOffer};
pub use stmts::{
    IAccept, ICase, ICheck, IDc, IExpr, IOrder, IPiece, IRelation, Operand, OrderRowsRef, Written,
    Yields,
};
pub use values::{Design, Slot, ValueClass};

use crate::choices::ChoiceKey;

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
    /// An instance: an index into `Board::insts`. The board itself is `InstId(0)`.
    InstId
);
id!(
    /// A pin node: an index into `Board::pins`.
    PinId
);
id!(
    /// A net: an index into `Board::nets`.
    NetId
);
id!(
    /// A value slot: an index into `Board::slots`.
    SlotId
);
id!(
    /// A value class, the slots joins hold equal: an index into `Board::classes`.
    ClassId
);
id!(
    /// A count variable of a group whose count is a range: an index into `Board::counts`.
    CountId
);
id!(
    /// An instantiated relation: an index into `Board::relations`.
    RelId
);
id!(
    /// An instantiated check: an index into `Board::checks`.
    CheckId
);
id!(
    /// A DC element: an index into `Board::dc`.
    DcId
);
id!(
    /// An order of a part instance or group: an index into `Board::orders`.
    OrderId
);
id!(
    /// A chain: an index into `Board::chains`.
    ChainId
);
id!(
    /// A line of an offer: an index into `Board::lines`.
    LineId
);
id!(
    /// An offer of a part instance: an index into `Board::offers`.
    OfferId
);
id!(
    /// A case: an index into `Board::cases`.
    CaseId
);

impl InstId {
    /// The board's own instance.
    pub const BOARD: InstId = InstId(0);
}

/// An instance's path from the board, with no leading dot: `reg.output_cap[0]`, and
/// `reg.output_cap[1..]` for a group's tail. The board's own path is empty. It is the key of a
/// choice and of the pick lock (13 4.6, 07b 4.2.4), so it is stable from build to build.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct InstPath(pub String);

impl InstPath {
    /// The board's path.
    pub fn root() -> InstPath {
        InstPath(String::new())
    }

    /// This path one member further: `reg` and `ic` give `reg.ic`.
    pub fn member(&self, name: &str) -> InstPath {
        if self.0.is_empty() {
            InstPath(name.to_string())
        } else {
            InstPath(format!("{}.{name}", self.0))
        }
    }

    /// The `i`th explicit member of the group at this path: `reg.output_cap[0]`.
    pub fn index(&self, i: u32) -> InstPath {
        InstPath(format!("{}[{i}]", self.0))
    }

    /// The tail of the group at this path, the members from `lo` on: `reg.output_cap[1..]`.
    pub fn tail(&self, lo: u32) -> InstPath {
        InstPath(format!("{}[{lo}..]", self.0))
    }

    /// The path a choice for the instance at this path is keyed at: this path with every
    /// element's index left out, `regs[0].ic` and `regs[1..].ic` both `regs.ic`. A group's
    /// members are one part from one row (02 rule 5), so whatever is chosen for one of them,
    /// at any depth, is chosen for all.
    pub fn key(&self) -> InstPath {
        let mut out = String::with_capacity(self.0.len());
        let mut depth = 0u32;
        for c in self.0.chars() {
            match c {
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                _ if depth == 0 => out.push(c),
                _ => {}
            }
        }
        InstPath(out)
    }

    /// As a message writes it, from the board with a leading dot: `.reg.ic` (open question 4).
    /// The board's own path is `.`.
    pub fn dotted(&self) -> String {
        format!(".{}", self.0)
    }
}

impl fmt::Display for InstPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One board, elaborated: the tables the solver reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    /// The board's definition (a system's, for a system).
    pub def: DefId,
    /// `insts[0]` is the board.
    pub insts: Vec<Inst>,
    pub pins: Vec<PinNode>,
    pub nets: Vec<Net>,
    pub slots: Vec<Slot>,
    pub classes: Vec<ValueClass>,
    pub counts: Vec<CountVar>,
    /// Every statement `if` and `match` reached, at the instance of its block.
    pub branches: Vec<IBranch>,
    pub relations: Vec<IRelation>,
    pub checks: Vec<ICheck>,
    pub accepts: Vec<IAccept>,
    pub cases: Vec<ICase>,
    pub dc: Vec<IDc>,
    pub orders: Vec<IOrder>,
    pub chains: Vec<IChain>,
    pub offers: Vec<IOffer>,
    pub lines: Vec<ILine>,
    pub not_evaluated: Vec<NotEvaluated>,
    /// Lookups derived from the tables above (finding 11 of the review: a scan per lookup
    /// made elaboration quadratic in the parts).
    pub(crate) lookups: Lookups,
}

/// Lookups derived from a board's tables and the program, kept beside them. They change no
/// answer: two boards with the same tables are equal whatever their lookups hold. They are
/// shareable between threads, so a board's resolve can travel with the build that made it
/// (the pipeline's reset road, #1781).
#[derive(Default)]
pub(crate) struct Lookups {
    /// Each listed branch's index in `Board::branches`, by `(inst, def, branch)`.
    branches: BTreeMap<(InstId, DefId, BranchId), usize>,
    /// `tree::block_chains` of each definition asked for.
    pub chains: Mutex<BTreeMap<DefId, Arc<Vec<Vec<MemberId>>>>>,
}

impl Clone for Lookups {
    fn clone(&self) -> Lookups {
        Lookups {
            branches: self.branches.clone(),
            chains: Mutex::new(
                self.chains
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone(),
            ),
        }
    }
}

impl PartialEq for Lookups {
    fn eq(&self, _: &Lookups) -> bool {
        true
    }
}

impl fmt::Debug for Lookups {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Lookups")
    }
}

impl Board {
    /// A board with nothing in it yet: the tree builder adds `insts[0]`.
    pub fn new(def: DefId) -> Board {
        Board {
            def,
            insts: Vec::new(),
            pins: Vec::new(),
            nets: Vec::new(),
            slots: Vec::new(),
            classes: Vec::new(),
            counts: Vec::new(),
            branches: Vec::new(),
            relations: Vec::new(),
            checks: Vec::new(),
            accepts: Vec::new(),
            cases: Vec::new(),
            dc: Vec::new(),
            orders: Vec::new(),
            chains: Vec::new(),
            offers: Vec::new(),
            lines: Vec::new(),
            not_evaluated: Vec::new(),
            lookups: Lookups::default(),
        }
    }

    pub fn inst(&self, id: InstId) -> &Inst {
        &self.insts[id.index()]
    }

    pub fn pin(&self, id: PinId) -> &PinNode {
        &self.pins[id.index()]
    }

    pub fn net(&self, id: NetId) -> &Net {
        &self.nets[id.index()]
    }

    pub fn slot(&self, id: SlotId) -> &Slot {
        &self.slots[id.index()]
    }

    pub fn class(&self, id: ClassId) -> &ValueClass {
        &self.classes[id.index()]
    }

    /// The instance at `path`, when the tree has one.
    pub fn inst_at(&self, path: &str) -> Option<InstId> {
        self.insts
            .iter()
            .position(|i| i.path.0 == path)
            .map(InstId::new)
    }

    /// The branch `branch` of `def` at `inst`, once the tree has reached it.
    pub fn branch(&self, inst: InstId, def: DefId, branch: BranchId) -> Option<&IBranch> {
        let at = |b: &&IBranch| b.inst == inst && b.def == def && b.branch == branch;
        match self.lookups.branches.get(&(inst, def, branch)) {
            Some(&i) => self.branches.get(i).filter(at),
            // A branch pushed to `branches` without `add_branch` is not indexed.
            None if self.lookups.branches.len() != self.branches.len() => {
                self.branches.iter().find(at)
            }
            None => None,
        }
    }

    /// Lists a branch the tree reached, indexed for `branch`.
    pub(crate) fn add_branch(&mut self, b: IBranch) {
        self.lookups
            .branches
            .insert((b.inst, b.def, b.branch), self.branches.len());
        self.branches.push(b);
    }
}

/// An instance of a definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Inst {
    pub path: InstPath,
    /// Its definition: for a generic member, the chosen provider, or the generic itself when
    /// none is chosen (a `Contract`).
    pub def: DefId,
    /// Its type arguments, substituted (06 4.5.4).
    pub args: Vec<Ty>,
    pub kind: InstKind,
    /// The instance and the member of it this one is, `None` for the board.
    pub parent: Option<(InstId, MemberId)>,
    /// Where the member is declared.
    pub declared: At,
    /// The generic it stands for: for a provider chosen for a generic member, and for a
    /// contract.
    pub stands_for: Option<DefId>,
    /// Declared in a part's `support` section (06 4.1.2).
    pub support: bool,
    /// What each member of `def` is in this instance, by `MemberId`.
    pub members: Vec<Slotted>,
    /// How many instances it stands for: the product of the tails it is inside ([`Mult`]).
    /// Every pin, slot and instance inside it has at least its factors.
    pub mult: Mult,
}

impl Inst {
    /// What the member `member` of `def` is here.
    pub fn member(&self, member: MemberId) -> &Slotted {
        &self.members[member.index()]
    }
}

/// What an instance is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstKind {
    Board,
    Module,
    Part,
    Interface,
    /// An open generic member: an instance of the generic itself (the contract view, 1.3).
    Contract,
    /// An instance an offer offers (07b 2).
    Offer,
    /// A member that takes one instance from an offer (`.status: .u.gpio`, 07b 2).
    Taker,
}

/// What a member is in an instance.
#[derive(Debug, Clone, PartialEq)]
pub enum Slotted {
    Inst(InstId),
    Pin(PinId),
    Value(SlotId),
    Group(Group),
    /// Declared only in an arm that is decided not taken (11 4.3.7).
    Absent(Arm),
    /// Declared only in an arm that is not decided yet.
    Undecided(Arm),
    /// A group whose count is a member with no value yet (02 rule 7): the count's place.
    Waiting(Place),
    /// An optional pin that a part's pin tables do not list and that the part joins to
    /// nothing inside itself: the part does not have it (an IC with no `.en`; gap 10).
    NotGiven,
}

/// Which element of a group a pin node or a value slot is, when its member is a group of
/// pins or of values: `.lanes[2]`, or the tail `.lanes[1..]` (whose `mult` says how many).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Elem {
    Nth(u32),
    /// The tail, the members from this index on.
    Tail(u32),
}

impl Elem {
    /// As a path writes it after the member's name: `[2]`, `[1..]`.
    pub fn suffix(self) -> String {
        match self {
            Elem::Nth(i) => format!("[{i}]"),
            Elem::Tail(lo) => format!("[{lo}..]"),
        }
    }
}

/// A group of members (page 02). Its members are the elements `groups::elements` lists.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// `[0]` to `[lo-1]`: the members that always exist and may be named (02 rule 6).
    pub explicit: Vec<Slotted>,
    /// One representative of the members from `lo` on, when the count may be more than `lo`.
    pub tail: Option<(Box<Slotted>, CountId)>,
    pub count: CountRef,
}

/// A group's count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountRef {
    Fixed(u32),
    /// A range the solver picks in.
    Var(CountId),
    /// A member's value (02 rule 7).
    Member(SlotId),
}

/// How many of a thing there are: the product, over every group tail it is inside, of the
/// members that tail stands for. Each factor is `n - lo`, where `n` is the value of the
/// factor's count variable; the factors run from the outermost tail in.
///
/// One (no factor) is a thing outside every tail. `.stages[1..]` of `.stages: 1..4 x Stage`
/// is `[(#0, 1)]`, `n0 - 1` instances; `.stages[1..].caps[1..]`, where `Stage` has
/// `.caps: 1..3 x Capacitor`, is `[(#0, 1), (#1, 1)]`, `(n0 - 1) * (n1 - 1)` instances. A
/// pin, a slot, a DC element or a net inside such an instance has the same product.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Mult {
    /// The tails it is inside, the outermost first. Empty: one.
    pub factors: Vec<Factor>,
}

/// One factor of a [`Mult`]: a group's tail, the members from `lo` on, `n - lo` of them where
/// `n` is the count variable's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Factor {
    pub count: CountId,
    pub lo: u32,
}

impl Mult {
    /// One thing: outside every tail.
    pub const ONE: Mult = Mult {
        factors: Vec::new(),
    };

    /// The members of one tail, inside no other.
    pub fn tail(count: CountId, lo: u32) -> Mult {
        Mult {
            factors: vec![Factor { count, lo }],
        }
    }

    /// Whether it is one thing, outside every tail.
    pub fn is_one(&self) -> bool {
        self.factors.is_empty()
    }

    /// This multiplicity times one more tail, inside the others.
    pub fn times(&self, count: CountId, lo: u32) -> Mult {
        let mut factors = self.factors.clone();
        factors.push(Factor { count, lo });
        Mult { factors }
    }

    /// This multiplicity as seen from inside `outer`: the factors left once those it shares
    /// with `outer` from the outermost in are taken off. A thing at `[(#0, 1), (#1, 1)]` seen
    /// from `[(#0, 1)]` (another instance of the same tail member) is `[(#1, 1)]`.
    pub fn within(&self, outer: &Mult) -> Mult {
        let shared = self
            .factors
            .iter()
            .zip(&outer.factors)
            .take_while(|(a, b)| a == b)
            .count();
        Mult {
            factors: self.factors[shared..].to_vec(),
        }
    }

    /// The factors two multiplicities share from the outermost in: what a net of pins of both
    /// stands for.
    pub fn shared(&self, other: &Mult) -> Mult {
        let shared = self
            .factors
            .iter()
            .zip(&other.factors)
            .take_while(|(a, b)| a == b)
            .count();
        Mult {
            factors: self.factors[..shared].to_vec(),
        }
    }
}

/// The count of a group whose count is a range: `lo..hi`, `hi` open when `None`.
///
/// A group inside a tail has one count variable for every member the tail stands for: a
/// group's members are identical, one part from one row (02 rule 5), so `.stages[1..].caps`
/// is one count however many stages there are, and `owner` is the tail's representative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountVar {
    /// The instance the group is a member of, and the member.
    pub owner: InstId,
    pub member: MemberId,
    pub lo: u32,
    pub hi: Option<u32>,
    /// A join pairs this group's members with another's `[i]` to `[i]` (05 4.3.3), so their
    /// counts are one: the lowest-numbered count of the groups so joined, which the solver
    /// gives this one's value. `None` when no join ties it (it is its own).
    pub same_as: Option<CountId>,
}

/// A statement `if` or `match` of a definition, at one instance.
#[derive(Debug, Clone, PartialEq)]
pub struct IBranch {
    /// The instance of the block it is written in: the instance whose definition it is, for
    /// a branch of the body; the member's instance for one in a declaration's block, each
    /// member of a group (and its tail) with its own state, since what each is joined to may
    /// differ. A branch in a `for`'s body has one state for every element: the flow makes it
    /// `Either` when they differ.
    pub inst: InstId,
    /// The definition whose `branches` it indexes (a provider runs its generic's body too).
    pub def: DefId,
    pub branch: BranchId,
    pub state: BranchState,
}

/// What the flow says of a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchState {
    /// Not looked at yet.
    Undecided,
    /// Decided before the solve: the arm taken (an `if`'s `then` is 0, its `else` 1).
    Taken(u32),
    /// Either arm may be taken: the solver's (11 4.1.4).
    Either,
    /// Waits for these choices (the contract view).
    Pending(Vec<ChoiceKey>),
}

/// A statement or a group that elaboration could not evaluate, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct NotEvaluated {
    pub scope: InstId,
    pub at: At,
    pub why: Why,
}

/// Why something is on the not-evaluated list.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /// A group whose count is a member that has no value yet (02 rule 7).
    Count(SlotId),
    /// An index of a group that reads a member with no value yet (02 rule 6).
    Index(SlotId),
    /// A question that has no answer on this board.
    Question(netsmith_semantics::ir::Question),
    /// It waits for these choices.
    Pending(Vec<ChoiceKey>),
}
