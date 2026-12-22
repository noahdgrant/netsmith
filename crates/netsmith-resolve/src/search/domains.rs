//! Finite domains (07 4.3; 08 4.1–4.4; 12 4.1.4; design 4.4.2–4.4.3): each order's rows, from
//! its inline table or its catalog (`load_rows`), filtered by the board's column narrowings
//! (a text, enum or `Bool` cell equal, a range cell inside) and by the packages a joined pin
//! needs, in the project's order of preference (the lock, the preferred list, the channel's
//! class, the file); and row S7, a fitted part with no `.mpn` (`messages::NO_MPN`).
//!
//! This file belongs to P5 (wave C). The stubs are its entry points, with their final
//! signatures.

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::Graph;

/// Each order's rows left, in the order of preference.
#[derive(Debug, Clone, Default)]
pub(crate) struct Domains {}

/// The domains of `board`'s orders.
pub(crate) fn domains(_cx: &mut Cx<'_>, _board: &Board, _graph: &Graph) -> Domains {
    Domains::default()
}

/// Reports every fitted part with no order table and no `.mpn` (S7): static, before the
/// search.
pub(crate) fn check_mpn(_cx: &mut Cx<'_>, _board: &Board) {}
