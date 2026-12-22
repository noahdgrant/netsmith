//! The value search (02; 04 4.3.2, 4.5.1, 4.5.4; 07 4.3.4; 08 4.3–4.4; 09 4.3; design
//! 4.4.1, 4.4.5): static constraints judged once; per group, counts upward and rows fewest
//! first, forward checking that refuses a row only soundly, conflict-directed backjumping, and
//! leaf verification with the cases; under `prefer`, warnings as constraints.
//!
//! This file belongs to P8 (wave D). The stub is its entry point, with its final signature.

use std::collections::BTreeMap;

use netsmith_elaborate::model::{Board, CountId};

use super::coupling::Groups;
use super::domains::Domains;
use crate::Cx;
use crate::dc::netlist::Netlist;
use crate::model::{AtomBox, Graph, Pick};

/// What the search found: a row per order and a value per count, and the box of atoms they
/// give (each cell and count a point, each stated range its own).
#[derive(Debug, Clone, Default)]
pub(crate) struct Found {
    pub picks: Vec<Pick>,
    pub counts: BTreeMap<CountId, u32>,
    pub atoms: AtomBox,
}

/// Searches `board`'s rows and counts. A group with no solution is reported (S4, S6, or the
/// failing constraint's own message) and leaves its orders unpicked.
pub(crate) fn search(
    _cx: &mut Cx<'_>,
    _board: &Board,
    _graph: &Graph,
    _domains: &Domains,
    _netlist: &Netlist,
    _groups: &Groups,
) -> Found {
    Found::default()
}
