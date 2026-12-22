//! The finished runs of an `Elaborator`, by the choices they read (design 1.3).
//!
//! A run reads its `Choices` only at the keys it reaches (`choices::provider`), and records
//! them ([`ChoicesRead`]). A later `Choices` that gives the same at each of those keys, and
//! picks anything at keys the run never reached, has the same elaboration, so the cache hands
//! it back with no work. The runs are kept for the `Elaborator`'s life: one per provider
//! assignment the solver tries, each linear in the board.
//!
//! This file belongs to EP6.

use crate::Elaborated;
use crate::choices::Choices;
use crate::model::choices::ChoicesRead;

/// Finished runs, by the choices they read.
#[derive(Debug, Default)]
pub(crate) struct Cache {
    runs: Vec<(ChoicesRead, Elaborated)>,
}

impl Cache {
    /// The run with `choices`, when one is kept.
    pub fn get(&self, choices: &Choices) -> Option<&Elaborated> {
        self.runs
            .iter()
            .find(|(read, _)| read.matches(choices))
            .map(|(_, done)| done)
    }

    /// Keeps the run `done`, which read `read`.
    pub fn put(&mut self, read: ChoicesRead, done: &Elaborated) {
        self.runs.push((read, done.clone()));
    }
}
