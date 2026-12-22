//! `accept` and the verdict (09 4.3.2, 4.6): an accepted finding with its reason, an accept
//! whose checks all hold (`nothing to accept`, awaiting wording), the warnings level, and
//! whether the board passes.
//!
//! - **An accept** marks every finding of its checks that fails, in the base state and in
//!   every case, accepted with its reason and its place (09 4.6.3); while its guard is false
//!   it accepts nothing. A guard that may be true or false over the box leaves the accept not
//!   settled: its findings stay, and a warning says so ([`NOT_SETTLED`]), since accepting
//!   them would pass a point where the guard is false. Only a warning or a note is accepted: the checker refuses an accept
//!   of an error (09 4.6.2).
//! - **Nothing to accept** (09 4.6.4): an accept none of whose checks fails anywhere (and none
//!   is not evaluated) is a warning, [`NOTHING_TO_ACCEPT`].
//! - **The warnings level** (09 4.3.2): under `error` a warning left is an error; under
//!   `report` and `prefer` it is listed. A note fails nothing.
//! - **The diagnostics:** each finding that fails is reported at its severity with its message
//!   (rule [`messages::CHECK`], or the tool's rule), the values it reads as related notes; an
//!   accepted one is a note ([`ACCEPTED`]). A check not evaluated is listed in the findings
//!   only.
//! - **The verdict:** the board passes when no finding is left that fails as an error.
//!
//! Messages of this file that await the owner's review:
//! - [`NOTHING_TO_ACCEPT`]: ``nothing to accept: `.reg.no_dcr_limit` holds``;
//! - [`ACCEPTED`]: ``<the check's message>; accepted (line 12): <the reason>``;
//! - [`NOT_SETTLED`]: ``the accept of `.reg.no_dcr_limit` is not settled: its guard may be true
//!   or false, so it accepts nothing``.
//!
//! This file belongs to P9.

use netsmith_elaborate::model::{Board, CheckId, IExpr};
use netsmith_semantics::{Diagnostic, Severity, Sources};

use super::lower::{self, Lower};
use crate::eval::judge_rel;
use crate::model::{AtomBox, DcOracle, Finding, Graph, Judged, Origin, Outcome, Verdict};
use crate::{Cx, WarningLevel, messages};

/// The rule of an accept whose checks all hold (awaiting the owner's review).
pub const NOTHING_TO_ACCEPT: &str = "09-nothing-to-accept";
/// The rule of an accepted finding's note (awaiting the owner's review).
pub const ACCEPTED: &str = "09-accepted";
/// The rule of an accept whose guard may be true or false (a warning, awaiting the owner's
/// review).
pub const NOT_SETTLED: &str = "09-accept-not-settled";

/// Applies `board`'s accepts and the project's warnings level to `judged`, reports its
/// findings and sets its verdict. An accept's guard is judged over the picks' box `atoms`.
pub(crate) fn apply(
    cx: &mut Cx<'_>,
    board: &Board,
    graph: &Graph,
    atoms: &AtomBox,
    dc: &mut dyn DcOracle,
    judged: &mut Judged,
) {
    let sources = cx.sources();
    let sub = lower::full_box(graph, atoms);
    let mut lower = Lower::new(board, graph, None);
    for accept in &board.accepts {
        // Its guard: true over the whole box accepts, false over the whole box accepts
        // nothing, and anything else leaves the accept not settled.
        let mut settled = true;
        if let Some(g) = &accept.guard {
            let node = lower.expr(g);
            let holds = judge_rel::check_truth(cx, &lower.graph, node, &sub, dc) == Verdict::Holds;
            if !holds {
                let not = lower.expr(&IExpr::Not(Box::new(g.clone())));
                if judge_rel::check_truth(cx, &lower.graph, not, &sub, dc) == Verdict::Holds {
                    continue;
                }
                settled = false;
            }
        }
        let mine = |f: &Finding| matches!(f.origin, Origin::Check(c) if accept.checks.contains(&c));
        let mut any = false;
        let mut left = false;
        for f in judged.findings.iter_mut().filter(|f| mine(f)) {
            any = true;
            if f.outcome == Outcome::Fails && f.severity != Severity::Error {
                if settled {
                    f.outcome = Outcome::Accepted {
                        reason: accept.reason.clone(),
                        at: accept.at,
                    };
                } else {
                    left = true;
                }
            }
        }
        if left && let Some(&first) = accept.checks.first() {
            judged.findings.push(Finding {
                origin: Origin::Tool(NOT_SETTLED),
                case: None,
                severity: Severity::Warning,
                outcome: Outcome::Fails,
                message: format!(
                    "the accept of {} is not settled: its guard may be true or false, so it \
                     accepts nothing",
                    names(board, &accept.checks)
                ),
                values: Vec::new(),
                widened: None,
                at: accept.at,
                inst: board.inst(board.checks[first.index()].inst).path.clone(),
            });
        }
        if !any && let Some(&first) = accept.checks.first() {
            let verb = if accept.checks.len() == 1 {
                "holds"
            } else {
                "hold"
            };
            judged.findings.push(Finding {
                origin: Origin::Check(first),
                case: None,
                severity: Severity::Warning,
                outcome: Outcome::NothingToAccept,
                message: format!("nothing to accept: {} {verb}", names(board, &accept.checks)),
                values: Vec::new(),
                widened: None,
                at: accept.at,
                inst: board.inst(board.checks[first.index()].inst).path.clone(),
            });
        }
    }
    let level = cx.project.prefs.warnings;
    let mut ok = true;
    let mut diagnostics = Vec::new();
    for f in &judged.findings {
        let Some(d) = diagnostic(sources, f, level) else {
            continue;
        };
        if d.severity == Severity::Error {
            ok = false;
        }
        diagnostics.push(d);
    }
    for d in diagnostics {
        if !cx.diagnostics.contains(&d) {
            cx.report(d);
        }
    }
    judged.ok = ok;
}

/// The checks of an accept as its messages name them: `` `.a`, `.b` ``.
fn names(board: &Board, checks: &[CheckId]) -> String {
    let names: Vec<String> = checks
        .iter()
        .map(|&c| format!("`{}`", check_path(board, c)))
        .collect();
    names.join(", ")
}

/// A check's path as an accept names it: `.reg.no_dcr_limit`, or its instance's path with
/// the check's place for a check with no name.
fn check_path(board: &Board, c: CheckId) -> String {
    let check = &board.checks[c.index()];
    let inst = messages::inst_path(board, check.inst);
    match &check.name {
        Some(name) if inst == "." => format!(".{name}"),
        Some(name) => format!("{inst}.{name}"),
        None => inst,
    }
}

/// The diagnostic of a finding, at the warnings level `level`: none for a check not
/// evaluated.
fn diagnostic(sources: &Sources, f: &Finding, level: WarningLevel) -> Option<Diagnostic> {
    let rule = match f.origin {
        Origin::Check(_) => messages::CHECK,
        Origin::Relation(_) => messages::BOUND,
        Origin::Tool(rule) => rule,
    };
    let (severity, rule, message) = match &f.outcome {
        Outcome::NotEvaluated { .. } => return None,
        Outcome::Fails => {
            let severity = match (f.severity, level) {
                (Severity::Warning, WarningLevel::Error) => Severity::Error,
                (s, _) => s,
            };
            (severity, rule, f.message.clone())
        }
        Outcome::Accepted { reason, at } => (
            Severity::Note,
            ACCEPTED,
            format!(
                "{}; accepted {}: {reason}",
                f.message,
                messages::line(sources, f.at, *at)
            ),
        ),
        Outcome::NothingToAccept => (Severity::Warning, NOTHING_TO_ACCEPT, f.message.clone()),
    };
    let mut d = Diagnostic::error(rule, f.at, message);
    d.severity = severity;
    if f.outcome == Outcome::Fails {
        for (path, value) in &f.values {
            d = d.with_related(f.at, format!("{path} is {value}"));
        }
    }
    Some(d)
}
