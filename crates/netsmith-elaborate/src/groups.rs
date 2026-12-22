//! Groups (page 02): a fixed count's members, a range's explicit members and its tail, and
//! the members of a group whose count is a member, once the flow gives it (design 3.5).
//!
//! This file belongs to EP1 (wave B). The stubs are its entry points, with their final
//! signatures.

use netsmith_semantics::ir::Count;

use crate::model::{Group, Mult, Slotted};

/// What a group of `count` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // EP1 makes and reads it
pub(crate) enum Plan {
    /// `n` explicit members, `[0]` to `[n-1]`, and a tail of the members from `n` on when the
    /// count may be more than `n` (`hi` open when `None`).
    Members {
        explicit: u32,
        tail: Option<Option<u32>>,
    },
    /// The count is a member with no value yet: the group waits (02 rule 7).
    Waiting,
    /// The count is a member whose value is not a whole number of at least 1.
    Invalid,
}

/// The plan of a group of `count`, where `member` is the value the flow gives a count that is
/// a member.
#[allow(dead_code)] // EP1 calls it
pub(crate) fn plan(_count: &Count, _member: Option<f64>) -> Plan {
    Plan::Waiting
}

/// A group's elements: each explicit member with `Mult::One`, then the tail with its
/// multiplicity.
#[allow(dead_code)] // EP1 calls it
pub(crate) fn elements(_group: &Group) -> Vec<(Slotted, Mult)> {
    Vec::new()
}
