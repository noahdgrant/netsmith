//! Nets, chains and net names (EP2; 05 4.1–4.5, 06 4.3.1, 07 4.1.4; design 3.2).

use netsmith_elaborate::model::NetName;
use netsmith_elaborate::{Choices, Elaborated, print};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, board, board_with, mine};

/// EP2's rule codes.
const RULES: &[&str] = &[
    "05-two-net-names",
    "05-one-name-two-nets",
    "04-two-defaults",
    "05-no-partner",
    "05-pin-unjoined",
    "07-pin-unjoined",
    "07-no-connect-joined",
];

/// The printed board's lines that start with `what`.
fn lines(checked: &Checked, done: &Elaborated, what: &str) -> Vec<String> {
    print::board(&checked.program, &done.board)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(what))
        .map(|l| {
            // The last line carries the board's closing paren.
            let open = l.matches('(').count();
            let close = l.matches(')').count();
            l[..l.len() - close.saturating_sub(open)].to_string()
        })
        .collect()
}

/// Each net's name, as `(how, name)`.
fn names(done: &Elaborated) -> Vec<(&'static str, String)> {
    done.board
        .nets
        .iter()
        .map(|n| {
            let how = match n.name {
                NetName::Given(..) => "given",
                NetName::Default(..) => "default",
                NetName::Derived(_) => "derived",
            };
            (how, n.name.text().to_string())
        })
        .collect()
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for (module, name) in BOARDS {
        let (_, done) = board(module, name, &Choices::none());
        assert_eq!(mine(&done, RULES), [], "{name}");
    }
}

/// Page 05's example: the chain makes three nets, `3V3`, the node between `.r1` and `.led`,
/// and the rail's `GND`. The unnamed one is called after its first part pin in the board's
/// order of declaration (open question 6), which is `.led`'s, declared before `.r1`: page 05
/// 4.5.4 writes the same, `net-led.anode`.
#[test]
fn indicator_has_three_nets() {
    let (checked, done) = board("src::boards::indicator", "Indicator", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(net"),
        [
            r#"(net 0 "3V3" given boundary .supply.pos .r1.a)"#,
            r#"(net 1 "GND" default boundary .supply.neg .led.cathode)"#,
            r#"(net 2 "net-led.anode" derived .led.anode .r1.b)"#,
        ]
    );
    assert_eq!(
        lines(&checked, &done, "(chain"),
        ["(chain . .supply.pos (part .r1 .r1.a .r1.b) (part .led .led.anode .led.cathode) .supply.neg)"]
    );
}

/// `BuckIc`'s own `.sw.neg ~ .vin.neg` runs in its provider (06 4.3.1), so the IC's two
/// grounds are the input's; `.sw.neg` has no row in `Zbuck`, so it is an alias of `.vin.neg`
/// (07 4.1.4).
///
/// The output's ground is the same net: `proof::regulator::Buck` joins `.vout.neg` to
/// `.vin.neg`, so the board has one net that `Rail`'s default names `GND`.
#[test]
fn buck_joins_its_ic_ground_to_the_input() {
    let (checked, done) = board("src::boards::buck", "BuckSupply", &Choices::none());
    let gnd: Vec<String> = lines(&checked, &done, "(net")
        .into_iter()
        .filter(|l| l.contains("\"GND\""))
        .collect();
    assert_eq!(
        gnd,
        [
            r#"(net 1 "GND" default boundary .input.neg .reg.ic.vin.neg .reg.ic.sw.neg .reg.divider.bottom .reg.divider.rbottom.b .reg.input_cap[0].b .reg.input_cap[1..].b .reg.output_cap[0].b .reg.output_cap[1..].b .reg.vin.neg .reg.vout.neg .out.neg)"#,
        ]
    );
    assert_eq!(
        lines(&checked, &done, "(pin .reg.ic.sw.neg "),
        ["(pin .reg.ic.sw.neg alias .reg.ic.vin.neg (net 1))"]
    );
    // A group in a chain is in parallel between its two nodes: the explicit member and the
    // tail (05 4.4.3); a part's `support` chain runs at the part.
    assert_eq!(
        lines(&checked, &done, "(chain"),
        [
            "(chain .reg .reg.ic.sw.pos (part .reg.inductor .reg.inductor.a .reg.inductor.b) .reg.vout.pos)",
            "(chain .reg .reg.vin.pos (parallel .reg.input_cap[0] .reg.input_cap[1..]) .reg.vin.neg)",
            "(chain .reg .reg.vout.pos (parallel .reg.output_cap[0] .reg.output_cap[1..]) .reg.vout.neg)",
            "(chain .reg.ic .reg.ic.bst (part .reg.ic.cboot .reg.ic.cboot.a .reg.ic.cboot.b) .reg.ic.sw.pos)",
            "(chain .reg.divider .reg.divider.top (part .reg.divider.rtop .reg.divider.rtop.a .reg.divider.rtop.b) .reg.divider.fb (part .reg.divider.rbottom .reg.divider.rbottom.a .reg.divider.rbottom.b) .reg.divider.bottom)",
        ]
    );
    // The other names: the board's, and those derived from a first part pin.
    assert_eq!(
        names(&done),
        [
            ("given", "VIN".to_string()),
            ("default", "GND".to_string()),
            ("derived", "net-reg.ic.cboot.a".to_string()),
            ("derived", "net-reg.ic.cboot.b".to_string()),
            ("derived", "net-reg.ic.fb".to_string()),
            ("given", "3V3".to_string()),
        ]
    );
}

/// The I2C bus of `SensorNode` is one net per line, through the hub `.bus`, with the
/// controller's lines on it; it is named after its first part pin, a line coming after a
/// part's own pin (open question 6).
#[test]
fn sensor_node_has_one_net_per_bus_line() {
    let (checked, done) = board("src::boards::sensor_node", "SensorNode", &Choices::none());
    let sda: Vec<String> = lines(&checked, &done, "(net")
        .into_iter()
        .filter(|l| l.contains(" .bus.sda"))
        .collect();
    assert_eq!(
        sda,
        [r#"(net 8 "net-t1.i2c.sda" derived boundary .mcu.twim0.sda .t1.i2c.sda .t2.i2c.sda .pullups.bus.sda .pullups.sda_pullup.b .bus.sda)"#]
    );
    // An offered interface's `own` levels join the part's own rail inside it: aliases.
    assert_eq!(
        lines(&checked, &done, "(pin .mcu.twim0.levels.reference.pos "),
        ["(pin .mcu.twim0.levels.reference.pos alias .mcu.vdd.pos (net 5))"]
    );
}

/// Row 3 of design 1.2 (05 4.5.3).
#[test]
fn two_names_on_one_net() {
    let src = "\
import proof::sources::Rail
import proof::passive::Resistor

board Names {
    .supply: Rail { .pos.net &= \"A\" }
    .r: Resistor
    .r.a.net &= \"B\"
    .supply.pos ~ .r.a
}
";
    let (_, done) = board_with(src, "Names", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            r#"these pins are one net but name it differently: `A` on `.supply.pos`, `B` on `.r.a`"#
                .to_string(),
            "05-two-net-names"
        )]
    );
}

/// Two nets of one board that are not joined and have one name are an error (the owner,
/// 2026-12-22): here two rails' `GND` defaults, each net with a part's pin. Joined, they are
/// one net; with no part's pin, a net is no copper and is not counted.
#[test]
fn two_nets_with_one_name() {
    let src = "\
import proof::sources::Rail
import proof::passive::Resistor

board Grounds {
    .a: Rail
    .b: Rail
    .ra: Resistor
    .rb: Resistor
    .a.pos ~> .ra ~> .a.neg
    .b.pos ~> .rb ~> .b.neg
}
";
    let (_, done) = board_with(src, "Grounds", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "two nets are named GND: .a.neg's and .b.neg's; join them or rename one".to_string(),
            "05-one-name-two-nets"
        )]
    );
    let joined = src.replace("    .b.pos ~> .rb ~> .b.neg\n", "    .b.pos ~> .rb ~> .b.neg\n    .a.neg ~ .b.neg\n");
    let (_, done) = board_with(&joined, "Grounds", &Choices::none());
    assert_eq!(mine(&done, RULES), []);
    let named = src.replace("    .b: Rail\n", "    .b: Rail { .neg.net &= \"AGND\" }\n");
    let (_, done) = board_with(&named, "Grounds", &Choices::none());
    assert_eq!(mine(&done, RULES), []);
    // Rails with no part on them.
    let (_, done) = board_with(
        "import proof::sources::Rail\n\nboard Bare {\n    .a: Rail\n    .b: Rail\n}\n",
        "Bare",
        &Choices::none(),
    );
    assert_eq!(mine(&done, RULES), []);
}

/// A board's name replaces a rail's default (04 4.4.1): no fault.
#[test]
fn a_name_gives_way_to_no_default() {
    let src = "\
import proof::sources::Rail

board Zero {
    .a: Rail { .neg.net &= \"0V\" }
}
";
    let (_, done) = board_with(src, "Zero", &Choices::none());
    assert_eq!(mine(&done, RULES), []);
    assert!(names(&done).contains(&("given", "0V".to_string())));
}

/// Two `"GND"` defaults on one net give the same value, so they are one (04 4.4.3).
#[test]
fn two_equal_defaults_are_one() {
    let src = "\
import proof::sources::Rail

board Two {
    .a: Rail
    .b: Rail
    .a ~ .b
}
";
    let (_, done) = board_with(src, "Two", &Choices::none());
    assert_eq!(mine(&done, RULES), []);
    assert_eq!(
        names(&done),
        [
            ("derived", "net-a.pos".to_string()),
            ("default", "GND".to_string())
        ]
    );
}

/// `"GND"` and `"AGND"` defaults on one net are 04's two defaults, across definitions.
#[test]
fn two_different_defaults_on_one_net() {
    let src = "\
interface Dgnd {
    .neg: Pin power
    .neg.net ?= \"GND\"
}

interface Agnd {
    .neg: Pin power
    .neg.net ?= \"AGND\"
}

board Grounds {
    .d: Dgnd
    .a: Agnd
    .d.neg ~ .a.neg
}
";
    let (_, done) = board_with(src, "Grounds", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            ".d.neg.net has two defaults, at line 3 and line 8; keep one, and state the other with &="
                .to_string(),
            "04-two-defaults"
        )]
    );
}

/// Across files, each line says its file.
#[test]
fn two_defaults_in_two_files() {
    let src = "\
import proof::sources::Rail

interface Agnd {
    .neg: Pin power
    .neg.net ?= \"AGND\"
}

board Grounds {
    .r: Rail
    .a: Agnd
    .r.neg ~ .a.neg
}
";
    let (_, done) = board_with(src, "Grounds", &Choices::none());
    let found = mine(&done, RULES);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].0.starts_with(".r.neg.net has two defaults, at proof/sources.nsm line ")
            && found[0].0.contains(" and src/t.nsm line 5;"),
        "{found:?}"
    );
}


/// The class of the slot at `path` (`.a.neg.net`).
fn class_of(checked: &Checked, done: &Elaborated, path: &str) -> netsmith_elaborate::model::ClassId {
    let b = &done.board;
    let slot = (0..b.slots.len())
        .map(netsmith_elaborate::model::SlotId::new)
        .find(|&s| netsmith_elaborate::messages::slot_path(&checked.program, b, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    b.slot(slot).class
}

/// The `.net` slots of the pins of one net are one class (design 3.3), so the class says the
/// net's name; the `.net` of a pin on another net is a class of its own.
#[test]
fn the_net_slots_of_one_net_are_one_class() {
    let src = "\
import proof::sources::Rail

board Two {
    .a: Rail
    .b: Rail
    .a ~ .b
}
";
    let (checked, done) = board_with(src, "Two", &Choices::none());
    let a = class_of(&checked, &done, ".a.neg.net");
    assert_eq!(a, class_of(&checked, &done, ".b.neg.net"));
    assert_ne!(a, class_of(&checked, &done, ".a.pos.net"));
    assert_eq!(class_of(&checked, &done, ".a.pos.net"), class_of(&checked, &done, ".b.pos.net"));
    assert_eq!(
        done.board.class(a).design,
        netsmith_elaborate::model::Design::Known(netsmith_semantics::ir::Value::Text(
            "GND".to_string()
        ))
    );
}

/// Each fault of a net's name is reported once, by the nets, though the flow's class of the
/// net's `.net` slots holds both statements: row 3, and two `.net` defaults.
#[test]
fn a_net_s_name_faults_are_reported_once() {
    let names = "\
import proof::sources::Rail
import proof::passive::Resistor

board Names {
    .supply: Rail { .pos.net &= \"A\" }
    .r: Resistor
    .r.a.net &= \"B\"
    .supply.pos ~ .r.a
}
";
    let (_, done) = board_with(names, "Names", &Choices::none());
    let found = crate::common::messages(&done);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "05-two-net-names");

    let defaults = "\
interface Dgnd {
    .neg: Pin power
    .neg.net ?= \"GND\"
}

interface Agnd {
    .neg: Pin power
    .neg.net ?= \"AGND\"
}

board Grounds {
    .d: Dgnd
    .a: Agnd
    .d.neg ~ .a.neg
}
";
    let (_, done) = board_with(defaults, "Grounds", &Choices::none());
    let found = crate::common::messages(&done);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, "04-two-defaults");
}

/// Modules with a group of pins each, of different counts (finding 1).
const GROUPS: &str = "\
import proof::passive::Resistor

module M {
    .p: 1..3 x Pin
    .r: Resistor
    .p[0] ~ .r.a
}
module N {
    .q: 2..3 x Pin
    .r: Resistor
    .q[1] ~ .r.a
}
module F {
    .q: 3 x Pin
    .r: Resistor
    .q[2] ~ .r.a
}
module L {
    .q: 1..5 x Pin
}

board B {
    .m: M
    .n: N
    .f: F
    .l: L
    .m.p ~ .n.q
    .m.p ~ .f.q
    .m.p ~ .l.q
}
";

#[test]
fn two_groups_join_index_by_index_and_their_tails_tie_their_counts() {
    let (checked, done) = board_with(GROUPS, "B", &Choices::none());
    // A tail joins a tail from the same index, and their counts are one.
    assert_eq!(
        lines(&checked, &done, "(count"),
        [
            "(count .m.p 1..3)",
            "(count .n.q 2..3)",
            "(count .l.q 1..5 (same #0))",
        ]
    );
    let nets = lines(&checked, &done, "(net ");
    assert!(
        nets.iter()
            .any(|n| n.ends_with("derived (tail #0 1) .m.p[1..] .l.q[1..])")),
        "{nets:#?}"
    );
    // `.n.q` has a member `[1]` that `.m.p`'s tail stands for, and `.f.q` has no tail:
    // neither pairs `[i]` with `[i]` for every count. Only `[0]` is joined.
    let one = "a join pairs `[i]` with `[i]`, so their counts must be one: give both the same count, or ranges from the same lowest count";
    assert_eq!(
        mine(&done, RULES),
        [
            (
                format!("`.m.p` is a group of 1..3 and `.n.q` a group of 2..3; {one}"),
                "05-no-partner"
            ),
            (
                format!("`.m.p` is a group of 1..3 and `.f.q` a group of 3; {one}"),
                "05-no-partner"
            ),
        ]
    );
    assert!(
        nets.iter()
            .any(|n| n.ends_with(" .m.p[0] .m.r.a .n.q[0] .f.q[0] .l.q[0])")),
        "{nets:#?}"
    );
    assert!(
        !nets.iter().any(|n| n.contains(".m.p[1..] .n.q[1]")),
        "{nets:#?}"
    );
}

/// An unnamed net is named by its first part pin in the board's depth-first order of
/// declaration, though the tree made it in a later round (open question 6; finding 7).
#[test]
fn a_net_is_named_by_its_first_part_pin_in_declaration_order() {
    let src = "\
import proof::passive::Resistor

module M {
    .on: Bool
    .on ?= true
    .p: Pin
    if .on {
        .r: Resistor
        .r.a ~ .p
    }
}

board T {
    .m: M
    .z: Resistor
    .m.p ~ .z.a
}
";
    let (checked, done) = board_with(src, "T", &Choices::none());
    assert!(done.diagnostics.is_empty(), "{:?}", done.diagnostics);
    assert_eq!(
        lines(&checked, &done, "(net "),
        [
            "(net 0 \"net-m.r.a\" derived .m.p .m.r.a .z.a)",
            "(net 1 \"net-m.r.b\" derived .m.r.b)",
            "(net 2 \"net-z.b\" derived .z.b)",
        ]
    );
}
