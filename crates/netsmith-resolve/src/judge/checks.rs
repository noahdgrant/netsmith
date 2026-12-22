//! Checks (09 4.1–4.5; 14 4.1.4–4.1.6): each `ICheck` judged in the base state and again in
//! each case, where only `voltage(...)` and the pins' currents take the case's values and a
//! check that reads an off net is not judged; with the values its condition reads, and row J1
//! (`messages::CHECK`).
//!
//! This file belongs to P9 (wave D). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;

use crate::Cx;
use crate::model::{AtomBox, CaseResult, DcOracle, Graph, Judged};

/// Judges `board`'s checks over the picks' box `atoms`, in the base state through `dc` and
/// in each of `cases`.
pub(crate) fn judge(
    _cx: &mut Cx<'_>,
    _board: &Board,
    _graph: &Graph,
    _atoms: &AtomBox,
    _dc: &mut dyn DcOracle,
    _cases: &[CaseResult],
) -> Judged {
    Judged {
        findings: Vec::new(),
        ok: true,
    }
}
