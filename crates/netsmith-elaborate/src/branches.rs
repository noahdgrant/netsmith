//! Branches whose conditions are known before the solve (11 4.3.5–4.3.7; design 3.4): the
//! final pass that re-evaluates every decided condition, the branch that holds joins or
//! declarations and is left "either", and reads of members declared in an arm not taken.
//!
//! - **Either** (11 4.3.6, the board's half): a branch the final flow leaves to the solver
//!   whose arms hold a join, a chain or a declaration, at any depth. One that waits for a
//!   choice (`Pending`) is not an error: the choice decides it.
//! - **The recheck** (3.4, step 5): a branch decided in a round whose condition the final
//!   flow gives otherwise, as when a part made later states a member whose default the
//!   condition read.
//! - **Absent members** (11 4.3.7; row 8): a place of a listed statement that resolves to a
//!   member declared only in arms not taken. A statement inside such an arm is not listed, so
//!   every such read is from outside the arm.
//!
//! The messages of the first two, and of row 8 for an `if`, await the owner's review (open
//! question 9).
//!
//! Rules: row 8 of design 1.2, and the board half of 11 4.3.6 (open question 9).
//!
//! This file belongs to EP3.

use std::collections::BTreeSet;

use netsmith_semantics::diag::{self, Diagnostic};
use netsmith_semantics::ids::{BranchId, DefId, VariantId};
use netsmith_semantics::ir::{Arm, Place, Stmt, TExpr, Ty, Value};

use crate::elab::{Cx, Oracle, Placed};
use crate::flow::{self, Flow, Guard};
use crate::lower;
use crate::messages;
use crate::model::{BranchState, Design, InstId, SlotId};
use crate::places::{self, Resolved};
use crate::tree;

/// A branch with a join or a declaration that the flow leaves to the solver (11 4.3.6).
pub const CONDITION_UNKNOWN: &str = "11-condition-unknown";
/// A condition decided in a round that the final flow gives otherwise (design 3.4).
pub const CONDITION_CHANGED: &str = "11-condition-changed";
/// A read of a member whose branch is not taken (11 4.3.7; row 8).
pub const BRANCH_NOT_TAKEN: &str = "11-branch-not-taken";

/// Reports the branches the flow cannot decide that must be, the conditions that changed
/// after they were decided, and every read of an absent member.
pub(crate) fn finish(cx: &mut Cx<'_>, stmts: &[Placed<'_>], flow: &Flow) {
    let branches = cx.board.branches.clone();
    let listed = lower::Branches::new(cx, stmts);
    for b in &branches {
        let Some(p) = listed.at(b.def, b.inst, b.branch).next() else {
            continue;
        };
        match &b.state {
            BranchState::Either => either(cx, flow, p),
            BranchState::Taken(k) => {
                let now = flow.branch(&cx.board, b.inst, b.def, b.branch);
                if !matches!(now, BranchState::Undecided) && now != BranchState::Taken(*k) {
                    changed(cx, flow, p);
                }
            }
            _ => {}
        }
    }
    absent_reads(cx, stmts, flow);
}

/// A branch's condition: an `if`'s, or a `match`'s scrutinee.
fn condition(s: &Stmt) -> Option<&TExpr> {
    match s {
        Stmt::If { cond, .. } => Some(cond),
        Stmt::Match { scrutinee, .. } => Some(scrutinee),
        _ => None,
    }
}

/// What an arm holds that a condition the solver decides may not guard: `Some("join")` for
/// a join or a chain, `Some("declaration")` for a declaration, at any depth.
fn structural(list: &[Stmt]) -> Option<&'static str> {
    let mut decl = false;
    for s in list {
        match s {
            Stmt::Join(_) | Stmt::Chain(_) => return Some("join"),
            Stmt::Decl { .. } => decl = true,
            Stmt::If {
                then, otherwise, ..
            } => match structural(then).or(structural(otherwise)) {
                Some("join") => return Some("join"),
                Some(_) => decl = true,
                None => {}
            },
            Stmt::Match { arms, .. } => {
                for (_, body) in arms {
                    match structural(body) {
                        Some("join") => return Some("join"),
                        Some(_) => decl = true,
                        None => {}
                    }
                }
            }
            Stmt::For { body, .. } => match structural(body) {
                Some("join") => return Some("join"),
                Some(_) => decl = true,
                None => {}
            },
            _ => {}
        }
    }
    decl.then_some("declaration")
}

/// The first slot a condition reads that has no value before the solve, as a message names
/// it; the condition as written when it reads none.
fn unknown_read(cx: &mut Cx<'_>, flow: &Flow, p: &Placed<'_>, cond: &TExpr) -> String {
    let reads = flow::reads(cx, flow, &p.env, cond);
    match reads
        .iter()
        .find(|s| !matches!(flow.design(**s), Design::Known(_)))
    {
        Some(s) => messages::slot_path(cx.program, &cx.board, *s),
        None => cx.sources.snippet(cond.at).trim().to_string(),
    }
}

/// A branch left "either" whose arms hold a join or a declaration (11 4.3.6).
fn either(cx: &mut Cx<'_>, flow: &Flow, p: &Placed<'_>) {
    let what = match p.stmt {
        Stmt::If {
            then, otherwise, ..
        } => match (structural(then), structural(otherwise)) {
            (Some("join"), _) | (_, Some("join")) => Some("join"),
            (a, b) => a.or(b),
        },
        Stmt::Match { arms, .. } => {
            let found: Vec<&str> = arms.iter().filter_map(|(_, b)| structural(b)).collect();
            if found.contains(&"join") {
                Some("join")
            } else {
                found.first().copied()
            }
        }
        _ => None,
    };
    let Some(what) = what else { return };
    let Some(cond) = condition(p.stmt) else {
        return;
    };
    let read = unknown_read(cx, flow, p, cond);
    let d = Diagnostic::error(
        CONDITION_UNKNOWN,
        cond.at,
        format!(
            "a {what}'s condition must be known before the solve; `{read}` has no value on this board"
        ),
    );
    if !cx.diagnostics.contains(&d) {
        cx.report(d);
    }
}

/// A condition the final flow gives otherwise than the round that decided it.
fn changed(cx: &mut Cx<'_>, flow: &Flow, p: &Placed<'_>) {
    let Some(cond) = condition(p.stmt) else {
        return;
    };
    let reads = flow::reads(cx, flow, &p.env, cond);
    // The member a narrowing stated after a default the condition read gave way, else the
    // first that is stated at all.
    let stated: Vec<(SlotId, (netsmith_semantics::source::At, bool))> = reads
        .iter()
        .filter_map(|s| flow.stated_at(*s).map(|x| (*s, x)))
        .collect();
    let pick = stated
        .iter()
        .find(|(_, (_, defaulted))| *defaulted)
        .or(stated.first());
    let n = diag::line_of(cx.sources, cond.at);
    let message = match pick {
        Some((s, (at, _))) => format!(
            "the condition at line {n} changes once `{}` is stated at {}; state it where the condition can see it",
            messages::slot_path(cx.program, &cx.board, *s),
            flow::line_words(cx, cond.at, *at),
        ),
        None => match reads.first() {
            Some(s) => format!(
                "the condition at line {n} changes once `{}` is stated; state it where the condition can see it",
                messages::slot_path(cx.program, &cx.board, *s),
            ),
            None => format!(
                "the condition at line {n} changes once its members are stated; state them where the condition can see them"
            ),
        },
    };
    let d = Diagnostic::error(CONDITION_CHANGED, cond.at, message);
    if !cx.diagnostics.contains(&d) {
        cx.report(d);
    }
}

/// The listed statement of the branch `branch` of `def` at `inst`, the instance of its block
/// (for a message: `Branches` is the index of a walk of every branch).
fn branch_stmt<'a, 'p>(
    stmts: &'a [Placed<'p>],
    inst: InstId,
    def: DefId,
    branch: BranchId,
) -> Option<&'a Placed<'p>> {
    stmts.iter().find(|p| {
        p.env.scope() == inst
            && p.def == def
            && matches!(p.stmt, Stmt::If { branch: b, .. } | Stmt::Match { branch: b, .. } if *b == branch)
    })
}

/// Every place of a listed statement that resolves to a member whose arms are not taken.
fn absent_reads(cx: &mut Cx<'_>, stmts: &[Placed<'_>], flow: &Flow) {
    let program = cx.program;
    let mut seen = BTreeSet::new();
    for (i, p) in stmts.iter().enumerate() {
        if flow::guard(program, &cx.board, p) == Guard::NotTaken {
            continue;
        }
        let mut list: Vec<&Place> = Vec::new();
        places::stmt_places(program, p.def, p.stmt, &mut list);
        for place in list {
            let Resolved::Absent { inst, member, arm } =
                places::lookup(program, &cx.board, flow, &p.env, place)
            else {
                continue;
            };
            if !seen.insert((i, inst, member)) {
                continue;
            }
            let message = absent_message(cx, stmts, flow, inst, member, arm);
            let d = Diagnostic::error(BRANCH_NOT_TAKEN, place.at, message);
            if !cx.diagnostics.contains(&d) {
                cx.report(d);
            }
        }
    }
}

/// Row 8's message: the absent member, the branch's scrutinee and the arm's variants, and
/// the variant it is; for an `if`, the condition and whether it is false or true.
fn absent_message(
    cx: &mut Cx<'_>,
    stmts: &[Placed<'_>],
    flow: &Flow,
    inst: InstId,
    member: netsmith_semantics::ids::MemberId,
    arm: Arm,
) -> String {
    let program = cx.program;
    let path = messages::member_path(program, &cx.board, inst, member);
    let def = cx.board.inst(inst).def;
    let p = tree::run_defs(program, def)
        .into_iter()
        .find_map(|d| branch_stmt(stmts, inst, d, arm.branch));
    let Some(p) = p else {
        return format!("`{path}` exists only in a branch that is not taken");
    };
    match p.stmt {
        Stmt::Match {
            scrutinee, arms, ..
        } => {
            let reads = flow::reads(cx, flow, &p.env, scrutinee);
            let scrut = match reads.first() {
                Some(s) => messages::slot_path(program, &cx.board, *s),
                None => cx.sources.snippet(scrutinee.at).trim().to_string(),
            };
            let Ty::Enum(e) = scrutinee.ty else {
                return format!("`{path}` exists only when `{scrut}` is another variant");
            };
            let en = program.enum_(e);
            let bare = |set: &[VariantId]| -> String {
                let names: Vec<&str> = set
                    .iter()
                    .map(|v| en.variants[v.index()].name.as_str())
                    .collect();
                match names.as_slice() {
                    [one] => one.to_string(),
                    many => format!("{{{}}}", many.join(", ")),
                }
            };
            let declared = arms
                .get(arm.arm as usize)
                .map(|(v, _)| v.as_slice())
                .unwrap_or_default();
            let wanted = match declared {
                [one] => format!("{}::{}", en.name, en.variants[one.index()].name),
                _ => format!("{}::{}", en.name, bare(declared)),
            };
            let is = match reads.first().map(|s| flow.design(*s)) {
                Some(Design::Known(Value::Variant(_, v))) => bare(&[v]),
                Some(Design::Known(Value::Variants(_, set))) => {
                    bare(&set.into_iter().collect::<Vec<_>>())
                }
                _ => "another variant".to_string(),
            };
            format!("`{path}` exists only when `{scrut}` is `{wanted}`, and it is `{is}`")
        }
        Stmt::If { cond, .. } => {
            let text = cx.sources.snippet(cond.at).trim().to_string();
            if arm.arm == 0 {
                format!("`{path}` exists only when `{text}`, and it is false")
            } else {
                format!("`{path}` exists only when `{text}` is false, and it is true")
            }
        }
        _ => format!("`{path}` exists only in a branch that is not taken"),
    }
}
