//! Union-find over pin nodes, for nets (design 3.2).
//!
//! This file belongs to EP2 (wave C). The stubs are its entry points, with their final
//! signatures.

use crate::model::PinId;

/// Disjoint sets of pin nodes.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)] // EP2 fills and reads it
pub(crate) struct UnionFind {
    parent: Vec<u32>,
}

#[allow(dead_code)] // EP2 calls them
impl UnionFind {
    /// `n` pins, each in a set of its own.
    pub fn new(_n: usize) -> UnionFind {
        UnionFind::default()
    }

    /// The representative of `pin`'s set.
    pub fn find(&mut self, pin: PinId) -> PinId {
        pin
    }

    /// Puts `a` and `b` in one set; whether they were in two.
    pub fn union(&mut self, _a: PinId, _b: PinId) -> bool {
        false
    }
}
