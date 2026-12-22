//! The circuit questions (EP5; 10 4.3, 14 4.2; design 3.5): `ends`, `used`, `board`,
//! `parts_on`, `chain_start`, `upstream`, `connected`, and the nodes `voltage`, `up_at` and
//! `time_at`, read off the statements that ask them.

use netsmith_elaborate::model::{IExpr, IPiece, IRelation};
use netsmith_elaborate::{Choices, Elaborated, print};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, board, board_with, mine};

/// EP5's rule codes of questions.
const RULES: &[&str] = &["10-board-two"];

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for (module, name) in BOARDS {
        let (_, done) = board(module, name, &Choices::none());
        assert_eq!(mine(&done, RULES), [], "{name}");
    }
}

/// The relations whose source text starts with `text`, at the instance `scope`, printed.
fn relations(checked: &Checked, done: &Elaborated, scope: &str, text: &str) -> Vec<String> {
    let at = |r: &&IRelation| done.board.inst(r.written.scope).path.dotted() == scope;
    done.board
        .relations
        .iter()
        .filter(|r| r.written.text.starts_with(text))
        .filter(at)
        .map(|r| {
            format!(
                "{} {}",
                print::expr(&checked.program, &done.board, &r.left),
                print::expr(&checked.program, &done.board, &r.right)
            )
        })
        .collect()
}

/// The conditions of the checks of the instance `inst`, printed.
fn checks(checked: &Checked, done: &Elaborated, inst: &str) -> Vec<String> {
    done.board
        .checks
        .iter()
        .filter(|c| done.board.inst(c.inst).path.dotted() == inst)
        .map(|c| print::expr(&checked.program, &done.board, &c.cond))
        .collect()
}

fn show(checked: &Checked, done: &Elaborated, e: &IExpr) -> String {
    print::expr(&checked.program, &done.board, e)
}

fn sensor_node() -> (Checked, Elaborated) {
    board("src::boards::sensor_node", "SensorNode", &Choices::none())
}

/// `ends(.bus)` of the pull-ups is every other end of the bus, the MCU's offered controller and
/// the two sensors, and not the board's hub `.bus`, which the board joins whole to the others
/// (open question 7).
#[test]
fn ends_of_the_pullups_bus_leave_out_the_hub() {
    let (checked, done) = sensor_node();
    assert_eq!(
        relations(&checked, &done, ".pullups", ".bus_capacitance =="),
        [
            ".pullups.bus_capacitance (+ (sum ((else .mcu.twim0.capacitance 0.00000000001) \
             (else .t1.i2c.capacitance 0.00000000001) (else .t2.i2c.capacitance 0.00000000001))) \
             (else .pullups.trace_capacitance 0))"
        ]
    );
}

/// The `for e in ends(.bus)` of the pull-ups holds its body once per end, its `if` read for
/// each end, and `{e}` in a message names the end.
#[test]
fn a_for_over_ends_runs_once_per_end() {
    let (checked, done) = sensor_node();
    let supply: Vec<String> = checks(&checked, &done, ".pullups")
        .into_iter()
        .filter(|c| c.starts_with("(<= (max .pullups.supply.voltage)"))
        .collect();
    assert_eq!(
        supply,
        [
            "(<= (max .pullups.supply.voltage) (+ (max .mcu.twim0.levels.reference.voltage) 0.5))",
            "(<= (max .pullups.supply.voltage) (+ (max .t1.i2c.levels.reference.voltage) 0.5))",
            "(<= (max .pullups.supply.voltage) (+ (max .t2.i2c.levels.reference.voltage) 0.5))",
        ]
    );
    let guards: Vec<String> = done
        .board
        .checks
        .iter()
        .filter_map(|c| c.guard.as_ref())
        .map(|g| print::expr(&checked.program, &done.board, g))
        .filter(|g| g.contains("sink_current"))
        .collect();
    assert_eq!(
        guards,
        [
            "(given .mcu.twim0.sink_current)",
            "(given .t1.i2c.sink_current)",
            "(given .t2.i2c.sink_current)",
        ]
    );
    let named: Vec<String> = done
        .board
        .checks
        .iter()
        .filter(|c| done.board.inst(c.inst).path.dotted() == ".pullups")
        .flat_map(|c| c.message.iter().skip(1))
        .filter_map(|p| match p {
            IPiece::SelfPath(p) => Some(p.dotted()),
            _ => None,
        })
        .collect();
    assert_eq!(
        named,
        [".mcu.twim0", ".t1.i2c", ".t2.i2c", ".mcu.twim0", ".t1.i2c", ".t2.i2c"]
    );
}

/// `used(o)` is known at elaboration: the board joins `.twim0` and not `.twim1`, so the
/// part's check over them reaches the Judge stage with constants (07b 4.3).
#[test]
fn used_is_a_constant() {
    let (checked, done) = sensor_node();
    assert!(
        checks(&checked, &done, ".mcu").contains(&"(<= (count (true false)) 1)".to_string()),
        "{:?}",
        checks(&checked, &done, ".mcu")
    );
}

/// `board(Environment)` is the board's `.env`, an `Industrial`, which provides it.
#[test]
fn board_finds_the_environment_by_its_type() {
    let (checked, done) = sensor_node();
    assert!(
        checks(&checked, &done, ".reg.inductor")
            .contains(&"(>= (min .env.temperature) .reg.inductor.temp_min)".to_string())
    );
}

/// A board with no environment gives `board(Environment)` not given (10 4.3.7).
#[test]
fn board_with_none_is_not_given() {
    let (checked, done) = board("src::boards::indicator", "Indicator", &Choices::none());
    assert!(
        checks(&checked, &done, ".r1").contains(&"(>= (min absent) .r1.temp_min)".to_string()),
        "{:?}",
        checks(&checked, &done, ".r1")
    );
}

/// Two members of one type found by `board(T)` (open question 13; wording awaiting the
/// owner's review).
#[test]
fn two_environments_are_an_error() {
    let src = r#"import proof::env::{Industrial, Commercial}
import proof::passive::Resistor

board Twice {
    .inside: Industrial
    .outside: Commercial
    .r: Resistor
}
"#;
    let (_, done) = board_with(src, "Twice", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.inside` and `.outside` are both an Environment; a board has one".to_string(),
            "10-board-two"
        )]
    );
}

/// A part that asks what is on its pin's net, beside the buck's output.
const ASKS: &str = r#"import proof::sources::Rail
import proof::regulator::Buck
import proof::passive::Capacitor
import proof::env::Part
import src::parts::Zbuck

/// Asks what is on its pin's net. Invented.
part Zask {
    .total: Capacitance
    .total == sum(c in parts_on(.a, Capacitor): c.capacitance)
    .parts: Number
    .parts == count(parts_on(.a, Part))
    .v: Voltage
    .v == voltage(.a, .a)

    pins {
        .a  passive  "A"  "1"
    }

    order (.mpn, .package) {
        "ZASK-1" "0402"  source "invented for netsmith's elaboration tests"
    }
}

board Asks {
    .input: Rail { .voltage &= 12V +/- 10% }
    .reg: Buck<Zbuck> { .vout.voltage &= 3.3V +/- 3% }
    .input ~ .reg.vin
    .reg.ic.en ~ .input.pos
    .x: Zask
    .x.a ~ .reg.vout.pos
}
"#;

/// `parts_on(.a, Capacitor)` from a part on the buck's output is its output capacitor, with
/// the group's tail and its multiplicity; `parts_on(.a, Part)` leaves out the asker.
#[test]
fn parts_on_holds_the_tail_and_not_the_asker() {
    let (checked, done) = board_with(ASKS, "Asks", &Choices::none());
    assert_eq!(
        relations(&checked, &done, ".x", ".total =="),
        [".x.total (sum (.reg.output_cap[0].capacitance) (tail #1 1 .reg.output_cap[1..].capacitance))"]
    );
    let parts = relations(&checked, &done, ".x", ".parts ==");
    assert_eq!(parts.len(), 1);
    assert!(parts[0].contains("(tail #1 1 true)"), "{}", parts[0]);
    // The inductor, the divider's top resistor, the first output capacitor and the tail.
    assert_eq!(parts[0].matches("true").count(), 4, "{}", parts[0]);
    let v = relations(&checked, &done, ".x", ".v ==");
    assert_eq!(v.len(), 1);
    assert!(v[0].starts_with(".x.v (voltage net"), "{}", v[0]);
}

/// Resistors that ask where their chain starts, and what is before them.
const CHAINS: &str = r#"import proof::sources::Rail

/// A resistor that asks about its chain. Invented.
part Zr {
    .resistance: Resistance
    .resistance &= 1kohm
    .start: Voltage
    .start == chain_start(Rail).voltage
    .before: Number
    .before == count(upstream(Zr))

    dc resistor(from: .a, to: .b, resistance: .resistance)

    pins {
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }

    order (.mpn, .package) {
        "ZR-1" "0402"  source "invented for netsmith's elaboration tests"
    }
}

/// A chain from a pin of the module's own: no `Rail` owns its start.
module Div {
    .top: Pin
    .bottom: Pin
    .r: Zr
    .top ~> .r ~> .bottom
}

board Chains {
    .out: Rail { .voltage &= 5V }
    .d: Div
    .d.top ~ .out.pos
    .d.bottom ~ .out.neg
    .r1: Zr
    .r2: Zr
    .out.pos ~> .r1 ~> .r2 ~> .out.neg
    .lone: Zr
}
"#;

/// `chain_start(Rail)` is the rail whose pin starts the chain (`.r1`), or, when the start pin
/// belongs to no rail (`.d.top`), the rail on its net nearest in the tree (open question 8);
/// a part in no chain gets one not given. `upstream(Zr)` is the `Zr` before the asker.
#[test]
fn chain_start_and_upstream() {
    let (checked, done) = board_with(CHAINS, "Chains", &Choices::none());
    let start = |inst: &str| relations(&checked, &done, inst, ".start ==");
    assert_eq!(start(".r1"), [".r1.start .out.voltage"]);
    assert_eq!(start(".r2"), [".r2.start .out.voltage"]);
    assert_eq!(start(".d.r"), [".d.r.start .out.voltage"]);
    assert_eq!(start(".lone"), [".lone.start absent"]);
    let before = |inst: &str| relations(&checked, &done, inst, ".before ==");
    assert_eq!(before(".r1"), [".r1.before (count ())"]);
    assert_eq!(before(".r2"), [".r2.before (count (true))"]);
}

/// A board that asks about the MCU's lines.
const LINES: &str = r#"import proof::sources::Rail
import proof::passive::Resistor
import src::parts::Zmcu

board Lines {
    .supply: Rail { .voltage &= 3.3V }
    .mcu: Zmcu
    .supply ~ .mcu.vdd
    .r: Resistor
    .mcu.p01 ~ .r.a
    .r.b ~ .supply.neg
    .on_p00: Bool
    .on_p00 == connected(.mcu.twim0.sda, .mcu.p00)
    .on_p01: Bool
    .on_p01 == connected(.mcu.twim0.sda, .mcu.p01)
    .grounded: Bool
    .grounded == connected(.r.b, .mcu.vdd.neg)
    check min(up_at(.supply.pos)) >= 0s else error "the supply comes up"
    check max(time_at(.supply.pos, 1V)) <= 1s else error "the supply reaches 1 V"
}
"#;

/// `connected` is `true` on one net, `LineOn` for a line and a pin it may still be put on, and
/// `false` for a pin the board joins directly, which no line goes on (07b 4.2.3; 10 4.4.3).
/// `up_at` and `time_at` are nodes over the supply's net.
#[test]
fn connected_waits_for_a_line_and_the_time_nodes() {
    let (checked, done) = board_with(LINES, "Lines", &Choices::none());
    let line = done
        .board
        .lines
        .iter()
        .position(|l| show(&checked, &done, &IExpr::Pin(l.node)) == ".mcu.twim0.sda")
        .expect("the line .mcu.twim0.sda");
    assert_eq!(
        relations(&checked, &done, ".", ".on_p00 =="),
        [format!(".on_p00 (line-on {line} .mcu.p00)")]
    );
    assert_eq!(relations(&checked, &done, ".", ".on_p01 =="), [".on_p01 false"]);
    assert_eq!(relations(&checked, &done, ".", ".grounded =="), [".grounded true"]);
    let supply = checks(&checked, &done, ".");
    assert!(
        supply.iter().any(|c| c.starts_with("(>= (min (up_at net")),
        "{supply:?}"
    );
    assert!(
        supply.iter().any(|c| c.starts_with("(<= (max (time_at net") && c.contains(" 1)) 1)")),
        "{supply:?}"
    );
}

/// The questions over nets are answered once the nets are built, whatever the nets are
/// called: a net named with the empty text is still a net.
#[test]
fn questions_wait_for_the_nets_not_for_their_names() {
    let src = r#"import proof::sources::Rail
import proof::passive::Resistor

board Unnamed {
    .supply: Rail { .voltage &= 3.3V; .pos.net &= "" }
    .r: Resistor
    .supply.pos ~ .r.a
    .r.b ~ .supply.neg
    .on: Bool
    .on == connected(.r.a, .supply.pos)
}
"#;
    let (checked, done) = board_with(src, "Unnamed", &Choices::none());
    assert_eq!(relations(&checked, &done, ".", ".on =="), [".on true"]);
}

/// `ends` reads the board's statements once they are final, not a new list per question: a
/// board that asks it three times builds as many lists as one that asks it once.
#[test]
fn ends_does_not_rebuild_the_statements() {
    let asks = |n: usize| {
        let mut src = String::from(
            "import proof::bus::I2c\nimport src::parts::Zsense\n\nboard Asks {\n    .t: Zsense\n    .bus: I2c\n    .t.i2c ~ .bus\n",
        );
        for i in 0..n {
            src.push_str(&format!(
                "    .c{i}: Capacitance\n    .c{i} == sum(e in ends(.bus): e.capacitance else 10pF)\n"
            ));
        }
        src.push_str("}\n");
        let checked = crate::common::with(&src);
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        let unit = crate::common::def(&checked, "src::t", "Asks");
        let mut e = netsmith_elaborate::Elaborator::new(&checked.program, &checked.sources, unit);
        e.run(&Choices::none());
        e.work().lists
    };
    let (one, three) = (asks(1), asks(3));
    println!("statement lists: {one} for one question, {three} for three");
    assert_eq!(one, three);
}
