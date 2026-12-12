//! What a stack of boards asks of the solver (ADR 0147): the contacts between two neighbouring
//! boards carry the current that crosses there, wherever power is fed in or drawn.

use netsmith_check::{Checked, Loader, check};
use netsmith_solve::{Catalogs, Solution, solve_system};

fn run(src: &str) -> (Checked, Solution) {
    let c = check("stack.nsm", src, &Loader::std());
    assert!(c.is_ok(), "the source should check clean:\n{}\n{src}", c.render());
    let s = solve_system(&c.systems[0], &Catalogs::jlcpcb());
    (c, s)
}

fn messages(s: &Solution) -> Vec<String> {
    s.diagnostics.iter().map(|d| d.message.clone()).collect()
}

/// Nothing is wrong and every requirement was evaluated.
fn passes(src: &str) {
    let (_, s) = run(src);
    assert!(s.diagnostics.is_empty(), "{:#?}\n{src}", messages(&s));
    assert!(
        s.deferred.is_empty(),
        "{:?}",
        s.deferred
            .iter()
            .map(|&i| s.model.show_expr(&s.model.relations()[i].rhs))
            .collect::<Vec<_>>()
    );
}

/// The messages of the failed requirements on contacts, with the line of each.
fn overloaded(src: &str) -> Vec<(String, String)> {
    let (_, s) = run(src);
    let found: Vec<(String, String)> = s
        .diagnostics
        .iter()
        .map(|d| {
            let line = src[d.span.start..d.span.end].to_string();
            (line, d.message.clone())
        })
        .collect();
    assert!(!found.is_empty(), "nothing was refused:\n{src}");
    for (_, m) in &found {
        assert!(m.contains("pin_current"), "another fault: {m}");
    }
    found
}

/// The gaps refused, by the upper board of each, sorted and each once.
fn gaps(src: &str) -> Vec<String> {
    let mut lines: Vec<String> = overloaded(src)
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    lines.sort();
    lines.dedup();
    lines
}

/// A 1x4 stack-through connector rated 1 A a contact: ground on 1 and 2 on each board, the rail
/// on 3 and 4.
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
        .pin_current &= 1A
    }
}
";

/// A board on the stack that gives (positive) or draws (negative) `current` on the rail, with
/// its ground on `grounds` of the connector's contacts and the rail on `supplies`.
fn board_on(name: &str, current: &str, grounds: &[u32], supplies: &[u32]) -> String {
    let wires: String = grounds
        .iter()
        .map(|n| format!("    .v5.neg ~ .j.p{n}\n"))
        .chain(
            supplies
                .iter()
                .map(|n| format!("    .v5.pos ~ .j.p{n}\n")),
        )
        .collect();
    format!(
        "board {name} {{
    .v5: Rail {{ .pos.net &= \"5V\"; .neg.net &= \"GND\"; .current &= {current} }}
    .j: Stack1x4
{wires}}}
"
    )
}

/// A board on two contacts of each: 2 A on the rail and 2 A on the ground.
fn board(name: &str, current: &str) -> String {
    board_on(name, current, &[1, 2], &[3, 4])
}

/// Boards with these currents, bottom first, stacked in order: `.a` under `.b` and so on.
fn stack(currents: &[&str]) -> String {
    let names = ["a", "b", "c", "d"];
    let boards: String = currents
        .iter()
        .zip(names)
        .map(|(i, n)| board(&n.to_uppercase(), i))
        .collect();
    let members: String = names[..currents.len()]
        .iter()
        .map(|n| format!("    .{n}: {}\n", n.to_uppercase()))
        .collect();
    let mates: String = names[..currents.len()]
        .windows(2)
        .map(|p| format!("    .{}.j.mating ~ .{}.j.mating\n", p[0], p[1]))
        .collect();
    format!("{PARTS}{boards}system S {{\n{members}{mates}}}\n")
}

const AB: &str = ".a.j.mating ~ .b.j.mating";
const BC: &str = ".b.j.mating ~ .c.j.mating";
const CD: &str = ".c.j.mating ~ .d.j.mating";

#[test]
fn a_stack_is_judged_gap_by_gap_and_not_by_the_current_of_the_whole_chain() {
    // Fed at the bottom with up to 4 A. Each gap carries only what the boards above it draw,
    // never what the supply could give.
    passes(&stack(&["0A..4A", "-100mA", "-100mA", "-100mA"]));
    // 3.6 A crosses the first gap, 2.4 A the second and 1.2 A the third: two contacts of 1 A
    // carry the third only.
    let src = stack(&["0A..4A", "-1.2A", "-1.2A", "-1.2A"]);
    assert_eq!(gaps(&src), [AB, BC]);
}

#[test]
fn power_is_fed_in_at_any_board() {
    // Fed at the top: the gaps are the other way round.
    let src = stack(&["-1.2A", "-1.2A", "-1.2A", "0A..4A"]);
    assert_eq!(gaps(&src), [BC, CD]);
    // Fed in the middle: 1.8 A down and 1.8 A up, and no gap carries the 3.6 A.
    passes(&stack(&["-1.8A", "0A..4A", "-900mA", "-900mA"]));
}

#[test]
fn a_supply_larger_than_the_contacts_is_no_fault_when_the_loads_are_small() {
    // The supply could give 10 A; what crosses is what the other side draws.
    passes(&stack(&["0A..10A", "-500mA", "-500mA"]));
    passes(&stack(&["-500mA", "-500mA", "0A..10A"]));
}

#[test]
fn a_range_of_draw_is_judged_at_its_worst() {
    passes(&stack(&["0A..4A", "-1A..-100mA", "-1A..0A"]));
    let src = stack(&["0A..4A", "-1.5A..-100mA", "-600mA..0A"]);
    assert_eq!(gaps(&src), [AB]);
}

#[test]
fn a_current_drawn_by_a_board_above_a_spacer_crosses_both_gaps() {
    let src = format!(
        "{PARTS}{}board B {{ .j: Stack1x4 }}\n{}system S {{
    .a: A
    .b: B
    .c: C
    .a.j.mating ~ .b.j.mating
    .b.j.mating ~ .c.j.mating
}}
",
        board("A", "0A..4A"),
        board("C", "-2.5A"),
    );
    assert_eq!(gaps(&src), [AB, BC]);
    passes(&src.replace("-2.5A", "-2A"));
}

#[test]
fn the_ground_contacts_carry_the_return() {
    // The rail has two contacts and the ground one: 1.5 A comes back over 1 A.
    let src = format!(
        "{PARTS}{}{}system S {{
    .a: A
    .b: B
    .a.j.mating ~ .b.j.mating
}}
",
        board_on("A", "0A..4A", &[1], &[3, 4]),
        board_on("B", "-1.5A", &[1], &[3, 4]),
    );
    let found = overloaded(&src);
    assert!(found.iter().all(|(line, _)| line == AB), "{found:#?}");
    passes(&src.replace("-1.5A", "-1A"));
}

#[test]
fn a_card_in_a_socket_on_the_stack_draws_through_the_gaps_below_it() {
    // The card hangs off the middle board by an ordinary mate, which has no port of its own
    // for the rail: what it draws crosses the first gap, and not the second.
    let src = |card: &str| {
        format!(
            "{PARTS}{}board B {{
    .j: Stack1x4
    .s: Socket1x4
    .j.p1 ~ .s.p1
    .j.p2 ~ .s.p2
    .j.p3 ~ .s.p3
    .j.p4 ~ .s.p4
}}
{}board Card {{
    .v5: Rail {{ .pos.net &= \"5V\"; .neg.net &= \"GND\"; .current &= {card} }}
    .j: Header1x4
    .v5.neg ~ .j.p1
    .v5.neg ~ .j.p2
    .v5.pos ~ .j.p3
    .v5.pos ~ .j.p4
}}
system S {{
    .a: A
    .b: B
    .c: C
    .card: Card
    .a.j.mating ~ .b.j.mating
    .b.j.mating ~ .c.j.mating
    .card.j.mating ~ .b.s.mating
}}
",
            board("A", "0A..6A"),
            board("C", "-100mA"),
        )
    };
    passes(&src("-1.5A"));
    assert_eq!(gaps(&src("-2.5A")), [AB]);
}

#[test]
fn a_board_that_names_a_rail_it_does_not_use_draws_nothing() {
    // Its port has no current stated and nothing inside takes any, so it is 0 A: neither a
    // load nor a supply that has to cover the others.
    let src = stack(&["0A..4A", "-1A", "-1A"]).replacen("; .current &= -1A", "", 1);
    passes(&src);
}

#[test]
fn a_stack_with_no_supply_on_a_rail_is_refused() {
    let (_, s) = run(&stack(&["-100mA", "-100mA", "-100mA"]));
    let msgs = messages(&s);
    assert!(
        msgs.iter()
            .any(|m| m.contains("the currents at the join `a.v5 ~ b.v5 ~ c.v5` cannot add up to zero")),
        "{msgs:#?}"
    );
}

#[test]
fn logic_levels_are_checked_across_a_board_that_only_passes_the_line() {
    let src = |vih: &str| {
        format!(
            "{PARTS}
import std::logic::Logic

part Driver {{
    .vdd: Rail
    .out: Logic
    .out.reference ~ .vdd
    .out.voh &= 2.4V
    .out.vol &= 0.1V
    pins {{
        .vdd.pos   power  \"VDD\" \"1\"
        .vdd.neg   power  \"GND\" \"2\"
        .out.line  output \"OUT\" \"3\"
    }}
}}

part Receiver {{
    .vdd: Rail
    .in: Logic
    .in.reference ~ .vdd
    .in.vih &= {vih}
    .in.vil &= 0.8V
    pins {{
        .vdd.pos   power \"VDD\" \"1\"
        .vdd.neg   power \"GND\" \"2\"
        .in.line   input \"IN\"  \"3\"
    }}
}}

board A {{
    .v3: Rail {{ .pos.net &= \"3V3\"; .neg.net &= \"GND\"; .voltage &= 3.3V }}
    .u: Driver
    .u.vdd ~ .v3
    .j: Stack1x4
    .v3.neg ~ .j.p1
    .u.out.line ~ .j.p3
}}
board B {{ .j: Stack1x4 }}
board C {{
    .v3: Rail {{ .pos.net &= \"3V3\"; .neg.net &= \"GND\"; .voltage &= 3.3V }}
    .u: Receiver
    .u.vdd ~ .v3
    .j: Stack1x4
    .v3.neg ~ .j.p1
    .u.in.line ~ .j.p3
}}
system S {{
    .a: A
    .b: B
    .c: C
    .a.j.mating ~ .b.j.mating
    .b.j.mating ~ .c.j.mating
}}
"
        )
    };
    let (_, fine) = run(&src("2V"));
    assert!(fine.diagnostics.is_empty(), "{:#?}", messages(&fine));
    let (_, s) = run(&src("2.8V"));
    let msgs = messages(&s);
    assert_eq!(msgs.len(), 1, "{msgs:#?}");
    for needle in [
        "of `a`",
        "of `c`",
        "`a.j` pin 3 against `c.j` pin 3",
        "voh",
        "vih",
    ] {
        assert!(msgs[0].contains(needle), "`{needle}` is not in: {}", msgs[0]);
    }
}
