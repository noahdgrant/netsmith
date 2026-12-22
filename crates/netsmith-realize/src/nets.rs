//! The design's nets (design 4.3): each elaborated net once per index of its multiplicity,
//! with the pads of its part pins, a tail net's derived name taking the copy's path, and the
//! errors of a net name a tail makes several (`messages::NET_TAIL_NAME`) and of two nets of one
//! name (`messages::DUPLICATE_NET`). Nets with no pad are dropped. This file belongs to W2;
//! until it lands it is a stub that makes no net.

use netsmith_core::Net;

use crate::Cx;
use crate::model::PartTable;

/// The nets of the board, sorted by name, each net's pins sorted by part position and pad.
/// Counts each net in `Work::nets`.
pub(crate) fn nets(_cx: &mut Cx<'_>, _table: &PartTable) -> Vec<Net> {
    Vec::new()
}
