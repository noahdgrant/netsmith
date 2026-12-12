//! Boards stacked on stack-through connectors (ADR 0147): which mates can be built, the checks
//! along a line that crosses several boards, and the ports and grounds a stack joins. The current
//! through its contacts is in `netsmith-solve`'s `tests/mate_stack.rs`.

use netsmith_check::*;

fn run(src: &str) -> Checked {
    check("stack.nsm", src, &Loader::std())
}

fn messages(c: &Checked) -> Vec<String> {
    c.diagnostics.iter().map(|d| d.message.clone()).collect()
}

fn clean(src: &str) -> Checked {
    let c = run(src);
    assert!(c.is_ok(), "{}\n{src}", c.render());
    c
}

/// The one error `src` has, which must mention each needle.
fn refused(src: &str, needles: &[&str]) {
    let c = run(src);
    let msgs = messages(&c);
    assert_eq!(msgs.len(), 1, "expected one error: {msgs:#?}\n{src}");
    for needle in needles {
        assert!(
            msgs[0].contains(needle),
            "`{needle}` is not in: {}",
            msgs[0]
        );
    }
}

/// A 1x4 connector of each gender, and parts that drive and read a line. All invented.
const PARTS: &str = "
import std::parts::connector::{Header1x4, Mating, Socket1x4}
import std::sources::Rail

part Stack1x4 {
    pins {
        .p1 passive \"P1\" \"1\"
        .p2 passive \"P2\" \"2\"
        .p3 passive \"P3\" \"3\"
        .p4 passive \"P4\" \"4\"
    }
    .mating: Mating {
        .kind &= \"pin_header\"
        .gender &= \"stack_through\"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 4
    }
}

part Driver {
    pins {
        .y output \"Y\" \"1\"
    }
}

part Reader {
    pins {
        .a input \"A\" \"1\"
    }
}
";

/// A board with a stack connector `j`: ground on contact 1, a 5 V rail on contact 2, and
/// `body` for the rest.
fn board(name: &str, body: &str) -> String {
    format!(
        "board {name} {{
    .v5: Rail {{ .pos.net &= \"5V\"; .neg.net &= \"GND\"; .voltage &= 5V +/- 5% }}
    .j: Stack1x4
    .v5.neg ~ .j.p1
    .v5.pos ~ .j.p2
    {body}
}}
"
    )
}

/// A board that only has its connector: every contact passes through it.
fn spacer(name: &str) -> String {
    format!("board {name} {{\n    .j: Stack1x4\n}}\n")
}

fn system(members: &[(&str, &str)], mates: &[(&str, &str)], more: &str) -> String {
    let members: String = members
        .iter()
        .map(|(n, t)| format!("    .{n}: {t}\n"))
        .collect();
    let mates: String = mates
        .iter()
        .map(|(a, b)| format!("    .{a}.mating ~ .{b}.mating\n"))
        .collect();
    format!("system S {{\n{members}{mates}{more}}}\n")
}

/// Three boards, `.a` under `.b` under `.c`, of the types `A`, `B` and `C`.
fn three(a: &str, b: &str, c: &str) -> String {
    format!(
        "{PARTS}{a}{b}{c}{}",
        system(
            &[("a", "A"), ("b", "B"), ("c", "C")],
            &[("a.j", "b.j"), ("b.j", "c.j")],
            ""
        )
    )
}

fn joins(c: &Checked) -> Vec<String> {
    let m = &c.system("S").unwrap().model;
    m.joins()
        .iter()
        .map(|&(a, b)| format!("{} ~ {}", m.path_of(a), m.path_of(b)))
        .collect()
}

fn grounds(c: &Checked) -> Vec<Vec<String>> {
    let m = &c.system("S").unwrap().model;
    m.ground_groups()
        .iter()
        .map(|g| {
            g.nets
                .iter()
                .map(|n| format!("{}.{}", m.path_of(n.board), n.net))
                .collect()
        })
        .collect()
}

fn role(c: &Checked, mate: usize, contact: usize) -> (Role, Role) {
    let c = &c.system("S").unwrap().model.mates()[mate].contacts[contact - 1];
    (c.a.role, c.b.role)
}

#[test]
fn three_boards_stack_on_their_stack_through_connectors() {
    let c = clean(&three(
        &board("A", ""),
        &board("B", ""),
        &board("C", ""),
    ));
    let m = &c.system("S").unwrap().model;
    assert_eq!(m.mates().len(), 2);
    assert_eq!(joins(&c), ["a.v5 ~ b.v5", "b.v5 ~ c.v5"]);
    // One balance over the three boards' rails.
    assert!(
        m.balances()
            .iter()
            .any(|b| b.net == "a.v5 ~ b.v5 ~ c.v5" && b.draws.len() == 3),
        "{:#?}",
        m.balances().iter().map(|b| &b.net).collect::<Vec<_>>()
    );
    assert_eq!(grounds(&c), [["a.GND", "b.GND", "c.GND"]]);
    // Each mate is listed with the join that reaches its far board.
    let listed: Vec<usize> = m.mates().iter().map(|m| m.ports.len()).collect();
    assert_eq!(listed, [1, 1]);
}

#[test]
fn two_connectors_side_by_side_stack_four_boards() {
    let two = |name: &str| {
        board(
            name,
            ".k: Stack1x4\n    .v5.neg ~ .k.p1\n    .v5.pos ~ .k.p4",
        )
    };
    let src = format!(
        "{PARTS}{}{}{}{}{}",
        two("A"),
        two("B"),
        two("C"),
        two("D"),
        system(
            &[("a", "A"), ("b", "B"), ("c", "C"), ("d", "D")],
            &[
                ("a.j", "b.j"),
                ("a.k", "b.k"),
                ("b.j", "c.j"),
                ("b.k", "c.k"),
                ("c.j", "d.j"),
                ("c.k", "d.k"),
            ],
            ""
        )
    );
    let c = clean(&src);
    assert_eq!(joins(&c), ["a.v5 ~ b.v5", "b.v5 ~ c.v5", "c.v5 ~ d.v5"]);
}

#[test]
fn a_board_that_only_passes_a_rail_and_a_ground_needs_no_port() {
    let c = clean(&three(&board("A", ""), &spacer("B"), &board("C", "")));
    assert_eq!(joins(&c), ["a.v5 ~ c.v5"]);
    // The spacer's contacts carry what runs past it.
    assert_eq!(role(&c, 0, 1), (Role::Ground, Role::Ground));
    assert_eq!(role(&c, 0, 2), (Role::Power, Role::Power));
    assert_eq!(role(&c, 0, 3), (Role::Open, Role::Open));
    // The grounds of the two boards are one, and the spacer has none of its own.
    assert_eq!(grounds(&c), [["a.GND", "c.GND"]]);
}

#[test]
fn voltages_agree_across_a_board_that_passes_the_rail() {
    let src = three(
        &board("A", ""),
        &spacer("B"),
        &board("C", "").replace("5V +/- 5%", "3.3V +/- 5%"),
    );
    // The values are equated; the solver says that they disagree.
    let c = clean(&src);
    let m = &c.system("S").unwrap().model;
    assert!(!m.equalities().is_empty());
}

#[test]
fn a_signal_goes_up_the_stack_to_a_board_that_reads_it() {
    let c = clean(&three(
        &board("A", ".d: Driver\n    .d.y ~ .j.p3"),
        &board("B", ""),
        &board("C", ".r: Reader\n    .r.a ~ .j.p3"),
    ));
    assert_eq!(role(&c, 0, 3), (Role::Signal, Role::Open));
    // Fed in at the top, read at the bottom.
    clean(&three(
        &board("A", ".r: Reader\n    .r.a ~ .j.p3"),
        &spacer("B"),
        &board("C", ".d: Driver\n    .d.y ~ .j.p3"),
    ));
}

#[test]
fn an_input_that_nothing_on_the_stack_drives_is_refused() {
    let src = three(
        &board("A", ""),
        &board("B", ""),
        &board("C", ".r: Reader\n    .r.a ~ .j.p3"),
    );
    let c = run(&src);
    let msgs = messages(&c);
    assert_eq!(msgs.len(), 1, "{msgs:#?}");
    assert!(msgs[0].contains("has an input and nothing that drives it"), "{msgs:#?}");
}

#[test]
fn two_outputs_at_the_two_ends_of_a_stack_are_refused() {
    refused(
        &three(
            &board("A", ".d: Driver\n    .d.y ~ .j.p3"),
            &board("B", ""),
            &board("C", ".d: Driver\n    .d.y ~ .j.p3"),
        ),
        &["is an output on two boards", "`a.d.y`", "`c.d.y`"],
    );
}

#[test]
fn power_and_ground_cannot_meet_however_many_boards_are_between_them() {
    refused(
        &three(
            &board("A", ".v5.pos ~ .j.p3"),
            &spacer("B"),
            &board("C", ".v5.neg ~ .j.p3"),
        ),
        &[
            "a line through the stack is",
            "power on `5V` of `.a`",
            "ground on `GND` of `.c`",
        ],
    );
}

#[test]
fn a_signal_and_a_rail_cannot_meet_across_the_stack() {
    refused(
        &three(
            &board("A", ".d: Driver\n    .d.y ~ .j.p3"),
            &spacer("B"),
            &board("C", ".v5.pos ~ .j.p3"),
        ),
        &["a line through the stack is", "signal on", "power on `5V` of `.c`"],
    );
}

#[test]
fn a_board_that_uses_the_stack_wires_its_ground() {
    let loose = "board C {
    .j: Stack1x4
    .r: Reader
    .r.a ~ .j.p3
}
";
    refused(
        &three(
            &board("A", ".d: Driver\n    .d.y ~ .j.p3"),
            &board("B", ""),
            loose,
        ),
        &[
            "`.c` takes power or signals from the stack",
            "contact 3 is a signal on `.c.j`",
            "wires no contact to its ground",
        ],
    );
}

#[test]
fn a_port_join_that_the_stack_makes_already_is_refused() {
    let src = three(&board("A", ""), &spacer("B"), &board("C", ""))
        .replace("    .b.j.mating ~ .c.j.mating\n", "    .b.j.mating ~ .c.j.mating\n    .a.v5 ~ .c.v5\n");
    refused(
        &src,
        &["`.a.v5` and `.c.v5` are already joined by the stack"],
    );
}

#[test]
fn two_ports_of_one_board_on_one_line_are_ambiguous() {
    let c = board("C", ".in: Rail\n    .in ~ .v5");
    refused(
        &three(&board("A", ""), &spacer("B"), &c),
        &["`.c.in`, `.c.v5` are all on the lines of the stack"],
    );
}

// ---- which mates can be built -----------------------------------------------------------

#[test]
fn an_ordinary_connector_still_mates_with_one_other() {
    let src = format!(
        "{PARTS}
board Low {{ .j: Socket1x4 }}
board High {{ .j: Header1x4 }}
{}",
        system(
            &[("low", "Low"), ("one", "High"), ("two", "High")],
            &[("low.j", "one.j"), ("low.j", "two.j")],
            ""
        )
    );
    refused(
        &src,
        &["`.low.j` is already mated; a connector mates with one other"],
    );
}

#[test]
fn a_stack_ends_in_a_plain_socket_below_and_a_plain_header_above() {
    let src = format!(
        "{PARTS}
board Low {{
    .gnd: Rail
    .j: Socket1x4
    .gnd.neg ~ .j.p1
}}
board High {{
    .gnd: Rail
    .j: Header1x4
    .gnd.neg ~ .j.p1
}}
{}{}",
        board("Mid", ""),
        system(
            &[("low", "Low"), ("m", "Mid"), ("n", "Mid"), ("high", "High")],
            &[("low.j", "m.j"), ("m.j", "n.j"), ("high.j", "n.j")],
            ""
        )
    );
    clean(&src);
}

#[test]
fn a_third_mate_of_a_stack_through_connector_is_refused() {
    let src = format!(
        "{PARTS}{}{}",
        spacer("B"),
        system(
            &[("a", "B"), ("b", "B"), ("c", "B"), ("d", "B")],
            &[("a.j", "b.j"), ("a.j", "c.j"), ("a.j", "d.j")],
            ""
        )
    );
    refused(&src, &["`.a.j` is already mated on both its faces"]);
}

#[test]
fn the_two_faces_of_a_connector_lead_to_two_boards() {
    let src = format!(
        "{PARTS}{}board Two {{ .j: Stack1x4; .k: Stack1x4 }}\n{}",
        spacer("B"),
        system(
            &[("a", "B"), ("b", "Two")],
            &[("a.j", "b.j"), ("a.j", "b.k")],
            ""
        )
    );
    refused(&src, &["`.a.j` is mated to two connectors of `.b`"]);
}

#[test]
fn a_connector_takes_one_header_and_one_socket_at_most() {
    for (plain, takes) in [("Header1x4", "two headers"), ("Socket1x4", "two sockets")] {
        let src = format!(
            "{PARTS}{}board P {{ .j: {plain} }}\n{}",
            spacer("B"),
            system(
                &[("mid", "B"), ("x", "P"), ("y", "P")],
                &[("mid.j", "x.j"), ("mid.j", "y.j")],
                ""
            )
        );
        refused(&src, &["`.mid.j` is stack-through", takes]);
    }
}

#[test]
fn a_column_of_connectors_cannot_end_in_a_header_at_both_ends() {
    let src = format!(
        "{PARTS}{}board P {{ .j: Header1x4 }}\n{}",
        spacer("B"),
        system(
            &[("x", "P"), ("m", "B"), ("n", "B"), ("y", "P")],
            &[("x.j", "m.j"), ("m.j", "n.j"), ("n.j", "y.j")],
            ""
        )
    );
    refused(&src, &["ends in a header at both ends"]);
}

#[test]
fn the_boards_of_a_stack_make_no_ring() {
    let src = format!(
        "{PARTS}{}{}",
        spacer("B"),
        system(
            &[("a", "B"), ("b", "B"), ("c", "B")],
            &[("a.j", "b.j"), ("b.j", "c.j"), ("c.j", "a.j")],
            ""
        )
    );
    refused(&src, &["closes a ring of boards"]);
}

#[test]
fn two_columns_cannot_put_two_boards_both_ways_round() {
    let src = format!(
        "{PARTS}
board X {{ .j: Socket1x4; .k: Stack1x4 }}
board Y {{ .j: Stack1x4; .k: Socket1x4 }}
{}",
        system(
            &[("x", "X"), ("y", "Y")],
            &[("x.j", "y.j"), ("x.k", "y.k")],
            ""
        )
    );
    refused(&src, &["point both ways"]);
}

#[test]
fn a_subset_of_a_connector_mated_on_both_faces_is_refused() {
    let src = three(&board("A", ""), &board("B", ""), &board("C", "")).replace(
        "    .b.j.mating ~ .c.j.mating\n",
        "    .b.j.mating ~ .c.j.mating\n    .b.j.mating.contacts &= 1..4\n",
    );
    refused(&src, &["`.b.j.mating.contacts` narrows a stack-through connector"]);
}

#[test]
fn a_soldered_joint_is_not_stack_through() {
    let src = format!("{PARTS}{}{}", spacer("B"), system(&[("a", "B"), ("b", "B")], &[("a.j", "b.j")], ""))
        .replace(".kind &= \"pin_header\"", ".kind &= \"land_grid\"");
    refused(&src, &["has the gender `stack_through`; a `land_grid` is a `module` or a `host`"]);
}

#[test]
fn the_order_the_mates_are_written_in_does_not_matter() {
    let a = three(&board("A", ""), &spacer("B"), &board("C", ""));
    let b = a.replace(
        "    .a.j.mating ~ .b.j.mating\n    .b.j.mating ~ .c.j.mating\n",
        "    .c.j.mating ~ .b.j.mating\n    .b.j.mating ~ .a.j.mating\n",
    );
    assert_ne!(a, b);
    let (a, b) = (clean(&a), clean(&b));
    assert_eq!(joins(&a), joins(&b));
    assert_eq!(grounds(&a), grounds(&b));
}

#[test]
fn a_card_on_one_board_of_a_stack_is_fed_through_it() {
    // `.mid` passes the rail to a card in its own socket, with no port of its own.
    let src = format!(
        "{PARTS}
board Mid {{
    .j: Stack1x4
    .s: Socket1x4
    .j.p1 ~ .s.p1
    .j.p2 ~ .s.p2
}}
board Card {{
    .v5: Rail {{ .pos.net &= \"5V\"; .neg.net &= \"GND\" }}
    .j: Header1x4
    .v5.neg ~ .j.p1
    .v5.pos ~ .j.p2
}}
{}{}",
        board("End", ""),
        system(
            &[("low", "End"), ("mid", "Mid"), ("high", "End"), ("card", "Card")],
            &[("low.j", "mid.j"), ("mid.j", "high.j"), ("card.j", "mid.s")],
            ""
        )
    );
    let c = clean(&src);
    let joins = joins(&c);
    assert_eq!(joins.len(), 2, "{joins:?}");
    assert!(joins.iter().any(|j| j.contains("card.v5")), "{joins:?}");
}

/// Pulls a line low; its high is a pull-up's, somewhere on the line.
const OPENER: &str = "
import std::parts::passive::Resistor

part Opener {
    .vdd: Rail
    pins {
        .vdd.pos power \"VDD\" \"1\"
        .vdd.neg power \"GND\" \"2\"
        .y open_drain \"Y\" \"3\"
    }
}
";

#[test]
fn a_pull_up_anywhere_on_the_stack_takes_an_open_drain_line_high() {
    let driver = board("A", ".u: Opener\n    .u.vdd ~ .v5\n    .u.y ~ .j.p3");
    let reader = ".r: Reader\n    .r.a ~ .j.p3";
    let pulled = format!(
        "{reader}\n    .r1: Resistor {{ .resistance &= 4.7kohm +/- 1% }}\n    .v5.pos ~> .r1 ~> .j.p3"
    );
    // Two boards up, past a board with nothing of its own.
    clean(&(OPENER.to_string() + &three(&driver, &spacer("B"), &board("C", &pulled))));
    let c = run(&(OPENER.to_string() + &three(&driver, &spacer("B"), &board("C", reader))));
    let msgs = messages(&c);
    assert!(
        msgs.iter().any(|m| m.contains("no pull-up")),
        "{msgs:#?}"
    );
}
