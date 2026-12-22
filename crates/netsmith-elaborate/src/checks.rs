//! Checks and accepts (page 09): each check of each instance, with `{self}` its path, and
//! each `accept` resolved to the check instances it names.
//!
//! - A check is of its block's instance (`Env::scope`): `Part`'s checks are of every part,
//!   and `{self}` is that instance (`IPiece::SelfPath`, printed `Board.path` by
//!   `messages::self_path`, 09 4.5.2). Its guard is its arms' (11 4.1.4).
//! - An `accept .x name "reason"` names the checks called `name` of the instance `.x`, or of
//!   each member of the group `.x`, wherever the definition that declares them is (a check of
//!   `Part` is accepted at a part). The checker has refused a name no check has. An accept
//!   in an arm the flow leaves to the solver has that arm's guard, as a check does.
//! - A check through a group whose count waits goes on the not-evaluated list.
//!
//! This file belongs to EP4.

use std::collections::BTreeMap;

use netsmith_semantics::ir::Stmt;
use netsmith_semantics::ir::walk::Section;

use crate::elab::{Cx, Oracle, Placed};
use crate::groups;
use crate::lower;
use crate::model::{CheckId, IAccept, ICheck, InstId, NotEvaluated, Slotted};
use crate::places::{self, Resolved};

/// Fills `cx.board.checks` and `cx.board.accepts`.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    let branches = lower::Branches::new(cx, stmts);
    for s in stmts {
        if matches!(s.section, Section::Case(_)) {
            continue;
        }
        if let Stmt::Check(i) = s.stmt {
            check(cx, oracle, &branches, s, *i);
        }
    }
    // The checks of each (instance, name), in the board's order.
    let mut named: BTreeMap<(InstId, String), Vec<CheckId>> = BTreeMap::new();
    for (k, c) in cx.board.checks.iter().enumerate() {
        if let Some(name) = &c.name {
            named
                .entry((c.inst, name.clone()))
                .or_default()
                .push(CheckId::new(k));
        }
    }
    for s in stmts {
        if let Stmt::Accept(a) = s.stmt {
            let targets = match places::resolve(cx, oracle, &s.env, &a.target) {
                Resolved::Inst(i) | Resolved::Element(i, _) => vec![i],
                Resolved::Group(g) => groups::elements(&g)
                    .into_iter()
                    .filter_map(|(m, _)| match m {
                        Slotted::Inst(i) => Some(i),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let checks = checks_named(&named, &targets, &a.check);
            let guard = lower::guard(cx, oracle, &branches, s, &s.env);
            cx.board.accepts.push(IAccept {
                checks,
                reason: a.reason.clone(),
                guard,
                at: a.at,
            });
        }
    }
}

fn check(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    stmts: &lower::Branches<'_, '_>,
    s: &Placed<'_>,
    i: usize,
) {
    let program = cx.program;
    let decl = &program.def(s.def).checks[i];
    for env in lower::expand(cx, oracle, &s.env) {
        let this = env.scope();
        let guard = lower::guard(cx, oracle, stmts, s, &env);
        let cond = lower::lower(cx, oracle, &env, &decl.cond);
        let (message, waits) = lower::template(cx, oracle, &env, &decl.message, this);
        if let Some(why) = cond.waits.or(waits) {
            cx.board.not_evaluated.push(NotEvaluated {
                scope: this,
                at: decl.at,
                why,
            });
            continue;
        }
        cx.board.checks.push(ICheck {
            inst: this,
            def: s.def,
            index: i,
            name: decl.name.clone(),
            severity: decl.severity,
            cond: cond.expr,
            guard,
            message,
            at: decl.at,
        });
    }
}

/// The checks called `name` of the instances `targets`, in the board's order.
fn checks_named(
    named: &BTreeMap<(InstId, String), Vec<CheckId>>,
    targets: &[InstId],
    name: &str,
) -> Vec<CheckId> {
    let mut out: Vec<CheckId> = targets
        .iter()
        .filter_map(|&i| named.get(&(i, name.to_string())))
        .flatten()
        .copied()
        .collect();
    out.sort();
    out.dedup();
    out
}
