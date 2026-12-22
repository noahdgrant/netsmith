//! Checks and acceptances (page 09).
//!
//! WP10 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::ir::Stmt;

/// `check [name:] COND else SEVERITY "MESSAGE"`: a check in `Def::checks`, placed as
/// `Stmt::Check(i)`.
pub(crate) fn lower_check(_lw: &mut Lower<'_>, _stmt: &ast::Check, _out: &mut Vec<Stmt>) {}

/// `accept PATH.NAME "REASON"`: a `Stmt::Accept`.
pub(crate) fn lower_accept(_lw: &mut Lower<'_>, _stmt: &ast::Accept, _out: &mut Vec<Stmt>) {}

/// Checks that check names are unique, and that every acceptance names a check that may be
/// accepted.
pub(crate) fn run(_cx: &mut Cx) {}
