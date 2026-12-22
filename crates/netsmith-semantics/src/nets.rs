//! Nets (page 05): a net named with `&=` only in a board, and `unused`.
//!
//! WP6 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::ir::Stmt;

/// `unused .x`: a `Stmt::Unused`.
pub(crate) fn lower_unused(_lw: &mut Lower<'_>, _stmt: &ast::Unused, _out: &mut Vec<Stmt>) {}

/// Checks that only a board names a net.
pub(crate) fn run(_cx: &mut Cx) {}
