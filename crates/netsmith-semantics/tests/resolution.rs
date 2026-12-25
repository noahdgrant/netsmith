//! Member tables and resolved places (page 02; 06 4.4.1 and 4.5.4; 07 4.1.1; 12 2) (WP3),
//! printed with `print.rs`.

use netsmith_semantics::ir::{Count, Def, DcElement, Origin, PinKind, Program, Step, Ty};
use netsmith_semantics::{Checked, print};

use crate::common::{check_proof, fragment};

fn def<'a>(p: &'a Program, name: &str) -> &'a Def {
    p.defs.iter().find(|d| d.name == name).expect(name)
}

fn clean(src: &str) -> Checked {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    checked
}

/// The place a member's group count names.
fn count_place(p: &Program, d: &str, member: &str) -> String {
    let d = def(p, d);
    match &d.member(d.member_named(member).expect(member)).ty {
        Ty::Group {
            count: Count::Member(place),
            ..
        } => print::place(p, place),
        t => panic!("{member} is {t:?}"),
    }
}

/// The place a pin member's `from` names.
fn from_place(p: &Program, d: &str, member: &str) -> String {
    let d = def(p, d);
    let pin = d.member(d.member_named(member).expect(member)).pin.as_ref();
    print::place(p, pin.and_then(|f| f.from.as_ref()).expect("a from"))
}

const RAIL: &str = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
    .width: Number
}
";

#[test]
fn a_dotted_path_reaches_any_depth() {
    let src = format!(
        "{RAIL}part Ldo {{\n    .vin: Rail\n    .en: Pin input abs_max 6V from .vin.neg\n    .lines: .vin.width x Pin\n}}\n"
    );
    let checked = clean(&src);
    let p = &checked.program;
    assert_eq!(from_place(p, "Ldo", "en"), ".vin.neg");
    assert_eq!(count_place(p, "Ldo", "lines"), ".vin.width");
    let ldo = def(p, "Ldo");
    let en = ldo.member(ldo.member_named("en").expect("en"));
    let facts = en.pin.as_ref().expect("facts");
    assert_eq!(facts.kind, Some(PinKind::Input));
    assert_eq!(facts.abs_max.map(|r| r.hi), Some(Some(6.0)));
}

#[test]
fn a_pin_has_its_built_in_members() {
    // `from` names a pin (07 2), and a relation reads a pin's built-in member.
    let src = "module M {\n    .a: Pin\n    .n: 2 x Pin\n    .p: Pin from .n[1]\n    .c: Current\n    .c == .n[1].current\n}\n";
    let checked = clean(src);
    let p = &checked.program;
    assert_eq!(from_place(p, "M", "p"), ".n[1]");
}

#[test]
fn a_parameter_reaches_its_bounds_members() {
    let src = "
generic BuckIc {
    .vin: Rail
}
module Buck<Ic: BuckIc> {
    .ic: Ic
    .lines: .ic.vin.width x Pin
}
";
    let checked = clean(&format!("{RAIL}{src}"));
    let p = &checked.program;
    assert_eq!(count_place(p, "Buck", "lines"), ".ic.vin.width");
    let buck = def(p, "Buck");
    let Ty::Group {
        count: Count::Member(place),
        ..
    } = &buck.member(buck.member_named("lines").expect("lines")).ty
    else {
        panic!("a group");
    };
    let bound = p.defs.iter().position(|d| d.name == "BuckIc").expect("BuckIc");
    assert!(matches!(place.steps[1], Step::Member(d, _) if d.index() == bound));
}

#[test]
fn a_type_argument_reaches_its_own_members() {
    // 06 4.5.4: a board that names `Lt8641` may reach any member of `.reg.ic`.
    let src = "
generic BuckIc {
    .vin: Rail
}
part Lt8641 provides BuckIc {
    .extra: Rail
}
module Buck<Ic: BuckIc> {
    .ic: Ic
}
module Board {
    .reg: Buck<Lt8641>
    .lines: .reg.ic.extra.width x Pin
}
";
    let checked = clean(&format!("{RAIL}{src}"));
    let p = &checked.program;
    assert_eq!(count_place(p, "Board", "lines"), ".reg.ic.extra.width");
    assert_eq!(
        print::ty(p, &def(p, "Board").members[0].ty),
        "Buck<Lt8641>"
    );
}

#[test]
fn a_provider_inherits_the_generics_members() {
    let src = "
generic Coax {
    .signal: Pin passive
    .max_frequency: Frequency
}
part Sma provides Coax {
    pins {
        .signal passive \"SIG\" \"1\"
        .shield passive \"GND\" \"2\"
    }
    .max_frequency &= 6GHz
}
";
    let checked = clean(src);
    let p = &checked.program;
    let sma = def(p, "Sma");
    let coax = p.defs.iter().position(|d| d.name == "Coax").expect("Coax");
    let signal = sma.member_named("signal").expect("signal");
    assert!(matches!(
        sma.member(signal).origin,
        Origin::Inherited { from, .. } if from.index() == coax
    ));
    // The row for `.signal` declares no second pin; the row for `.shield` declares one.
    assert_eq!(sma.members.iter().filter(|m| m.name == "signal").count(), 1);
    let shield = sma.member(sma.member_named("shield").expect("shield"));
    assert!(matches!(shield.origin, Origin::PinRow(_)));
    assert_eq!(shield.pin.as_ref().and_then(|f| f.kind), Some(PinKind::Passive));
    assert_eq!(sma.inherited.len(), 2 + 11);
}

#[test]
fn branches_are_numbered_outer_first() {
    let src = "
module M {
    .on: Bool
    .other: Bool
    if .on {
        .a: Voltage
        if .other {
            .b: Voltage
        }
    } else if .other {
        .c: Voltage
    } else {
        .d: Voltage
    }
}
";
    let checked = clean(src);
    let m = def(&checked.program, "M");
    assert_eq!(m.branches.len(), 3);
    assert_eq!(m.branches[0].parent, None);
    let arm = |name: &str| m.member(m.member_named(name).expect(name)).arms.clone();
    assert_eq!(arm("a")[0].branch.index(), 0);
    assert_eq!((arm("b")[0].branch.index(), arm("b")[0].arm), (1, 0));
    assert_eq!(m.branches[1].parent.map(|a| (a.branch.index(), a.arm)), Some((0, 0)));
    // `else if` is a branch inside arm 1 of the one before it.
    assert_eq!(m.branches[2].parent.map(|a| (a.branch.index(), a.arm)), Some((0, 1)));
    assert_eq!((arm("c")[0].branch.index(), arm("c")[0].arm), (2, 0));
    assert_eq!((arm("d")[0].branch.index(), arm("d")[0].arm), (2, 1));
    assert!(arm("on").is_empty());
}

#[test]
fn a_support_sections_parts_are_members() {
    let src = "
part Cap {
    .a: Pin passive
    .b: Pin passive
}
part Ic {
    .vin: Pin power
    support {
        .bypass: Cap
    }
}
";
    let checked = clean(src);
    let ic = def(&checked.program, "Ic");
    assert!(ic.member(ic.member_named("bypass").expect("bypass")).support);
    assert!(!ic.member(ic.member_named("vin").expect("vin")).support);
}

#[test]
fn the_raw_dc_terminals() {
    let src = "
generic Diode {
    .anode: Pin passive
    .cathode: Pin passive
    .vf: Voltage
    dc diode(cathode: .cathode, anode: .anode, forward_voltage: .vf)
}
part Bat54 provides Diode {}
part Cell {
    .rail: Rail
    dc source(rail: .rail)
}
part Low {
    .g: Pin input
    .d: Pin passive
    .s: Pin passive
    .th: Voltage
    .r: Resistance
    dc nmos(gate: .g, drain: .d, source: .s, threshold: .th, on_resistance: .r)
}
part High {
    .g: Pin input
    .d: Pin passive
    .s: Pin passive
    .th: Voltage
    .r: Resistance
    dc pmos(gate: .g, drain: .d, source: .s, threshold: .th, on_resistance: .r)
}
";
    let checked = clean(&format!("{RAIL}{src}"));
    let p = &checked.program;
    let terminals = |name: &str| {
        let t = def(p, name).dc_terminals.as_ref().expect("terminals");
        let places: Vec<String> = t.terminals.iter().map(|pl| print::place(p, pl)).collect();
        (p.def(t.from).name.clone(), t.element, places)
    };
    // By the element's order of operands, not the order written.
    assert_eq!(
        terminals("Diode"),
        (
            "Diode".to_string(),
            DcElement::Diode,
            vec![".anode".to_string(), ".cathode".to_string()]
        )
    );
    assert_eq!(terminals("Bat54").0, "Diode");
    assert_eq!(terminals("Cell").2, [".rail"]);
    // A MOS switch's gate is in no chain: it is entered where its current comes in.
    assert_eq!(terminals("Low").2, [".d", ".s"]);
    assert_eq!(terminals("High").2, [".s", ".d"]);
    assert!(def(p, "Rail").dc_terminals.is_none());
}

#[test]
fn the_proofs_tables() {
    let checked = check_proof();
    let p = &checked.program;
    // `CatalogCapacitor` has `Part`'s members, and its pins from the generic it provides.
    let cap = print::def(p, p.defs.iter().position(|d| d.name == "CatalogCapacitor").map(netsmith_semantics::ids::DefId::new).expect("CatalogCapacitor"));
    assert!(cap.contains("(member .temp_min (q K^1 point) optional (from Part.temp_min))"), "{cap}");
    assert!(cap.contains("(member .a Pin (pin passive) (from Capacitor.a))"), "{cap}");
    // `Buck`'s `.vin` is inherited from `BuckConverter`.
    let buck = def(p, "Buck");
    let vin = buck.member(buck.member_named("vin").expect("vin"));
    assert!(matches!(vin.origin, Origin::Inherited { from, .. } if p.def(from).name == "BuckConverter"));
    // `I2c.sda`'s default kind is `Passive`.
    let i2c = def(p, "I2c");
    let sda = i2c.member(i2c.member_named("sda").expect("sda"));
    assert_eq!(sda.pin.as_ref().and_then(|f| f.kind), Some(PinKind::Passive));
    // The DC terminals of a part and of a generic.
    let names = |d: &str| -> Vec<String> {
        def(p, d)
            .dc_terminals
            .as_ref()
            .expect(d)
            .terminals
            .iter()
            .map(|pl| print::place(p, pl))
            .collect()
    };
    assert_eq!(names("Resistor"), [".a", ".b"]);
    assert_eq!(names("BuckIc"), [".vin", ".sw"]);
}
