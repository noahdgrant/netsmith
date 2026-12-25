//! The nearest rows and providers (design 4.4.6, 4.2): each refused row's worst constraint as
//! a normalised violation, ranked ascending, ties by row order, up to three; and the messages
//! of rows S4 and S6 (`messages::NO_ORDER_CODE`, `messages::NO_ROW`).
//!
//! - **The rows that match come first.** A row every filter kept (it has what the board
//!   states) and the search refused ranks before every row a filter refused, however far its
//!   constraint is broken: the 10 ohm row refused for its dissipation is named before the 11
//!   ohm row a filter refused for its value.
//! - **The violation** of a bound `a <= b` is how far the side that must be lower can be above
//!   the other, over `max(|b|, width(b), ε)`; of a requirement, how far the value is outside
//!   the narrowing over the same; of a row a filter refused, the same for a range cell, and `1`
//!   for a text, an enum, a `Bool` or a package.
//! - **The messages.** After the exact prefix of the rules-table row, the nearest row is
//!   `the nearest, KT-0603R, fails because …`, and each other one `; XL-1005SURC fails because
//!   …`. The text after `because` is the failing constraint's own message (S1 or S2 form), or
//!   for a row a filter refused, `.u.vout.voltage is 3.234V..3.366V in this row, and the board
//!   states 2.5V`.
//!
//! Awaiting the owner's review: every word after the rows' prefixes (`; X fails because`, the
//! filter's `is … in this row, and the board states …`, the package's `the board joins …,
//! which only … have`, a check's `its check fails: …` and the empty catalog's `there is no
//! row to pick from`).
//!
//! This file belongs to P8 (wave D).

use crate::model::{Iv, RowRef};

/// The rows listed in S4 and S6.
pub(crate) const NEAREST: usize = 3;

/// A row the search refused, by how far its worst constraint is broken, and that
/// constraint's own message (S1 or S2 form).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refusal {
    pub row: RowRef,
    /// Whether a filter refused it: it does not have what the board states.
    pub filtered: bool,
    pub violation: f64,
    pub why: String,
}

/// The `k` nearest of `refusals`, nearest first: one per row, its least violation; the rows
/// the search refused before those a filter refused.
pub(crate) fn nearest(mut refusals: Vec<Refusal>, k: usize) -> Vec<Refusal> {
    refusals.sort_by(|a, b| {
        a.row.cmp(&b.row).then(
            a.violation
                .partial_cmp(&b.violation)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    refusals.dedup_by(|b, a| a.row == b.row);
    refusals.sort_by(|a, b| {
        a.filtered.cmp(&b.filtered).then_with(|| {
            a.violation
                .partial_cmp(&b.violation)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.row.cmp(&b.row))
        })
    });
    refusals.truncate(k);
    refusals
}

/// How far `x` is outside `r`, over `r`'s scale: `0` inside.
pub(crate) fn outside(x: Iv, r: Iv) -> f64 {
    let d = (x.lo - r.hi).max(r.lo - x.hi).max(0.0);
    d / scale(r)
}

/// How far `a` is above `u`, over the scale of `b`, the range `u` is an end of.
pub(crate) fn above(a: f64, u: f64, b: Iv) -> f64 {
    (a - u).max(0.0) / scale(b)
}

/// `max(|r|, width(r), ε)`.
fn scale(r: Iv) -> f64 {
    let size = |x: f64| if x.is_finite() { x.abs() } else { 0.0 };
    let width = if r.lo.is_finite() && r.hi.is_finite() {
        r.hi - r.lo
    } else {
        0.0
    };
    size(r.lo).max(size(r.hi)).max(width).max(1e-12)
}

/// The words after a row's prefix: the nearest rows, each with why it fails.
pub(crate) fn listing(rows: &[(String, String)]) -> String {
    if rows.is_empty() {
        return "there is no row to pick from".to_string();
    }
    let mut out = String::new();
    for (i, (mpn, why)) in rows.iter().enumerate() {
        if i == 0 {
            out.push_str(&format!("the nearest, {mpn}, fails because {why}"));
        } else {
            out.push_str(&format!("; {mpn} fails because {why}"));
        }
    }
    out
}

/// S4: `no order code of Ldo9 fits: …`.
pub(crate) fn no_order_code(def: &str, rows: &[(String, String)]) -> String {
    format!("no order code of {def} fits: {}", listing(rows))
}

/// S6: `no row of led fits .led: …`.
pub(crate) fn no_row(family: &str, path: &str, rows: &[(String, String)]) -> String {
    format!("no row of {family} fits {path}: {}", listing(rows))
}
