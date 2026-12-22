//! The lock file (13 4.6; 07b 4.2.4; 08 4.4.2; design 4.5): a source's [`SourceLock`] read
//! from and written to TOML with sorted keys, so its diffs are stable; and the lock a resolve
//! hands back, its providers, picks and pins.
//!
//! This file belongs to P10 (wave E). The stubs are its entry points, with their final
//! signatures.

use netsmith_elaborate::{Choices, Elaborated};

use crate::model::{BoardLock, SourceLock};
use crate::{Leaf, Project};

/// The lock of a source, from its TOML.
pub fn read_lock(_text: &str) -> Result<SourceLock, String> {
    Ok(SourceLock::default())
}

/// A source's lock as TOML, its keys sorted.
pub fn write_lock(_lock: &SourceLock) -> String {
    String::new()
}

/// The lock of what a resolve chose.
pub(crate) fn record(
    _project: &Project<'_>,
    _choices: &Choices,
    _elaborated: &Elaborated,
    _leaf: &Leaf,
) -> BoardLock {
    BoardLock::default()
}
