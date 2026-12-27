//! DC over ranges (P6; 07 4.2.7–4.2.8, gap 8, gap 11, design 3.6–3.7): the vertex hull of a
//! divider is exact, an LED chain's current over its supply, resistor and forward voltage, a
//! pull-up's current over its pin's states and in each state alone, two regulators in a
//! chain, a switching regulator's input current by the interval fixed point, a collapse, the
//! vertex budget's note, the atoms a DC quantity depends on, and every point solve counted.
//!
//! Awaiting the owner's review: the budget note (``the DC network of `.r1` has 2 values with
//! ranges, more than 1; state some of them, or the checks that read it are not evaluated``,
//! rule `07-dc-budget`) and the collapse (``the supply of `.reg` cannot give what it asks: at
//! 12V in and 5A out its input falls to nothing``, rule `07-collapse`).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::{Board, NetId, PinId, SlotId};
use netsmith_elaborate::{Choices, Elaborated, elaborate};
use netsmith_resolve::internals::dc::{self, BUDGET, COLLAPSE, Netlist, Ranges, power_order};
use netsmith_resolve::internals::{gradient, quantity_graph};
use netsmith_resolve::messages::{pin_path, slot_path};
use netsmith_resolve::model::{
    AtomBox, AtomId, AtomKind, Bounds, DcOracle, DcQ, Dom, Graph, Iv, QDef,
};
use netsmith_resolve::{Work, model::Node};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, check_fixtures, def, mine, project, with_resolved, with};

/// A board elaborated, its graph and netlist, and a box of its atoms.
pub struct Fx {
    pub checked: Checked,
    pub done: Elaborated,
    pub graph: Graph,
    pub netlist: Netlist,
    pub sub: AtomBox,
}

impl Fx {
    pub fn new(checked: Checked, module: &str, name: &str) -> Fx {
        assert!(checked.diagnostics.is_empty(), "{}", checked.render());
        let unit = def(&checked, module, name);
        let done = elaborate(&checked, unit, &Choices::none());
        assert!(done.is_ok(), "{:?}", done.diagnostics);
        let graph = quantity_graph(&project(&checked), &done, &BTreeMap::new()).0;
        let netlist = dc::of(
            &checked.program,
            &done.board,
            done.system.as_ref(),
            &graph,
            &BTreeMap::new(),
        );
        let mut doms: Vec<Dom> = graph.atoms.iter().map(|a| a.dom.clone()).collect();
        // Every count is one, as when the tails stand for nothing.
        for (i, a) in graph.atoms.iter().enumerate() {
            if matches!(a.kind, AtomKind::Count(_)) {
                doms[i] = Dom::Range(Iv { lo: 1.0, hi: 1.0 });
            }
        }
        Fx {
            checked,
            done,
            graph,
            netlist,
            sub: AtomBox { doms },
        }
    }

    pub fn board(module: &str, name: &str) -> Fx {
        Fx::new(check_fixtures(), module, name)
    }

    pub fn inline(src: &str, name: &str) -> Fx {
        Fx::new(with(src), "fx::t", name)
    }

    pub fn b(&self) -> &Board {
        &self.done.board
    }

    pub fn ranges(&self) -> Ranges<'_> {
        Ranges::new(self.b(), &self.graph, &self.netlist)
    }

    fn slot(&self, path: &str) -> SlotId {
        let p = &self.checked.program;
        (0..self.b().slots.len())
            .map(SlotId::new)
            .find(|&s| slot_path(p, self.b(), s) == path)
            .unwrap_or_else(|| panic!("no slot {path}"))
    }

    /// The atom of the slot at `path`.
    pub fn atom(&self, path: &str) -> AtomId {
        let q = self.graph.of_slot[self.slot(path).index()];
        match self.graph.quantities[q.index()].def {
            QDef::Atom(a) => a,
            ref d => panic!("{path} is no atom: {d:?}"),
        }
    }

    /// Gives the atom of the slot at `path` the range `lo..hi`.
    pub fn set(&mut self, path: &str, lo: f64, hi: f64) -> &mut Fx {
        let a = self.atom(path);
        self.sub.doms[a.index()] = Dom::Range(Iv { lo, hi });
        self
    }

    pub fn pin(&self, path: &str) -> PinId {
        let p = &self.checked.program;
        (0..self.b().pins.len())
            .map(PinId::new)
            .find(|&x| pin_path(p, self.b(), x) == path)
            .unwrap_or_else(|| panic!("no pin {path}"))
    }

    pub fn net(&self, pin: &str) -> NetId {
        self.b().pin(self.pin(pin)).net
    }

    pub fn voltage(&self, a: &str, b: &str) -> DcQ {
        DcQ::Voltage(self.net(a), self.net(b))
    }

    /// The atom of the driven pin at `path`.
    pub fn driven(&self, path: &str) -> AtomId {
        let pin = self.pin(path);
        let i = self
            .graph
            .atoms
            .iter()
            .position(|a| a.kind == AtomKind::Driven(pin))
            .unwrap_or_else(|| panic!("{path} does not drive"));
        AtomId::new(i)
    }
}

/// Whether `a` agrees with `b` to a part in `rel`.
fn near(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * (1e-12 + a.abs().max(b.abs()))
}

/// The bounds are exact (to the rounding of the solves) and are `lo..hi`.
#[track_caller]
pub fn assert_exact(b: Bounds, lo: f64, hi: f64) {
    let inner = b.inner.unwrap_or_else(|| panic!("no inner bound: {b:?}"));
    for (x, want) in [
        (inner.lo, lo),
        (inner.hi, hi),
        (b.outer.lo, lo),
        (b.outer.hi, hi),
    ] {
        assert!(near(x, want, 1e-9), "{b:?} is not {lo}..{hi}");
    }
    assert!(b.outer.lo <= inner.lo && inner.hi <= b.outer.hi, "{b:?}");
}

const DIVIDER: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

board Divider {
    .s: Rail { .voltage &= 10V }
    .r1: Zres { .resistance &= 1kohm +/- 1%; .max_power &= 1W }
    .r2: Zres { .resistance &= 1kohm +/- 1%; .max_power &= 1W }
    .s.pos ~> .r1 ~> .r2 ~> .s.neg
}
"#;

#[test]
fn the_vertex_hull_of_a_divider_is_exact() {
    // ADR 0076's example: interval arithmetic gives 4.90V..5.10V, the network 4.95V..5.05V.
    let fx = Fx::inline(DIVIDER, "Divider");
    let mut ranges = fx.ranges();
    let b = ranges.bounds(fx.voltage(".r1.b", ".s.neg"), &fx.sub);
    assert_exact(b, 10.0 * 990.0 / 2000.0, 10.0 * 1010.0 / 2000.0);
    // The divider's current: the supply over the two in series.
    let r1 = netsmith_elaborate::model::DcId::new(
        fx.b()
            .dc
            .iter()
            .position(|d| d.inst == fx.b().inst_at("r1").unwrap())
            .unwrap(),
    );
    let i = ranges.bounds(DcQ::Current(r1), &fx.sub);
    assert_exact(i, 10.0 / 2020.0, 10.0 / 1980.0);
    let drop = ranges.bounds(DcQ::Drop(r1), &fx.sub);
    assert_exact(drop, 10.0 * 990.0 / 2000.0, 10.0 * 1010.0 / 2000.0);
}

#[test]
fn a_dc_quantity_depends_on_the_atoms_of_its_network_alone() {
    let fx = Fx::inline(DIVIDER, "Divider");
    let mut ranges = fx.ranges();
    let q = fx.voltage(".r1.b", ".s.neg");
    let deps: BTreeSet<AtomId> = ranges.depends(q).unwrap().into_iter().collect();
    for path in [".r1.resistance", ".r2.resistance", ".s.voltage"] {
        assert!(deps.contains(&fx.atom(path)), "{path}: {deps:?}");
    }
    for path in [".r1.max_power", ".r2.max_power"] {
        assert!(!deps.contains(&fx.atom(path)), "{path}: {deps:?}");
    }
    // The monotonicity test sees through the oracle: a DC node's derivative is unknown in
    // the atoms its network reads, and zero in every other.
    let node = fx
        .graph
        .nodes
        .iter()
        .position(|n| matches!(n, Node::Dc(DcQ::Current(_))))
        .expect("a DC node");
    let dual = gradient(
        &fx.graph,
        netsmith_resolve::model::NodeId::new(node),
        &fx.sub,
        &mut ranges,
        &mut Work::default(),
    );
    let listed: BTreeSet<AtomId> = dual.grad.iter().map(|&(a, _)| a).collect();
    assert!(listed.contains(&fx.atom(".r1.resistance")), "{listed:?}");
    assert!(!listed.contains(&fx.atom(".r1.max_power")), "{listed:?}");
}

/// The indicator's LED current over its supply, resistor and forward voltage.
fn led_current(supply: (f64, f64)) -> Bounds {
    let mut fx = Fx::board("src::boards::indicator", "Indicator");
    fx.set(".supply.voltage", supply.0, supply.1)
        .set(".r1.resistance", 120.0, 130.0)
        .set(".led.forward_voltage", 1.8, 2.2);
    let mut ranges = fx.ranges();
    ranges.bounds(DcQ::PinCurrent(fx.pin(".led.anode")), &fx.sub)
}

#[test]
fn an_led_chains_current_is_its_hull_over_supply_resistor_and_forward_voltage() {
    let b = led_current((3.0, 3.6));
    assert_exact(b, (3.0 - 2.2) / 130.0, (3.6 - 1.8) / 120.0);
}

#[test]
fn a_diode_that_may_block_keeps_both_states() {
    // Below 1.8 V the LED blocks. Each state is kept, since some vertex is its own, so the
    // outer bound is the union of each state's hull over every vertex: the conducting
    // state's reaches below zero where it is not its own, and the gap is a widening the
    // evaluator reports or closes by splitting. The inner bound is what the vertices reach.
    let b = led_current((1.5, 3.6));
    let inner = b.inner.expect("an inner bound");
    assert!(near(inner.lo, 0.0, 1e-9) && near(inner.hi, 1.8 / 120.0, 1e-9), "{b:?}");
    assert!(b.outer.lo < 0.0 && near(b.outer.hi, 1.8 / 120.0, 1e-9), "{b:?}");
    // Above the forward voltage the blocking state is ruled out at every vertex: exact.
    let b = led_current((2.3, 3.6));
    assert_exact(b, (2.3 - 2.2) / 130.0, (3.6 - 1.8) / 120.0);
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
    .r: Zres { .resistance &= 4.7kohm +/- 1% }
    .s ~ .u.vdd
    .s.pos ~> .r ~> .u.out
}
"#;

#[test]
fn a_pull_ups_current_is_its_hull_over_low_and_released_and_each_state_alone() {
    let mut fx = Fx::inline(PULL_UP, "PullUp");
    let state = fx.driven(".u.out").index();
    let q = DcQ::PinCurrent(fx.pin(".r.a"));
    let low = (3.3 / (4.7e3 * 1.01), 3.3 / (4.7e3 * 0.99));
    let mut ranges = fx.ranges();
    assert_exact(ranges.bounds(q, &fx.sub), 0.0, low.1);
    drop(ranges);
    fx.sub.doms[state] = Dom::States(BTreeSet::from([0]));
    let mut ranges = fx.ranges();
    assert_exact(ranges.bounds(q, &fx.sub), low.0, low.1);
    drop(ranges);
    fx.sub.doms[state] = Dom::States(BTreeSet::from([1]));
    let mut ranges = fx.ranges();
    assert_exact(ranges.bounds(q, &fx.sub), 0.0, 0.0);
}

const CHAIN: &str = r#"
import proof::sources::Rail
import fx::parts::{UsbPower, Zload, Zreg33}

/// A 1.8 V LDO. Invented.
part Zreg18 {
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .quiescent_current: Current
    .vout.voltage &= 1.8V +/- 2%
    .quiescent_current &= 10uA..20uA

    dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)

    pins {
        .vin.pos   power  "IN"   "1"
        .vin.neg   power  "GND"  "2"
        .vout.pos  power  "OUT"  "3"
    }
}

board Chain {
    .usb: UsbPower
    .first: Zreg33
    .second: Zreg18
    .load: Zload
    .usb.vbus ~ .first.vin
    .first.vout ~ .second.vin
    .second.vout ~ .load.vdd
}
"#;

#[test]
fn two_regulators_in_a_chain_draw_the_load_and_both_quiescent_currents() {
    let fx = Fx::inline(CHAIN, "Chain");
    let mut ranges = fx.ranges();
    let first = ranges.bounds(DcQ::PinCurrent(fx.pin(".first.vin.pos")), &fx.sub);
    assert_exact(first, 0.1 + 10e-6 + 55e-6, 0.5 + 20e-6 + 80e-6);
    let second = ranges.bounds(DcQ::PinCurrent(fx.pin(".second.vin.pos")), &fx.sub);
    assert_exact(second, 0.1 + 10e-6, 0.5 + 20e-6);
    // The source gives it all.
    let usb = ranges.bounds(DcQ::PinCurrent(fx.pin(".usb.vbus.pos")), &fx.sub);
    assert_exact(usb, -(0.5 + 20e-6 + 80e-6), -(0.1 + 10e-6 + 55e-6));
    // The power tree puts an island that draws on a regulator before the regulator's.
    let order = power_order(&fx.netlist);
    let island = |pin: &str| {
        let e = fx
            .netlist
            .elements
            .iter()
            .position(|el| {
                el.dc.is_some_and(|d| {
                    fx.b().dc[d.index()].inst == fx.b().inst_at(pin).unwrap()
                })
            })
            .unwrap();
        fx.netlist.elements[e].island.unwrap()
    };
    let at = |i| order.iter().position(|&x| x == i).unwrap();
    assert!(at(island("second")) < at(island("first")), "{order:?}");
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
    .efficiency &= 0.85..0.95
    pins {
        .vin.pos   power  "IN"   "1"
        .vin.neg   power  "GND"  "2"
        .vout.pos  power  "OUT"  "3"
    }
    .vin.neg ~ .vout.neg
    dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency)
}

board Fed {
    .s: Rail { .voltage &= 11V..13V }
    .feed: Zres { .resistance &= 1ohm }
    .reg: Zsw
    .load: Zres { .resistance &= 10ohm }
    .s.pos ~> .feed ~> .reg.vin.pos
    .reg.vin.neg ~ .s.neg
    .reg.vout.pos ~> .load ~> .s.neg
}
"#;

/// `Iin` of a switching input behind `r` from `vs`, giving `p` at efficiency `eff`.
fn drawn(vs: f64, r: f64, p: f64, eff: f64) -> f64 {
    let pin = p / eff;
    let vin = (vs + (vs * vs - 4.0 * r * pin).sqrt()) / 2.0;
    pin / vin
}

#[test]
fn a_switching_regulators_input_current_is_an_interval_fixed_point() {
    let fx = Fx::inline(FED, "Fed");
    let mut ranges = fx.ranges();
    let b = ranges.bounds(DcQ::PinCurrent(fx.pin(".reg.vin.pos")), &fx.sub);
    let lo = drawn(13.0, 1.0, 2.5, 0.95);
    let hi = drawn(11.0, 1.0, 2.5, 0.85);
    // The inner bound is the point fixed points at the vertices.
    let inner = b.inner.expect("an inner bound");
    assert!(near(inner.lo, lo, 1e-9) && near(inner.hi, hi, 1e-9), "{b:?}");
    // The outer bound is the interval fixed point: it holds the inner, and meets it.
    assert!(b.outer.lo <= inner.lo && inner.hi <= b.outer.hi, "{b:?}");
    assert!(near(b.outer.lo, lo, 1e-6) && near(b.outer.hi, hi, 1e-6), "{b:?}");
    assert!(ranges.take_notes().is_empty());
}

/// 07 4.2.10: a catch diode's share over a box is `(1 - Vout / Vin)` of what the output gives,
/// lowest at the lowest input and highest at the highest, where the input draws least.
#[test]
fn a_catch_diodes_share_is_its_hull_over_the_input() {
    let src = FED
        .replace("import fx::parts::Zres", "import fx::parts::{Zdiode, Zres}")
        .replace(
            "dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency)",
            "dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency,\n                           \
             catch: .catch)\n    support {\n        .catch: Zdiode\n        \
             .catch.anode ~ .vin.neg\n        .catch.cathode ~ .vout.pos\n    }",
        );
    let fx = Fx::inline(&src, "Fed");
    let mut ranges = fx.ranges();
    let share = |vs: f64, eff: f64| (1.0 - 5.0 / (vs - drawn(vs, 1.0, 2.5, eff))) * 0.5;
    let (lo, hi) = (share(11.0, 0.85), share(13.0, 0.95));
    for (q, sign) in [
        (DcQ::PinCurrent(fx.pin(".reg.catch.anode")), 1.0),
        (DcQ::PinCurrent(fx.pin(".reg.catch.cathode")), -1.0),
    ] {
        let b = ranges.bounds(q, &fx.sub);
        let inner = b.inner.expect("an inner bound");
        let (want_lo, want_hi) = if sign > 0.0 { (lo, hi) } else { (-hi, -lo) };
        assert!(
            near(inner.lo, want_lo, 1e-9) && near(inner.hi, want_hi, 1e-9),
            "{b:?}"
        );
        assert!(b.outer.lo <= inner.lo && inner.hi <= b.outer.hi, "{b:?}");
        assert!(
            near(b.outer.lo, want_lo, 1e-6) && near(b.outer.hi, want_hi, 1e-6),
            "{b:?}"
        );
    }
    // The output still gives the whole load.
    let out = ranges.bounds(DcQ::PinCurrent(fx.pin(".reg.vout.pos")), &fx.sub);
    assert_exact(out, -0.5, -0.5);
    assert!(ranges.take_notes().is_empty());
}

#[test]
fn a_source_that_cannot_give_what_a_regulator_asks_is_a_collapse() {
    // 25 W out of a 12 V source behind 10 ohm: at most 3.6 W reaches the input.
    let src = FED
        .replace(".voltage &= 11V..13V", ".voltage &= 12V")
        .replace(".efficiency &= 0.85..0.95", ".efficiency &= 0.9")
        .replace(".resistance &= 1ohm", ".resistance &= 10ohm")
        .replace(".load: Zres { .resistance &= 10ohm }", ".load: Zres { .resistance &= 1ohm }");
    let fx = Fx::inline(&src, "Fed");
    let mut ranges = fx.ranges();
    let point = ranges.result(&fx.sub);
    let b = point.pin_currents[&fx.pin(".reg.vin.pos")];
    assert_eq!(b, Bounds::UNKNOWN, "no current: the input falls to nothing");
    let notes: Vec<(String, &str)> = ranges
        .take_notes()
        .into_iter()
        .map(|d| (d.message, d.rule))
        .collect();
    assert_eq!(
        notes,
        [(
            "the supply of `.reg` cannot give what it asks: at 12V in and 5A out its input \
             falls to nothing"
                .to_string(),
            COLLAPSE
        )]
    );
}

#[test]
fn an_island_past_the_vertex_budget_is_not_evaluated_and_says_so() {
    let fx = Fx::inline(DIVIDER, "Divider");
    let mut ranges = fx.ranges().with_budget(1);
    let point = ranges.result(&fx.sub);
    let q = fx.voltage(".r1.b", ".s.neg");
    let r1a = point.pin_currents[&fx.pin(".r1.a")];
    assert_eq!(r1a, Bounds::UNKNOWN);
    assert_eq!(ranges.bounds(q, &fx.sub), Bounds::UNKNOWN);
    let notes: Vec<(String, &str)> = ranges
        .take_notes()
        .into_iter()
        .map(|d| (d.message, d.rule))
        .collect();
    assert_eq!(
        notes,
        [(
            "the DC network of `.r1` has 2 values with ranges, more than 1; state some of \
             them, or the checks that read it are not evaluated"
                .to_string(),
            BUDGET
        )]
    );
    // The default budget holds it.
    let mut ranges = fx.ranges();
    assert_ne!(ranges.bounds(q, &fx.sub), Bounds::UNKNOWN);
    assert_eq!(dc::VERTEX_BITS, 16);
}

#[test]
fn every_point_solve_is_counted_and_a_box_asked_again_solves_nothing() {
    let fx = Fx::inline(DIVIDER, "Divider");
    let mut ranges = fx.ranges();
    let q = fx.voltage(".r1.b", ".s.neg");
    ranges.bounds(q, &fx.sub);
    let once = ranges.work();
    assert!(once.dc_solves > 0, "{once:?}");
    assert!(once.work >= once.dc_solves * dc::WORK_PER_SOLVE, "{once:?}");
    ranges.bounds(q, &fx.sub);
    assert_eq!(ranges.work().dc_solves, once.dc_solves);
    // A point is one solve of the board, counted too.
    // A point no vertex is: each resistor at its nominal 1 kohm.
    let mut point = vec![f64::NAN; fx.graph.atoms.len()];
    for (i, d) in fx.sub.doms.iter().enumerate() {
        if let Dom::Range(iv) = d {
            point[i] = iv.mid();
        }
    }
    let x = ranges.at(q, &netsmith_resolve::model::AtomPoint { values: point });
    assert!(near(x, 5.0, 1e-12), "{x}");
    assert!(ranges.work().dc_solves > once.dc_solves);
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    for &(module, name) in BOARDS {
        let found = with_resolved(module, name, |done| mine(done, &[BUDGET, COLLAPSE]));
        assert!(found.is_empty(), "{module}::{name}: {found:?}");
    }
}

const DRIVER: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

/// A part whose output drives to the higher of its two supplies. Invented.
part Zdrv {
    .vdd: Rail
    .vio: Rail
    .vdd.current &= 1mA
    .vio.current &= 1mA
    .vio.neg ~ .vdd.neg
    pins {
        .vdd.pos  power   "VDD"  "1"
        .vdd.neg  power   "GND"  "2"
        .vio.pos  power   "VIO"  "3"
        .out      output  "OUT"  "4"
    }
}

board Drv {
    .s1: Rail { .voltage &= 3.3V }
    .s2: Rail { .voltage &= 3V..3.6V }
    .u: Zdrv
    .r1: Zres { .resistance &= 1kohm }
    .r2: Zres { .resistance &= 1kohm }
    .r3: Zres { .resistance &= 1kohm }
    .s1 ~ .u.vdd
    .s2 ~ .u.vio
    .u.out ~> .r1 ~> .r2 ~> .s1.neg
    .s2.pos ~> .r3 ~> .r2.a
}
"#;

#[test]
fn a_driven_pins_reference_that_changes_inside_the_box_is_each_reference_in_turn() {
    // High, `.out` is at the higher of VDD (3.3V) and VIO (3V..3.6V): the current into `.r1`
    // is (2 * max(3.3V, VIO) - VIO) / 3kohm, from 1.1mA at VIO = 3.3V to 1.2mA at either end.
    let mut fx = Fx::inline(DRIVER, "Drv");
    let state = fx.driven(".u.out").index();
    fx.sub.doms[state] = Dom::States(BTreeSet::from([1]));
    let q = DcQ::PinCurrent(fx.pin(".r1.a"));
    let b = fx.ranges().bounds(q, &fx.sub);
    assert!(b.outer.lo <= 1.1e-3 && b.outer.hi >= 1.2e-3 - 1e-12, "{b:?}");
    // At VIO = 3.3V alone, the value is reached.
    let a = fx.atom(".s2.voltage");
    let mut mid = fx.sub.clone();
    mid.doms[a.index()] = Dom::Range(Iv { lo: 3.3, hi: 3.3 });
    let m = fx.ranges().bounds(q, &mid);
    assert!(near(m.outer.lo, 1.1e-3, 1e-9), "{m:?}");
    assert!(b.outer.lo <= m.outer.lo, "the outer bound {b:?} leaves out {m:?}");
}

/// A board whose part drives `n` pins, each joined only to a contact of a connector that
/// states nothing about its current, on a supply known to a tolerance. Invented.
fn driven_to_a_connector(n: usize) -> String {
    let rows: String = (0..n)
        .map(|i| format!("        .p{i} bidirectional \"P{i}\" \"{}\"\n", i + 3))
        .collect();
    let contacts: String = (0..n)
        .map(|i| format!("        .p{i} passive \"P{i}\" \"{}\"\n", i + 1))
        .collect();
    let joins: String = (0..n).map(|i| format!("    .u.p{i} ~ .h.p{i}\n")).collect();
    format!(
        r#"
import proof::sources::Rail

/// A part with pins that drive. Invented.
part Zgpio {{
    .vdd: Rail
    pins {{
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
{rows}    }}
    order (.mpn) {{
        "ZGPIO-1" source "invented for netsmith's solver tests"
    }}
}}

/// A connector whose contacts state no current. Invented.
part Zpins {{
    pins {{
{contacts}    }}
    order (.mpn) {{
        "ZPINS-1" source "invented for netsmith's solver tests"
    }}
}}

board Gpio {{
    .s: Rail {{ .voltage &= 3.3V +/- 5% }}
    .u: Zgpio
    .h: Zpins
    .s ~ .u.vdd
{joins}}}
"#
    )
}

/// A pin that drives a connector's contact whose current nothing states is in an island that
/// waits (07 4.2.4): no point of the box gives its current a value, so the DC analysis names
/// no atom it depends on, and the evaluator does not split the box for it. It split each such
/// pin's current (and each relation that read one, on the pins' states) to its whole budget,
/// so a module with 40 pins on a header resolved for minutes (the Easyduino ESP32-S3 port).
/// The splits do not grow with the pins.
#[test]
fn a_pin_current_no_point_reaches_is_not_split_for() {
    let splits = |n: usize| {
        let (_, done) = crate::common::resolve_with(&driven_to_a_connector(n), "Gpio");
        let errors: Vec<_> = done
            .diagnostics
            .iter()
            .filter(|d| d.severity == netsmith_semantics::Severity::Error)
            .map(|d| d.message.clone())
            .collect();
        assert!(errors.is_empty(), "{n} pins: {errors:?}");
        done.work.splits
    };
    let (four, eight) = (splits(4), splits(8));
    assert_eq!(four, eight, "the splits grow with the pins");
}

/// A header with two pins and no DC statement, whose pins' currents a board states. Invented.
const ZHDR: &str = r#"
/// A header with two pins and no DC statement. Invented.
part Zhdr {
    .designator ?= "J"
    pins {
        .p1  passive  "1"  "1"
        .p2  passive  "2"  "2"
    }
    order (.mpn, .package) {
        "ZHDR-2" "HDR-1x2"  source "invented for netsmith's solver tests"
    }
}
"#;

/// A rail fed through a resistor and a diode, whose load is a header's pins, stated: no
/// element of the chain's island reaches the ground the rail's voltage is read from.
const BEHIND_A_CHAIN: &str = r#"
import proof::sources::Rail
import fx::parts::{Zdiode, Zres}

board Fed {
    .supply: Rail { .voltage &= 5V +/- 5% }
    .protected: Rail
    .protected.neg ~ .supply.neg
    .sense: Zres { .resistance &= 1ohm; .max_power &= 1W; .mpn &= "ZSENSE-1" }
    .blocking: Zdiode
    .supply.pos ~> .sense ~> .blocking ~> .protected.pos
    .out: Zhdr
    .protected.pos ~ .out.p1
    .protected.neg ~ .out.p2
    .out.p1.current &= 100mA
    .out.p2.current &= -100mA
    .protected.voltage >= 4V
}
"#;

/// The errors of a resolve of the inline board `name` of `src`.
fn errors_of(src: &str, name: &str) -> Vec<String> {
    let (_, done) = crate::common::resolve_with(src, name);
    done.diagnostics
        .iter()
        .filter(|d| d.severity == netsmith_semantics::Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// Issue 1901: the rail's ground is a fixed node the chain's island does not touch (only the
/// header's stated current reaches it), so its potential was in no solve of the island and the
/// rail's voltage had no outer bound, where a resistor as the load gave one.
#[test]
fn a_rail_behind_a_chain_whose_load_is_a_stated_pin_current_has_both_ends() {
    let src = format!("{BEHIND_A_CHAIN}{ZHDR}");
    let fx = Fx::inline(&src, "Fed");
    let b = fx
        .ranges()
        .bounds(fx.voltage(".protected.pos", ".protected.neg"), &fx.sub);
    // The supply, less 100 mV across the resistor and 0.2 V to 0.45 V across the diode.
    assert_exact(b, 4.75 - 0.1 - 0.45, 5.25 - 0.1 - 0.2);
    let errors = errors_of(&src, "Fed");
    assert!(errors.is_empty(), "{errors:?}");
}

/// A low-side MOSFET whose gate is on a logic rail of its own, under an LED's chain; the logic
/// rail's voltage is `logic`.
fn gate_on_a_held_rail(logic: &str) -> String {
    format!(
        r#"
import proof::sources::Rail
import fx::parts::Zres

/// An N-channel MOSFET. Invented.
part Zfet {{
    .threshold: Voltage
    .on_resistance: Resistance
    pins {{
        .g  passive  "G"  "1"
        .d  passive  "D"  "2"
        .s  passive  "S"  "3"
    }}
    dc nmos(gate: .g, drain: .d, source: .s, threshold: .threshold,
            on_resistance: .on_resistance)
    order (.mpn, .package) {{
        "ZFET-1" "SOT-23"  source "invented for netsmith's solver tests"
    }}
}}

/// An LED. Invented.
part Zled {{
    .forward_voltage: Voltage
    .current: Current
    pins {{
        .anode    passive  "A"  "1"
        .cathode  passive  "K"  "2"
    }}
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage,
             current: .current)
    order (.mpn, .package) {{
        "ZLED-1" "0603"  source "invented for netsmith's solver tests"
    }}
}}

board LowSide {{
    .supply: Rail {{ .voltage &= 5V +/- 5% }}
    .logic: Rail {{ .voltage &= {logic} }}
    .logic.neg ~ .supply.neg
    .q: Zfet {{ .threshold &= 1V..2V; .on_resistance &= 50mohm }}
    .r: Zres {{ .resistance &= 330ohm +/- 1%; .max_power &= 1W; .mpn &= "ZR-330" }}
    .led: Zled {{ .forward_voltage &= 1.8V..2.2V }}
    .q.g ~ .logic.pos
    .supply.pos ~> .r ~> .led ~> .q.d
    .q.s ~ .supply.neg
}}
"#
    )
}

/// Issue 1901: a MOS switch's gate on a held rail of its own has a drive every vertex knows,
/// so the outer bound keeps only the state the drive gives, as the inner one does. It kept
/// both, so an LED's current under an on switch reached zero, and a window on it failed.
#[test]
fn a_mos_switch_whose_gate_is_on_a_held_rail_keeps_the_state_its_drive_gives() {
    let led = |logic: &str| {
        let fx = Fx::inline(&gate_on_a_held_rail(logic), "LowSide");
        let mut ranges = fx.ranges();
        ranges.bounds(DcQ::PinCurrent(fx.pin(".led.anode")), &fx.sub)
    };
    // Driven at 3.3 V, above the most its threshold may be: on, and the LED carries the
    // supply less its drop over the resistor and the channel.
    assert_exact(
        led("3.3V +/- 5%"),
        (4.75 - 2.2) / (330.0 * 1.01 + 0.05),
        (5.25 - 1.8) / (330.0 * 0.99 + 0.05),
    );
    // Driven at 0.5 V, under the least its threshold may be: off, and it carries nothing.
    assert_exact(led("0.5V"), 0.0, 0.0);
    // So a window on the on LED's current holds.
    let src = gate_on_a_held_rail("3.3V +/- 5%").replace(
        "    .q.s ~ .supply.neg\n",
        "    .q.s ~ .supply.neg\n    .led.current &= 5mA..15mA\n",
    );
    let errors = errors_of(&src, "LowSide");
    assert!(errors.is_empty(), "{errors:?}");
}

/// Issue 1901: a logic input that only a pull-up holds draws nothing (open question 4b), so the
/// line sits at the supply and reads high. The supply's ground is a fixed node the pull-up's
/// island does not touch, so the line's voltage had no outer bound, and the input's check
/// failed with the line `(not known)`.
#[test]
fn an_input_that_only_a_pull_up_holds_reads_its_supply() {
    let src = r#"
import proof::sources::Rail
import fx::parts::{SupplyMonitor, Zres}

board PulledUp {
    .supply: Rail { .voltage &= 3.3V +/- 5% }
    .mon: SupplyMonitor
    .mon.vdd ~ .supply
    .pullup: Zres { .resistance &= 47kohm +/- 5%; .max_power &= 100mW; .mpn &= "ZR-47K" }
    .supply.pos ~> .pullup ~> .mon.det.line
}
"#;
    let fx = Fx::inline(src, "PulledUp");
    let b = fx
        .ranges()
        .bounds(fx.voltage(".mon.det.line", ".supply.neg"), &fx.sub);
    assert_exact(b, 3.3 * 0.95, 3.3 * 1.05);
    let errors = errors_of(src, "PulledUp");
    assert!(errors.is_empty(), "{errors:?}");
}
