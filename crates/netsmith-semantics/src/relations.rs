//! Relations (page 04): lowering, the two sides' agreement in type, and the left side's
//! shape (one member for `&=`, `?=`, `==`).
//!
//! WP4 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Stmt;

/// `&=`, `==`, `<=`, `>=`, `?=`: a `Stmt::Relation`.
pub(crate) fn lower_relation(_lw: &mut Lower<'_>, _stmt: &ast::Relation, _out: &mut Vec<Stmt>) {}
