//! A system: its boards, and the joins and mates between them (06 4.7; 12 4.3.2). This file
//! belongs to EP0, then EP7 (wave E).

use netsmith_semantics::source::At;

use super::{Board, InstId, PinId, SlotId};

/// A system, elaborated: one board per member board, and what joins them.
#[derive(Debug, Clone, PartialEq)]
pub struct System {
    pub boards: Vec<Board>,
    pub links: Vec<SystemLink>,
}

/// A pin, a value or an instance of one of a system's boards: the board's index, and the id
/// in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnBoard {
    Pin(usize, PinId),
    Slot(usize, SlotId),
    Inst(usize, InstId),
}

/// A join or a mate between two boards. It makes values equal and balances currents, and
/// makes no net (06 4.7).
#[derive(Debug, Clone, PartialEq)]
pub struct SystemLink {
    pub left: OnBoard,
    pub right: OnBoard,
    pub at: At,
}
