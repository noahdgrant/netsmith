//! Enums (page 03): their fields and variants, and the lookup of a variant.
//!
//! WP4 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast::Ident;

use crate::check::{Asts, Cx};
use crate::ids::{EnumId, VariantId};

/// Lowers every enum's fields and variants into `Program::enums`.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}

/// The variant `name` of `e`, or its error (with "did you mean") reported.
#[allow(dead_code)] // WP4 fills it and calls it from expr.rs
pub(crate) fn variant(_cx: &mut Cx, _e: EnumId, _name: &Ident) -> Option<VariantId> {
    None
}
