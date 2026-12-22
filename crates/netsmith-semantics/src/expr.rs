//! Expressions (pages 01, 03, 11): the typing of every expression, conditional expressions
//! and curves. Calls `questions.rs`, `aggregates.rs` and `functions.rs` for what they type.
//!
//! WP4 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::{Stmt, TExpr};

/// The typed expression; `TExpr::error` (with its error reported) when it does not type.
#[allow(dead_code)] // WP4 fills it; every area that reads an expression calls it
pub(crate) fn lower_expr(lw: &mut Lower<'_>, expr: &ast::Expr) -> TExpr {
    TExpr::error(lw.at(expr.span))
}

/// An expression alone, as a statement: only a fragment holds one (`parts_on(.a, Capacitor)`).
pub(crate) fn lower_expr_stmt(_lw: &mut Lower<'_>, _expr: &ast::Expr, _out: &mut Vec<Stmt>) {}
