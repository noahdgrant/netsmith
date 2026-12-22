//! Union-find over pin nodes, for nets (design 3.2).
//!
//! The representative of a set is its lowest pin: so a set's representative does not depend
//! on the order of the unions, and the nets come out in the order of their first pins.
//!
//! This file belongs to EP2.

use crate::model::PinId;

/// Disjoint sets of pin nodes.
#[derive(Debug, Clone, Default)]
pub(crate) struct UnionFind {
    parent: Vec<u32>,
}

impl UnionFind {
    /// `n` pins, each in a set of its own.
    pub fn new(n: usize) -> UnionFind {
        UnionFind {
            parent: (0..n as u32).collect(),
        }
    }

    /// The representative of `pin`'s set: its lowest pin.
    pub fn find(&mut self, pin: PinId) -> PinId {
        let mut root = pin.0;
        while self.parent[root as usize] != root {
            root = self.parent[root as usize];
        }
        // Path compression: every pin on the way points at the root.
        let mut cur = pin.0;
        while self.parent[cur as usize] != root {
            let next = self.parent[cur as usize];
            self.parent[cur as usize] = root;
            cur = next;
        }
        PinId(root)
    }

    /// Puts `a` and `b` in one set; whether they were in two.
    pub fn union(&mut self, a: PinId, b: PinId) -> bool {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return false;
        }
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        self.parent[hi.index()] = lo.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_is_named_by_its_lowest_pin() {
        let mut uf = UnionFind::new(5);
        assert!(uf.union(PinId(3), PinId(4)));
        assert!(uf.union(PinId(4), PinId(1)));
        assert!(!uf.union(PinId(1), PinId(3)));
        assert_eq!(uf.find(PinId(4)), PinId(1));
        assert_eq!(uf.find(PinId(3)), PinId(1));
        assert_eq!(uf.find(PinId(0)), PinId(0));
        assert_eq!(uf.find(PinId(2)), PinId(2));
    }
}
