//! A part's pins (design 1.3, `PartPin`; 3): the rows of the pin table for its package, in
//! table order, each with its datasheet name, its pads, its kind and the function of the line
//! on it. A pin its package lacks is left out. `power_flow` is the graph's (`graph.rs`). This
//! file belongs to W1; until it lands it is a stub that gives no pin.

use netsmith_core::PartPin;

use crate::Cx;
use crate::model::{Expanded, RowPin};

/// The pins of the copy `part`, as the design lists them, and the same pins for the table.
/// Counts each pin in `Work::pins`.
#[allow(dead_code)] // parts.rs calls it
pub(crate) fn pins(_cx: &mut Cx<'_>, _part: &Expanded) -> (Vec<PartPin>, Vec<RowPin>) {
    (Vec::new(), Vec::new())
}
