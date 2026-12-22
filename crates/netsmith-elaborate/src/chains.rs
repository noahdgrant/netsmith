//! Chains (05 4.4; design 3.2): each link's terminals, unioned in order, and the
//! [`IChain`](crate::model::IChain) that `chain_start` and `upstream` read.
//!
//! This file belongs to EP2 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::elab::{Cx, Oracle, Placed};
use crate::uf::UnionFind;

/// Unions every chain's consecutive terminals into `uf`, and fills `cx.board.chains`.
#[allow(dead_code)] // EP2 calls it from `nets::build`
pub(crate) fn build(
    _cx: &mut Cx<'_>,
    _stmts: &[Placed<'_>],
    _oracle: &dyn Oracle,
    _uf: &mut UnionFind,
) {
}
