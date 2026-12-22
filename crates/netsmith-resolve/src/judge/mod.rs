//! The judge (09; 07b 4.3; 12 4.1.5; 14 4.1.4–4.1.6; design 1.4): every check in the base
//! state and in each case, the absolute limits of pins, `accept` and the warnings level, and
//! the rendered labels. This file belongs to P0; its files belong to P9.

pub(crate) mod accept;
pub(crate) mod checks;
pub(crate) mod limits;
pub(crate) mod lower;
pub(crate) mod render;

use netsmith_elaborate::model::Board;
use netsmith_semantics::Diagnostic;

use crate::model::{AtomBox, CaseResult, DcOracle, DcResult, Graph, Judged, Pick, Pins};
use crate::{Cx, Project, Work};

/// The judge's whole pass over one board, as a resolve runs it after the search: the checks
/// in the base state and each case, the absolute limits, the accepts and the verdict, with what
/// it reported and counted. For this crate's tests, which give their own DC and picks (an
/// order with no pick leaves what reads its cells not evaluated).
#[allow(clippy::too_many_arguments)]
pub fn judge_board(
    project: &Project<'_>,
    board: &Board,
    graph: &Graph,
    pins: &Pins,
    atoms: &AtomBox,
    picks: &[Pick],
    dc: &mut dyn DcOracle,
    base: &DcResult,
    cases: &[CaseResult],
) -> (Judged, Vec<Diagnostic>, Work) {
    let mut cx = Cx::new(project, board.def, Work::default());
    let mut judged = checks::judge(&mut cx, board, graph, atoms, picks, dc, cases, None);
    limits::judge(
        &mut cx,
        board,
        graph,
        pins,
        atoms,
        dc,
        base,
        cases,
        &mut judged,
    );
    accept::apply(&mut cx, board, graph, atoms, dc, &mut judged);
    (judged, cx.diagnostics, cx.work)
}
