//! Files and modules (page 13, 4.1): module paths from file paths, and the file-name rules
//! (lower case with underscores, ASCII outside text). `SourceSet::from_dir` comes here
//! (until then the tests build their sets in `tests/common`).
//!
//! WP1 fills this file. The stubs have their final signatures and do nothing.

use crate::check::{Asts, Cx};

/// Checks every file's name and text: lower case with underscores, ASCII outside text.
pub(crate) fn run(_asts: &Asts, _cx: &mut Cx) {}
