//! Joins become nets (05 4.1–4.5; 06 4.3.1; design 3.2): union-find over the pin nodes by
//! every join's pairs, the chains' terminals (`chains::build`) and every alias, then one
//! [`Net`](crate::model::Net) per set, named by a `.net` narrowing, a default in force, or its
//! first part pin, and marked a boundary when it carries a pin of a bundle the board declares.
//!
//! Rules: 05's two names on one net (row 3 of design 1.2), and 04's two defaults for `.net`.
//!
//! This file belongs to EP2 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};

/// Builds `cx.board.nets` and sets every pin node's `net`.
pub(crate) fn build(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _oracle: &dyn Oracle) {}
