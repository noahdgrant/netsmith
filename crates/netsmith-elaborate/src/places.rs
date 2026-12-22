//! Resolving a place of a statement to what it names on this board: a slot, a pin, an
//! instance, a group (design 3.1). It starts at the statement's block, an enclosing block, a
//! binder or a question's answer, maps each step through `Def::inherited` when the step's
//! definition is a generic the instance provides, evaluates an index from the flow, and
//! reads variant data.
//!
//! This file belongs to EP1 (wave B). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ids::{BinderId, EnumId, MemberId};
use netsmith_semantics::ir::{Arm, Place};

use crate::choices::ChoiceKey;
use crate::elab::{Cx, Oracle};
use crate::model::{Group, InstId, Mult, PinId, SlotId};

/// Where a statement's places start.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Env {
    /// The instances of the blocks it is written in, the innermost last: `Base::Block` is the
    /// last, `Base::Outer(k)` the one `k` before it.
    pub blocks: Vec<InstId>,
    /// What each binder of a `for` or an aggregate it is inside is bound to.
    pub binders: Vec<(BinderId, Resolved)>,
}

impl Env {
    /// The body of the instance `inst`.
    #[allow(dead_code)] // EP1 calls it
    pub fn at(inst: InstId) -> Env {
        Env {
            blocks: vec![inst],
            binders: Vec::new(),
        }
    }

    /// The instance whose block it is.
    #[allow(dead_code)] // EP1 calls it
    pub fn scope(&self) -> InstId {
        *self.blocks.last().unwrap_or(&InstId::BOARD)
    }
}

/// What a place names.
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)] // EP1 makes them
pub(crate) enum Resolved {
    Slot(SlotId),
    Pin(PinId),
    Inst(InstId),
    /// An instance with its multiplicity: an element of a set a binder runs over.
    Element(InstId, Mult),
    Group(Group),
    /// A field of a slot of enum type (page 03): `.dielectric.temp_min`.
    Field(SlotId, EnumId, usize),
    /// A member declared only in an arm decided not taken (row 8 of design 1.2).
    Absent {
        inst: InstId,
        member: MemberId,
        arm: Arm,
    },
    /// A member in an arm that is not decided yet.
    Undecided {
        inst: InstId,
        member: MemberId,
        arm: Arm,
    },
    /// Through a group whose count is a member with no value yet (02 rule 7).
    Waiting(Place),
    /// Inside an open generic (the contract view).
    Pending(Vec<ChoiceKey>),
    /// What does not resolve on this board: an error already reported.
    Unresolved,
}

/// What `place`, written in a statement at `env`, names on `cx.board`. An index past a
/// group's end is reported with 02's message, and the place is `Unresolved`.
#[allow(dead_code)] // EP1 calls it
pub(crate) fn resolve(
    _cx: &mut Cx<'_>,
    _oracle: &dyn Oracle,
    _env: &Env,
    _place: &Place,
) -> Resolved {
    Resolved::Unresolved
}
