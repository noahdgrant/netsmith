//! Group tails expanded (design 4.2): every copy of every part instance on the board, and the
//! indexes a multiplicity stands for, with `CountVar::same_as` giving tied counts one value.
//! This file belongs to W1; until it lands it is a stub that expands nothing.

use netsmith_elaborate::model::Mult;

use crate::Cx;
use crate::model::Expanded;

/// Every copy of every part instance on the board, in the tree's order, each tail's copies in
/// the order of their indexes. Counts each copy of a tail in `Work::copies`.
pub(crate) fn parts(_cx: &mut Cx<'_>) -> Vec<Expanded> {
    Vec::new()
}

/// The indexes `mult` stands for, one entry per factor, the outermost first: the product of
/// `lo..n` over its factors, where `n` is the factor's count (`Resolved::counts`). One empty
/// index for a multiplicity of one.
#[allow(dead_code)] // W1 and W2 call it
pub(crate) fn indexes(_cx: &Cx<'_>, mult: &Mult) -> Vec<Vec<u32>> {
    if mult.is_one() {
        vec![Vec::new()]
    } else {
        Vec::new()
    }
}
