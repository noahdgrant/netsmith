//! Joins (page 05, 4.1–4.3): pin to pin, whole interfaces of one kind, ports of different
//! kinds matched by name with a map and `except`. The checker computes the pairs.
//!
//! WP6 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Stmt;

/// `.a ~ .b`: a `Stmt::Join` with its pairs.
pub(crate) fn lower_join(_lw: &mut Lower<'_>, _stmt: &ast::Join, _out: &mut Vec<Stmt>) {}
