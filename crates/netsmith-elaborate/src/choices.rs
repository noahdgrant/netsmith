//! What a run is given: the provider of each generic member and each open type argument
//! (design 1.3). Counts, rows and lines are never choices: one run holds every count as a
//! variable and every line as an open node.
//!
//! Keys are instance paths, so they are stable from build to build (13 4.6). A run finds
//! them as it goes (`Elaborated::open`): a generic member opens `(path, Provider)`, a module
//! provider with type parameters opens `(path, Arg(p))` once chosen (open question 12), and a
//! provider's own generic members open keys below it. A key left open is the contract view
//! (open question 11): the member is its generic, and what needs its inside is `Pending`.
//!
//! **A lone part is no choice.** A key that `Choices` leaves out, whose generic has one
//! provider and that provider is a part, is that part: the run builds it and leaves the key
//! out of `Elaborated::open`, so there is nothing to search, to try or to lock. Every family is
//! a generic whose provider is std's catalog part (`CatalogResistor provides Resistor`; the
//! owner's decision of 2026-12-24), so a board's resistors are built at once, and its picks
//! are the rows of that part. A second provider (a project's own part) makes the key a choice.
//! A module or an interface is never lone: its type arguments and generic members below it
//! are the search's.
//!
//! The candidates of a point are the generic's providers in the order std and the project
//! list them; the project's preference (13 4.4.3, page 08) is the solver's, since elaboration
//! reads no manifest.
//!
//! This file belongs to EP0 (the types), then EP6.

use std::collections::BTreeMap;

use netsmith_semantics::Diagnostic;
use netsmith_semantics::ids::{DefId, ParamId};
use netsmith_semantics::ir::DefKind;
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
    /// Its providers, in the program's order of definitions (`Program::providers`). This is
    /// no preference: the project's (13 4.4.3, page 08) is the solver's, since elaboration
    /// reads no manifest.
    pub candidates: Vec<DefId>,
    /// Where the member is declared.
    pub at: At,
}

/// The rule of a pick that is not among its key's candidates (awaiting the owner's review).
pub(crate) const NOT_A_PROVIDER: &str = "06-not-a-provider";

/// The provider chosen at `key`, a member whose type is the generic `generic` (or a parameter
/// bound by it). With none chosen, a lone part provider is the provider (the module's
/// docs); otherwise the key is recorded as open in `cx` and the member is its contract.
///
/// Every key looked up is noted in `cx.read`, which the cache keys the finished run by. A pick
/// that does not provide `generic` is reported once (rule [`NOT_A_PROVIDER`]) and the key is
/// left open, so the run is the contract view and `Elaborated::open` lists the candidates.
pub(crate) fn provider(cx: &mut Cx<'_>, key: ChoiceKey, generic: DefId, at: At) -> Option<DefId> {
    let picked = cx.choices.get(&key);
    let first = cx.read.note(&key, picked);
    let candidates = cx.program.providers.of(generic);
    if let Some(def) = picked {
        if candidates.contains(&def) {
            return Some(def);
        }
        if first {
            let message = not_a_provider(cx, &key, generic, def);
            cx.report(Diagnostic::error(NOT_A_PROVIDER, at, message));
        }
    }
    // Noted as left out above, so the cache matches a run that leaves the key out too.
    if picked.is_none()
        && let [only] = candidates
        && cx.program.def(*only).kind == DefKind::Part
    {
        return Some(*only);
    }
    if !cx.open.iter().any(|p| p.key == key) {
        cx.open.push(ChoicePoint {
            key,
            generic,
            candidates: candidates.to_vec(),
            at,
        });
    }
    None
}

/// The message of a pick `def` at `key` that does not provide `generic`.
fn not_a_provider(cx: &Cx<'_>, key: &ChoiceKey, generic: DefId, def: DefId) -> String {
    let name = |d: DefId| cx.program.def(d).name.as_str();
    let path = key.inst.dotted();
    match key.slot {
        ChoiceSlot::Provider => format!(
            "`{path}` is a {}, and {} does not provide it",
            name(generic),
            name(def)
        ),
        ChoiceSlot::Arg(_) => format!(
            "`{path}` takes a type argument that provides {}, and {} does not",
            name(generic),
            name(def)
        ),
    }
}
