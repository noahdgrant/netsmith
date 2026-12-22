//! Chains, offers, lines, and what a circuit question answers (05 4.4; 07b 4.1–4.3; 10
//! 4.3–4.4). This file belongs to EP0, then EP5 (wave D); EP2 fills `IChain`.

use netsmith_semantics::ids::MemberId;
use netsmith_semantics::source::At;

use super::{IExpr, InstId, LineId, Mult, OfferId, PinId, SlotId};
use crate::choices::ChoiceKey;

/// A chain `~>`, in order: what `chain_start` and `upstream` read.
#[derive(Debug, Clone, PartialEq)]
pub struct IChain {
    pub links: Vec<ChainLink>,
    pub at: At,
    /// The instance whose statement it is.
    pub scope: InstId,
}

/// A link of a chain.
#[derive(Debug, Clone, PartialEq)]
pub enum ChainLink {
    Node(PinId),
    /// A part, entered by its first DC terminal and left by its second.
    Part {
        inst: InstId,
        enter: PinId,
        leave: PinId,
    },
    /// A group: every explicit member and the tail, each between the same two nodes.
    Parallel(Vec<InstId>),
}

/// An offer of one part instance (07b 2).
#[derive(Debug, Clone, PartialEq)]
pub struct IOffer {
    /// The offering part's instance, and the offer's member of it.
    pub part: InstId,
    pub member: MemberId,
    /// Joined, or taken by a declaration (07b 4.2.1).
    pub used: bool,
    pub lines: Vec<LineId>,
}

/// A line of an offer: a pin node that goes on one physical pin of its part (07b 4.2).
#[derive(Debug, Clone, PartialEq)]
pub struct ILine {
    pub offer: OfferId,
    pub node: PinId,
    /// Its `.pin`.
    pub pin_slot: SlotId,
    /// The physical pins it may go on, less those the board joins directly (07b 4.2.3).
    pub candidates: Vec<PinId>,
    /// A constant narrowing of its `.pin`: the pins left, and where it is written.
    pub narrowed: Option<(Vec<PinId>, At)>,
}

/// What a circuit question answers at elaboration (10 4.3).
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// A value, or an expression for the solver (`LineOn`, `Voltage`).
    Expr(IExpr),
    /// A set of instances, each with its multiplicity as the asker sees it (`Mult::within`
    /// the asker's): a part in the same tail member as the asker is one (`ends`,
    /// `parts_on`).
    Insts(Vec<(InstId, Mult)>),
    /// One instance (`board(T)`, `chain_start(T)`).
    Inst(InstId),
    /// Not given (`board(T)` with none, 10 4.3.6).
    Absent,
    /// It waits for these choices; with none, for the nets, which a finished run always has
    /// (the flow asks while the tree grows).
    Pending(Vec<ChoiceKey>),
    /// Nothing to say: an argument that did not resolve to what the question asks about,
    /// whose error is reported.
    Unknown,
}
