//! Value slots and their classes, and what the design states of them (04 4.1, 4.4; 05
//! 4.2.2). This file belongs to EP0, then EP3 (wave C).

use netsmith_semantics::ids::MemberId;
use netsmith_semantics::ir::{Ty, Value};

use super::{ClassId, Elem, InstId, Mult, OrderId, PinId, RelId, SlotId};
use crate::choices::ChoiceKey;

/// A value member of one instance, or a built-in member of one pin node (12 2.2).
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub owner: InstId,
    /// A member of the owner's definition; for a pin's built-in member, a member of
    /// `Builtins::pin`, and `pin` is the pin.
    pub member: MemberId,
    pub pin: Option<PinId>,
    /// Its element, when its member is a group of values.
    pub elem: Option<Elem>,
    /// The member's type, substituted.
    pub ty: Ty,
    pub optional: bool,
    pub class: ClassId,
    pub mult: Mult,
}

/// The slots joins hold equal: the shared, non-`own` value members of interfaces joined whole
/// (05 4.2.2). A slot no join reaches is a class of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueClass {
    pub slots: Vec<SlotId>,
    /// The intersection of its constant narrowings.
    pub narrowed: Option<Value>,
    /// Every `&=` on a slot of it outside cases, constant or reading members, those in arms
    /// left to the solver with their `guard`.
    pub narrowings: Vec<RelId>,
    /// The default in force: none when a narrowing that holds on every solve states the
    /// class (04 4.4.2). When only narrowings in arms left to the solver state it, it is
    /// still here, and holds only where none of them does: its relation's `default` is
    /// `Yields::Unless` and its `guard` says where. Every default on the class's slots is
    /// marked so (`IRelation::default`); a default that gave way is `Yields::GaveWay`.
    pub default: Option<RelId>,
    /// A column of an order: a row's cell may state it (open question 10).
    pub from_order: Option<OrderId>,
    /// What a branch condition reads.
    pub design: Design,
}

impl ValueClass {
    /// A class of the slots `slots` that nothing states yet.
    pub fn new(slots: Vec<SlotId>) -> ValueClass {
        ValueClass {
            slots,
            narrowed: None,
            narrowings: Vec::new(),
            default: None,
            from_order: None,
            design: Design::Either,
        }
    }
}

/// What the design says of a value before the solve (11 4.1).
#[derive(Debug, Clone, PartialEq)]
pub enum Design {
    Known(Value),
    /// The solver's: it may be any value its narrowings leave.
    Either,
    /// Waits for these choices (the contract view, 1.3).
    Pending(Vec<ChoiceKey>),
}
