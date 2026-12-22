//! The circuit questions (page 10; 14 4.2): `connected`, `voltage`, `parts_on`, `ends`,
//! `chain_start`, `upstream`, `board`, `used`, `up_at` and `time_at`.
//!
//! WP11 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::TExpr;
use crate::source::At;

/// A call of a question by name, typed; `None` when `name` is not a question.
#[allow(dead_code)] // WP11 fills it; WP4 (expr.rs) calls it
pub(crate) fn lower_question(
    _lw: &mut Lower<'_>,
    _name: &ast::Ident,
    _args: &[ast::Expr],
    _at: At,
) -> Option<TExpr> {
    None
}
