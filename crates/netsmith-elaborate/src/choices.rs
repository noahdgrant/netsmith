//! What a run is given: the provider of each generic member and each open type argument
//! (design 1.3). Counts, rows and lines are never choices: one run holds every count as a
//! variable and every line as an open node.
//!
//! This file belongs to EP0 (the types, and [`provider`], which looks a key up), then EP6
//! (wave D), which adds what the cache needs.

use std::collections::BTreeMap;

use netsmith_semantics::ids::{DefId, ParamId};
use netsmith_semantics::source::At;

use crate::elab::Cx;
use crate::model::InstPath;

/// The providers chosen for a run. A key left out is open: its member is elaborated as its
/// contract, and the key is listed in `Elaborated::open`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Choices {
    pub picks: BTreeMap<ChoiceKey, DefId>,
}

impl Choices {
    /// No choice made: every generic member is its contract.
    pub fn none() -> Choices {
        Choices::default()
    }

    /// These choices and one more.
    pub fn with(mut self, key: ChoiceKey, def: DefId) -> Choices {
        self.picks.insert(key, def);
        self
    }

    pub fn get(&self, key: &ChoiceKey) -> Option<DefId> {
        self.picks.get(key).copied()
    }
}

/// A choice point: an instance's path and what is chosen there.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChoiceKey {
    /// `reg`, `reg.ic`.
    pub inst: InstPath,
    pub slot: ChoiceSlot,
}

impl ChoiceKey {
    /// The provider of the generic member at `inst`.
    pub fn provider(inst: &str) -> ChoiceKey {
        ChoiceKey {
            inst: InstPath(inst.to_string()),
            slot: ChoiceSlot::Provider,
        }
    }

    /// The type argument `param` of the module at `inst` (`Buck<?>`'s `Ic`, open question 12).
    pub fn arg(inst: &str, param: ParamId) -> ChoiceKey {
        ChoiceKey {
            inst: InstPath(inst.to_string()),
            slot: ChoiceSlot::Arg(param),
        }
    }
}

/// What is chosen at an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChoiceSlot {
    /// The provider of a generic member.
    Provider,
    /// A type argument a module provider leaves open, among the providers of its bound.
    Arg(ParamId),
}

/// A choice point a run reached that its `Choices` left open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoicePoint {
    pub key: ChoiceKey,
    /// The generic (or the parameter's bound) a candidate provides.
    pub generic: DefId,
    /// Its providers, in the project's order of preference (13 4.4.3).
    pub candidates: Vec<DefId>,
    /// Where the member is declared.
    pub at: At,
}

/// The provider chosen at `key`, a member whose type is the generic `generic` (or a parameter
/// bound by it). With none chosen, the key is recorded as open in `cx` and the member is its
/// contract.
#[allow(dead_code)] // EP1 calls it for every generic member and open type argument
pub(crate) fn provider(cx: &mut Cx<'_>, key: ChoiceKey, generic: DefId, at: At) -> Option<DefId> {
    if let Some(def) = cx.choices.get(&key) {
        return Some(def);
    }
    if !cx.open.iter().any(|p| p.key == key) {
        cx.open.push(ChoicePoint {
            key,
            generic,
            candidates: cx.program.providers.of(generic).to_vec(),
            at,
        });
    }
    None
}
