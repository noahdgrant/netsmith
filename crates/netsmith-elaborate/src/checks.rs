//! Checks and accepts (page 09): each check of each instance, with `{self}` its path, and
//! each `accept` resolved to the check instances it names.
//!
//! This file belongs to EP4 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Fills `cx.board.checks` and `cx.board.accepts`.
pub(crate) fn build(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _oracle: &dyn Oracle) {}
