//! Aliases (design 2.1, step 1): an `==` whose right side is a bare slot or a
//! `voltage(a, b)` makes its two sides one quantity, and marks its left side worked out; but
//! the left side of `x == voltage(pos, neg)` on a held pair is not worked out (07 4.2.7, gap
//! 11).
//!
//! This file belongs to P2 (wave B). The stub is its entry point, with its final signature.

use netsmith_elaborate::model::Board;
use netsmith_semantics::Program;

/// The slots each alias makes one, the worked-out marks and the held pairs.
#[derive(Debug, Clone, Default)]
pub(crate) struct Aliases {}

/// The aliases of `board`'s relations.
pub(crate) fn union(_program: &Program, _board: &Board) -> Aliases {
    Aliases::default()
}
