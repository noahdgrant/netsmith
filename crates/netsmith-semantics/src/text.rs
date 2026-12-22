//! Message and label templates (page 09; 12 4.1.5): `{expr}`, `{self}` and the text between.
//!
//! WP10 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Template;

/// The typed template of a text.
#[allow(dead_code)] // WP10 fills it and calls it from checks.rs and for `.label`
pub(crate) fn lower_template(_lw: &mut Lower<'_>, _text: &ast::Text) -> Template {
    Template::default()
}
