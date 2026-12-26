//! `netsmith import port skeleton` (#452) over the reference boards of the four ports: one member for
//! each footprint, one join for each net, the original's net names, and a parts file that
//! `PortParts` reads back. The joins are read back from the source and are the original's nets.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use netsmith_tools::port::PortParts;
use netsmith_tools::port_skeleton::skeleton;
use netsmith_netlist::Netlist;
use netsmith_testkit::TempDir;

use crate::common;

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

const BOARDS: &[&str] = &[
    "easyduino_esp32s3/reference/Easyduino_ESP32S3.kicad_pcb",
    "orbit/reference/ORBIT.kicad_pcb",
    "rp2350_minimal/reference/RPI-RP2350A-MINIMAL_R4-S1.kicad_pcb",
    "power_manifold_charger/reference/charger-module.kicad_pcb",
];

#[test]
fn the_skeleton_of_each_ports_original_has_its_parts_and_its_nets() {
    for board in BOARDS {
        let path = examples().join(board);
        let text = fs::read_to_string(&path).unwrap();
        let original = Netlist::from_kicad_pcb(&text).unwrap();
        let src = TempDir::new("port-skeleton-src");
        let s = skeleton(&text, board, "Port", &src).unwrap();

        // A member for each footprint, and a parts file that names each designator once.
        assert_eq!(s.members, original.components.len(), "{board}");
        let parts = PortParts::parse(&s.parts, "parts.toml").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(parts.len(), original.components.len(), "{board}");
        for c in &original.components {
            assert!(parts.path_of(&c.refdes).is_some(), "{board}: {}", c.refdes);
        }
        // With no part files, every member that is not a standard part is a gap.
        assert_eq!(s.standard + s.gaps.len(), s.members, "{board}");
        // The RP2350 board's passives have IPC footprint names (`generic_resc1005x35`), which
        // the skeleton's table does not read: each is a gap.
        assert_eq!(
            s.standard == 0,
            board.starts_with("rp2350"),
            "{board}: {}",
            s.standard
        );

        // A join for each net of two pins or more, and a name on each net the original names.
        let joined: Vec<_> = original.nets.iter().filter(|n| n.pins.len() > 1).collect();
        assert_eq!(s.joins, joined.len(), "{board}");
        let own_names = original
            .nets
            .iter()
            .filter(|n| !n.name.starts_with("Net-(") && !n.name.starts_with("unconnected-("))
            .count();
        assert_eq!(s.named, own_names, "{board}");

        // Every R, C and L the skeleton made a standard part carries the TODO on its line.
        let lines: Vec<&str> = s.source.lines().collect();
        for (line, refdes) in &s.tolerances {
            let text = lines[line - 1];
            assert!(
                text.contains(&format!(".{}: ", refdes.to_lowercase()))
                    && text.ends_with("// TODO tolerance: the original states none"),
                "{board}: line {line}: {text}"
            );
        }
        let todo = lines
            .iter()
            .filter(|l| l.contains("TODO tolerance:"))
            .count();
        assert_eq!(todo, s.tolerances.len(), "{board}");
    }
}

#[test]
fn a_gaps_pins_are_named_as_part_from_symbol_names_them() {
    let skeleton_of = |board: &str| {
        let text = fs::read_to_string(examples().join(board)).unwrap();
        let src = TempDir::new("port-skeleton-names");
        skeleton(&text, board, "Port", &src).unwrap().source
    };
    // The charger's microcontroller, whose board names carry the pad: `VDD/VDDA_6`, `VREF+_5`.
    let charger = skeleton_of(BOARDS[3]);
    for pin in [".u1.vdd_vdda_6", ".u1.vref_5"] {
        assert!(
            charger.contains(pin),
            "no `{pin}` in the charger's skeleton"
        );
    }
    // The Easyduino's USB bridge: `~{RST}_9` has an overbar.
    let easyduino = skeleton_of(BOARDS[0]);
    assert!(
        easyduino.contains(".u3.rst_9_n"),
        "no `.u3.rst_9_n` in the Easyduino's skeleton"
    );
}

/// A board of a resistor and a part with a file of its own, and a part with none.
const SMALL: &str = r#"(kicad_pcb (version 20240108)
  (footprint "Resistor_SMD:R_0603_1608Metric"
    (property "Reference" "R1") (property "Value" "4k7")
    (pad "1" smd rect (net 1 "VCC")) (pad "2" smd rect (net 2 "Net-(R1-Pad2)")))
  (footprint "Package_TO_SOT_SMD:SOT-23"
    (property "Reference" "U1") (property "Value" "ABC1")
    (pad "1" smd rect (net 2 "Net-(R1-Pad2)")) (pad "2" smd rect (net 3 "GND")) (pad "3" smd rect (net 1 "VCC")))
  (footprint "Package_TO_SOT_SMD:SOT-23"
    (property "Reference" "U2") (property "Value" "XYZ-9")
    (pad "1" smd rect (net 3 "GND") (pinfunction "~{EN}"))
    (pad "2" smd rect (net 1 "VCC") (pinfunction "IN+"))
    (pad "3" smd rect (net 1 "VCC") (pinfunction "IN_POS"))
    (pad "4" smd rect (net 1 "VCC") (pinfunction "IN+"))
    (pad "5" smd rect (net 3 "GND") (pinfunction "IN+"))
    (pad "6" smd rect (net 3 "GND")))
)"#;

/// The header lines that say the board states no process.
const NO_PROCESS: &str = "//!\n//! The board states no process, which the original does not say: until it has one\n//! (`.process: TwoLayer`, from `std::mfg::jlcpcb`) it has a schematic and no layout.\n";

/// The pins a path names, as `(member, pin path)`: `.u1.pa14_boot0` is
/// `("u1", "pa14_boot0")`, and `.net` after it is dropped.
fn member_pin(expr: &netsmith_syntax::ast::Expr) -> (String, String) {
    use netsmith_syntax::ast::{ExprKind, PathSegment};
    let ExprKind::Path(path) = &expr.kind else {
        panic!("a join or a net name of something that is not a path: {expr:?}");
    };
    let mut names: Vec<String> = path
        .segments
        .iter()
        .map(|s| match s {
            PathSegment::Member(m) => m.name.clone(),
            PathSegment::Index(_) => panic!("an index in a skeleton's path"),
        })
        .collect();
    if names.last().map(String::as_str) == Some("net") {
        names.pop();
    }
    (names[0].clone(), names[1..].join("."))
}

#[test]
fn the_skeleton_of_each_ports_original_has_its_nets_in_joins_of_two_sides() {
    use netsmith_syntax::ast::{DefinitionKind, ExprKind, ItemKind, StmtKind};
    for board in BOARDS {
        let text = fs::read_to_string(examples().join(board)).unwrap();
        let original = Netlist::from_kicad_pcb(&text).unwrap();
        let src = TempDir::new("port-skeleton-reset");
        let new = skeleton(&text, board, "Port", &src).unwrap();
        // The header says the board states no process, and the source is formatted.
        assert!(new.source.contains(NO_PROCESS), "{board}");
        assert_eq!(netsmith_syntax::format(&new.source).unwrap(), new.source, "{board}");

        // It parses, and its joins, each of two sides, are the original's nets, pad for pad.
        let (file, errors) = netsmith_syntax::parse_file(&new.source);
        assert!(errors.is_empty(), "{board}: {errors:?}");
        let parts = PortParts::parse(&new.parts, "parts.toml").unwrap();
        let pads = |(member, pin): (String, String)| -> Vec<(String, String)> {
            let refdes = parts.reference_of(&member).unwrap().to_string();
            new.pads[&(member, pin)]
                .iter()
                .map(|pad| (refdes.clone(), pad.clone()))
                .collect()
        };
        let def = file
            .items
            .iter()
            .find_map(|i| match &i.kind {
                ItemKind::Definition(d) if d.kind == DefinitionKind::Board => Some(d),
                _ => None,
            })
            .unwrap();
        let mut nets: Vec<BTreeSet<(String, String)>> = Vec::new();
        let mut names = BTreeMap::new();
        for stmt in &def.body.stmts {
            match &stmt.kind {
                StmtKind::Join(join) => {
                    let joined: BTreeSet<_> = pads(member_pin(&join.left))
                        .into_iter()
                        .chain(pads(member_pin(&join.right)))
                        .collect();
                    // Joins are transitive (page 05): merge every net this join touches.
                    let (touching, mut rest): (Vec<_>, Vec<_>) =
                        nets.into_iter().partition(|n| !n.is_disjoint(&joined));
                    let mut merged = joined;
                    for n in touching {
                        merged.extend(n);
                    }
                    rest.push(merged);
                    nets = rest;
                }
                StmtKind::Relation(r) => {
                    let ExprKind::Text(name) = &r.right.kind else {
                        panic!("{board}: a relation that is not a net name");
                    };
                    names.insert(pads(member_pin(&r.left))[0].clone(), name.plain().unwrap());
                }
                _ => {}
            }
        }
        let expected: BTreeSet<BTreeSet<(String, String)>> = original
            .nets
            .iter()
            .filter(|n| n.pins.len() > 1)
            .map(|n| {
                n.pins
                    .iter()
                    .map(|(c, pad)| (original.components[*c].refdes.clone(), pad.clone()))
                    .collect()
            })
            .collect();
        assert_eq!(nets.into_iter().collect::<BTreeSet<_>>(), expected, "{board}");
        assert_eq!(names.len(), new.named, "{board}");
        for (pin, name) in &names {
            let i = original.find(&pin.0).unwrap();
            let net = original.net_of(i, &pin.1).unwrap();
            assert_eq!(&original.nets[net].name, name, "{board}");
        }
    }
}

/// [`SMALL`]'s `ABC1`: a table for its package, and its order
/// codes. Invented.
const ABC1: &str = r#"/// An invented part in a SOT-23, for this test.
part Abc1 {
    .designator &= "U"

    pins "SOT-23" {
        .out  output  "OUT"  "1"
        .gnd  power   "GND"  "2"
        .vin  power   "VIN"  "3"
    }

    order (.mpn, .manufacturer, .package) {
        "ABC1" "Invented" "SOT-23" source "invented for this test"
    }
}
"#;

#[test]
fn a_part_file_in_the_project_names_the_pins_and_a_footprint_without_one_is_a_gap() {
    let src = TempDir::new("port-skeleton-reset-own");
    fs::write(src.join("abc1.nsm"), ABC1).unwrap();
    let s = skeleton(SMALL, "small.kicad_pcb", "Small", &src).unwrap();
    let text = &s.source;
    assert!(text.contains("import src::abc1::Abc1\n"), "{text}");
    assert!(
        text.contains(
            "    // VCC\n    .r1.a ~ .u1.vin\n    .r1.a ~ .u2.in_pos\n    .r1.a ~ .u2.in_pos_2\n    .r1.a.net &= \"VCC\"\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "    // GND\n    .u1.gnd ~ .u2.en_n\n    .u1.gnd ~ .u2.in_pos_3\n    .u1.gnd ~ .u2.'6'\n"
        ),
        "{text}"
    );
    assert_eq!(s.gaps, ["U2"]);
}

/// A board of a supply of the project's own, a resistor and an LED, whose skeleton has no gap.
const WHOLE: &str = r#"(kicad_pcb (version 20240108)
  (footprint "Package_TO_SOT_SMD:SOT-23"
    (property "Reference" "U1") (property "Value" "SUP5")
    (pad "1" smd rect (net 1 "VCC")) (pad "2" smd rect (net 3 "GND")))
  (footprint "Resistor_SMD:R_0603_1608Metric"
    (property "Reference" "R1") (property "Value" "1k")
    (pad "1" smd rect (net 1 "VCC")) (pad "2" smd rect (net 2 "Net-(D1-A)")))
  (footprint "LED_SMD:LED_0603_1608Metric"
    (property "Reference" "D1") (property "Value" "GREEN")
    (pad "1" smd rect (net 3 "GND")) (pad "2" smd rect (net 2 "Net-(D1-A)")))
)"#;

/// `WHOLE`'s supply: an invented 5 V source in a SOT-23.
const SUP5: &str = r#"import std::sources::Rail

/// An invented 5 V supply in a SOT-23, for this test.
part Sup5 {
    .designator &= "U"
    .out: Rail
    .out.voltage &= 5V +/- 5%

    dc source(rail: .out)

    pins "SOT-23" {
        .out.pos  power  "VOUT"  "1"
        .out.neg  power  "GND"   "2"
    }

    order (.mpn, .manufacturer, .package) {
        "SUP5" "Invented" "SOT-23" source "invented for this test"
    }
}
"#;

#[test]
fn a_reset_skeleton_with_no_gap_checks_clean_and_resolves() {
    let project = TempDir::new("port-skeleton-reset-whole");
    let src = project.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("sup5.nsm"), SUP5).unwrap();
    let s = skeleton(WHOLE, "whole.kicad_pcb", "Whole", &src).unwrap();
    assert!(s.gaps.is_empty() && s.standard == 2, "{}", s.source);
    for line in [
        "import src::sup5::Sup5\n",
        "import std::parts::passive::{Color, Led, Resistor}\n",
        ".d1: Led { .color &= Color::Green; .package &= \"0603\" }\n",
        ".r1: Resistor { .resistance &= 1kohm +/- 1%; .package &= \"0603\" }",
        "    .u1.out.pos ~ .r1.a\n    .u1.out.pos.net &= \"VCC\"\n",
    ] {
        assert!(s.source.contains(line), "{line}:\n{}", s.source);
    }
    let main = src.join("main.nsm");
    fs::write(&main, &s.source).unwrap();
    let (done, errors) = common::reset::resolved(&main, "Whole");
    assert_eq!(errors, Vec::<String>::new(), "{}", s.source);
    // Each part is picked: the supply by its order code, the others from std's catalogs.
    assert_eq!(done.picks.len(), 3, "{:?}", done.picks);
}
