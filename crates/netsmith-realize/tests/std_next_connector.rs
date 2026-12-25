//! The new std's connectors and mechanical parts (`std-next/parts/connector.nsm` and
//! `mechanical.nsm`, porting step 8): a test board for each definition, checked, resolved and
//! realized through the reset stages, as `std_next.rs` does for steps 1 to 3. A system of two
//! boards whose headers mate holds `Mating`'s and `MatingConnector`'s rules.

use std::collections::BTreeMap;

use netsmith_realize::{Assembly, Held, Realized, realize};
use netsmith_resolve::Resolved;
use netsmith_resolve::model::judged::Outcome;
use netsmith_semantics::ir::{OrderRows, Value};
use netsmith_semantics::source::{ModulePath, SourceFile};
use netsmith_semantics::{CatalogFile, CatalogOrigin, Checked, Severity, check};

use crate::common::{def, errors, manifest_dir, messages, ports, project, std_options, std_sources};

/// The new std, the ports and `src` as `ports::t`, with `catalogs` as the project's catalogs
/// (each a family and its text).
fn checked(src: &str, catalogs: &[(&str, &str)]) -> Checked {
    let mut set = std_sources();
    set.modules.insert(
        ModulePath::parse("ports::t"),
        SourceFile {
            name: "ports/t.nsm".to_string(),
            text: src.to_string(),
        },
    );
    for (family, text) in catalogs {
        set.catalogs.push(CatalogFile {
            family: family.to_string(),
            name: format!("catalogs/{family}.csv"),
            text: text.to_string(),
            origin: CatalogOrigin::Project,
        });
    }
    let checked = check(&set, &std_options());
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    checked
}

struct Built {
    /// The resolve's errors, then the realize's, then the checks that fail with an error.
    errors: Vec<String>,
    realized: Vec<Realized>,
}

/// The unit `name` of `src` (a board or a system), with `catalogs`, resolved and realized.
fn build_with(src: &str, name: &str, catalogs: &[(&str, &str)]) -> Built {
    let checked = checked(src, catalogs);
    let done: Resolved =
        netsmith_resolve::resolve(&project(&checked), def(&checked, "ports::t", name));
    let mut errors: Vec<String> = errors(&done).into_iter().map(|(m, _)| m).collect();
    let mut realized = Vec::new();
    if errors.is_empty() {
        match realize(&checked, &done, &Held::new(), None) {
            Ok(r) => realized = r,
            Err(e) => errors.extend(messages(&e).into_iter().map(|(m, _)| m)),
        }
    }
    errors.extend(
        done.judged
            .findings
            .iter()
            .filter(|f| matches!(f.outcome, Outcome::Fails) && f.severity == Severity::Error)
            .map(|f| f.message.clone()),
    );
    Built { errors, realized }
}

/// Asserts the unit builds with no error, and gives what it built.
fn builds_with(src: &str, name: &str, catalogs: &[(&str, &str)]) -> Built {
    let built = build_with(src, name, catalogs);
    assert!(built.errors.is_empty(), "{:#?}", built.errors);
    built
}

fn builds(src: &str, name: &str) -> Built {
    builds_with(src, name, &[])
}

/// Asserts the unit fails, one of its errors saying `words`.
fn refused(src: &str, name: &str, words: &str) {
    let built = build_with(src, name, &[]);
    assert!(
        built.errors.iter().any(|m| m.contains(words)),
        "no error says {words:?}: {:#?}",
        built.errors
    );
}

/// The part at `path` of the first board realized: its designator, kind, provides, package and
/// part number.
fn part(built: &Built, path: &str) -> (String, String, Vec<String>, Option<String>, String) {
    let r = &built.realized[0];
    let at = r
        .design
        .parts
        .iter()
        .position(|p| p.path == path)
        .unwrap_or_else(|| panic!("no part {path}"));
    let p = &r.design.parts[at];
    (
        p.refdes.clone(),
        p.kind.clone(),
        p.provides.clone(),
        p.package.clone(),
        r.sourcing[at].mpn.clone().unwrap_or_default(),
    )
}

// The headers and sockets

/// The rows of a CSV file by their header, each cell unquoted (`""` is a quote in a quoted
/// cell).
fn table(path: &std::path::Path) -> Vec<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(path).expect("the file reads");
    let mut rows = Vec::new();
    let (mut row, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => row.push(std::mem::take(&mut cell)),
            ('\n', false) => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (c, _) => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    let header = rows.remove(0);
    rows.into_iter()
        .map(|r| header.iter().cloned().zip(r).collect())
        .collect()
}

/// Each header and socket with its count of pins.
const HEADERS: &[(&str, usize)] = &[
    ("Header1x2", 2),
    ("Header1x4", 4),
    ("Header1x8", 8),
    ("Header1x10", 10),
    ("Socket1x2", 2),
    ("Socket1x4", 4),
    ("Socket1x8", 8),
    ("Socket1x10", 10),
    ("Header2x3", 6),
    ("Header2x5", 10),
    ("Header2x10", 20),
];

/// Each header and socket has one order code, today's row of `data/jlcpcb/catalog/header.csv`:
/// every row of it is a part's, with its source word for word, its LCSC code and class those of
/// `data/offers/lcsc.csv`, and its manufacturer the brand the row's notes name.
#[test]
fn every_header_and_socket_keeps_todays_row_and_source_word_for_word() {
    let root = manifest_dir().join("../..");
    let today = table(&root.join("data/jlcpcb/catalog/header.csv"));
    let offers: BTreeMap<String, (String, String)> = table(&root.join("data/offers/lcsc.csv"))
        .into_iter()
        .map(|r| (r["mpn"].clone(), (r["sku"].clone(), r["class"].to_lowercase())))
        .collect();
    let checked = ports();
    let mut seen = Vec::new();
    for (name, _) in HEADERS {
        let d = checked
            .program
            .def(def(checked, "std::parts::connector", name));
        let order = d.order.as_ref().expect("an order table");
        let OrderRows::Inline(rows) = &order.rows else {
            panic!("{name}: its order codes are inline");
        };
        assert_eq!(rows.len(), 1, "{name}");
        let row = &rows[0];
        let text = |i: usize| match &row.cells[i] {
            Some(Value::Text(t)) => t.clone(),
            other => panic!("{name} cell {i}: {other:?}"),
        };
        let mpn = text(0);
        let old = today
            .iter()
            .find(|r| r["mpn"] == mpn)
            .unwrap_or_else(|| panic!("{name}: {mpn} is not in header.csv"));
        assert_eq!(row.source, old["source"], "{name}");
        let brand = old["notes"].split('.').next().expect("a brand");
        assert_eq!(text(1), brand, "{name}");
        let (sku, class) = &offers[&mpn];
        let lcsc: Vec<(&str, &str, Option<&str>)> = row
            .suppliers
            .iter()
            .map(|s| (s.supplier.as_str(), s.code.as_str(), s.class.as_deref()))
            .collect();
        assert_eq!(lcsc, [("lcsc", sku.as_str(), Some(class.as_str()))], "{name}");
        seen.push(mpn);
    }
    seen.sort();
    let mut all: Vec<String> = today.iter().map(|r| r["mpn"].clone()).collect();
    all.sort();
    assert_eq!(seen, all);
}

/// A header on one board: picked by its row, a hand-soldered connector `J1` in KiCad's
/// arrangement, a `MatingConnector`; its pins draw nothing unless the board states what its
/// wires carry, and that is held to the contact's 3 A.
#[test]
fn a_header_is_its_row_and_holds_its_wires_to_its_rating() {
    let board = |wires: &str| {
        format!(
            r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::connector::Header1x2

board T {{
    .supply: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= "VCC" }}
    .j: Header1x2
    .r: Resistor {{ .resistance &= 1kohm +/- 1% }}
    .supply.pos ~ .j.p1
    .supply.neg ~ .j.p2
    .supply.pos ~> .r ~> .supply.neg
    {wires}
}}
"#
        )
    };
    let built = builds(&board(""), "T");
    assert_eq!(
        part(&built, "j"),
        (
            "J1".into(),
            "Header1x2".into(),
            vec!["MatingConnector".into(), "Connector".into()],
            Some("PinHeader_1x02_P2.54mm".into()),
            "PH2.54-1X2P-H25".into()
        )
    );
    let r = &built.realized[0];
    let at = r.design.parts.iter().position(|p| p.path == "j").expect("j");
    assert_eq!(r.design.parts[at].value, "Conn_01x02");
    assert_eq!(r.sourcing[at].assembly, Assembly::Hand);
    builds(&board(".j.p1.current &= 2A..2.5A"), "T");
    refused(
        &board(".j.p1.current &= 2A..4A"),
        "T",
        "its datasheet rates a contact for",
    );
}

/// Every header and socket builds on a board of its own, in KiCad's arrangement, with a pin for
/// each contact.
#[test]
fn every_header_and_socket_builds() {
    for &(name, n) in HEADERS {
        let src = format!("import std::parts::connector::{name}\n\nboard T {{\n    .j: {name}\n}}\n");
        let built = builds(&src, "T");
        let (refdes, kind, _, package, _) = part(&built, "j");
        assert_eq!((refdes.as_str(), kind.as_str()), ("J1", name));
        let rows = &name[name.len() - name.trim_start_matches(char::is_alphabetic).len()..];
        let (rows, _) = rows.split_once('x').expect("an arrangement");
        let rows: usize = rows.parse().expect("rows");
        let family = if name.starts_with("Socket") {
            "PinSocket"
        } else {
            "PinHeader"
        };
        assert_eq!(
            package,
            Some(format!("{family}_{rows}x{:02}_P2.54mm", n / rows)),
            "{name}"
        );
        assert_eq!(built.realized[0].design.parts[0].pins.len(), n, "{name}");
        // The 2x3 is a programming header's footprint: nobody fits it, as today.
        let fitter = if name == "Header2x3" {
            Assembly::None
        } else {
            Assembly::Hand
        };
        assert_eq!(built.realized[0].sourcing[0].assembly, fitter, "{name}");
    }
}

// Mates

/// A carrier with `socket` and a card with `header`, mated by the system `S`.
fn stack(socket: &str, header: &str) -> String {
    format!(
        r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::connector::{{Header1x2, Header1x4, Socket1x2, Socket1x4}}

board Carrier {{
    .supply: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= "VCC" }}
    .slot: {socket}
    .supply.pos ~ .slot.p1
    .supply.neg ~ .slot.p2
}}

board Card {{
    .power: Rail {{ .voltage &= 5V +/- 5% }}
    .j1: {header}
    .r: Resistor {{ .resistance &= 1kohm +/- 1% }}
    .power.pos ~ .j1.p1
    .power.neg ~ .j1.p2
    .power.pos ~> .r ~> .power.neg
}}

system S {{
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}}
"#
    )
}

/// A header mates with its socket, contact for contact; two headers, or two sockets, do not.
#[test]
fn a_header_mates_with_a_socket_and_never_with_a_header() {
    let built = builds(&stack("Socket1x2", "Header1x2"), "S");
    assert_eq!(built.realized.len(), 2);
    refused(
        &stack("Header1x2", "Header1x2"),
        "S",
        "a header mates with a socket, a module with its host",
    );
    refused(
        &stack("Socket1x2", "Socket1x2"),
        "S",
        "S.card.j1 (Gender::Socket) cannot mate with a Gender::Socket",
    );
}

/// A mate joins two connectors of one count of contacts: a 1x2 header in a 1x4 socket is
/// refused (a partial mate is a gap, `std-next/GAPS.md`).
#[test]
fn a_mate_of_two_counts_is_refused() {
    let built = build_with(&stack("Socket1x4", "Header1x2"), "S", &[]);
    assert!(!built.errors.is_empty());
}

/// A connector is in one mate, a stack-through one in one on each face.
#[test]
fn a_connector_is_in_one_mate() {
    let src = format!(
        "{}\n{}",
        stack("Socket1x2", "Header1x2"),
        r#"
system Two {
    .carrier: Carrier
    .card: Card
    .spare: Card
    .carrier.slot.mating ~ .card.j1.mating
    .carrier.slot.mating ~ .spare.j1.mating
}
"#
    );
    refused(&src, "Two", "Two.carrier.slot mates with 2 connectors");
    // A project's stack-through connector is in a mate on each face.
    let through = format!(
        "{}\n{}",
        stack("Socket1x2", "Header1x2"),
        r#"
import std::parts::connector::{Gender, MateKind, MatingConnector}

/// A two-contact stack-through socket. Invented.
part Through2 provides MatingConnector {
    pins {
        .p1  passive  "1"  "1"
        .p2  passive  "2"  "2"
    }
    .mating.kind &= MateKind::PinHeader
    .mating.gender &= Gender::StackThrough
    .mating.pitch &= 2.54mm
    .mating.rows &= 1
    .mating.positions &= 2
    .mating.contacts[0] ~ .p1
    .mating.contacts[1] ~ .p2
    .p1.current ?= 0A
    .p2.current ?= 0A
    order (.mpn, .manufacturer) {
        "THRU-2" "Acme"  source "invented for netsmith's tests"
    }
}

board Middle {
    .power: Rail { .voltage &= 5V +/- 5% }
    .j: Through2
    .power.pos ~ .j.p1
    .power.neg ~ .j.p2
}

system Three {
    .carrier: Carrier
    .middle: Middle
    .card: Card
    .carrier.slot.mating ~ .middle.j.mating
    .middle.j.mating ~ .card.j1.mating
}
"#
    );
    let built = builds(&through, "Three");
    assert_eq!(built.realized.len(), 3);
}

/// A project's soldered connector (a castellated module) provides `MatingConnector`: it is a
/// module or a host, and soldered face to face its seat is 0 mm.
#[test]
fn a_soldered_mating_is_a_module_or_a_host_with_no_seat() {
    let src = |gender: &str, seat: &str| {
        format!(
            r#"
import std::parts::connector::{{Gender, MateKind, MatingConnector}}

/// A castellated module's edge, two contacts. Invented.
part Castellated2 provides MatingConnector {{
    pins {{
        .p1  passive  "1"  "1"
        .p2  passive  "2"  "2"
    }}
    .mating.kind &= MateKind::Castellated
    .mating.gender &= Gender::{gender}
    .mating.pitch &= 1.27mm
    .mating.rows &= 1
    .mating.positions &= 2
    .mating.contacts[0] ~ .p1
    .mating.contacts[1] ~ .p2
    {seat}
    order (.mpn, .manufacturer) {{
        "CAST-2" "Acme"  source "invented for netsmith's tests"
    }}
}}

board T {{
    .m: Castellated2
}}
"#
        )
    };
    builds(&src("Module", ""), "T");
    builds(&src("Host", ".mating.seat &= 0mm"), "T");
    refused(&src("Header", ""), "T", "so it is a module or a host, not a Gender::Header");
    refused(&src("Module", ".mating.seat &= 1mm"), "T", "so its seat is 0 mm");
}

// The connectors a project brings the row of

/// A catalog's text with `columns` and one invented row of `cells`.
fn row(columns: &str, cells: &str) -> String {
    format!("{columns},source,lcsc,lcsc_class\n{cells},invented for netsmith's tests,,\n")
}

/// The coaxial jack, the USB Type-C receptacles and the OBD-II plug have std's pin table and no
/// row: with none, a board that uses one has nothing to pick; with a project's row, it builds.
#[test]
fn the_coax_usb_and_obd_parts_take_a_projects_row() {
    let coax = r#"
import std::parts::connector::Coax

board T {
    .rf: Coax { .max_frequency >= 1.6GHz }
}
"#;
    refused(coax, "T", "coax");
    let rows = row(
        "mpn,manufacturer,package,impedance,max_frequency,temp_min,temp_max",
        "SMA-1,Acme,SMA_Amphenol_132134,50ohm,6GHz,-40degC,85degC",
    );
    let built = builds_with(coax, "T", &[("coax", &rows)]);
    let (refdes, _, _, _, mpn) = part(&built, "rf");
    assert_eq!((refdes.as_str(), mpn.as_str()), ("J1", "SMA-1"));

    let power = r#"
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::connector::UsbCPower

board T {
    .usb: UsbCPower { .vbus.voltage &= 5V +/- 5% }
    .power: Rail
    .usb.vbus ~ .power
    .rd1: Resistor { .resistance &= 5.1kohm +/- 1% }
    .rd2: Resistor { .resistance &= 5.1kohm +/- 1% }
    .usb.cc1 ~> .rd1 ~> .usb.vbus.neg
    .usb.cc2 ~> .rd2 ~> .usb.vbus.neg
    .usb.shell ~ .usb.vbus.neg
}
"#;
    let rows = row(
        "mpn,manufacturer,package,temp_min,temp_max",
        "USBC-6,Acme,GCT_USB4125_6P,-40degC,85degC",
    );
    builds_with(power, "T", &[("usb_c_power", &rows)]);

    let usb2 = r#"
import std::bus::Usb2
import std::parts::connector::UsbC2

board T {
    .usb: UsbC2 { .usb.vbus.voltage &= 5V +/- 5% }
    .bus: Usb2
    .usb.usb ~ .bus
}
"#;
    let rows = row(
        "mpn,manufacturer,package,temp_min,temp_max",
        "USBC-16,Acme,GCT_USB4105_16P,-40degC,85degC",
    );
    let built = builds_with(usb2, "T", &[("usb_c2", &rows)]);
    assert_eq!(part(&built, "usb").3.as_deref(), Some("GCT_USB4105_16P"));

    let sink = r#"
import std::sources::Rail
import std::parts::connector::UsbCSink

board T {
    .usb: UsbCSink { .vbus.voltage &= 5V +/- 5% }
    .power: Rail
    .usb.vbus ~ .power
    unused .usb.dp
    unused .usb.dm
}
"#;
    refused(sink, "T", "usb_c_receptacle_16p");
    let rows = row(
        "mpn,manufacturer,package,temp_min,temp_max",
        "USBC-16,Acme,HRO_TYPE-C-31-M-12,-40degC,85degC",
    );
    let hro = sink.replace(
        "UsbCSink { .vbus",
        "UsbCSink { .receptacle.package &= \"HRO_TYPE-C-31-M-12\"; .vbus",
    );
    let built = builds_with(&hro, "T", &[("usb_c_receptacle_16p", &rows)]);
    let (refdes, kind, provides, package, mpn) = part(&built, "usb.receptacle");
    assert_eq!(
        (refdes.as_str(), kind.as_str(), package.as_deref(), mpn.as_str()),
        ("J1", "UsbCReceptacle16P", Some("HRO_TYPE-C-31-M-12"), "USBC-16")
    );
    assert_eq!(provides, ["UsbCSinkReceptacle", "Connector"]);
    assert_eq!(part(&built, "usb.cc1_rd").0, "R1");

    let obd = r#"
import std::parts::connector::Obd2M

board T {
    .plug: Obd2M { .vbatt.voltage &= 9V..16V }
    unused .plug
}
"#;
    let rows = row(
        "mpn,manufacturer,package,temp_min,temp_max",
        "OBD-16,Acme,J1962_M,-40degC,85degC",
    );
    let built = builds_with(obd, "T", &[("obd2_m", &rows)]);
    assert_eq!(built.realized[0].design.parts[0].pins.len(), 16);
}

// What the board makes

/// The programming pads, the holes, the fiducial, the test point, the label and the logo are
/// made by the board: no order code, nobody fits them, and each is its kind's designator and
/// stock package.
#[test]
fn what_the_board_makes_has_no_order_code() {
    let src = r#"
import std::sources::Rail
import std::parts::connector::ProgrammingPads6
import std::parts::mechanical::{Fiducial, Label, Logo, MountingHole, PlatedHole, TestPoint}

board T {
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .pads: ProgrammingPads6
    .pads.p1 ~ .supply.pos
    .pads.p2 ~ .supply.neg
    .hole: MountingHole { .head_diameter &= 5.5mm }
    .drilled: MountingHole { .package &= "2.375mm drill" }
    .bonded: PlatedHole
    .bonded.p1 ~ .supply.neg
    .fid: Fiducial
    .tp: TestPoint
    .tp.p1 ~ .supply.pos
    .rev: Label { .text &= "REV A" }
    .logo: Logo { .file &= "logo.svg"; .size &= 5mm.. }
}
"#;
    let built = builds(src, "T");
    let want = [
        ("pads", "J1", "TC2030-NL"),
        ("bonded", "H1", "M3"),
        ("drilled", "H2", "2.375mm drill"),
        ("hole", "H3", "M3"),
        ("fid", "FID1", "1mm"),
        ("tp", "TP1", "D1.5mm"),
    ];
    for (path, refdes, package) in want {
        let (r, _, _, p, mpn) = part(&built, path);
        assert_eq!(
            (r.as_str(), p.as_deref(), mpn.as_str()),
            (refdes, Some(package), ""),
            "{path}"
        );
    }
    assert_eq!(part(&built, "rev").0, "LBL1");
    assert_eq!(part(&built, "logo").0, "LOGO1");
    let r = &built.realized[0];
    assert!(
        r.sourcing.iter().all(|s| s.assembly == Assembly::None),
        "{:#?}",
        r.sourcing
    );
}

/// A test point on no net tests nothing, so its pin must be joined.
#[test]
fn a_test_point_on_no_net_is_refused() {
    let src = r#"
import std::parts::mechanical::TestPoint

board T {
    .tp: TestPoint
}
"#;
    refused(src, "T", "`.tp.p1`");
}

/// A regulator board that states what its output gives, `.output.current &= 0mA..50mA`, and
/// an LED board it powers through a mate, as `netsmith-cli`'s `system_layout.rs` has them.
const KIT: &str = r#"
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::{Header1x2, Socket1x2}
import std::parts::regulator::LinearRegulator
import std::parts::passive::{Led, Resistor}
import std::sources::Rail

board PowerBoard {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN" }
    .output: Rail { .pos.net &= "3V3"; .voltage &= 3.3V +/- 5%; .current &= 0mA..50mA }
    .regulator: LinearRegulator
    .input ~ .regulator.vin
    .regulator.vout ~ .output
    .power_in: Header1x2
    .power_out: Header1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2
    .output.pos ~ .power_out.p1
    .output.neg ~ .power_out.p2
}

board LampBoard {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .input: Rail { .pos.net &= "3V3" }
    .led: Led { .current &= 5mA..20mA }
    .r1: Resistor
    .power_in: Socket1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2
    .input.pos ~> .r1 ~> .led ~> .input.neg
}

system Kit {
    .power: PowerBoard
    .lamp: LampBoard
    .power.power_out.mating ~ .lamp.power_in.mating
}
"#;

/// A board of a system whose own rail states its current builds as it does alone. What the
/// board's regulator gives and what its header carries to the other board cancel on the
/// rail's net at every point (12 4.2.5), so the rail's current is 0, inside `0mA..50mA`; the
/// sum of their two ranges straddled zero, refused every row, and the search stopped with the
/// regulator's row unpicked.
#[test]
fn a_member_whose_rail_states_its_current_builds_in_its_system() {
    for name in ["PowerBoard", "Kit"] {
        let built = builds(KIT, name);
        let parts: Vec<_> = built.realized.iter().flat_map(|r| &r.design.parts).collect();
        let unpicked: Vec<_> = parts.iter().filter(|p| p.package.is_none()).collect();
        assert!(unpicked.is_empty(), "{name}: {unpicked:#?}");
        assert!(
            parts.iter().any(|p| p.value == "XC6206P332MR-G"),
            "{name}: {parts:#?}"
        );
    }
}
