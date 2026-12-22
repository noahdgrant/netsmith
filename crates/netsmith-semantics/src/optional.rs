//! A pass over the program: `optional` (page 04, 4.5): a member read bare, `given` and
//! `else` on a member that is not optional, `optional` on a pin or a part.
//!
//! WP7 fills this file. The stubs have their final signatures and do nothing.

use crate::check::Cx;

/// Checks every read of an optional member.
pub(crate) fn run(_cx: &mut Cx) {}
