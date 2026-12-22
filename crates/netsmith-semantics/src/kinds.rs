//! What each kind of definition may hold (page 06, 4.1–4.3), and the support section.
//!
//! WP5 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::ir::Stmt;

/// `support { }`: its statements into `Def::support`.
pub(crate) fn lower_support(_lw: &mut Lower<'_>, _stmt: &ast::Support, _out: &mut Vec<Stmt>) {}

/// Checks what every definition holds against its kind.
pub(crate) fn run(_cx: &mut Cx) {}
