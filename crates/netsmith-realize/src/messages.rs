//! The stage's message texts, one rule code and one function per rule (design 5.1, 7). A path
//! is written as the other stages write it, from the board with a leading dot (`.caps[1..]`).
//! The texts of the net rules await the owner's review (design, open question 6). This file
//! belongs to Z0; a package that needs a new message adds it here with its test in
//! `tests/messages.rs`.

/// A `Given` or `Default` net name on a net that a group tail makes several (design 4.3, open
/// question 6).
pub const NET_TAIL_NAME: &str = "realize-net-tail-name";
/// Two nets of the design with one name (design 4.3).
pub const DUPLICATE_NET: &str = "realize-duplicate-net";
/// A `.designator` that is not one or more capital letters (design 4.4).
pub const DESIGNATOR_LETTERS: &str = "realize-designator-letters";
/// Two parts that the lock gives one designator (design 4.4).
pub const DESIGNATOR_TWICE: &str = "realize-designator-twice";

/// `` `.caps[1..].a.net` names 2 nets "X"; name it outside the group, or name each member ``:
/// the net name at `path` stands for `count` nets.
pub fn net_tail_name(path: &str, count: u64, name: &str) -> String {
    format!(
        "`{path}` names {count} nets \"{name}\"; name it outside the group, or name each member"
    )
}

/// Two nets named `name`, each by its first part pin (`.r1.a`).
pub fn duplicate_net(name: &str, first: &str, second: &str) -> String {
    format!(
        "two nets are named \"{name}\", the net of `{first}` and the net of `{second}`; a name is one net: name one of them otherwise"
    )
}

/// The part at `path` has the letters `word`, which are not capital letters. The old design
/// stage's text, with the path dotted.
pub fn designator_letters(path: &str, word: &str) -> String {
    format!(
        "`{path}` has `.designator` \"{word}\", which is not one or more capital letters such as \"R\" or \"IC\""
    )
}

/// The lock gives the parts at `first` and `second` one designator. The old design stage's
/// text, with the paths dotted.
pub fn designator_twice(first: &str, second: &str, designator: &str) -> String {
    format!(
        "the pick lock gives `{first}` and `{second}` the same designator {designator}, and a designator names one part: give one of them another in the lock's `designators` table, or renumber with `netsmith project lock --update --renumber`"
    )
}

/// The note for a net whose tracks are sized for the part of its current that is known
/// (design 4.7; `Cause::Track`): `unknown` are the pins whose current is not evaluated
/// (`` `.u.vdd.pos` ``), `width` the track width as the note prints it (`0.25 mm`), and
/// `known` the current it is sized for (`50 mA`), `None` when no current on the net is known.
pub fn track_part(net: &str, unknown: &[String], width: &str, known: Option<&str>) -> String {
    let pins = unknown
        .iter()
        .map(|p| format!("`{p}`"))
        .collect::<Vec<_>>()
        .join(", ");
    match known {
        Some(known) => format!(
            "the current of {pins} is not evaluated, so the tracks of net `{net}` are {width}, a lower bound: sized for the {known} that is known, not for the whole current"
        ),
        None => format!(
            "the current of {pins} is not evaluated, so the tracks of net `{net}` are the process's least, {width}, a lower bound: no current on the net is known"
        ),
    }
}

/// Where a net's current comes from (`NetCurrent::source`, design 4.7): the DC analysis, and
/// the pins whose current it did not evaluate (`` `.u.vdd.pos` ``), which may add to it.
pub fn net_current_source(unknown: &[String]) -> String {
    let what = "the most the DC analysis finds into it over every value of its ranges";
    if unknown.is_empty() {
        return what.to_string();
    }
    let pins = unknown
        .iter()
        .map(|p| format!("`{p}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{what}; the current of {pins} is not evaluated, so it may be more")
}
