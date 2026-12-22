//! Pin functions (page 07b; 10 4.4): pools against offers, every line with pins, `.pin`
//! narrowings to pins that are offered, a line joined to its own part's pin, a declaration
//! that takes a fixed offer.
//!
//! WP12 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::check::Cx;
use crate::ir::Stmt;

/// `offer .name: Type { } on Pool`: an offer in `Def::offers` of the member `members::run`
/// declared.
pub(crate) fn lower_offer(
    _lw: &mut Lower<'_>,
    _stmt: &ast::Offer,
    _doc: Option<&ast::Doc>,
    _out: &mut Vec<Stmt>,
) {
}

/// Checks pools against offers, and every `.pin` narrowing.
pub(crate) fn run(_cx: &mut Cx) {}
