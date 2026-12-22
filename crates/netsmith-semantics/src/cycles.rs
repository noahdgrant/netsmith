//! A definition that contains itself (page 06, 4.7).
//!
//! WP5 fills this file. The stubs have their final signatures and do nothing.

use crate::check::Cx;

/// Checks that no definition contains itself through its members.
pub(crate) fn run(_cx: &mut Cx) {}
