//! The design-stated value flow (04 4.1, 4.4; 03; design 3.3): per class, the constant
//! narrowings and their intersection, contradictions, the default in force, and the
//! three-valued truth of the branch conditions over them (11 4.1). [`Flow`] is the
//! [`Oracle`] the tree grows by.
//!
//! Rules: rows 1 and 2 of design 1.2, 03's enum contradiction, and 04's two defaults.
//!
//! This file belongs to EP3 (wave C). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ids::{BranchId, DefId};

use crate::elab::{Cx, Oracle, Placed};
use crate::model::{Board, BranchState, Design, InstId, SlotId};

/// What the design states before the solve, for one round of the driver's loop.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flow {}

impl Oracle for Flow {
    fn branch(&self, _: &Board, _: InstId, _: DefId, _: BranchId) -> BranchState {
        BranchState::Undecided
    }

    fn value(&self, _: &Board, _: SlotId) -> Design {
        Design::Either
    }
}

/// Runs the flow over the narrowings and defaults of `stmts` that are unconditional or in
/// taken arms. Contradictions are reported once, in the final round.
pub(crate) fn run(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>]) -> Flow {
    Flow::default()
}

/// Writes what the final flow found into `cx.board.classes` (`narrowed`, `narrowings`,
/// `default`, `from_order`, `design`), once the relations and orders are built.
pub(crate) fn record(_cx: &mut Cx<'_>, _flow: &Flow) {}
