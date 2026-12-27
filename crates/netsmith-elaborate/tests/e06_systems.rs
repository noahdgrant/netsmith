//! Systems (EP7; 06 4.7, 10 4.3.2, 10 4.3.5, 12 4.3.2): a system is one tree whose member
//! boards keep their own nets, its joins and mates are links between them, values and
//! `ends` cross boards, and `connected` does not.

use netsmith_elaborate::messages;
use netsmith_elaborate::model::system::System;
use netsmith_elaborate::model::{Board, ClassId, IRelation, InstId, NetName};
use netsmith_elaborate::{Choices, Elaborated, print};
use netsmith_semantics::Checked;

use crate::common::{board, board_with, mine};

/// The rule codes a system's elaboration reports: 05's strict join, for a system's join of two
/// groups whose counts only elaboration knows.
const RULES: &[&str] = &["05-no-partner"];

/// The fixture systems.
const SYSTEMS: &[&str] = &["Pair", "Stack"];

fn system(name: &str) -> (Checked, Elaborated) {
    board("src::boards::pair", name, &Choices::none())
}

fn sys(done: &Elaborated) -> &System {
    done.system.as_ref().expect("a system")
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for name in SYSTEMS {
        let (_, done) = system(name);
        assert_eq!(mine(&done, RULES), [], "{name}");
    }
}

#[test]
fn every_fixture_system_elaborates_with_no_diagnostics() {
    for name in SYSTEMS {
        let (checked, done) = system(name);
        assert!(
            done.diagnostics.is_empty(),
            "{name}: {}",
            netsmith_semantics::diag::render(&checked.sources, &done.diagnostics)
        );
    }
}

/// A board elaborated alone has no system.
#[test]
fn a_board_has_no_system() {
    let (_, done) = board("src::boards::pair", "Host", &Choices::none());
    assert_eq!(done.system, None);
}

/// The class of the slot at `path`.
fn class(checked: &Checked, b: &Board, path: &str) -> ClassId {
    let slot = (0..b.slots.len())
        .map(netsmith_elaborate::model::SlotId::new)
        .find(|&s| messages::slot_path(&checked.program, b, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    b.slot(slot).class
}

fn pin_path(checked: &Checked, b: &Board, p: netsmith_elaborate::model::PinId) -> String {
    messages::pin_path(&checked.program, b, p)
}

/// Each board keeps its own nets (06 4.7.2): no net has pins of two boards, and each board
/// has its own `GND` (05 4.5.5). A net nobody names is called after its path on its own board,
/// and after a pin with a row before an alias (05 4.5.4): `.t.vdd.pos`, though the alias
/// `.t.i2c.levels.reference.pos` sorts first.
#[test]
fn each_board_keeps_its_own_nets() {
    let (checked, done) = system("Pair");
    let (b, s) = (&done.board, sys(&done));
    let paths: Vec<String> = s.boards.iter().map(|&i| b.inst(i).path.dotted()).collect();
    assert_eq!(paths, [".host", ".sensor"]);
    for net in &b.nets {
        let on: Vec<Option<usize>> = net
            .pins
            .iter()
            .map(|&p| s.board_of(b, b.pin(p).owner))
            .collect();
        assert!(on.iter().all(|k| *k == on[0] && k.is_some()), "{on:?}");
    }
    let gnd = |k: usize| -> Vec<String> {
        s.nets_of(b, k)
            .into_iter()
            .filter(|&n| b.net(n).name.text() == "GND")
            .map(|n| pin_path(&checked, b, b.net(n).pins[0]))
            .collect()
    };
    assert_eq!(
        gnd(0),
        [".host.supply.neg", ".host.bus.levels.reference.neg"]
    );
    assert_eq!(
        gnd(1),
        [".sensor.power.neg", ".sensor.bus.levels.reference.neg"]
    );
    let derived: Vec<&str> = s
        .nets_of(b, 1)
        .into_iter()
        .filter(|&n| matches!(b.net(n).name, NetName::Derived(_)))
        .map(|n| b.net(n).name.text())
        .collect();
    assert_eq!(
        derived,
        [
            "net-t.vdd.pos",
            "net-t.i2c.sda",
            "net-t.i2c.scl",
            "net-bus.levels.reference.pos"
        ]
    );
}

/// A system's join pairs the pins of two ports as links, not nets: `.host.supply ~
/// .sensor.power` links `pos` with `pos` and `neg` with `neg`, two `GND` nets stay two.
#[test]
fn a_system_join_links_pins_across_boards() {
    let (checked, done) = system("Pair");
    let (b, s) = (&done.board, sys(&done));
    let links: Vec<String> = s
        .links
        .iter()
        .map(|l| {
            assert!(!l.mate);
            format!(
                "{} {}",
                pin_path(&checked, b, l.left),
                pin_path(&checked, b, l.right)
            )
        })
        .filter(|l| !l.contains(".levels."))
        .collect();
    assert_eq!(
        links,
        [
            ".host.supply.pos .sensor.power.pos",
            ".host.supply.neg .sensor.power.neg",
            ".host.bus.sda .sensor.bus.sda",
            ".host.bus.scl .sensor.bus.scl",
        ]
    );
    let l = &s.links[1];
    assert_ne!(b.pin(l.left).net, b.pin(l.right).net);
}

/// A system's join makes the shared values of its two ports one class across the boards (06
/// 4.7.2): the host's supply voltage is the sensor's, and the host's bus frequency reaches the
/// sensor's part through the sensor board's own join; an `own` value stays apart.
#[test]
fn a_system_join_gives_value_classes_across_boards() {
    let (checked, done) = system("Pair");
    let b = &done.board;
    assert_eq!(
        class(&checked, b, ".host.supply.voltage"),
        class(&checked, b, ".sensor.t.vdd.voltage")
    );
    assert_eq!(
        class(&checked, b, ".host.bus.frequency"),
        class(&checked, b, ".sensor.t.i2c.frequency")
    );
    assert_ne!(
        class(&checked, b, ".host.supply.current"),
        class(&checked, b, ".sensor.power.current")
    );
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

/// `ends(.bus)` of the host's pull-ups finds the sensor's part on the other board, through the
/// system's join (10 4.3.5), and leaves out both boards' hubs (open question 7).
#[test]
fn ends_cross_boards_through_a_system_join() {
    let (checked, done) = system("Pair");
    assert_eq!(
        relations(&checked, &done, ".host.pullups", ".bus_capacitance =="),
        [
            ".host.pullups.bus_capacitance (+ (sum ((else .host.mcu.twim0.capacitance 0.00000000001) \
             (else .sensor.t.i2c.capacitance 0.00000000001))) \
             (else .host.pullups.trace_capacitance 0))"
        ]
    );
    // On the host alone, the sensor is not there.
    let (checked, alone) = board("src::boards::pair", "Host", &Choices::none());
    assert_eq!(
        relations(&checked, &alone, ".pullups", ".bus_capacitance =="),
        [
            ".pullups.bus_capacitance (+ (sum ((else .mcu.twim0.capacitance 0.00000000001))) \
             (else .pullups.trace_capacitance 0))"
        ]
    );
}

/// A mate pairs `.contacts[i]` with `.contacts[i]` (12 4.3.2), as links marked `mate`, and
/// the rail the headers carry is joined as if the system had joined it (06 4.7.3): one class
/// for its voltage from the carrier's supply to the card's sensor.
#[test]
fn a_mate_pairs_contact_with_contact_and_joins_the_ports_carried() {
    let (checked, done) = system("Stack");
    let (b, s) = (&done.board, sys(&done));
    let links: Vec<String> = s
        .links
        .iter()
        .map(|l| {
            assert!(l.mate);
            format!(
                "{} {}",
                pin_path(&checked, b, l.left),
                pin_path(&checked, b, l.right)
            )
        })
        .collect();
    assert_eq!(
        links,
        (0..4)
            .map(|i| format!(".carrier.slot.mating.contacts[{i}] .card.j1.mating.contacts[{i}]"))
            .collect::<Vec<_>>()
    );
    let carried: Vec<(String, String)> = s
        .carried
        .iter()
        .map(|c| (b.inst(c.left).path.dotted(), b.inst(c.right).path.dotted()))
        .collect();
    assert_eq!(
        carried,
        [(".carrier.slot.power".to_string(), ".card.j1.power".to_string())]
    );
    assert_eq!(
        class(&checked, b, ".carrier.supply.voltage"),
        class(&checked, b, ".card.t.vdd.voltage")
    );
    // The card's GND is its own (and its bus's levels have one more, joined to nothing).
    let gnd: Vec<usize> = (0..b.nets.len())
        .filter(|&n| b.nets[n].name.text() == "GND")
        .map(|n| s.board_of(b, b.pin(b.nets[n].pins[0]).owner).unwrap())
        .collect();
    assert_eq!(gnd, [0, 1, 1]);
}

const LOAD: &str = "\
import proof::sources::Rail
import proof::env::Industrial
import src::mating::Zheader

part Zload {
    .vdd: Rail
    .drawn: Current
    .drawn == sum(e in ends(.vdd): e.current)

    pins {
        .vdd.pos  power  \"VDD\"  \"1\"
        .vdd.neg  power  \"GND\"  \"2\"
    }

    order (.mpn, .package) {
        \"ZLOAD-1\" \"0603\"  source \"invented for netsmith's elaboration tests\"
    }
}

board Carrier {
    .env: Industrial
    .supply: Rail { .voltage &= 5V }
    .slot: Zheader
    .slot.power ~ .supply
}

board Card {
    .j1: Zheader
    .l: Zload
    .j1.power ~ .l.vdd
}

system S {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
    check not connected(.carrier.supply.pos, .card.l.vdd.pos)
        else error \"one net\"
}
";

/// `ends` follows the ports mated connectors carry (06 4.7.3, 10 4.3.5): the card's load
/// finds its own header's rail and the carrier's header's, across the mate.
#[test]
fn ends_cross_boards_through_a_mate() {
    let (checked, done) = board_with(LOAD, "S", &Choices::none());
    assert_eq!(
        relations(&checked, &done, ".card.l", ".drawn =="),
        [".card.l.drawn (sum (.carrier.slot.power.current .card.j1.power.current))"]
    );
}

/// Pins on two boards are never connected (10 4.3.2), even through a mate: the check's
/// condition is a constant.
#[test]
fn connected_is_false_across_boards() {
    let (checked, done) = board_with(LOAD, "S", &Choices::none());
    let conds: Vec<String> = done
        .board
        .checks
        .iter()
        .filter(|c| c.inst == InstId::BOARD)
        .map(|c| print::expr(&checked.program, &done.board, &c.cond))
        .collect();
    assert_eq!(conds, ["(not false)"]);
}

/// `board(T)` reads the board the asker is on: the carrier's header sees the carrier's
/// environment, the card's sees none.
#[test]
fn board_reads_the_askers_own_board() {
    let (checked, done) = board_with(LOAD, "S", &Choices::none());
    let temp = |inst: &str| -> String {
        done.board
            .checks
            .iter()
            .filter(|c| done.board.inst(c.inst).path.dotted() == inst)
            .map(|c| print::expr(&checked.program, &done.board, &c.cond))
            .find(|c| c.starts_with("(>= (min"))
            .unwrap_or_else(|| panic!("no check of {inst}"))
    };
    assert!(temp(".carrier.slot").contains(".carrier.env.temperature"), "{}", temp(".carrier.slot"));
    assert!(temp(".card.j1").contains("absent"), "{}", temp(".card.j1"));
}

/// Each board of a system provides std's `Board` (06 4.6.5): its check runs once per board,
/// at the board's own instance, and reads that board's environment.
#[test]
fn each_board_of_a_system_runs_boards_checks_once() {
    let (checked, done) = board_with(LOAD, "S", &Choices::none());
    let p = &checked.program;
    let found: Vec<(String, String, String)> = done
        .board
        .checks
        .iter()
        .filter(|c| p.def(c.def).name == "Board")
        .map(|c| {
            (
                done.board.inst(c.inst).path.dotted(),
                messages::self_path(p, &done.board, c.inst),
                print::expr(p, &done.board, &c.cond),
            )
        })
        .collect();
    let paths: Vec<(&str, &str)> = found
        .iter()
        .map(|(a, b, _)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(paths, [(".carrier", "S.carrier"), (".card", "S.card")]);
    assert_ne!(found[0].2, found[1].2, "{found:?}");
}
