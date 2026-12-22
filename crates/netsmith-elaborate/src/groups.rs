//! Groups (page 02): a fixed count's members, a range's explicit members and its tail, and
//! the members of a group whose count is a member, once the flow gives it (design 3.5).
//!
//! - A fixed count `n` has `n` explicit members and no tail.
//! - A range `lo..hi` has `lo` explicit members, the ones that always exist and may be named
//!   (02 rule 6), and one tail representative of the members from `lo` on when `hi > lo` or
//!   `hi` is open. The tail's `Mult::Tail { count, lo }` says there are `n - lo` of them.
//! - A member count waits until the flow gives the member a whole number of at least 1 (02
//!   rule 7); then it has that many explicit members.
//!
//! This file belongs to EP1.

use netsmith_semantics::ir::Count;

use crate::model::{CountRef, Group, Mult, Slotted};

/// What a group of `count` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
pub(crate) fn plan(count: &Count, member: Option<f64>) -> Plan {
    match count {
        Count::Fixed(n) => Plan::Members {
            explicit: *n,
            tail: None,
        },
        Count::Range { lo, hi } => Plan::Members {
            explicit: *lo,
            tail: match hi {
                Some(h) if h <= lo => None,
                h => Some(*h),
            },
        },
        Count::Member(_) => match member {
            None => Plan::Waiting,
            Some(n) if n >= 1.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX) => Plan::Members {
                explicit: n as u32,
                tail: None,
            },
            Some(_) => Plan::Invalid,
        },
    }
}

/// A group's elements: each explicit member with `Mult::One`, then the tail with its
/// multiplicity.
pub(crate) fn elements(group: &Group) -> Vec<(Slotted, Mult)> {
    let mut out: Vec<(Slotted, Mult)> = group
        .explicit
        .iter()
        .map(|s| (s.clone(), Mult::One))
        .collect();
    if let Some((tail, count)) = &group.tail {
        out.push((
            (**tail).clone(),
            Mult::Tail {
                count: *count,
                lo: group.explicit.len() as u32,
            },
        ));
    }
    out
}

/// How many members a group has for certain: its explicit ones, or its fixed count.
#[allow(dead_code)] // EP4 reads it for `count(...)` of a group with no tail
pub(crate) fn fixed_count(group: &Group) -> Option<u32> {
    match group.count {
        CountRef::Fixed(n) => Some(n),
        CountRef::Member(_) if group.tail.is_none() => Some(group.explicit.len() as u32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsmith_semantics::ir::{Base, Place, Ty};
    use netsmith_semantics::source::At;

    fn member() -> Count {
        Count::Member(Box::new(Place {
            base: Base::Block,
            steps: Vec::new(),
            ty: Ty::Error,
            at: At::builtin(),
        }))
    }

    #[test]
    fn a_plan_follows_page_02() {
        assert_eq!(
            plan(&Count::Fixed(4), None),
            Plan::Members {
                explicit: 4,
                tail: None
            }
        );
        assert_eq!(
            plan(&Count::Range { lo: 1, hi: Some(8) }, None),
            Plan::Members {
                explicit: 1,
                tail: Some(Some(8))
            }
        );
        assert_eq!(
            plan(&Count::Range { lo: 2, hi: None }, None),
            Plan::Members {
                explicit: 2,
                tail: Some(None)
            }
        );
        assert_eq!(
            plan(&Count::Range { lo: 3, hi: Some(3) }, None),
            Plan::Members {
                explicit: 3,
                tail: None
            }
        );
        assert_eq!(plan(&member(), None), Plan::Waiting);
        assert_eq!(
            plan(&member(), Some(4.0)),
            Plan::Members {
                explicit: 4,
                tail: None
            }
        );
        assert_eq!(plan(&member(), Some(0.0)), Plan::Invalid);
        assert_eq!(plan(&member(), Some(2.5)), Plan::Invalid);
    }
}
