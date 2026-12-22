//! Sets, aggregates and `for` (page 10, 4.2).
//!
//! WP11 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::{Stmt, TExpr};
use crate::source::At;

/// `sum(c in .bulk where c.fitted: c.capacitance)`, typed.
#[allow(dead_code)] // WP11 fills it; WP4 (expr.rs) calls it
pub(crate) fn lower_aggregate(_lw: &mut Lower<'_>, _agg: &ast::Aggregate, at: At) -> TExpr {
    TExpr::error(at)
}

/// `{.uart0, .twim0}`, typed: a set holds one type.
#[allow(dead_code)] // WP11 fills it; WP4 (expr.rs) calls it
pub(crate) fn lower_set(_lw: &mut Lower<'_>, _elems: &[ast::Expr], at: At) -> TExpr {
    TExpr::error(at)
}

/// `for e in S { }`: a `Stmt::For`.
pub(crate) fn lower_for(_lw: &mut Lower<'_>, _stmt: &ast::ForStmt, _out: &mut Vec<Stmt>) {}
