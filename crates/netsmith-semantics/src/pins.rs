//! Pin tables (page 07, 4.1): rows declare pins, packages, one kind per pin across
//! packages, aliases.
//!
//! WP8 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Stmt;

/// `pins "PKG" { rows }`: a table in `Def::pins`, and its pools in `Def::pools`.
pub(crate) fn lower_pins(_lw: &mut Lower<'_>, _stmt: &ast::PinTable, _out: &mut Vec<Stmt>) {}
