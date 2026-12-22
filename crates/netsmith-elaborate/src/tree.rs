//! The instance tree (06 4; 02; 07b 2; the contract view of design 1.3): one instance per
//! part, module, interface, offer, taker and `support` part, at every depth, with type
//! arguments put in and inherited members mapped (3.1). It also walks the statements of every
//! instance for the other areas ([`statements`]).
//!
//! This file belongs to EP1 (wave B). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Builds the tree of `cx.unit`: `insts[0]` for the board, and every member under it that is
/// declared in no arm or in an arm `oracle` says is taken. A generic member becomes its
/// chosen provider (`choices::provider`), or else its contract; a member in an arm that is not
/// decided is `Slotted::Undecided`. Every branch reached is listed in `Board::branches`.
pub(crate) fn build(cx: &mut Cx<'_>, _oracle: &dyn Oracle) {
    cx.board = crate::model::Board::new(cx.unit);
}

/// Instantiates the members and branches of every arm `oracle` now decides that was
/// undecided, and marks the members of the arms not taken `Slotted::Absent`. Whether any
/// branch changed.
pub(crate) fn decide(_cx: &mut Cx<'_>, _oracle: &dyn Oracle) -> bool {
    false
}

/// Every statement of every instance, in the board's depth-first order of declaration: each
/// instance's own definition's body, the bodies of the generics it provides (06 4.4.1), its
/// `support` section and its cases, and in them each declaration's block (against the new
/// member, with the enclosing instance as `Outer(1)`), each arm that is taken or undecided
/// (with its arms), and each `for` once per element of its set and once for a tail (with its
/// binder bound). A statement in an arm decided not taken is not listed.
pub(crate) fn statements<'p>(_cx: &Cx<'p>) -> Vec<Placed<'p>> {
    Vec::new()
}
