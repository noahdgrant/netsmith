//! `netsmith.toml` (page 13, 4.6): the dependency names, the catalog folder, and the keys
//! that were cut (`environment`, `assembly`).
//!
//! WP1 fills this file. The stubs have their final signatures and do nothing.

use crate::check::{Asts, Cx};

/// What the manifest says, for the passes after it.
#[derive(Debug, Default)]
pub(crate) struct Manifest {}

/// Reads the manifest (when the set has one) into `Cx::manifest`, and reports a cut key.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}
