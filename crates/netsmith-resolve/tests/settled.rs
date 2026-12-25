//! R0 of the design-stage seam (`docs/research/design-seam-design.md` 4.1): what a solved
//! board hands the design stage beside its ranges. Every built-in of a part and of its pins
//! settled (`Resolved::settled`), the picked row's source and offers (`Pick`), and the held
//! pairs of the DC analysis (`DcResult::held`) and the pairs one value with them
//! (`DcResult::held_alike`).

use netsmith_elaborate::model::{InstId, InstKind, PinId, PinSource, Slotted};
use netsmith_resolve::messages::pin_path;
use netsmith_resolve::{Resolved, Settled};
use netsmith_semantics::Program;
use netsmith_semantics::display;
use netsmith_semantics::ir::{Supplier, Ty, Value};

use crate::common::{fixtures, resolve_with, with_resolved};

/// The part built-ins of 12 2.1.
const PART: &[&str] = &[
    "designator",
    "mpn",
    "manufacturer",
    "package",
    "assembly",
    "fitted",
    "kind",
    "label",
];

/// A settled value as a line of a test prints it.
fn show(program: &Program, s: &Settled) -> String {
    match s {
        Settled::Num(b) => format!("num {:?}", b.outer),
        Settled::Text(t) => format!("{t:?}"),
        Settled::Variant(e, v) => display::value(program, &Value::Variant(*e, *v), &Ty::Error),
        Settled::Bool(b) => b.to_string(),
        Settled::Either => "either".to_string(),
        Settled::None => "none".to_string(),
    }
}

/// Every part's built-ins, one line each, `path: designator mpn ... label`.
fn parts(program: &Program, r: &Resolved) -> Vec<String> {
    let board = &r.elaborated.board;
    let mut out = Vec::new();
    for (i, inst) in board.insts.iter().enumerate() {
        if inst.kind != InstKind::Part {
            continue;
        }
        let values: Vec<String> = PART
            .iter()
            .map(|name| {
                let s = r
                    .settled_builtin(program, InstId::new(i), name)
                    .unwrap_or_else(|| panic!("{} has no .{name}", inst.path.0));
                show(program, &s)
            })
            .collect();
        out.push(format!("{}: {}", inst.path.0, values.join(" ")));
    }
    out
}

/// Every pin of a part's pin table, `path kind`.
fn pin_kinds(program: &Program, r: &Resolved) -> Vec<String> {
    let board = &r.elaborated.board;
    board
        .pins
        .iter()
        .enumerate()
        .filter(|(_, p)| matches!(p.source, PinSource::Row { .. }))
        .map(|(i, p)| {
            let path = pin_path(program, board, PinId::new(i));
            format!("{path} {}", show(program, &r.settled(program, p.kind)))
        })
        .collect()
}

/// The held pairs of a board's base state, by net name.
fn held(r: &Resolved) -> Vec<(String, String)> {
    let board = &r.elaborated.board;
    let name = |n: netsmith_elaborate::model::NetId| board.nets[n.index()].name.text().to_string();
    r.dc.held.iter().map(|&(a, b)| (name(a), name(b))).collect()
}

/// A part kept, and one not fitted, by hand, with a designator and a label of its own.
const INLINE: &str = r#"
import proof::passive::Resistor
import proof::sources::Rail

board T {
    .s: Rail { .voltage &= 3.3V }
    .kept: Resistor { .resistance &= 1.2kohm +/- 5% }
    .spare: Resistor {
        .resistance &= 1.2kohm +/- 5%
        .fitted &= false
        .assembly &= AssemblyMode::Hand
        .designator &= "RX"
        .label &= "spare {.designator}"
    }
    .s.pos ~> .kept ~> .s.neg
    .s.pos ~> .spare ~> .s.neg
}
"#;

#[test]
fn every_builtin_of_page_08s_indicator_settles() {
    let (parts, pins) = with_resolved("fx::boards::indicator_led", "Indicator", |r| {
        let p = &fixtures().program;
        (parts(p, r), pin_kinds(p, r))
    });
    assert_eq!(
        parts,
        [
            r#"led: "D" "KT-0603R" "Hubei KENTO Elec" "0603" AssemblyMode::Fab true PartKind::Led "Color::Red""#,
            r#"r1: "R" "0603WAF1200T5E" "UNI-ROYAL" "0603" AssemblyMode::Fab true PartKind::Resistor "120ohm""#,
        ]
    );
    assert_eq!(
        pins,
        [
            ".led.anode PinKind::Passive",
            ".led.cathode PinKind::Passive",
            ".r1.a PinKind::Passive",
            ".r1.b PinKind::Passive",
        ]
    );
}

#[test]
fn every_builtin_of_the_tps54202_buck_settles() {
    let (parts, pins) = with_resolved("fx::boards::buck_tps", "BuckTps", |r| {
        let p = &fixtures().program;
        (parts(p, r), pin_kinds(p, r))
    });
    assert_eq!(
        parts,
        [
            r#"reg.ic: "U" "TPS54202DDCR" "Texas Instruments" "SOT-23-6" AssemblyMode::Fab true PartKind::BuckIc "TPS54202DDCR""#,
            r#"reg.ic.boost: "C" "CL05B104KO5NNNC" "Samsung Electro-Mechanics" "0402" AssemblyMode::Fab true PartKind::Capacitor "100nF 16V""#,
            r#"reg.divider.rtop: "R" "0603WAF6802T5E" "UNI-ROYAL" "0603" AssemblyMode::Fab true PartKind::Resistor "68kohm""#,
            r#"reg.divider.rbottom: "R" "0402WGF1502TCE" "UNI-ROYAL" "0402" AssemblyMode::Fab true PartKind::Resistor "15kohm""#,
            r#"reg.inductor: "L" "MTQH322512S100MBT" "MetalLions" "1210" AssemblyMode::Fab true PartKind::Inductor "10uH""#,
            r#"reg.input_cap[0]: "C" "CL32B225KCJSNNE" "Samsung Electro-Mechanics" "1210" AssemblyMode::Fab true PartKind::Capacitor "2.2uF 100V""#,
            r#"reg.input_cap[1..]: "C" "CL32B225KCJSNNE" "Samsung Electro-Mechanics" "1210" AssemblyMode::Fab true PartKind::Capacitor "2.2uF 100V""#,
            r#"reg.output_cap[0]: "C" "CL21A476MQYNNNE" "Samsung Electro-Mechanics" "0805" AssemblyMode::Fab true PartKind::Capacitor "47uF 6.3V""#,
            r#"reg.output_cap[1..]: "C" "CL21A476MQYNNNE" "Samsung Electro-Mechanics" "0805" AssemblyMode::Fab true PartKind::Capacitor "47uF 6.3V""#,
            // An inline row that gives no manufacturer.
            r#"load: "U" "ZLOAD-1" none "SOT-23" AssemblyMode::Fab true PartKind::Ic "ZLOAD-1""#,
        ]
    );
    // A pin of an interface of the part (`.vin.pos`) takes its row's kind from the part's
    // table.
    assert_eq!(
        pins,
        [
            ".reg.ic.boost.a PinKind::Passive",
            ".reg.ic.boost.b PinKind::Passive",
            ".reg.ic.vin.pos PinKind::Power",
            ".reg.ic.vin.neg PinKind::Power",
            ".reg.ic.sw.pos PinKind::Power",
            ".reg.ic.fb PinKind::Input",
            ".reg.ic.en PinKind::Input",
            ".reg.ic.boot PinKind::Passive",
            ".reg.divider.rtop.a PinKind::Passive",
            ".reg.divider.rtop.b PinKind::Passive",
            ".reg.divider.rbottom.a PinKind::Passive",
            ".reg.divider.rbottom.b PinKind::Passive",
            ".reg.inductor.a PinKind::Passive",
            ".reg.inductor.b PinKind::Passive",
            ".reg.input_cap[0].a PinKind::Passive",
            ".reg.input_cap[0].b PinKind::Passive",
            ".reg.input_cap[1..].a PinKind::Passive",
            ".reg.input_cap[1..].b PinKind::Passive",
            ".reg.output_cap[0].a PinKind::Passive",
            ".reg.output_cap[0].b PinKind::Passive",
            ".reg.output_cap[1..].a PinKind::Passive",
            ".reg.output_cap[1..].b PinKind::Passive",
            ".load.vdd.pos PinKind::Power",
            ".load.vdd.neg PinKind::Power",
        ]
    );
}

#[test]
fn a_narrowing_settles_before_the_row_and_a_template_reads_what_settled() {
    let (checked, done) = resolve_with(INLINE, "T");
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let p = &checked.program;
    assert_eq!(
        parts(p, &done),
        [
            r#"kept: "R" "0603WAF1201T5E" "UNI-ROYAL" "0603" AssemblyMode::Fab true PartKind::Resistor "1.2kohm""#,
            r#"spare: "RX" "0603WAF1201T5E" "UNI-ROYAL" "0603" AssemblyMode::Hand false PartKind::Resistor "spare RX""#,
        ]
    );
    // A number settles to its range.
    let board = &done.elaborated.board;
    let spare = board.insts.iter().position(|i| i.path.0 == "spare").unwrap();
    let Slotted::Value(resistance) = board.insts[spare].members[program_member(p, &done, spare, "resistance")]
    else {
        panic!("no .resistance");
    };
    let Settled::Num(b) = done.settled(p, resistance) else {
        panic!("not a number");
    };
    assert_eq!((b.outer.lo, b.outer.hi), (1188.0, 1212.0));
    // `.resistance` is no built-in of a part.
    assert_eq!(done.settled_builtin(p, InstId::new(spare), "resistance"), None);
}

/// The index of the member `name` of the instance `inst`'s definition.
fn program_member(p: &Program, done: &Resolved, inst: usize, name: &str) -> usize {
    let def = done.elaborated.board.insts[inst].def;
    p.def(def).members.iter().position(|m| m.name == name).unwrap()
}

#[test]
fn a_pick_carries_its_rows_source_and_offers() {
    let (pick, cells) = with_resolved("fx::boards::indicator_led", "Indicator", |r| {
        let board = &r.elaborated.board;
        let pick = r
            .picks
            .iter()
            .find(|p| board.inst(board.orders[p.order.index()].insts[0]).path.0 == "led")
            .expect("a pick for .led")
            .clone();
        let cells = pick.cells.len();
        (pick, cells)
    });
    assert_eq!(pick.mpn, "KT-0603R");
    // `(.mpn, .manufacturer, .color, .forward_voltage, .max_forward_current, .package)`.
    assert_eq!(cells, 6);
    assert_eq!(pick.cells[5], Some(Value::Text("0603".to_string())));
    assert!(
        pick.source.starts_with("JLCPCB and LCSC part records, read 2026-11-01; datasheet:"),
        "{}",
        pick.source
    );
    assert_eq!(
        pick.suppliers,
        [Supplier {
            supplier: "lcsc".to_string(),
            code: "C2286".to_string(),
            class: Some("basic".to_string()),
        }]
    );
}

#[test]
fn the_held_pairs_of_page_14s_logger_are_its_sources_and_its_regulator() {
    // The USB supply's rail, the coin cell's, and the regulator's output; the divider and
    // the monitor's input hold nothing. A net nobody names is called after its part pin whose
    // path sorts first (05 4.5.4): the USB rail after the monitor's divider, `.mon_top.a`, and
    // the cell's after the backup diode, `.backup.anode`.
    let held = with_resolved("fx::boards::logger", "Logger", held);
    assert_eq!(
        held,
        [
            ("net-mon_top.a".to_string(), "GND".to_string()),
            ("net-backup.anode".to_string(), "GND".to_string()),
            ("3V3".to_string(), "GND".to_string()),
        ]
    );
}

#[test]
fn a_rail_held_from_outside_is_a_held_pair() {
    // Page 08's `Indicator`: nothing in the board holds `.supply`, so it is held from outside.
    let held = with_resolved("fx::boards::indicator_led", "Indicator", held);
    assert_eq!(held, [("3V3".to_string(), "GND".to_string())]);
}

#[test]
fn a_bucks_output_rail_is_one_value_with_its_held_switch_node() {
    // The TPS54202 holds its switch node (named for the bootstrap capacitor's `b`); the module
    // equates its `.vout.voltage` to it past the inductor, and `.out` is joined to `.vout`.
    let pairs = with_resolved("fx::boards::buck_tps", "BuckTps", |r| {
        let board = &r.elaborated.board;
        let name = |n: netsmith_elaborate::model::NetId| board.nets[n.index()].name.text();
        let mut pairs: Vec<String> = r
            .dc
            .held_alike
            .iter()
            .map(|&((a, b), (c, d))| format!("{} {} ~ {} {}", name(a), name(b), name(c), name(d)))
            .collect();
        pairs.dedup();
        pairs
    });
    assert_eq!(pairs, ["3V3 GND ~ net-reg.ic.boost.b GND"]);
}

/// Page 12 4.2 rule 6: an area's `.copper.current` settles to 0, and the area is no part.
#[test]
fn an_areas_copper_current_settles_to_zero() {
    let src = r#"
import proof::sources::Rail
import fx::parts::Zres

board T {
    .s: Rail { .voltage &= 3.3V }
    .r: Zres { .resistance &= 1kohm; .mpn &= "R1K"; .manufacturer &= "Invented" }
    .s.pos ~> .r ~> .s.neg
    .ground: Plane { .layer &= Layer::Inner1 }
    .ground.copper ~ .s.neg
}
"#;
    let (checked, done) = resolve_with(src, "T");
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let p = &checked.program;
    let board = &done.elaborated.board;
    let ground = board.insts.iter().position(|i| i.path.0 == "ground").unwrap();
    assert_eq!(board.insts[ground].kind, InstKind::Interface);
    let Slotted::Pin(copper) = board.insts[ground].members[program_member(p, &done, ground, "copper")]
    else {
        panic!("no .copper");
    };
    let Settled::Num(b) = done.settled(p, board.pin(copper).current) else {
        panic!("not a number");
    };
    assert_eq!((b.outer.lo, b.outer.hi), (0.0, 0.0));
}

/// P3 3.1: a part's height settles from its picked row's `height` cell, or from a statement;
/// one nothing gives is no range at all; a standoff nothing gives is its built-in `0mm`.
/// `from_row_alone` says which height is the row's.
#[test]
fn a_parts_facts_settle_from_its_row_or_a_statement() {
    let src = r#"
part Box {
    pins { .a passive "1" "1"; .b passive "2" "2" }
    order (.mpn, .manufacturer, .package, .height) {
        "BOX-1" "Acme" "0402" 0.4mm source "a row of this test"
    }
}

part Bare {
    pins { .a passive "1" "1"; .b passive "2" "2" }
    order (.mpn, .manufacturer, .package) { "BARE-1" "Acme" "0402" source "a row of this test" }
}

board T {
    .row: Box
    .stated: Box { .height &= 0mm..1mm; .pin_protrusion &= 0.5mm }
    .bare: Bare
    .row.a ~ .stated.a
    .row.b ~ .stated.b
    .row.a ~ .bare.a
    .row.b ~ .bare.b
}
"#;
    let (checked, done) = resolve_with(src, "T");
    assert!(done.is_ok(), "{:?}", done.diagnostics);
    let p = &checked.program;
    let board = &done.elaborated.board;
    let inst = |path: &str| InstId::new(board.insts.iter().position(|i| i.path.0 == path).unwrap());
    let range = |path: &str, name: &str| match done.settled_builtin(p, inst(path), name) {
        Some(Settled::Num(b)) => (b.outer.lo, b.outer.hi),
        other => panic!("{path}.{name}: {other:?}"),
    };
    assert_eq!(range("row", "height"), (0.0004, 0.0004));
    assert_eq!(range("stated", "height"), (0.0004, 0.0004), "the row's cell within the statement");
    assert_eq!(range("stated", "pin_protrusion"), (0.0005, 0.0005));
    assert_eq!(range("row", "standoff"), (0.0, 0.0), "the built-in default");
    let (lo, hi) = range("bare", "height");
    assert!(!lo.is_finite() || !hi.is_finite(), "no height is given: {lo}..{hi}");
    assert!(done.from_row_alone(p, inst("row"), "height"));
    assert!(!done.from_row_alone(p, inst("stated"), "height"), "a statement narrows it");
    assert!(!done.from_row_alone(p, inst("bare"), "height"), "its row has no height");
}
