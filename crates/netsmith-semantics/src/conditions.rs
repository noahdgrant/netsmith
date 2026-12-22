//! Statement conditionals (page 11, 4.3): lowering a statement `if` and `match`; then, over
//! the program, every variant covered and conditions known before the solve.
//!
//! WP7 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::ir::Stmt;

/// `if c { } else { }`: a `Stmt::If`, with its branch in `Def::branches`.
pub(crate) fn lower_if(_lw: &mut Lower<'_>, _stmt: &ast::IfStmt, _out: &mut Vec<Stmt>) {}

/// `match x { V => { } }`: a `Stmt::Match`, with its branch in `Def::branches`.
pub(crate) fn lower_match(_lw: &mut Lower<'_>, _stmt: &ast::MatchStmt, _out: &mut Vec<Stmt>) {}

/// Checks statement `match` coverage, and that a join's or a declaration's condition is
/// known before the solve (open question 18).
pub(crate) fn run(_cx: &mut Cx) {}
