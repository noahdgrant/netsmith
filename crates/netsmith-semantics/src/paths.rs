//! Paths (page 02): an `ast::Path` to a [`Place`]; the group and index rules; reaching past
//! a parameter's bound (06 4.5.4).
//!
//! WP3 fills this file. The stubs have their final signatures and do nothing.

use netsmith_syntax::ast;

use crate::body::Lower;
use crate::ir::Place;

/// The place a path names, from the block it is written in; `None` (with its error reported)
/// when it names nothing.
#[allow(dead_code)] // WP3 fills it; every area that reads a path calls it
pub(crate) fn lower_path(_lw: &mut Lower<'_>, _path: &ast::Path) -> Option<Place> {
    None
}
