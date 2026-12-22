//! `accept` and the verdict (09 4.3.2, 4.6): an accepted finding with its reason, an accept
//! whose checks all hold (`nothing to accept`, awaiting wording), the warnings level, and
//! whether the board passes.
//!
//! This file belongs to P9 (wave D). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::Judged;

/// Applies `board`'s accepts and the project's warnings level to `judged`, and sets its
/// verdict.
pub(crate) fn apply(_cx: &mut Cx<'_>, _board: &Board, _judged: &mut Judged) {}
