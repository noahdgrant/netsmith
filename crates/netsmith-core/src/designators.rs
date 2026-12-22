//! Reference designators: the order parts are numbered in, and the numbering (owner decisions
//! of issues #634 and #1653). Both design stages, the old one (`netsmith-design`) and the reset
//! language's (`netsmith-realize`), call this code, so they number a board the same way.
//!
//! The rule:
//! - parts are numbered by path in natural order ([`natural_path_order`]) within their letters,
//!   from 1;
//! - a part the pick lock records keeps its designator, when it has the same letters;
//! - a new part takes the number after the highest its letters have in the lock, so a number
//!   the lock remembers is not taken again;
//! - letters that are not one or more capital letters are an error ([`letters_error`]).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

/// The letters of a reference designator for a part with none stated: an integrated circuit,
/// the one kind that has no letters of its own (IEEE 315, ASME Y14.44).
pub const DEFAULT_LETTERS: &str = "U";

/// The order in which parts are numbered: paths compared segment by segment, and a number at
/// the end of a segment compared as a number, so `pads.tp2` comes before `pads.tp10` and
/// `.tp02` and `.tp2` stay apart (the shorter digit string first). The index of a member of a
/// group is such a number too: `decoupling[2]` before `decoupling[10]`. The same inputs always
/// give the same order, and a path without such a number sorts as plain text does.
pub fn natural_path_order(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = natural_segment_order(x, y);
                if order.is_ne() {
                    return order;
                }
            }
        }
    }
}

/// `tp` and `10` of `tp10`, and `decoupling[` and `10` of `decoupling[10]` (a member of a
/// group, ADR 0119); a segment that does not end in digits, or in an index, has none.
fn split_trailing_number(segment: &str) -> (&str, Option<&str>) {
    if let Some(inner) = segment.strip_suffix(']') {
        let stem = inner.trim_end_matches(|c: char| c.is_ascii_digit());
        if stem.len() < inner.len() && stem.ends_with('[') {
            return (stem, Some(&inner[stem.len()..]));
        }
    }
    let stem = segment.trim_end_matches(|c: char| c.is_ascii_digit());
    if stem.len() == segment.len() {
        (segment, None)
    } else {
        (stem, Some(&segment[stem.len()..]))
    }
}

fn natural_segment_order(a: &str, b: &str) -> Ordering {
    let ((stem_a, num_a), (stem_b, num_b)) = (split_trailing_number(a), split_trailing_number(b));
    stem_a.cmp(stem_b).then_with(|| match (num_a, num_b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => {
            // Without leading zeros the longer string is the larger number; the zeros are
            // only a tie-break, so that two spellings never compare equal.
            let (tx, ty) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            tx.len()
                .cmp(&ty.len())
                .then_with(|| tx.cmp(ty))
                .then_with(|| x.len().cmp(&y.len()))
        }
    })
}

/// The error for the letters `word` that the part at `path` states as its `.designator`, when
/// they are not one or more capital letters (`A` to `Z`): the number follows the letters, and a
/// designator with a digit, a space or nothing in the letters is not one. `None` when they are
/// letters. A caller that gets an error numbers the part with [`DEFAULT_LETTERS`].
pub fn letters_error(path: &str, word: &str) -> Option<String> {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_uppercase()) {
        return None;
    }
    Some(format!(
        "`{path}` has `.designator` \"{word}\", which is not one or more capital letters such as \"R\" or \"IC\""
    ))
}

/// `R12` as its letters and its number, when it is capital letters and a number from 1.
pub fn split_designator(designator: &str) -> Option<(&str, usize)> {
    let digits = designator.trim_start_matches(|c: char| c.is_ascii_uppercase());
    let letters = &designator[..designator.len() - digits.len()];
    if letters.is_empty() || digits.is_empty() || digits.starts_with('0') {
        return None;
    }
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((letters, digits.parse().ok()?))
}

/// The highest number of each set of letters among the designators the pick lock records for a
/// board (issue #1653), the parts it no longer has too. Two parts recorded with one designator
/// are an error that names both: a person edited the lock, and the board would have two parts
/// of one name.
pub fn held_designators(
    held: &BTreeMap<String, String>,
    errors: &mut Vec<String>,
) -> BTreeMap<String, usize> {
    let mut highest: BTreeMap<String, usize> = BTreeMap::new();
    let mut owner: HashMap<&str, &str> = HashMap::new();
    for (path, designator) in held {
        if let Some(first) = owner.insert(designator.as_str(), path.as_str()) {
            errors.push(format!(
                "the pick lock gives `{first}` and `{path}` the same designator {designator}, and a designator names one part: give one of them another in the lock's `designators` table, or renumber with `netsmith project lock --update --renumber`"
            ));
        }
        if let Some((letters, n)) = split_designator(designator) {
            let top = highest.entry(letters.to_string()).or_insert(0);
            *top = (*top).max(n);
        }
    }
    highest
}

/// The designators of a board's parts, one for each `(path, letters)` of `parts`, in the same
/// order. `parts` is in numbering order: the caller sorts its parts by [`natural_path_order`]
/// (a group's members after one another, as the caller makes them), and gives letters that
/// [`letters_error`] accepts.
///
/// A part `held` records a designator for, with the letters it has now, keeps it. The others
/// take, in order, the number after the highest of their letters that `held` records or a part
/// has, so a number the lock remembers is not taken again. With nothing held, every part is new
/// and the parts are numbered in order from 1. The errors of `held` itself
/// ([`held_designators`]) are pushed to `errors`.
pub fn number(
    parts: &[(&str, &str)],
    held: &BTreeMap<String, String>,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let mut highest = held_designators(held, errors);
    // Every kept number is known before any new one is given, so a new part never takes the
    // number of a part later in the order that keeps it.
    let kept: Vec<Option<usize>> = parts
        .iter()
        .map(|(path, letters)| {
            held.get(*path)
                .and_then(|d| split_designator(d))
                .filter(|(l, _)| l == letters)
                .map(|(_, n)| n)
        })
        .collect();
    parts
        .iter()
        .zip(kept)
        .map(|((_, letters), kept)| {
            let n = kept.unwrap_or_else(|| {
                let top = highest.entry(letters.to_string()).or_insert(0);
                *top += 1;
                *top
            });
            format!("{letters}{n}")
        })
        .collect()
}
