//! The block stack (page 02, 2 and 4.1–4.3): where a dotted path starts, the enclosing
//! blocks a bare name is looked up in, and binders.
//!
//! WP3 fills this file. The stubs have their final signatures and do nothing.

use crate::ids::DefId;

/// The blocks around a statement, innermost last.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {}

impl Scope {
    /// The scope at the top of a definition's body (or of a function's, with `None`).
    pub fn new(_def: Option<DefId>) -> Scope {
        Scope {}
    }
}
