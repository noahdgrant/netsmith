//! Cases (14 4.1): each case's narrowings, kept out of the base flow (14 4.1.2).
//!
//! This file belongs to EP4 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Fills `cx.board.cases`, and the relations of their narrowings with their `case`.
pub(crate) fn build(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _oracle: &dyn Oracle) {}
