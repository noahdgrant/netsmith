//! The naming case (page 02, 7.2): lower_snake_case for members, UpperCamelCase for types,
//! over every declared name; and a function named like a built-in (11 4.5.1).
//!
//! WP1 fills this file. The stubs have their final signatures and do nothing.

use crate::check::{Asts, Cx};

/// Checks the case of every declared name.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}
