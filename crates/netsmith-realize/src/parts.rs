//! The design's parts (design 1.3, `Part`; 4.4): each copy's designator, numbered through
//! `netsmith-core` by path within its letters and kept from the lock, its kind, the generics it
//! provides, its value, package and path, and its pins (`pins.rs`). This file belongs to W1;
//! until it lands it is a stub that makes no part.

use netsmith_core::Part;

use crate::Cx;
use crate::model::{Expanded, PartTable};

/// The parts of `expanded`, sorted by the natural order of their paths, and the table of them
/// in the same order. Counts each part in `Work::parts`.
pub(crate) fn parts(_cx: &mut Cx<'_>, _expanded: &[Expanded]) -> (Vec<Part>, PartTable) {
    (Vec::new(), PartTable::default())
}
