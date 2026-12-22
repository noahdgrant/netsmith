//! Systems (06 4.7; 10 4.3.5; 12 4.3.2): each member board elaborated on its own, and the
//! system's joins and mates as links between them; no net crosses a board.
//!
//! This file belongs to EP7 (wave E). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ir::DefKind;

use crate::elab::Cx;

/// Whether the unit is a system.
pub(crate) fn is_system(cx: &Cx<'_>) -> bool {
    cx.program.def(cx.unit).kind == DefKind::System
}

/// Elaborates the system `cx.unit` into `cx.system`.
pub(crate) fn build(_cx: &mut Cx<'_>) {}
