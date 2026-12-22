//! User functions (page 11, 4.5): signatures, bodies, purity, recursion, and their calls.
//!
//! WP9 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::{Asts, Cx};
use crate::ir::TExpr;
use crate::source::At;

/// Lowers every function's signature and body into `Program::fns`, and checks that none
/// reads a member or calls itself.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}

/// A call of a user function by name, typed against its signature; `None` when `name` is not
/// a user function in scope.
#[allow(dead_code)] // WP9 fills it; WP4 (expr.rs) calls it
pub(crate) fn lower_call(
    _lw: &mut Lower<'_>,
    _name: &ast::Ident,
    _args: &[ast::Expr],
    _at: At,
) -> Option<TExpr> {
    None
}
