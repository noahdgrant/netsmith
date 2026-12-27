//! The DC netlist and its point solves (P4; 07 4.2, 05 4.2.3, 12 4.2, design 3.1–3.5): each
//! element at one point, held pairs, pin currents and their signs, a module's port sums, a
//! board's boundary pins, a pin that drives, a diode that blocks, a MOS switch, a zero-ohm
//! bead, GMIN only on a singular matrix, the same bits from two solves, and the solves
//! counted.
//!
//! The quantity graph is P2's ([`graph`]).
//!
//! Awaiting the owner's review: this file reports no message of its own (P4 reports none).

use std::collections::BTreeMap;

use netsmith_elaborate::model::{Board, DcId, NetId, Operand, PinId, SlotId};
use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::Work;
use netsmith_resolve::internals::quantity_graph;
use netsmith_resolve::internals::dc::{self, BoardPoint, Inputs, Netlist, Param};
use netsmith_resolve::messages::{pin_path, slot_path};
use netsmith_resolve::model::{AtomKind, Graph, IslandId};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, check_fixtures, def, project, with};

/// P2's quantity graph of an elaborated board, with no placed pins.
fn graph(checked: &Checked, done: &Elaborated) -> Graph {
    quantity_graph(&project(checked), done, &BTreeMap::new()).0
}

/// A board elaborated, its test graph, its netlist, and a value for each parameter.
struct Fx {
    checked: Checked,
    done: Elaborated,
    graph: Graph,
    netlist: Netlist,
    values: Vec<f64>,
}

impl Fx {
    fn new(checked: Checked, module: &str, name: &str) -> Fx {
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        let unit = def(&checked, module, name);
        let done = elaborate(&checked, unit, &Choices::none());
        assert!(done.is_ok(), "{:?}", done.diagnostics);
        let graph = graph(&checked, &done);
        let netlist = dc::of(
            &checked.program,
            &done.board,
            done.system.as_ref(),
            &graph,
            &BTreeMap::new(),
        );
        // Every count is one, as when the tails stand for nothing.
        let mut values = vec![f64::NAN; netlist.params.len()];
        for (i, p) in netlist.params.iter().enumerate() {
            if let Param::Atom(a) = p.param
                && matches!(graph.atoms[a.index()].kind, AtomKind::Count(_))
            {
                values[i] = 1.0;
            }
        }
        Fx {
            checked,
            done,
            graph,
            netlist,
            values,
        }
    }

    fn board(module: &str, name: &str) -> Fx {
        Fx::new(check_fixtures(), module, name)
    }

    fn inline(src: &str, name: &str) -> Fx {
        Fx::new(with(src), "fx::t", name)
    }

    fn b(&self) -> &Board {
        &self.done.board
    }

    fn slot(&self, path: &str) -> SlotId {
        let p = &self.checked.program;
        (0..self.b().slots.len())
            .map(SlotId::new)
            .find(|&s| slot_path(p, self.b(), s) == path)
            .unwrap_or_else(|| panic!("no slot {path}"))
    }

    fn pin(&self, path: &str) -> PinId {
        let p = &self.checked.program;
        (0..self.b().pins.len())
            .map(PinId::new)
            .find(|&x| pin_path(p, self.b(), x) == path)
            .unwrap_or_else(|| panic!("no pin {path}"))
    }

    fn net(&self, pin: &str) -> NetId {
        self.b().pin(self.pin(pin)).net
    }

    /// The `IDc` of the instance at `path` (no leading dot).
    fn dc(&self, path: &str) -> DcId {
        let b = self.b();
        let i = b.inst_at(path).unwrap_or_else(|| panic!("no instance {path}"));
        DcId::new(b.dc.iter().position(|d| d.inst == i).expect("a DC element"))
    }

    /// Gives the parameter of the slot at `path` its value.
    fn set(&mut self, path: &str, v: f64) -> &mut Fx {
        let s = self.slot(path);
        let p = self
            .netlist
            .param_of_slot(s, &self.graph)
            .unwrap_or_else(|| panic!("{path} is no parameter"));
        self.values[p] = v;
        self
    }

    /// Gives the driven pin at `path` its state: 0 low, 1 high or released.
    fn drive(&mut self, path: &str, state: f64) -> &mut Fx {
        let pin = self.pin(path);
        let p = self
            .netlist
            .params
            .iter()
            .position(|p| {
                matches!(p.param, Param::Atom(a)
                    if self.graph.atoms[a.index()].kind == AtomKind::Driven(pin))
            })
            .unwrap_or_else(|| panic!("{path} does not drive"));
        self.values[p] = state;
        self
    }

    fn solve(&self, work: &mut Work) -> BoardPoint {
        dc::board(&self.netlist, &self.values, work)
    }

    fn current(&self, at: &BoardPoint, pin: &str) -> f64 {
        *at.pins
            .get(&self.pin(pin))
            .unwrap_or_else(|| panic!("{pin} has no current"))
    }

    fn voltage(&self, at: &BoardPoint, a: &str, b: &str) -> f64 {
        at.voltage(&self.netlist, self.net(a), self.net(b))
            .unwrap_or_else(|| panic!("no voltage({a}, {b})"))
    }
}

/// Whether two numbers agree to a part in 1e12.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * (1.0 + a.abs().max(b.abs()))
}

#[track_caller]
fn assert_near(a: f64, b: f64) {
    assert!(near(a, b), "{a} is not {b}");
}

/// Whether two numbers agree to a part in 1e9: a current through a small resistance comes
/// from the difference of two potentials, and keeps fewer digits.
#[track_caller]
fn assert_close(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()),
        "{a} is not {b}"
    );
}

fn indicator(supply: f64, r: f64, vf: f64) -> Fx {
    let mut fx = Fx::board("src::boards::indicator", "Indicator");
    fx.set(".supply.voltage", supply)
        .set(".r1.resistance", r)
        .set(".led.forward_voltage", vf);
    fx
}

#[test]
fn the_indicators_led_current_is_the_supply_less_its_drop_over_the_resistor() {
    let fx = indicator(3.3, 130.0, 2.0);
    let mut work = Work::default();
    let at = fx.solve(&mut work);
    let i = (3.3 - 2.0) / 130.0;
    let led = fx.dc("led");
    assert_near(at.current(&fx.netlist, led).unwrap(), i);
    assert_near(at.current(&fx.netlist, fx.dc("r1")).unwrap(), i);
    assert_near(at.drop(&fx.netlist, led).unwrap(), 2.0);
    assert_near(at.drop(&fx.netlist, fx.dc("r1")).unwrap(), 3.3 - 2.0);
    assert_near(fx.voltage(&at, ".led.anode", ".led.cathode"), 2.0);
    assert_near(fx.voltage(&at, ".supply.pos", ".supply.neg"), 3.3);
    // The rail is held from outside: the board states it and nothing in it holds it.
    assert_eq!(fx.netlist.held.len(), 1);
    assert!(matches!(fx.netlist.held[0].by, dc::HeldBy::Outside(_)));
}

#[test]
fn pin_currents_are_into_the_pin_and_a_boundary_pin_gives_what_the_board_draws() {
    // 12 4.2.1: `.current` is into the pin, so a pin that gives current is negative; a
    // resistor's `from` takes its current, its `to` gives it back.
    let fx = indicator(3.3, 130.0, 2.0);
    let at = fx.solve(&mut Work::default());
    let i = (3.3 - 2.0) / 130.0;
    for (pin, want) in [
        (".r1.a", i),
        (".r1.b", -i),
        (".led.anode", i),
        (".led.cathode", -i),
        // The board's own rail gives the current: negative at its `pos`.
        (".supply.pos", -i),
        (".supply.neg", i),
    ] {
        assert_near(fx.current(&at, pin), want);
    }
}

#[test]
fn a_diode_that_blocks_carries_nothing() {
    let fx = indicator(1.5, 130.0, 2.0);
    let at = fx.solve(&mut Work::default());
    let led = fx.dc("led");
    assert_eq!(at.current(&fx.netlist, led), Some(0.0));
    assert_near(fx.voltage(&at, ".led.anode", ".led.cathode"), 1.5);
    let island = fx.netlist.elements[fx.netlist.of_dc[&led]].island.unwrap();
    let s = at.islands[island.index()].as_ref().unwrap();
    assert_eq!(s.states, [false]);
}

#[test]
fn a_solve_gives_the_same_bits_twice_and_counts_its_solves() {
    let fx = indicator(3.3, 120.0, 1.9);
    let mut work = Work::default();
    let a = fx.solve(&mut work);
    let once = work.dc_solves;
    assert!(once > 0, "a solve is counted");
    assert_eq!(work.work, once * dc::WORK_PER_SOLVE);
    let b = fx.solve(&mut work);
    assert_eq!(work.dc_solves, 2 * once, "the same solve counts the same");
    let bits = |p: &BoardPoint| -> Vec<u64> {
        p.potentials
            .iter()
            .chain(&p.elements)
            .chain(p.pins.values())
            .map(|x| x.to_bits())
            .collect()
    };
    assert_eq!(bits(&a), bits(&b));
    assert_eq!(a, b);
}

#[test]
fn the_p0_entry_solves_one_island_at_a_point() {
    // `solve` reads the atoms of a point: the indicator's parameters are all atoms.
    let fx = indicator(3.3, 130.0, 2.0);
    let mut point = vec![f64::NAN; fx.graph.atoms.len()];
    for (p, def) in fx.netlist.params.iter().enumerate() {
        if let Param::Atom(a) = def.param {
            point[a.index()] = fx.values[p];
        }
    }
    let point = netsmith_resolve::model::AtomPoint { values: point };
    let led = fx.netlist.of_dc[&fx.dc("led")];
    let island = fx.netlist.elements[led].island.unwrap();
    let mut work = Work::default();
    let s = dc::solve(&fx.netlist, island, &point, &mut work).expect("a solution");
    let k = fx.netlist.islands[island.index()]
        .elements
        .iter()
        .position(|&e| e == led)
        .unwrap();
    assert_near(s.currents[k], 1.3 / 130.0);
    assert!(!s.gmin, "a matrix that is not singular has no GMIN");
    assert!(work.dc_solves > 0);
}

#[test]
fn the_bucks_divider_current_runs_from_its_held_switch_node() {
    let mut fx = Fx::board("src::boards::buck", "BuckSupply");
    fx.set(".input.voltage", 12.0)
        .set(".reg.ic.sw.voltage", 3.3)
        .set(".reg.divider.rtop.resistance", 68e3)
        .set(".reg.divider.rbottom.resistance", 22e3)
        .set(".reg.inductor.dc_resistance", 0.05)
        .set(".reg.ic.efficiency", 0.9)
        .set(".reg.ic.reverse_drop", 0.8);
    let at = fx.solve(&mut Work::default());
    let n = &fx.netlist;
    // Two held pairs: the input from outside, the switch node by the regulator. The divider's
    // `.vout` is defined by its equation, so the output rail is not held from outside.
    let by: Vec<_> = n.held.iter().map(|h| h.by).collect();
    assert_eq!(by.len(), 2, "{by:?}");
    assert!(matches!(by[0], dc::HeldBy::Regulator(..)));
    assert!(matches!(by[1], dc::HeldBy::Outside(_)));
    let i = 3.3 / (68e3 + 22e3 + 0.05);
    let rtop = at.current(n, fx.dc("reg.divider.rtop")).unwrap();
    assert_close(rtop, i);
    assert_close(at.current(n, fx.dc("reg.inductor")).unwrap(), i);
    assert_close(fx.voltage(&at, ".reg.ic.fb", ".input.neg"), i * 22e3);
    // What the regulator gives, and what its input draws for it.
    assert_close(at.held[0], i);
    let iin = 3.3 * i / (0.9 * 12.0);
    assert_close(fx.current(&at, ".reg.ic.vin.pos"), iin);
    assert_close(fx.current(&at, ".reg.ic.sw.pos"), -i);
    // The ground pin carries the input's return and the output's.
    assert_close(fx.current(&at, ".reg.ic.vin.neg"), -iin + i);
    // The enable and the feedback are inputs, and draw nothing.
    assert_eq!(fx.current(&at, ".reg.ic.en"), 0.0);
    assert_eq!(fx.current(&at, ".reg.ic.fb"), 0.0);
    // A module's port is the sum inside it; the board's boundary pin gives it.
    assert_close(fx.current(&at, ".reg.vin.pos"), iin);
    assert_close(fx.current(&at, ".input.pos"), -iin);
    assert_close(fx.current(&at, ".reg.divider.top"), i);
}

#[test]
fn a_source_and_a_linear_regulator_hold_their_rails() {
    let mut fx = Fx::inline(
        r#"
import proof::sources::Rail
import proof::passive::Resistor
import fx::parts::{CoinCell, UsbPower, Zdiode, Zload, Zreg33}

board Held {
    .usb: UsbPower
    .cell: CoinCell
    .reg: Zreg33
    .backup: Zdiode
    .load: Zload
    .top: Resistor
    .bottom: Resistor
    .v3v3: Rail
    .usb.vbus ~ .reg.vin
    .reg.vout ~ .v3v3
    .v3v3 ~ .load.vdd
    .cell.rail.pos ~> .backup ~> .v3v3.pos
    .cell.rail.neg ~ .v3v3.neg
    .usb.vbus.pos ~> .top ~> .bottom ~> .usb.vbus.neg
}
"#,
        "Held",
    );
    fx.set(".usb.vbus.voltage", 5.0)
        .set(".cell.rail.voltage", 3.0)
        .set(".reg.vout.voltage", 3.3)
        .set(".reg.quiescent_current", 60e-6)
        .set(".reg.body_drop", 0.6)
        .set(".backup.forward_voltage", 0.3)
        .set(".load.vdd.current", 0.2)
        .set(".top.resistance", 47e3)
        .set(".bottom.resistance", 22e3);
    let at = fx.solve(&mut Work::default());
    let n = &fx.netlist;
    let by: Vec<_> = n.held.iter().map(|h| h.by).collect();
    assert!(
        matches!(
            by[..],
            [
                dc::HeldBy::Source(_),
                dc::HeldBy::Source(_),
                dc::HeldBy::Regulator(..)
            ]
        ),
        "{by:?}"
    );
    assert_near(fx.voltage(&at, ".v3v3.pos", ".v3v3.neg"), 3.3);
    // The backup diode and the regulator's body diode block in the base state.
    assert_eq!(at.current(n, fx.dc("backup")), Some(0.0));
    let body = n
        .elements
        .iter()
        .position(|e| e.reverse_of.is_some())
        .unwrap();
    assert_eq!(at.elements[body], 0.0);
    // The load draws its stated current from the regulator, which draws it and its own.
    assert_near(fx.current(&at, ".load.vdd.pos"), 0.2);
    assert_near(fx.current(&at, ".reg.vout.pos"), -0.2);
    let iin = 0.2 + 60e-6;
    assert_near(fx.current(&at, ".reg.vin.pos"), iin);
    // The USB source gives the regulator's input and the divider's current.
    let div = 5.0 / 69e3;
    assert_near(fx.current(&at, ".usb.vbus.pos"), -(iin + div));
    assert_near(fx.current(&at, ".usb.vbus.neg"), iin + div);
    assert_near(fx.current(&at, ".cell.rail.pos"), 0.0);
    assert_near(fx.voltage(&at, ".top.b", ".usb.vbus.neg"), 5.0 * 22e3 / 69e3);
}

const FED: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

/// A switching regulator with a fixed output. Invented.
part Zsw {
    .vin: Rail
    .vout: Rail
    .vout.voltage &= 5V
    .efficiency: Number
    .efficiency &= 0.9
    pins {
        .vin.pos   power  "IN"   "1"
        .vin.neg   power  "GND"  "2"
        .vout.pos  power  "OUT"  "3"
    }
    .vin.neg ~ .vout.neg
    dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency)
}

board Fed {
    .s: Rail { .voltage &= 12V }
    .feed: Zres { .resistance &= 1ohm }
    .reg: Zsw
    .load: Zres { .resistance &= 10ohm }
    .s.pos ~> .feed ~> .reg.vin.pos
    .reg.vin.neg ~ .s.neg
    .reg.vout.pos ~> .load ~> .s.neg
}
"#;

fn fed(feed: f64, load: f64) -> (Fx, BoardPoint) {
    let mut fx = Fx::inline(FED, "Fed");
    fx.set(".s.voltage", 12.0)
        .set(".feed.resistance", feed)
        .set(".reg.vout.voltage", 5.0)
        .set(".reg.efficiency", 0.9)
        .set(".load.resistance", load);
    let at = fx.solve(&mut Work::default());
    (fx, at)
}

#[test]
fn a_switching_regulators_input_is_a_fixed_point_on_its_own_voltage() {
    let (fx, at) = fed(1.0, 10.0);
    // `Vin * Iin = Pout / eff` and `Vin = 12 - Iin * 1 ohm`: the higher root.
    let pin = 5.0 * 0.5 / 0.9;
    let vin = (12.0 + (144.0f64 - 4.0 * pin).sqrt()) / 2.0;
    assert_close(fx.voltage(&at, ".reg.vin.pos", ".s.neg"), vin);
    assert_close(fx.current(&at, ".reg.vin.pos"), pin / vin);
    assert_close(fx.current(&at, ".reg.vout.pos"), -0.5);
    let reg = fx.netlist.of_dc[&fx.dc("reg")];
    let island = fx.netlist.elements[reg].island.unwrap();
    assert_eq!(at.islands[island.index()].as_ref().unwrap().collapse, None);
}

/// `FED` with an asynchronous regulator: `Zsw` names the catch diode of its support section in
/// its DC statement, whose anode joins `anode` and whose cathode `cathode`, beside `more`.
fn fed_async(anode: &str, cathode: &str, more: &str) -> String {
    FED.replace("import fx::parts::Zres", "import fx::parts::{Zdiode, Zres}")
        .replace(
            "dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency)",
            &format!(
                "dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency,\n                           catch: .catch)\n    support {{\n        .catch: Zdiode\n        .catch.anode ~ {anode}\n        .catch.cathode ~ {cathode}\n{more}    }}"
            ),
        )
}

/// Solves an asynchronous `Fed` of `src` as `fed` does, with the catch diode's drop and the
/// values `more` gives.
fn fed_solved(src: &str, more: &[(&str, f64)]) -> (Fx, BoardPoint) {
    let mut fx = Fx::inline(src, "Fed");
    for (path, v) in more {
        fx.set(path, *v);
    }
    fx.set(".s.voltage", 12.0)
        .set(".feed.resistance", 1.0)
        .set(".reg.vout.voltage", 5.0)
        .set(".reg.efficiency", 0.9)
        .set(".load.resistance", 10.0)
        .set(".reg.catch.forward_voltage", 0.3);
    let at = fx.solve(&mut Work::default());
    (fx, at)
}

/// The catch share of `FED`'s regulator, `(1 - Vout / Vin)` of its 0.5 A.
fn fed_share() -> f64 {
    let pin = 5.0 * 0.5 / 0.9;
    let vin = (12.0 + (144.0f64 - 4.0 * pin).sqrt()) / 2.0;
    (1.0 - 5.0 / vin) * 0.5
}

/// 07 4.2.10: the diode a switching regulator's `catch:` names is its catch diode, and carries
/// `(1 - Vout / Vin)` of what the output gives, which still gives the whole load: the share is
/// on top of the network's balance, and the input draws the same.
#[test]
fn a_switching_regulators_catch_diode_carries_the_off_share_of_its_output() {
    let (fx, at) = fed_solved(&fed_async(".vin.neg", ".vout.pos", ""), &[]);
    assert_eq!(fx.netlist.catches.len(), 1, "one catch diode");
    let share = fed_share();
    assert_close(fx.current(&at, ".reg.catch.anode"), share);
    assert_close(fx.current(&at, ".reg.catch.cathode"), -share);
    let n = &fx.netlist;
    assert_close(at.current(n, fx.dc("reg.catch")).unwrap(), share);
    // The output gives the whole load, and the input draws what it did with no diode.
    assert_close(fx.current(&at, ".reg.vout.pos"), -0.5);
    let (bare, alone) = fed(1.0, 10.0);
    assert_close(
        fx.current(&at, ".reg.vin.pos"),
        bare.current(&alone, ".reg.vin.pos"),
    );
}

/// A catch diode behind a sense resistor to ground carries the same share: where it sits is
/// the board's (07 4.2.10).
#[test]
fn a_catch_diode_behind_a_sense_resistor_carries_its_share() {
    let more = "        .sense: Zres { .resistance &= 0.1ohm }\n        .sense.b ~ .vin.neg\n";
    let (fx, at) = fed_solved(
        &fed_async(".sense.a", ".vout.pos", more),
        &[(".reg.sense.resistance", 0.1)],
    );
    assert_eq!(fx.netlist.catches.len(), 1, "one catch diode");
    let share = fed_share();
    assert_close(fx.current(&at, ".reg.catch.anode"), share);
    assert_close(fx.current(&at, ".reg.catch.cathode"), -share);
    assert_close(fx.current(&at, ".reg.vout.pos"), -0.5);
}

/// A catch diode on a switch node that is not the regulator's output (an inductor between
/// them, here a small resistor) carries the same share.
#[test]
fn a_catch_diode_on_a_switch_node_that_is_not_the_output() {
    let more = "        .ind: Zres { .resistance &= 0.01ohm }\n        .ind.b ~ .vout.pos\n";
    let (fx, at) = fed_solved(
        &fed_async(".vin.neg", ".ind.a", more),
        &[(".reg.ind.resistance", 0.01)],
    );
    assert_eq!(fx.netlist.catches.len(), 1, "one catch diode");
    assert_ne!(fx.net(".reg.catch.cathode"), fx.net(".reg.vout.pos"));
    let share = fed_share();
    assert_close(fx.current(&at, ".reg.catch.anode"), share);
    assert_close(fx.current(&at, ".reg.catch.cathode"), -share);
}

/// A diode that no `catch:` names gets no share, even one across the output where a catch
/// diode would sit, either way round (07 4.2.10).
#[test]
fn a_diode_no_catch_names_is_no_catch_diode() {
    for (anode, cathode) in [(".s.neg", ".reg.vout.pos"), (".reg.vout.pos", ".s.neg")] {
        let src = FED
            .replace("import fx::parts::Zres", "import fx::parts::{Zdiode, Zres}")
            .replace(
                "    .reg.vout.pos ~> .load ~> .s.neg\n",
                &format!(
                    "    .reg.vout.pos ~> .load ~> .s.neg\n    .d: Zdiode\n    .d.anode ~ {anode}\n    .d.cathode ~ {cathode}\n"
                ),
            );
        let fx = Fx::inline(&src, "Fed");
        assert!(fx.netlist.catches.is_empty(), "{anode} to {cathode}");
    }
}

/// A generic regulator's optional catch diode (06 4.3.1): a provider that fills it has the
/// share on it, and a synchronous one that leaves it empty has no catch diode.
#[test]
fn a_synchronous_provider_has_no_catch_diode() {
    let src = r#"
import proof::sources::Rail
import fx::parts::Zres

generic Zd {
    .forward_voltage: Voltage
    .anode: Pin passive
    .cathode: Pin passive
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage)
}
part Zd1 provides Zd {
    .forward_voltage &= 0.2V..0.45V
    pins {
        .anode    passive  "A"  "1"
        .cathode  passive  "K"  "2"
    }
}

generic Zbuck {
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .efficiency: Number
    .catch: Zd optional
    dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency, catch: .catch)
}

part Zasync provides Zbuck {
    .vout.voltage &= 5V
    .efficiency &= 0.9
    pins {
        .vin.pos   power  "IN"   "1"
        .vin.neg   power  "GND"  "2"
        .vout.pos  power  "OUT"  "3"
    }
    support {
        .catch: Zd
        .catch.anode ~ .vin.neg
        .catch.cathode ~ .vout.pos
    }
}

part Zsync provides Zbuck {
    .vout.voltage &= 5V
    .efficiency &= 0.9
    pins {
        .vin.pos   power  "IN"   "1"
        .vin.neg   power  "GND"  "2"
        .vout.pos  power  "OUT"  "3"
    }
}

board Fed {
    .s: Rail { .voltage &= 12V }
    .feed: Zres { .resistance &= 1ohm }
    .reg: REG
    .load: Zres { .resistance &= 10ohm }
    .s.pos ~> .feed ~> .reg.vin.pos
    .reg.vin.neg ~ .s.neg
    .reg.vout.pos ~> .load ~> .s.neg
}
"#;
    let solve = |reg: &str| {
        let mut fx = Fx::inline(&src.replace("REG", reg), "Fed");
        fx.set(".s.voltage", 12.0)
            .set(".feed.resistance", 1.0)
            .set(".reg.vout.voltage", 5.0)
            .set(".reg.efficiency", 0.9)
            .set(".load.resistance", 10.0);
        if reg == "Zasync" {
            fx.set(".reg.catch.forward_voltage", 0.3);
        }
        let at = fx.solve(&mut Work::default());
        (fx, at)
    };
    let (sync, at) = solve("Zsync");
    assert!(sync.netlist.catches.is_empty());
    let reg = sync.b().inst_at("reg").expect("reg");
    let dc = sync.b().dc.iter().find(|d| d.inst == reg).expect("its DC element");
    assert_eq!(dc.operands.get("catch"), Some(&Operand::Absent));
    assert_close(sync.current(&at, ".reg.vout.pos"), -0.5);
    let (asy, at) = solve("Zasync");
    assert_eq!(asy.netlist.catches.len(), 1, "one catch diode");
    assert_close(asy.current(&at, ".reg.catch.anode"), fed_share());
}

#[test]
fn a_source_that_cannot_give_what_its_regulator_asks_collapses() {
    // 25 W out of a 12 V source behind 10 ohm: at most 3.6 W reaches the input.
    let (fx, at) = fed(10.0, 1.0);
    let reg = fx.netlist.of_dc[&fx.dc("reg")];
    let island = fx.netlist.elements[reg].island.unwrap();
    let s = at.islands[island.index()].as_ref().unwrap();
    let (e, vin) = s.collapse.expect("a collapse");
    assert_eq!(e, reg);
    assert!(vin < dc::COLLAPSE_VOLTS, "{vin}");
}

#[test]
fn a_modules_port_is_the_sum_of_the_part_pins_inside_it() {
    let mut fx = Fx::board("fx::boards::panel", "Panel");
    fx.set(".input.voltage", 5.0)
        .set(".dim.r.resistance", 1e3)
        .set(".bright.r.resistance", 330.0)
        .set(".dim.led.forward_voltage", 2.0)
        .set(".bright.led.forward_voltage", 2.0);
    let at = fx.solve(&mut Work::default());
    let dim = 3.0 / 1e3;
    let bright = 3.0 / 330.0;
    assert_near(fx.current(&at, ".dim.supply.pos"), dim);
    assert_near(fx.current(&at, ".dim.supply.neg"), -dim);
    assert_near(fx.current(&at, ".bright.supply.pos"), bright);
    assert_near(fx.current(&at, ".input.pos"), -(dim + bright));
    assert_near(fx.current(&at, ".input.neg"), dim + bright);
}

const PULL_UP: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

/// A part with an open-drain output. Invented.
part Zod {
    .vdd: Rail
    .vdd.current &= 1mA
    pins {
        .vdd.pos  power       "VDD"  "1"
        .vdd.neg  power       "GND"  "2"
        .out      open_drain  "OUT"  "3"
    }
}

board PullUp {
    .s: Rail { .voltage &= 3.3V }
    .u: Zod
    .r: Zres { .resistance &= 4.7kohm }
    .s ~ .u.vdd
    .s.pos ~> .r ~> .u.out
}
"#;

#[test]
fn a_pull_up_into_an_open_drain_pin_carries_current_while_it_is_low() {
    let mut fx = Fx::inline(PULL_UP, "PullUp");
    fx.set(".s.voltage", 3.3)
        .set(".r.resistance", 4.7e3)
        .set(".u.vdd.current", 1e-3);
    assert_eq!(fx.netlist.driven.len(), 1);
    assert_eq!(fx.netlist.driven[0].drive, dc::Drive::OpenDrain);
    fx.drive(".u.out", 0.0);
    let low = fx.solve(&mut Work::default());
    assert_near(fx.current(&low, ".u.out"), 3.3 / 4.7e3);
    assert_near(fx.voltage(&low, ".u.out", ".s.neg"), 0.0);
    // Its supply's stated current is drawn beside it.
    assert_near(fx.current(&low, ".u.vdd.pos"), 1e-3);
    fx.drive(".u.out", 1.0);
    let released = fx.solve(&mut Work::default());
    assert_eq!(fx.current(&released, ".u.out"), 0.0);
    assert_near(fx.voltage(&released, ".u.out", ".s.neg"), 3.3);
}

const FET: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

/// An N-channel MOSFET. Invented.
part Zfet {
    .threshold: Voltage
    .on_resistance: Resistance
    pins {
        .g  passive  "G"  "1"
        .d  passive  "D"  "2"
        .s  passive  "S"  "3"
    }
    dc nmos(gate: .g, drain: .d, source: .s, threshold: .threshold,
            on_resistance: .on_resistance)
}

board On {
    .s: Rail { .voltage &= 5V }
    .q: Zfet { .threshold &= 2V; .on_resistance &= 100mohm }
    .load: Zres { .resistance &= 100ohm }
    .s.pos ~> .load ~> .q.d
    .q.s ~ .s.neg
    .q.g ~ .s.pos
}

board Off {
    .s: Rail { .voltage &= 5V }
    .q: Zfet { .threshold &= 2V; .on_resistance &= 100mohm }
    .load: Zres { .resistance &= 100ohm }
    .s.pos ~> .load ~> .q.d
    .q.s ~ .s.neg
    .q.g ~ .s.neg
}
"#;

#[test]
fn an_nmos_switch_is_on_when_its_gate_reaches_its_threshold() {
    for (board, on) in [("On", true), ("Off", false)] {
        let mut fx = Fx::inline(FET, board);
        fx.set(".s.voltage", 5.0)
            .set(".q.threshold", 2.0)
            .set(".q.on_resistance", 0.1)
            .set(".load.resistance", 100.0);
        let at = fx.solve(&mut Work::default());
        let i = at.current(&fx.netlist, fx.dc("q")).expect("the switch's current");
        if on {
            assert_near(i, 5.0 / 100.1);
            assert_near(fx.current(&at, ".q.d"), i);
            assert_near(fx.current(&at, ".q.s"), -i);
        } else {
            assert_eq!(i, 0.0);
            assert_near(fx.voltage(&at, ".q.d", ".q.s"), 5.0);
        }
        assert_eq!(fx.current(&at, ".q.g"), 0.0, "the gate draws nothing");
    }
}

#[test]
fn a_zero_ohm_bead_is_a_branch_with_no_drop() {
    let mut fx = Fx::inline(
        r#"
import proof::sources::Rail
import fx::parts::Zres

board Bead {
    .s: Rail { .voltage &= 5V }
    .bead: Zres { .resistance &= 0ohm }
    .r: Zres { .resistance &= 100ohm }
    .s.pos ~> .bead ~> .r ~> .s.neg
}
"#,
        "Bead",
    );
    fx.set(".s.voltage", 5.0)
        .set(".bead.resistance", 0.0)
        .set(".r.resistance", 100.0);
    let at = fx.solve(&mut Work::default());
    assert_near(at.current(&fx.netlist, fx.dc("bead")).unwrap(), 0.05);
    assert_eq!(at.drop(&fx.netlist, fx.dc("bead")), Some(0.0));
    assert_near(at.drop(&fx.netlist, fx.dc("r")).unwrap(), 5.0);
    let island = fx.netlist.islands.iter().position(|i| !i.nodes.is_empty());
    let s = at.islands[island.unwrap()].as_ref().unwrap();
    assert!(!s.gmin);
}

#[test]
fn gmin_is_added_only_to_a_singular_matrix() {
    // Two diodes in series that both block leave the node between them to nothing.
    let mut fx = Fx::inline(
        r#"
import proof::sources::Rail
import fx::parts::Zdiode

board Two {
    .s: Rail { .voltage &= 1V }
    .d1: Zdiode
    .d2: Zdiode
    .s.pos ~> .d1 ~> .d2 ~> .s.neg
}
"#,
        "Two",
    );
    fx.set(".s.voltage", 1.0)
        .set(".d1.forward_voltage", 0.6)
        .set(".d2.forward_voltage", 0.6);
    let n = &fx.netlist;
    let island = IslandId::new(
        n.islands
            .iter()
            .position(|i| i.implicit.len() == 2)
            .unwrap(),
    );
    let potentials = n.potentials(&fx.values);
    let loads = vec![f64::NAN; n.held.len()];
    let inputs = Inputs {
        values: &fx.values,
        potentials: &potentials,
        loads: &loads,
    };
    let mut work = Work::default();
    let both_off = dc::solve_state(n, island, &inputs, &[false, false], &mut work).unwrap();
    assert!(both_off.solution.gmin, "the floating node needs GMIN");
    let first_on = dc::solve_state(n, island, &inputs, &[true, false], &mut work).unwrap();
    assert!(!first_on.solution.gmin);
    assert!(first_on.consistent);
    // Both conducting would hold 1.2 V across a rail of 1 V: no solution.
    let both_on = dc::solve_state(n, island, &inputs, &[true, true], &mut work);
    assert!(both_on.is_none_or(|a| !a.consistent));
    // The first consistent state is the one that conducts through the first diode.
    let s = dc::solve_island(n, island, &inputs, &mut work).unwrap();
    assert_eq!(s.states, [true, false]);
    assert!(!s.gmin);
}

#[test]
fn a_systems_link_carries_what_the_far_board_draws() {
    let mut fx = Fx::inline(
        r#"
import proof::sources::Rail
import fx::parts::Zres

board Giver {
    .supply: Rail { .voltage &= 5V }
}

board Taker {
    .power: Rail
    .r: Zres { .resistance &= 50ohm }
    .power.pos ~> .r ~> .power.neg
}

system Both {
    .a: Giver
    .b: Taker
    .a.supply ~ .b.power
}
"#,
        "Both",
    );
    fx.set(".a.supply.voltage", 5.0).set(".b.r.resistance", 50.0);
    let n = &fx.netlist;
    let links = n
        .elements
        .iter()
        .filter(|e| matches!(e.kind, dc::ElemKind::Link { .. }))
        .count();
    assert_eq!(links, 2);
    // The two rails the links join are held once.
    assert_eq!(n.held.len(), 1);
    let at = fx.solve(&mut Work::default());
    assert_near(fx.voltage(&at, ".b.power.pos", ".b.power.neg"), 5.0);
    assert_near(at.current(n, fx.dc("b.r")).unwrap(), 0.1);
    // The taker's rail gives its board the current, through the link.
    assert_near(fx.current(&at, ".b.power.pos"), -0.1);
    assert_near(fx.current(&at, ".b.power.neg"), 0.1);
}

/// Two boards whose two-contact headers mate, std's way: each contact is joined to a pin
/// with a row, whose `.current` (what its wires carry) is none by default, and which is rated
/// by a check. The giver feeds its header through a fuse (a resistor), behind which is a rail
/// that states no voltage; the taker loads its header's rail with a resistor.
const MATED: &str = r#"
import proof::sources::Rail
import fx::parts::Zres
import src::mating::Mating

/// A header with two contacts. Invented.
part Zpins {
    .designator ?= "J"
    .mating: Mating { .n &= 2 }
    .rating: Current
    pins {
        .p1  passive  "1"  "1"
        .p2  passive  "2"  "2"
    }
    .mating.contacts[0] ~ .p1
    .mating.contacts[1] ~ .p2
    // What its wires carry; none by default.
    .p1.current ?= 0A
    .p2.current ?= 0A
    check abs(.p1.current) <= .rating else error "{self}: p1 carries {abs(.p1.current)}"
    check abs(.p2.current) <= .rating else error "{self}: p2 carries {abs(.p2.current)}"
    order (.mpn, .package) {
        "ZPINS-2" "HDR-1x2"  source "invented for netsmith's solver tests"
    }
}

board Giver {
    .supply: Rail { .voltage &= 5V }
    .out: Rail
    .fuse: Zres { .resistance &= 1ohm; .max_power &= 1W; .mpn &= "ZFUSE-1" }
    .supply.pos ~> .fuse ~> .out.pos
    .supply.neg ~ .out.neg
    .header: Zpins { .rating &= 100mA }
    .out.pos ~ .header.p1
    .out.neg ~ .header.p2
}

board Taker {
    .input: Rail
    .load: Zres { .resistance &= 99ohm; .max_power &= 1W; .mpn &= "ZLOAD-99" }
    .socket: Zpins { .rating &= 100mA }
    .input.pos ~ .socket.p1
    .input.neg ~ .socket.p2
    .input.pos ~> .load ~> .input.neg
}

system Mated {
    .giver: Giver
    .taker: Taker
    .giver.header.mating ~ .taker.socket.mating
}
"#;

#[test]
fn a_mates_current_runs_through_its_contacts() {
    let mut fx = Fx::inline(MATED, "Mated");
    fx.set(".giver.supply.voltage", 5.0)
        .set(".giver.fuse.resistance", 1.0)
        .set(".taker.load.resistance", 99.0);
    // Only the giver's supply is held: the rail behind the fuse, and the taker's behind the
    // mate, are fed by them.
    assert_eq!(fx.netlist.held.len(), 1);
    let at = fx.solve(&mut Work::default());
    assert_close(fx.voltage(&at, ".taker.input.pos", ".taker.input.neg"), 4.95);
    assert_close(at.current(&fx.netlist, fx.dc("taker.load")).unwrap(), 0.05);
    // Each contact carries the load's current: into the giver's header from its rail and out
    // of the taker's socket into its own, and back on the other contact.
    assert_close(fx.current(&at, ".giver.header.p1"), 0.05);
    assert_close(fx.current(&at, ".taker.socket.p1"), -0.05);
    assert_close(fx.current(&at, ".taker.socket.p2"), 0.05);
    assert_close(fx.current(&at, ".giver.header.p2"), -0.05);
    // A contact's current is the DC analysis's: the default of what its wires carry gives way.
    let p1 = fx.graph.of_slot[fx.b().pin(fx.pin(".giver.header.p1")).current.index()];
    assert!(
        matches!(fx.graph.quantities[p1.index()].def, netsmith_resolve::model::QDef::Dc(_)),
        "{:?}",
        fx.graph.quantities[p1.index()].def
    );
    assert!(fx.graph.quantities[p1.index()].requirements.is_empty());
}

#[test]
fn a_mated_contact_is_judged_by_its_current() {
    let (checked, done) = crate::common::resolve_with(MATED, "Mated");
    assert!(done.is_ok(), "{:?}", crate::common::messages(&done));
    let pin = |path: &str| {
        (0..done.elaborated.board.pins.len())
            .map(PinId::new)
            .find(|&x| pin_path(&checked.program, &done.elaborated.board, x) == path)
            .unwrap()
    };
    let b = done.dc.pin_currents[&pin(".giver.header.p1")];
    assert!((b.outer.lo - 0.05).abs() < 1e-9 && (b.outer.hi - 0.05).abs() < 1e-9, "{b:?}");
    // At 10 mA, the 50 mA through each contact is over its rating.
    let (_, over) = crate::common::resolve_with(
        &MATED.replace("100mA", "10mA"),
        "Mated",
    );
    let failed: Vec<String> = crate::common::messages(&over)
        .into_iter()
        .map(|(m, _)| m)
        .filter(|m| m.contains("carries"))
        .collect();
    assert_eq!(failed.len(), 4, "{failed:?}");
    assert!(failed.iter().any(|m| m.contains("Mated.giver.header: p1 carries 50mA")), "{failed:?}");
}

/// A rail behind a fuse (a resistor) that states no voltage, and one that states it.
const FUSED: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

board Fused {
    .supply: Rail { .voltage &= 5V }
    .out: Rail
    .fuse: Zres { .resistance &= 1ohm }
    .supply.pos ~> .fuse ~> .out.pos
    .supply.neg ~ .out.neg
    .load: Zres { .resistance &= 99ohm }
    .out.pos ~> .load ~> .out.neg
}

board Stated {
    .supply: Rail { .voltage &= 5V }
    .out: Rail { .voltage &= 5V }
    .fuse: Zres { .resistance &= 1ohm }
    .supply.pos ~> .fuse ~> .out.pos
    .supply.neg ~ .out.neg
}
"#;

#[test]
fn a_rail_behind_a_fuse_is_fed_by_it_not_held_from_outside() {
    let mut fx = Fx::inline(FUSED, "Fused");
    use netsmith_resolve::model::quantity::HeldBy;
    let outside: Vec<_> = fx.graph.held.iter().filter(|h| h.by == HeldBy::Outside).collect();
    assert_eq!(outside.len(), 1, "{outside:?}");
    assert_eq!(outside[0].pos, fx.net(".supply.pos"));
    assert_eq!(fx.netlist.held.len(), 1);
    // Not held, but a rail: the design stage lists its nets with the rails'.
    assert_eq!(fx.graph.fed, [(fx.net(".out.pos"), fx.net(".out.neg"))]);
    fx.set(".supply.voltage", 5.0)
        .set(".fuse.resistance", 1.0)
        .set(".load.resistance", 99.0);
    let at = fx.solve(&mut Work::default());
    assert_close(fx.voltage(&at, ".out.pos", ".out.neg"), 4.95);
    assert_close(at.current(&fx.netlist, fx.dc("fuse")).unwrap(), 0.05);
    // A rail behind the fuse that states its voltage is held from outside still: a second
    // supply, as the board says.
    let stated = Fx::inline(FUSED, "Stated");
    let outside = stated
        .graph
        .held
        .iter()
        .filter(|h| h.by == HeldBy::Outside)
        .count();
    assert_eq!(outside, 2);
}

#[test]
fn a_pin_no_value_reaches_makes_its_island_wait() {
    // The sensor node's microcontroller states no supply current: its islands wait for it.
    let fx = Fx::board("src::boards::sensor_node", "SensorNode");
    let n = &fx.netlist;
    let vdd = physical_pin(&fx, ".mcu.vdd.pos");
    let waits: Vec<_> = n
        .islands
        .iter()
        .flat_map(|i| i.waits.iter().copied())
        .collect();
    assert!(waits.contains(&dc::Wait::Pin(vdd)), "{waits:?}");
}

fn physical_pin(fx: &Fx, path: &str) -> PinId {
    dc::physical(fx.b(), fx.pin(path))
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    // P4 reports no diagnostic: its netlist builds on every fixture board, the same twice,
    // and a point with no values solves nothing and panics nowhere.
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for &(module, name) in BOARDS {
        let unit = def(&checked, module, name);
        let done = elaborate(&checked, unit, &Choices::none());
        let g = graph(&checked, &done);
        let build = || {
            dc::of(
                &checked.program,
                &done.board,
                done.system.as_ref(),
                &g,
                &BTreeMap::new(),
            )
        };
        let n = build();
        assert_eq!(n, build(), "{name}: the netlist is the same twice");
        // Every pin the netlist drives is a driven atom of the graph.
        for d in &n.driven {
            assert!(
                matches!(n.params[d.state].param, Param::Atom(a)
                    if g.atoms[a.index()].kind == AtomKind::Driven(d.pin)),
                "{name}: the state of a driven pin is its graph atom"
            );
        }
        let values = vec![f64::NAN; n.params.len()];
        let at = dc::board(&n, &values, &mut Work::default());
        assert_eq!(at.islands.len(), n.islands.len(), "{name}");
    }
}



/// Page 04's `Panel` with areas on its nets (P9 4.8): a plane on the board's ground and a pour
/// in each lamp, on the lamp's ground.
const AREAS: &str = r#"
import proof::env::Commercial
import proof::sources::Rail
import proof::passive::Resistor
import fx::parts::Led

module Lamp {
    .supply: Rail
    .current: Current
    .current ?= 2mA..3mA
    .led: Led
    .r: Resistor
    .supply.pos ~> .r ~> .led ~> .supply.neg
    .led.current == .current
    .shield: Pour { .layer &= Layer::Bottom }
    .shield.copper ~ .supply.neg
}

board Panel {
    .env: Commercial
    .input: Rail { .voltage &= 5V +/- 5% }
    .dim: Lamp
    .bright: Lamp { .current &= 6mA..9mA }
    .input ~ .dim.supply
    .input ~ .bright.supply
    .ground: Plane { .layer &= Layer::Inner1 }
    .ground.copper ~ .input.neg
    .feed: Pour { .layer &= Layer::Top }
    .feed.copper ~ .input.pos
}
"#;

/// Page 12 4.2 rule 6: an area's copper carries no current, so a module's port and a board's
/// boundary pin sum what they did without it, and the copper's own current is 0.
#[test]
fn an_areas_copper_carries_no_current() {
    let mut fx = Fx::inline(AREAS, "Panel");
    fx.set(".input.voltage", 5.0)
        .set(".dim.r.resistance", 1e3)
        .set(".bright.r.resistance", 330.0)
        .set(".dim.led.forward_voltage", 2.0)
        .set(".bright.led.forward_voltage", 2.0);
    let at = fx.solve(&mut Work::default());
    let dim = 3.0 / 1e3;
    let bright = 3.0 / 330.0;
    assert_near(fx.current(&at, ".dim.supply.neg"), -dim);
    assert_near(fx.current(&at, ".bright.supply.pos"), bright);
    assert_near(fx.current(&at, ".input.pos"), -(dim + bright));
    assert_near(fx.current(&at, ".input.neg"), dim + bright);
    for copper in [".ground.copper", ".feed.copper", ".dim.shield.copper"] {
        assert_eq!(fx.current(&at, copper), 0.0, "{copper}");
        let pin = fx.pin(copper);
        assert_eq!(fx.b().pin(pin).source, netsmith_elaborate::model::PinSource::Area);
    }
}
