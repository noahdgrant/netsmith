//! Providers (06 4.3.2; 13 4.4; design 4.2): the contract view first; then each open key's
//! candidates in the order of the lock, the preferred list and std's and the project's order,
//! each pruned on its elaboration, its empty orders and its static relations, recursing into
//! nested keys; the first whose leaf holds wins; and row S3, no provider that works
//! (`messages::NO_PROVIDER`), nearest first.
//!
//! This file belongs to P10 (wave E). The stub is its entry point, with its final signature:
//! until P10 it elaborates the contract view, `Choices::none()`, and solves that one leaf.

use netsmith_elaborate::{Choices, Elaborated, Elaborator};

use crate::{Cx, Leaf};

/// The providers chosen, their elaboration, and its leaf.
pub(crate) struct Chosen {
    pub choices: Choices,
    pub elaborated: Elaborated,
    pub leaf: Leaf,
}

/// Searches the provider assignments of the unit through `elaborator`, solving each with
/// `leaf`.
pub(crate) fn search(
    cx: &mut Cx<'_>,
    elaborator: &mut Elaborator<'_>,
    leaf: &mut dyn FnMut(&mut Cx<'_>, &Elaborated) -> Leaf,
) -> Chosen {
    let choices = Choices::none();
    netsmith_core::job::checkpoint();
    let elaborated = elaborator.run(&choices);
    let leaf = leaf(cx, &elaborated);
    Chosen {
        choices,
        elaborated,
        leaf,
    }
}
