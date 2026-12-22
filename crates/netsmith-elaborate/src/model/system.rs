//! A system: its boards, and the joins and mates between them (06 4.7; 12 4.3.2). This file
//! belongs to EP0, then EP7 (wave E).
//!
//! A system is elaborated as one tree (`Elaborated::board`): its root is the system, each
//! member board an instance of kind `Board` under it, so every id is one board's or
//! another's in one numbering, and a value class or an `ends` answer may hold slots and
//! instances of two boards. No net crosses a board: a system's join is a [`SystemLink`] of
//! two pins instead.

use netsmith_semantics::source::At;

use super::{Board, InstId, NetId, PinId};

/// A system, elaborated: which instances of the tree are its boards, and what joins them.
#[derive(Debug, Clone, PartialEq)]
pub struct System {
    /// Each member board's instance, in the order of declaration (each member of a group of
    /// boards in turn).
    pub boards: Vec<InstId>,
    /// Each pair of pins a system's join or a mate pairs across two boards.
    pub links: Vec<SystemLink>,
    /// Each pair of interfaces two mated connectors carry (06 4.7.3): joined as if the system
    /// had joined them, so their shared values are one class and `ends` follows them.
    pub carried: Vec<Carried>,
}

/// Two pins on two boards that a system's join pairs. It makes no net (06 4.7.2): their
/// boards' nets stay apart, and the currents through it balance.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemLink {
    pub left: PinId,
    pub right: PinId,
    /// Paired by a mate of two connectors' `Mating` (12 4.3.2), not by a join of ports.
    pub mate: bool,
    pub at: At,
}

/// Two interfaces of one kind, on two mated connectors, whose pins the mate pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct Carried {
    pub left: InstId,
    pub right: InstId,
    /// The mate's join.
    pub at: At,
}

impl System {
    /// The index in [`System::boards`] of the board the instance `inst` is on; `None` for the
    /// system's root.
    pub fn board_of(&self, board: &Board, inst: InstId) -> Option<usize> {
        let mut cur = inst;
        loop {
            if let Some(k) = self.boards.iter().position(|&b| b == cur) {
                return Some(k);
            }
            cur = board.inst(cur).parent?.0;
        }
    }

    /// The nets of the `k`th board, in the tree's order.
    pub fn nets_of(&self, board: &Board, k: usize) -> Vec<NetId> {
        (0..board.nets.len())
            .map(NetId::new)
            .filter(|&n| {
                board
                    .net(n)
                    .pins
                    .first()
                    .is_some_and(|&p| self.board_of(board, board.pin(p).owner) == Some(k))
            })
            .collect()
    }
}
