//! Every definition's member table (page 02; 12 2; 07 4.1.1; 07b 2; 06 4.5.4): declared
//! members with their branch, pins declared by pin rows, members declared by offers, members
//! inherited from `provides`, the `Part` members of every part, the built-in members and a
//! parameter's bound members. Also the raw DC terminals of each definition.
//!
//! WP3 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::{Asts, Cx};
use crate::ir::Stmt;

/// Builds every definition's `members` (and `inherited`) from its tree, before any body is
/// lowered.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}

/// `.name: Type { ... }`: a `Stmt::Decl` of the member `run` declared, with its block.
pub(crate) fn lower_decl(
    _lw: &mut Lower<'_>,
    _stmt: &ast::Decl,
    _doc: Option<&ast::Doc>,
    _out: &mut Vec<Stmt>,
) {
}
