//! The items of every module (page 13, 4.1.2; 06 2): its definitions, enums and functions,
//! into the program, with their names unique in the module.
//!
//! WP1 fills this file. The stubs have their final signatures and do nothing.

use crate::check::{Asts, Cx};

/// The names of every module, for the imports and the passes after them.
#[derive(Debug, Default)]
pub(crate) struct Items {}

/// Collects every module into `Program::modules` and every item into `Program::defs`, `enums`
/// and `fns`, filling `Cx::def_items`, `enum_items` and `fn_items` alongside.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}
