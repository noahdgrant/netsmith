//! DC elements (07 4.2): one per part instance, or per group representative with its
//! multiplicity, its operands resolved to pin nodes, rails, slots or `Absent`.
//!
//! This file belongs to EP4 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle};

/// Fills `cx.board.dc` from the DC statement of every part instance (its own, or the one of a
/// generic it provides).
pub(crate) fn build(_cx: &mut Cx<'_>, _oracle: &dyn Oracle) {}
