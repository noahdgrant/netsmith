//! Relations (page 04): each `==`, `&=`, `?=`, `<=` and `>=` of each instance, with its
//! places resolved and its guard (design 1.4). A case's narrowings are `cases.rs`'s.
//!
//! This file belongs to EP4 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Fills `cx.board.relations` from the relations of `stmts`.
pub(crate) fn build(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _oracle: &dyn Oracle) {}
