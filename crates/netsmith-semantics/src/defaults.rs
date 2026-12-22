//! A pass over the program: at most one default (`?=`) per member within a definition
//! (page 04, 4.4.3).
//!
//! WP7 fills this file. The stubs have their final signatures and do nothing.

use crate::check::Cx;

/// Checks every definition's defaults.
pub(crate) fn run(_cx: &mut Cx) {}
