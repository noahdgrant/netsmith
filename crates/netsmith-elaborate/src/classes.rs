//! Value classes (05 4.2.2; design 3.3): a slot of an interface's shared value member unions
//! with the same member of each interface it is joined whole to (`Join::interfaces`), at
//! every depth, less `own`. `.net` slots take their net as their class; `.pin` slots stay per
//! line.
//!
//! This file belongs to EP3 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Placed};

/// Builds `cx.board.classes` and sets every slot's `class`, from the joins of `stmts`.
pub(crate) fn build(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>]) {}
