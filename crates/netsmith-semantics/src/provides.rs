//! Providers (page 06, 4.4–4.5): conformance to the generic, the provider index, one kind
//! of provider per generic, "nothing provides", type arguments against their bounds.
//!
//! WP5 fills this file. The stubs have their final signatures and do nothing.

use crate::check::Cx;

/// Builds `Program::providers` and checks every provider and type argument.
pub(crate) fn run(_cx: &mut Cx) {}
