//! The design's nets (design 4.3, W2): each net with the pads of its part pins, a tail's copies,
//! a line on its pin, the names, and the errors of a name a tail makes several and of two nets
//! of one name. The parts are made by the test (`table`, `parts`) until the stage makes them:
//! pads named as the pins are, designators as the paths.

use netsmith_core::{Part, PartPin, PinKind};
use netsmith_elaborate::model::{InstId, InstKind, Mult, PinSource};
use netsmith_realize::{Expanded, Graphed, PartRow, PartTable, RowPin, fill_path, graph_of};
use netsmith_resolve::Resolved;
use netsmith_semantics::Checked;

use crate::common::{errors, fixtures, messages, resolve_port, resolve_with};


/// The copies of `mult`, as the stage indexes them: the product of `lo..n` over its factors.
fn copies(done: &Resolved, mult: &Mult) -> Vec<Vec<u32>> {
    let board = &done.elaborated.board;
    let mut out = vec![Vec::new()];
    for f in &mult.factors {
        let var = &board.counts[f.count.index()];
        let n = done
            .counts
            .get(&f.count)
            .or_else(|| var.same_as.and_then(|s| done.counts.get(&s)))
            .copied()
            .unwrap_or(f.lo);
        out = out
            .into_iter()
            .flat_map(|i| {
                (f.lo..n).map(move |k| {
                    let mut i = i.clone();
                    i.push(k);
                    i
                })
            })
            .collect();
    }
    out
}

/// The parts of the board at `root`, every copy of a tail, each with its pins that have a row,
/// one pad named as the pin is (`vin.pos`), designated by its path from the board.
pub fn table(checked: &Checked, done: &Resolved, root: InstId) -> PartTable {
    let program = &checked.program;
    let board = &done.elaborated.board;
    let under = |mut inst: InstId, top: InstId| loop {
        if inst == top {
            return true;
        }
        match board.inst(inst).parent {
            Some((parent, _)) => inst = parent,
            None => return false,
        }
    };
    let prefix = board.inst(root).path.0.clone();
    let cut = |path: &str| {
        if prefix.is_empty() {
            path.to_string()
        } else {
            path.strip_prefix(&format!("{prefix}."))
                .unwrap_or(path)
                .to_string()
        }
    };
    let mut rows = Vec::new();
    for (i, inst) in board.insts.iter().enumerate() {
        let id = InstId::new(i);
        if inst.kind != InstKind::Part || !under(id, root) {
            continue;
        }
        for index in copies(done, &inst.mult) {
            let tree_path = fill_path(&inst.path.0, &index);
            let pins = board
                .pins
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    matches!(p.source, PinSource::Row { .. })
                        && under(p.owner, id)
                        && p.mult.within(&inst.mult).is_one()
                })
                .map(|(k, p)| {
                    let owner = &board.inst(p.owner).path.0;
                    let inside = owner
                        .strip_prefix(inst.path.0.as_str())
                        .map(|s| s.trim_start_matches('.'))
                        .unwrap_or("");
                    let member = &program.member(board.inst(p.owner).def, p.member).name;
                    let name = if inside.is_empty() {
                        member.clone()
                    } else {
                        format!("{inside}.{member}")
                    };
                    RowPin {
                        pin: netsmith_elaborate::model::PinId::new(k),
                        index: index.clone(),
                        pads: vec![name.clone()],
                        name,
                    }
                })
                .collect();
            rows.push(PartRow {
                part: Expanded {
                    inst: id,
                    index: index.clone(),
                },
                path: cut(&tree_path),
                refdes: cut(&tree_path),
                tree_path,
                pins,
            });
        }
    }
    rows.sort_by(|a, b| netsmith_core::designators::natural_path_order(&a.path, &b.path));
    PartTable { rows }
}

/// The parts of `table`, each pin with the kind its `.kind` settles to.
pub fn parts(checked: &Checked, done: &Resolved, table: &PartTable) -> Vec<Part> {
    let program = &checked.program;
    let board = &done.elaborated.board;
    table
        .rows
        .iter()
        .map(|row| Part {
            refdes: row.refdes.clone(),
            kind: program.def(board.inst(row.part.inst).def).name.clone(),
            provides: Vec::new(),
            declared_kind: None,
            value: String::new(),
            package: None,
            path: row.path.clone(),
            pins: row
                .pins
                .iter()
                .map(|p| {
                    let kind = match done.settled(program, board.pin(p.pin).kind).variant() {
                        Some((e, v)) => {
                            match program.enum_(e).variants[v.index()].name.to_lowercase().as_str()
                            {
                                "power" => PinKind::Power,
                                _ => PinKind::Passive,
                            }
                        }
                        None => PinKind::Passive,
                    };
                    PartPin {
                        name: p.name.clone(),
                        datasheet: p.name.clone(),
                        kind,
                        pads: p.pads.clone(),
                        function: None,
                        power_flow: None,
                    }
                })
                .collect(),
        })
        .collect()
}

/// The nets and the graph of a resolved board, over the test's table, with its parts.
pub fn graphed(checked: &Checked, done: &Resolved) -> (Graphed, Vec<Part>) {
    assert!(done.is_ok(), "{:?}", errors(done));
    let table = table(checked, done, InstId::BOARD);
    let mut parts = parts(checked, done, &table);
    let g = graph_of(checked, done, InstId::BOARD, &table, &mut parts);
    (g, parts)
}

/// Each net as its name and its pins, `refdes.pad`.
pub fn net_list(g: &Graphed) -> Vec<(String, Vec<String>)> {
    g.nets
        .iter()
        .map(|n| {
            (
                n.name.clone(),
                n.pins
                    .iter()
                    .map(|p| format!("{}.{}", p.refdes, p.pin))
                    .collect(),
            )
        })
        .collect()
}

/// A capacitor with one row, for the inline boards. Invented.
pub const CAP: &str = r#"
import proof::sources::Rail

/// A capacitor with one row. Invented.
part Zcap {
    .designator ?= "C"
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    dc open(a: .a, b: .b)
    .capacitance: Capacitance
    order (.mpn, .capacitance) {
        "ZCAP-1" 1uF  source "invented for netsmith's design-stage tests"
    }
}
"#;

#[test]
fn the_led_ports_nets_have_their_pads_and_names() {
    let done = resolve_port("ports::led", "LedExample", "led");
    let (g, _) = graphed(fixtures(), &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        net_list(&g),
        vec![
            ("GND".to_string(), s(&["led.cathode", "power_in.p2"])),
            ("VCC".to_string(), s(&["power_in.p1", "r1.a"])),
            ("net-led.anode".to_string(), s(&["led.anode", "r1.b"])),
        ]
    );
    assert_eq!(g.work.nets, 3);
    assert_eq!(g.work.copies, 0);
}

#[test]
fn a_tail_of_three_capacitors_is_one_net_with_three_pads() {
    let src = format!(
        "{CAP}
board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .caps: 1..8 x Zcap
    .s.pos ~> .caps ~> .s.neg
    sum(c in .caps: c.capacitance) >= 2.5uF
}}
"
    );
    let (checked, done) = resolve_with(&src, "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(
        net_list(&g),
        vec![
            (
                "GND".to_string(),
                s(&["caps[0].b", "caps[1].b", "caps[2].b"])
            ),
            (
                "net-caps[0].a".to_string(),
                s(&["caps[0].a", "caps[1].a", "caps[2].a"])
            ),
        ]
    );
    // Two nets, neither a copy of a tail net: the tail's pins are on the rail's nets.
    assert_eq!((g.work.nets, g.work.copies), (2, 0));
}

/// A stage of two capacitors in series between two ports, three to five of them, with the
/// net named at `NAME`.
fn stages(name: &str) -> String {
    format!(
        "{CAP}
/// Two capacitors in series. Invented.
module Zstage {{
    .p: Pin
    .q: Pin
    .c1: Zcap
    .c2: Zcap
    .p ~> .c1 ~> .c2 ~> .q
}}

board T {{
    .stages: 1..8 x Zstage
    sum(s in .stages: s.c1.capacitance) >= 2.5uF
    {name}
}}
"
    )
}

#[test]
fn a_tail_net_is_one_net_per_copy_named_by_its_path() {
    let (checked, done) = resolve_with(&stages(""), "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    let names: Vec<String> = g.nets.iter().map(|n| n.name.clone()).collect();
    assert_eq!(
        names,
        [
            "net-stages[0].c1.a",
            "net-stages[0].c1.b",
            "net-stages[0].c2.b",
            "net-stages[1].c1.a",
            "net-stages[1].c1.b",
            "net-stages[1].c2.b",
            "net-stages[2].c1.a",
            "net-stages[2].c1.b",
            "net-stages[2].c2.b",
        ]
    );
    let mid = &g.nets[7];
    assert_eq!(
        mid.pins
            .iter()
            .map(|p| format!("{}.{}", p.refdes, p.pin))
            .collect::<Vec<_>>(),
        ["stages[2].c1.b", "stages[2].c2.a"]
    );
    // The six nets of the tail's two stages are copies.
    assert_eq!((g.work.nets, g.work.copies), (9, 6));
}

/// A group of stages, each a capacitor across a rail of its own, which `Rail` names `GND` by
/// default (`.neg.net ?= "GND"`), so a tail of them names several nets alike; the first stage's
/// rail is the board's, `0V`, and there are as many as hold `sum` of capacitance.
fn rails(sum: &str) -> String {
    format!(
        "{CAP}
/// A capacitor across a rail of its own. Invented.
module Zrailed {{
    .r: Rail
    .c: Zcap
    .r.pos ~> .c ~> .r.neg
}}

board T {{
    .main: Rail {{ .voltage &= 3.3V; .neg.net &= \"0V\" }}
    .stages: 1..8 x Zrailed
    .stages[0].r ~ .main
    sum(s in .stages: s.c.capacitance) >= {sum}
}}
"
    )
}

#[test]
fn a_default_name_on_a_net_a_tail_makes_several_is_an_error() {
    let (checked, done) = resolve_with(&rails("2.5uF"), "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(
        messages(&g.diagnostics),
        vec![(
            "`.stages[1..].r.neg.net` names 2 nets \"GND\"; name it outside the group, or name \
             each member"
                .to_string(),
            netsmith_realize::messages::NET_TAIL_NAME
        )]
    );
}

#[test]
fn a_default_name_on_a_tail_of_one_is_its_net() {
    let (checked, done) = resolve_with(&rails("1.5uF"), "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    let gnd = g.nets.iter().find(|n| n.name == "GND").expect("the tail's ground");
    assert_eq!(
        gnd.pins
            .iter()
            .map(|p| format!("{}.{}", p.refdes, p.pin))
            .collect::<Vec<_>>(),
        ["stages[1].c.b"]
    );
}

/// Two capacitors in series on a rail, with `name` added.
fn series(name: &str) -> String {
    format!(
        "{CAP}
board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .c1: Zcap
    .c2: Zcap
    .s.pos ~> .c1 ~> .c2 ~> .s.neg
    {name}
}}
"
    )
}

#[test]
fn two_nets_of_one_name_are_an_error() {
    // The rail's net is given the name the net between the capacitors is called after.
    let (checked, done) = resolve_with(&series(".s.pos.net &= \"net-c1.b\""), "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(
        messages(&g.diagnostics),
        vec![(
            "two nets are named \"net-c1.b\", the net of `.c1.a` and the net of `.c1.b`; a name \
             is one net: name one of them otherwise"
                .to_string(),
            netsmith_realize::messages::DUPLICATE_NET
        )]
    );
}

#[test]
fn nets_of_their_own_names_are_no_error() {
    let (checked, done) = resolve_with(&series(".s.pos.net &= \"VCC\""), "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    let names: Vec<&str> = g.nets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["GND", "VCC", "net-c1.b"]);
}

#[test]
fn a_line_is_on_the_net_of_the_pin_it_is_put_on() {
    let src = format!(
        "{CAP}
import fx::parts::Zfour

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .u: Zfour
    .u.vdd ~ .s
    .status: .u.gpio
    .c: Zcap
    .status ~> .c ~> .s.neg
}}
"
    );
    let (checked, done) = resolve_with(&src, "T");
    let (g, _) = graphed(&checked, &done);
    assert_eq!(messages(&g.diagnostics), vec![]);
    let on = |pad: &str| {
        g.nets
            .iter()
            .find(|n| n.pins.iter().any(|p| format!("{}.{}", p.refdes, p.pin) == pad))
            .map(|n| n.name.clone())
    };
    let line_net = on("c.a").expect("the capacitor is on a net");
    let pin = done.pins.values().next().expect("the line is put on a pin");
    let pin_name = &checked
        .program
        .member(
            done.elaborated.board.inst(done.elaborated.board.pin(*pin).owner).def,
            done.elaborated.board.pin(*pin).member,
        )
        .name;
    assert_eq!(on(&format!("u.{pin_name}")), Some(line_net));
}
