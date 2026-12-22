//! Time (14 4.2; design 3.9): `up_at` and `time_at` over the power tree, from each source's
//! `rise`, each regulator's input, enable, `enable_delay` and `soft_start`, and the RC of a
//! pull-up; or not given, with the reason a check that reads it is not evaluated for.
//!
//! This file belongs to P7 (wave D). The stub is its entry point, with its final signature.

use std::collections::BTreeMap;

use netsmith_elaborate::model::{Board, NetId};

use crate::Cx;
use crate::dc::netlist::Netlist;
use crate::model::{AtomBox, Graph, TimeAnswer};

/// When each net of the power tree is up, over the picks' box `atoms`.
pub(crate) fn times(
    _cx: &mut Cx<'_>,
    _board: &Board,
    _graph: &Graph,
    _netlist: &Netlist,
    _atoms: &AtomBox,
) -> BTreeMap<NetId, TimeAnswer> {
    BTreeMap::new()
}
