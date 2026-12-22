//! The nearest rows and providers (design 4.4.6, 4.2): each refused row's worst constraint as
//! a normalised violation, ranked ascending, ties by row order, up to three; and the messages
//! of rows S4 and S6 (`messages::NO_ORDER_CODE`, `messages::NO_ROW`).
//!
//! This file belongs to P8 (wave D). The stub is its entry point, with its final signature.

use crate::model::RowRef;

/// A row the search refused, by how far its worst constraint is broken, and that
/// constraint's own message (S1 or S2 form).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refusal {
    pub row: RowRef,
    pub violation: f64,
    pub why: String,
}

/// The `k` nearest of `refusals`, nearest first.
#[allow(dead_code)] // P8 fills it and calls it, and P10 ranks providers by it
pub(crate) fn nearest(_refusals: Vec<Refusal>, _k: usize) -> Vec<Refusal> {
    Vec::new()
}
