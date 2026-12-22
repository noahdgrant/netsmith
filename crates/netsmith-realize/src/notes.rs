//! The source's own writing the drawing may show (design 4.6): the doc comments of the members
//! and definitions of the board, and its `==` relations with their results. This file belongs
//! to W3; until it lands it is a stub.

use netsmith_core::Note;

use crate::Cx;
use crate::model::PartTable;

/// The notes of the board, in source order.
pub(crate) fn notes(_cx: &mut Cx<'_>, _table: &PartTable) -> Vec<Note> {
    Vec::new()
}
