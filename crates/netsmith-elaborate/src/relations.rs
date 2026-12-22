//! Relations (page 04): each `==`, `&=`, `?=`, `<=` and `>=` of each instance, with its
//! places resolved and its guard (design 1.4). A case's narrowings are `cases.rs`'s.
//!
//! - One relation per listed statement: `tree::statements` has already listed a `for`'s body
//!   once per element and once for a tail, and a group's block once per member, so `for c in
//!   .input_cap` gives two. A `for` over a question's answer is listed once and expanded here
//!   (`lower::expand`).
//! - `Written::scope` is the statement's block's instance (`Env::scope`): `.input`'s for
//!   `.input: Rail { .voltage &= 12V }`.
//! - A relation through a group whose count waits (02 rule 7) is not built; it goes on the
//!   not-evaluated list.
//!
//! This file belongs to EP4.

use netsmith_semantics::ir::walk::Section;
use netsmith_semantics::ir::{RelOp, Stmt};

use crate::elab::{Cx, Oracle, Placed};
use crate::lower;
use crate::model::{CaseId, IRelation, NotEvaluated, RelId, Written, Yields};

/// Fills `cx.board.relations` from the relations of `stmts` outside cases.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    let branches = lower::Branches::new(cx, stmts);
    for s in stmts {
        if matches!(s.section, Section::Case(_)) {
            continue;
        }
        if matches!(s.stmt, Stmt::Relation(_)) {
            relation(cx, oracle, &branches, s, None);
        }
    }
}

/// Builds the relation `s` (a `Stmt::Relation`) once per instance its binders run over, with
/// `case`, and gives the ids made.
pub(crate) fn relation(
    cx: &mut Cx<'_>,
    oracle: &dyn Oracle,
    stmts: &lower::Branches<'_, '_>,
    s: &Placed<'_>,
    case: Option<CaseId>,
) -> Vec<RelId> {
    let Stmt::Relation(r) = s.stmt else {
        return Vec::new();
    };
    let mut made = Vec::new();
    for env in lower::expand(cx, oracle, &s.env) {
        let left = lower::lower(cx, oracle, &env, &r.left);
        let guard = lower::guard(cx, oracle, stmts, s, &env);
        let right = lower::lower(cx, oracle, &env, &r.right);
        if let Some(why) = left.waits.or(right.waits) {
            cx.board.not_evaluated.push(NotEvaluated {
                scope: env.scope(),
                at: r.at,
                why,
            });
            continue;
        }
        made.push(RelId::new(cx.board.relations.len()));
        cx.board.relations.push(IRelation {
            op: r.op,
            left: left.expr,
            right: right.expr,
            guard,
            case,
            default: (r.op == RelOp::Default).then_some(Yields::InForce),
            written: Written {
                at: r.at,
                text: r.text.clone(),
                scope: env.scope(),
            },
        });
    }
    made
}
