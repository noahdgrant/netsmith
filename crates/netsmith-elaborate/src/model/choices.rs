//! What a run records about the choices it reached (design 1.3): the keys it looked up, with
//! what its `Choices` gave at each. A finished run depends on its choices only through these
//! keys, so the cache (`cache.rs`) hands it to any `Choices` that gives the same at each of
//! them, whatever else it picks. The types of a choice are `crate::choices`.
//!
//! This file belongs to EP0, then EP6.

use netsmith_semantics::ids::DefId;

use crate::choices::{ChoiceKey, Choices};

/// The keys a run read from its `Choices`, each once, in the order reached.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChoicesRead {
    /// The keys `Choices` gave a definition, with it (also one refused as not a provider).
    pub read: Vec<(ChoiceKey, DefId)>,
    /// The keys reached that `Choices` left open.
    pub open: Vec<ChoiceKey>,
}

impl ChoicesRead {
    /// Notes that `key` was looked up and gave `got`. Whether it is the first time.
    pub fn note(&mut self, key: &ChoiceKey, got: Option<DefId>) -> bool {
        if self.read.iter().any(|(k, _)| k == key) || self.open.contains(key) {
            return false;
        }
        match got {
            Some(def) => self.read.push((key.clone(), def)),
            None => self.open.push(key.clone()),
        }
        true
    }

    /// Whether `choices` gives what this run read at every key it read: a run with them is
    /// this run.
    pub fn matches(&self, choices: &Choices) -> bool {
        self.read.iter().all(|(k, d)| choices.get(k) == Some(*d))
            && self.open.iter().all(|k| choices.get(k).is_none())
    }
}
