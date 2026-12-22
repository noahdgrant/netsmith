//! The finished runs of an `Elaborator`, by their choices (design 1.3).
//!
//! This file belongs to EP6 (wave D). The stubs are its entry points, with their final
//! signatures.

use crate::Elaborated;
use crate::choices::Choices;

/// Finished runs, by the choices they read.
#[derive(Debug, Default)]
pub(crate) struct Cache {}

impl Cache {
    /// The run with `choices`, when one is kept.
    pub fn get(&self, _choices: &Choices) -> Option<&Elaborated> {
        None
    }

    /// Keeps the run `done` with `choices`.
    pub fn put(&mut self, _choices: &Choices, _done: &Elaborated) {}
}
