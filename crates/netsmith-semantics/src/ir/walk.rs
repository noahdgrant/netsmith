//! One walk over every place a definition's statements live.
//!
//! A definition holds statements in three sections: its body, a part's `support` section and
//! its cases ([`Section`]). Inside them, statements hold statements in a declaration's block
//! (an offer's block is one too: its member's origin is `Origin::Offer`), the arms of a
//! statement `if` or `match`, and a `for`'s body. A `Stmt::Check(i)` places the check
//! `Def::checks[i]`. [`def`] walks all of them in the order they are written, and calls a
//! [`Visitor`]'s hooks on the way; every hook does nothing by default, and a visitor that
//! leaves out a section or a `for` says so with [`Visitor::section`] or [`Visitor::enter_for`].

use crate::ids::{BinderId, MemberId};
use crate::ir::{Arm, CheckDecl, Def, Stmt, TExpr};

/// Where a list of a definition's statements is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// `Def::body`.
    Body,
    /// `Def::support`, a part's support section.
    Support,
    /// `Def::cases[i].body`.
    Case(usize),
}

/// The hooks of a walk. `'a` is the life of the definition walked, so a visitor may keep
/// references into it.
pub trait Visitor<'a> {
    /// Whether to walk a section; `true` by default.
    fn section(&mut self, _section: Section) -> bool {
        true
    }

    /// After a section that was walked.
    fn leave_section(&mut self, _section: Section) {}

    /// Every statement, before the statements it holds.
    fn stmt(&mut self, _stmt: &'a Stmt) {}

    /// Before a declaration's block.
    fn enter_decl(&mut self, _member: MemberId) {}

    /// After a declaration's block.
    fn leave_decl(&mut self, _member: MemberId) {}

    /// Before an arm of a statement `if` (arm 0 is `then`, 1 the `else`) or `match`;
    /// `branch` is the `Stmt::If` or `Stmt::Match`.
    fn enter_arm(&mut self, _arm: Arm, _branch: &'a Stmt) {}

    /// After an arm.
    fn leave_arm(&mut self, _arm: Arm) {}

    /// Whether to walk a `for`'s body; `true` by default.
    fn enter_for(&mut self, _binder: BinderId, _set: &'a TExpr) -> bool {
        true
    }

    /// After a `for`'s body that was walked.
    fn leave_for(&mut self, _binder: BinderId) {}

    /// The check a `Stmt::Check(index)` places.
    fn check(&mut self, _index: usize, _check: &'a CheckDecl) {}
}

/// Walks every section of a definition: its body, its support section, then its cases.
pub fn def<'a>(d: &'a Def, v: &mut impl Visitor<'a>) {
    section(d, Section::Body, &d.body, v);
    if let Some(support) = &d.support {
        section(d, Section::Support, support, v);
    }
    for (i, case) in d.cases.iter().enumerate() {
        section(d, Section::Case(i), &case.body, v);
    }
}

fn section<'a>(d: &'a Def, s: Section, list: &'a [Stmt], v: &mut impl Visitor<'a>) {
    if v.section(s) {
        stmts(d, list, v);
        v.leave_section(s);
    }
}

/// Walks statements of `d` and everything they hold.
pub fn stmts<'a>(d: &'a Def, list: &'a [Stmt], v: &mut impl Visitor<'a>) {
    for s in list {
        v.stmt(s);
        match s {
            Stmt::Decl { member, block } => {
                v.enter_decl(*member);
                stmts(d, block, v);
                v.leave_decl(*member);
            }
            Stmt::If {
                then,
                otherwise,
                branch,
                ..
            } => {
                for (k, b) in [then, otherwise].into_iter().enumerate() {
                    arm(d, Arm::new(*branch, k), s, b, v);
                }
            }
            Stmt::Match { arms, branch, .. } => {
                for (k, (_, b)) in arms.iter().enumerate() {
                    arm(d, Arm::new(*branch, k), s, b, v);
                }
            }
            Stmt::For { binder, set, body } => {
                if v.enter_for(*binder, set) {
                    stmts(d, body, v);
                    v.leave_for(*binder);
                }
            }
            Stmt::Check(i) => {
                if let Some(c) = d.checks.get(*i) {
                    v.check(*i, c);
                }
            }
            Stmt::Relation(_) | Stmt::Join(_) | Stmt::Chain(_) | Stmt::Accept(_) => {}
            Stmt::Unused(_) => {}
        }
    }
}

fn arm<'a>(d: &'a Def, a: Arm, branch: &'a Stmt, body: &'a [Stmt], v: &mut impl Visitor<'a>) {
    v.enter_arm(a, branch);
    stmts(d, body, v);
    v.leave_arm(a);
}

/// A visitor that calls a function on every statement.
pub struct EachStmt<F>(pub F);

impl<'a, F: FnMut(&'a Stmt)> Visitor<'a> for EachStmt<F> {
    fn stmt(&mut self, s: &'a Stmt) {
        (self.0)(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsmith_syntax::Span;

    use crate::diag::Severity;
    use crate::ids::BranchId;
    use crate::ir::{Case, DefKind, TExprKind, Template, Ty, Value};
    use crate::source::{At, FileId};

    fn at() -> At {
        At::new(FileId(0), Span::new(0, 0))
    }

    fn truth() -> TExpr {
        TExpr {
            kind: TExprKind::Const(Value::Bool(true)),
            ty: Ty::Bool,
            at: at(),
        }
    }

    #[derive(Default)]
    struct Log(Vec<String>);

    impl<'a> Visitor<'a> for Log {
        fn section(&mut self, s: Section) -> bool {
            self.0.push(format!("{s:?}"));
            true
        }
        fn stmt(&mut self, s: &'a Stmt) {
            let word = match s {
                Stmt::Decl { .. } => "decl",
                Stmt::If { .. } => "if",
                Stmt::For { .. } => "for",
                Stmt::Check(_) => "check-stmt",
                Stmt::Unused(_) => "unused",
                _ => "other",
            };
            self.0.push(word.to_string());
        }
        fn enter_arm(&mut self, a: Arm, _: &'a Stmt) {
            self.0.push(format!("arm {}", a.arm));
        }
        fn check(&mut self, i: usize, _: &'a CheckDecl) {
            self.0.push(format!("check {i}"));
        }
    }

    #[test]
    fn it_visits_every_place_statements_live() {
        let mut d = Def::new("P", DefKind::Part, None, at());
        d.checks.push(CheckDecl {
            name: None,
            name_at: None,
            severity: Severity::Note,
            cond: truth(),
            message: Template::default(),
            at: at(),
        });
        d.body = vec![
            Stmt::Decl {
                member: MemberId::new(0),
                block: vec![Stmt::Unused(Vec::new())],
            },
            Stmt::If {
                cond: truth(),
                then: vec![Stmt::Check(0)],
                otherwise: vec![Stmt::For {
                    binder: BinderId::new(0),
                    set: truth(),
                    body: vec![Stmt::Unused(Vec::new())],
                }],
                branch: BranchId::new(0),
            },
        ];
        d.support = Some(vec![Stmt::Unused(Vec::new())]);
        d.cases.push(Case {
            name: "c".into(),
            body: vec![Stmt::Unused(Vec::new())],
            at: at(),
        });
        let mut log = Log::default();
        def(&d, &mut log);
        assert_eq!(
            log.0,
            [
                "Body",
                "decl",
                "unused",
                "if",
                "arm 0",
                "check-stmt",
                "check 0",
                "arm 1",
                "for",
                "unused",
                "Support",
                "unused",
                "Case(0)",
                "unused"
            ]
        );
    }
}
