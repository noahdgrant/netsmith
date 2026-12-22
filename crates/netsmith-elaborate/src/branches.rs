//! Branches whose conditions are known before the solve (11 4.3.5–4.3.7; design 3.4): the
//! final pass that re-evaluates every decided condition, the branch that holds joins or
//! declarations and is left "either", and reads of members declared in an arm not taken.
//!
//! Rules: row 8 of design 1.2, and the board half of 11 4.3.6 (open question 9).
//!
//! This file belongs to EP3 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Placed};
use crate::flow::Flow;

/// Reports the branches the flow cannot decide that must be, the conditions that changed
/// after they were decided, and every read of an absent member.
pub(crate) fn finish(_cx: &mut Cx<'_>, _stmts: &[Placed<'_>], _flow: &Flow) {}
