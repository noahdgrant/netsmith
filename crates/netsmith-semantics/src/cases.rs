//! Cases (page 14, 4.1): only in a board, narrowings only, narrowing something, unique names.
//!
//! - `case NAME { ... }` is a statement of a board's own body (14 4.1.1). Anywhere else (a
//!   module, a system, a declaration's block) it is refused, and its body is not lowered.
//! - Under an `if` or a `match` it is refused too: the design is solved once (14 4.1.2), so a
//!   case cannot hang on a condition. The spec is silent; the message awaits the owner's review.
//! - Its body holds `&=` only, and no narrowing of a line's `.pin`: the pin assignment is the
//!   same in every case (14 4.1.2). `offers.rs` does not walk a case, so that is said once.
//!   Each narrowing lowers as a [`Stmt::Relation`] into [`Case::body`], not into the board's
//!   body, so the base state leaves it out and later stages judge the checks again with the
//!   case's values.
//! - A case with no statement narrows nothing. One whose statements were all refused has its
//!   error already, and gets no second one.
//! - Names are unique in a board ([`run`]); the second is reported, naming the first's line.

use netsmith_syntax::ast::{self, RelationOp, StmtKind};

use crate::body::{self, Lower};
use crate::check::Cx;
use crate::diag::{self, Diagnostic};
use crate::ir::{Case, DefKind, Stmt, Ty};

/// `case backup { ... }` in a module, a system or a declaration's block.
pub const OUTSIDE_BOARD: &str = "14-case-outside-board";
/// `case x { .r ~ .gnd }`: a statement other than a narrowing.
pub const NOT_A_NARROWING: &str = "14-case-not-a-narrowing";
/// `case x { }`.
pub const NARROWS_NOTHING: &str = "14-case-narrows-nothing";
/// `case backup` twice in one board.
pub const CASE_TWICE: &str = "14-case-twice";

// The rule below has no table row: its message awaits the owner's review.

/// `if .x { case y { ... } }`: a case under a condition.
pub const CASE_IN_BRANCH: &str = "14-case-in-branch";
/// `case y { .u.gpio.pin &= .u.p0 }`: a case that narrows a line's `.pin` (14 4.1.2).
pub const NARROWS_PIN: &str = "14-case-narrows-pin";

/// `case NAME { }`: a case in `Def::cases`.
pub(crate) fn lower_case(lw: &mut Lower<'_>, stmt: &ast::Case, _out: &mut Vec<Stmt>) {
    let at = lw.at(stmt.name.span);
    let in_board = lw
        .def
        .is_some_and(|d| lw.cx.program.def(d).kind == DefKind::Board)
        && lw.scope.depth() <= 1
        && !lw.scope.in_function();
    if !in_board {
        lw.cx.report(Diagnostic::error(
            OUTSIDE_BOARD,
            at,
            "only a board states a case: it names a state of the board's supplies",
        ));
        return;
    }
    let Some(def) = lw.def else {
        return;
    };
    let mut inner = Vec::new();
    let mut refused = false;
    for s in &stmt.body.stmts {
        match &s.kind {
            StmtKind::Relation(r) if r.op == RelationOp::Narrow => {
                body::lower_stmt(lw, s, &mut inner);
                if let Some(Stmt::Relation(rel)) = inner.last()
                    && matches!(rel.left.ty, Ty::PartPin(_))
                {
                    let at = rel.at;
                    inner.pop();
                    refused = true;
                    lw.cx.report(Diagnostic::error(
                        NARROWS_PIN,
                        at,
                        "a case cannot narrow a line's `.pin`: the pin assignment is the same in every case",
                    ));
                }
            }
            StmtKind::Error => refused = true,
            kind => {
                refused = true;
                let message = refusal(kind);
                lw.cx
                    .report(Diagnostic::error(NOT_A_NARROWING, lw.at(s.span), message));
            }
        }
    }
    if stmt.body.stmts.is_empty() && !refused {
        lw.cx.report(Diagnostic::error(
            NARROWS_NOTHING,
            at,
            format!("the case `{}` narrows nothing", stmt.name.name),
        ));
    }
    lw.cx.program.defs[def.index()].cases.push(Case {
        name: stmt.name.name.clone(),
        body: inner,
        at,
    });
}

/// Why a statement other than a narrowing has no place in a case. Only the join's message
/// is the spec's (14 Errors); the others await the owner's review.
fn refusal(kind: &StmtKind) -> &'static str {
    match kind {
        StmtKind::Join(_) => "a case holds narrowings only; a join is the same in every case",
        StmtKind::Chain(_) => "a case holds narrowings only; a chain is the same in every case",
        StmtKind::Decl(_) => {
            "a case holds narrowings only; a member is the same in every case: declare it in the board"
        }
        StmtKind::Check(_) | StmtKind::Accept(_) => {
            "a case holds narrowings only; every check of the board is judged again in every case"
        }
        StmtKind::Relation(r) if r.op == RelationOp::Default => {
            "a case holds narrowings only; a case states its value: write `&=`"
        }
        StmtKind::Relation(_) => {
            "a case holds narrowings only; relations are judged in the base state only"
        }
        StmtKind::Case(_) => "a case holds narrowings only; a case cannot hold another case",
        _ => "a case holds narrowings only; write this outside it",
    }
}

/// Checks that case names are unique in every board, and that no case is under a condition.
pub(crate) fn run(cx: &mut Cx) {
    let mut found = Vec::new();
    for def in &cx.program.defs {
        for (i, case) in def.cases.iter().enumerate() {
            let under = def.branches.iter().any(|b| {
                b.at.file == case.at.file
                    && b.at.span.start <= case.at.span.start
                    && case.at.span.end <= b.at.span.end
            });
            if under {
                found.push(Diagnostic::error(
                    CASE_IN_BRANCH,
                    case.at,
                    "a case is a state of the whole board, solved once: write it outside the `if` or `match`",
                ));
            }
            if let Some(first) = def.cases[..i].iter().find(|c| c.name == case.name) {
                let line = diag::line_of(&cx.sources, first.at);
                found.push(Diagnostic::error(
                    CASE_TWICE,
                    case.at,
                    format!(
                        "the board already has a case named `{}` (line {line})",
                        case.name
                    ),
                ));
            }
        }
    }
    for d in found {
        cx.report(d);
    }
}
