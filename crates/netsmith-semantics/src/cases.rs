//! Cases (page 14, 4.1): only in a board, narrowings only, narrowing something, unique names.
//!
//! WP13 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::ir::Stmt;

/// `case NAME { }`: a case in `Def::cases`.
pub(crate) fn lower_case(_lw: &mut Lower<'_>, _stmt: &ast::Case, _out: &mut Vec<Stmt>) {}

/// Checks that case names are unique in every board.
pub(crate) fn run(_cx: &mut Cx) {}
