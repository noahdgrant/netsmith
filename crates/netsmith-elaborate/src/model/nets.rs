//! Pin nodes and nets (05 4.1–4.5). This file belongs to EP0, then EP2 (wave C).

use std::collections::BTreeSet;

use netsmith_semantics::ids::MemberId;
use netsmith_semantics::source::At;

use super::{Elem, InstId, LineId, Mult, NetId, PinId, SlotId};

/// A pin of an instance: a node of the circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct PinNode {
    pub owner: InstId,
    pub member: MemberId,
    pub source: PinSource,
    pub net: NetId,
    /// Its built-in `.current` and `.kind` (12 2.2).
    pub current: SlotId,
    pub kind: SlotId,
    /// Its built-in `.net` (the text of its net's name) and `.pin` (a line's physical pin).
    pub net_name: SlotId,
    pub part_pin: SlotId,
    /// Its element, when its member is a group of pins.
    pub elem: Option<Elem>,
    pub mult: Mult,
}

/// Where a pin node's kind and facts come from.
#[derive(Debug, Clone, PartialEq)]
pub enum PinSource {
    /// A part's pin with a row: the table and the row of the owner's `Def::pins`, and the
    /// packages it exists in (`None`: every package).
    Row {
        table: usize,
        row: usize,
        packages: Option<BTreeSet<String>>,
    },
    /// A part's pin with no row, joined inside the part to one that has one (07 4.1.4).
    Alias(PinId),
    /// A pin of a bundle or a module: a port.
    Port,
    /// A line of an offer (07b 4.2).
    Line(LineId),
    /// A pin of an open generic.
    Contract,
    /// The copper of an area on a net, a `Plane`'s or a `Pour`'s `.copper` (P9 4.8): no part
    /// backs it, it carries no current, and it is no port where current enters (12 4.2 rule 6).
    Area,
}

/// A net: the pins joins connect on one board.
#[derive(Debug, Clone, PartialEq)]
pub struct Net {
    pub pins: Vec<PinId>,
    pub name: NetName,
    /// It carries a pin of a bundle the board declares itself: where current enters the board
    /// (open question 14).
    pub boundary: bool,
    /// How many nets it stands for: the tails all its pins are inside ([`Mult::shared`] of
    /// their multiplicities, with each count the one a join ties it to,
    /// `CountVar::same_as`). A net whose pins are all inside `.stages[1..]` is one net per
    /// stage of the tail, `n - lo` of them; one with a pin outside every tail is one.
    pub mult: Mult,
}

/// A net's name (05 4.5).
#[derive(Debug, Clone, PartialEq)]
pub enum NetName {
    /// A narrowing of a pin's `.net`.
    Given(String, At),
    /// A default in force (`.neg.net ?= "GND"`).
    Default(String, At),
    /// `net-` and the path of its part pin whose path sorts first (05 4.5.4, `naming_pin`).
    Derived(String),
}

impl NetName {
    /// The name's text.
    pub fn text(&self) -> &str {
        match self {
            NetName::Given(s, _) | NetName::Default(s, _) | NetName::Derived(s) => s,
        }
    }
}
