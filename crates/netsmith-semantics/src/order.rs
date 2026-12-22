//! Order tables (page 07, 4.3): header paths, cell types, `.mpn` always a column and
//! unique, a source on every row, never both rows and `from`.
//!
//! WP8 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Stmt;

/// `order (...) { rows }` or `order (...) from "name"`: `Def::order`.
pub(crate) fn lower_order(_lw: &mut Lower<'_>, _stmt: &ast::Order, _out: &mut Vec<Stmt>) {}
