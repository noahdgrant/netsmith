//! Absolute limits (07 4.1.6; 07b 4.1.4): each physical pin's `abs_min` and `abs_max` against
//! the operating point, in the base state and in each case.
//!
//! This file belongs to P9 (wave D). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::{CaseResult, DcResult, Judged};

/// Judges `board`'s pins' absolute limits against `dc` and `cases`, adding to `judged`.
pub(crate) fn judge(
    _cx: &mut Cx<'_>,
    _board: &Board,
    _dc: &DcResult,
    _cases: &[CaseResult],
    _judged: &mut Judged,
) {
}
