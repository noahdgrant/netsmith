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

#[test]
fn the_areas_messages() {
    assert_eq!(messages::AREA_NO_NET, "realize-area-no-net");
    assert_eq!(
        messages::area_no_net(".ground"),
        "`.ground` is on no net of the board: join `.ground.copper` to a pin of its net, outside every group"
    );
    assert_eq!(messages::AREA_LAYER, "realize-area-layer");
    assert_eq!(
        messages::area_no_layer(".ground"),
        "`.ground` is on no one layer: state it, as `.ground.layer &= Layer::Inner1`"
    );
    assert_eq!(
        messages::area_layer("Node", 2, "Inner1"),
        "Node's process has 2 copper layers, so it has no Layer::Inner1"
    );
    assert_eq!(messages::AREA_TWICE, "realize-area-twice");
    assert_eq!(
        messages::area_twice("Inner1", ".a", ".b"),
        "`.a` and `.b` are both on Layer::Inner1, and a layer has one area: a patch of another net is a zone of the routes file (ADR 0153)"
    );
    assert_eq!(messages::PLANE_SETTING, "realize-plane-setting");
    assert_eq!(
        messages::plane_setting(".ground", &["clearance", "pads"]),
        "`.ground` is a plane and states `.clearance`, `.pads`, which the board model holds only for a pour so far: leave them out, and the plane keeps the process's clearance and KiCad's thermal reliefs"
    );
}
