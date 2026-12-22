//! Currents and track widths (design 4.7): each net's and pin's current from the DC analysis,
//! the branch currents a source states, and their IPC-2221 widths when a process is given. A
//! net with a pin whose current is not evaluated gets a note (`messages::track_part`). This
//! file belongs to W4; until it lands it is a stub.

use netsmith_core::{Features, Net};

use crate::Cx;
use crate::model::PartTable;

/// Fills `net_widths`, `net_currents`, `pin_currents` and `branch_currents` of `features`, and
/// adds the notes of the nets sized for part of their current to `Cx::notes`.
pub(crate) fn currents(
    _cx: &mut Cx<'_>,
    _table: &PartTable,
    _nets: &[Net],
    _features: &mut Features,
) {
}
