//! Chains (page 05, 4.4): links with DC terminals, groups alone, inline groups.
//!
//! WP6 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Stmt;

/// `.a ~> .x ~> .b`: a `Stmt::Chain`, declaring a member for each inline group.
pub(crate) fn lower_chain(_lw: &mut Lower<'_>, _stmt: &ast::Chain, _out: &mut Vec<Stmt>) {}
