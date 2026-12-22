//! DC statements (page 07, 4.2; 14 2): the element, its operands by name and their
//! quantities, one statement per rail, an equation the element already writes.
//!
//! WP8 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Stmt;

/// `dc element(operand: .member, ...)`: a statement in `Def::dc`.
pub(crate) fn lower_dc(_lw: &mut Lower<'_>, _stmt: &ast::Dc, _out: &mut Vec<Stmt>) {}
