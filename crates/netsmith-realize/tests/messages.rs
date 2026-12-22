//! The stage's messages (`messages.rs`), each with its exact text. The packages that report
//! them test where they are reported.

use netsmith_realize::messages;

#[test]
fn a_net_name_a_tail_makes_several() {
    assert_eq!(messages::NET_TAIL_NAME, "realize-net-tail-name");
    assert_eq!(
        messages::net_tail_name(".caps[1..].a.net", 2, "X"),
        "`.caps[1..].a.net` names 2 nets \"X\"; name it outside the group, or name each member"
    );
}

#[test]
fn two_nets_of_one_name() {
    assert_eq!(messages::DUPLICATE_NET, "realize-duplicate-net");
    assert_eq!(
        messages::duplicate_net("X", ".r1.a", ".r2.b"),
        "two nets are named \"X\", the net of `.r1.a` and the net of `.r2.b`; a name is one net: name one of them otherwise"
    );
}

#[test]
fn letters_that_are_not_capitals() {
    assert_eq!(messages::DESIGNATOR_LETTERS, "realize-designator-letters");
    assert_eq!(
        messages::designator_letters(".r1", "r"),
        "`.r1` has `.designator` \"r\", which is not one or more capital letters such as \"R\" or \"IC\""
    );
}

#[test]
fn one_designator_twice_in_the_lock() {
    assert_eq!(messages::DESIGNATOR_TWICE, "realize-designator-twice");
    assert_eq!(
        messages::designator_twice(".r1", ".r2", "R1"),
        "the pick lock gives `.r1` and `.r2` the same designator R1, and a designator names one part: give one of them another in the lock's `designators` table, or renumber with `netsmith project lock --update --renumber`"
    );
}

#[test]
fn tracks_sized_for_part_of_the_current() {
    let unknown = [".u.vdd.pos".to_string(), ".v.vdd.pos".to_string()];
    assert_eq!(
        messages::track_part("VCC", &unknown, "0.3 mm", Some("50 mA")),
        "the current of `.u.vdd.pos`, `.v.vdd.pos` is not evaluated, so the tracks of net `VCC` are 0.3 mm, a lower bound: sized for the 50 mA that is known, not for the whole current"
    );
    assert_eq!(
        messages::track_part("VCC", &unknown[..1], "0.2 mm", None),
        "the current of `.u.vdd.pos` is not evaluated, so the tracks of net `VCC` are the process's least, 0.2 mm, a lower bound: no current on the net is known"
    );
}

#[test]
fn where_a_net_current_comes_from() {
    assert_eq!(
        messages::net_current_source(&[]),
        "the most the DC analysis finds into it over every value of its ranges"
    );
    assert_eq!(
        messages::net_current_source(&[".u.vdd.pos".to_string(), ".v.vdd.pos".to_string()]),
        "the most the DC analysis finds into it over every value of its ranges; the current of `.u.vdd.pos`, `.v.vdd.pos` is not evaluated, so it may be more"
    );
}
