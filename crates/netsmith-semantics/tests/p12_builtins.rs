//! The built-in members, enums and definitions (page 12; 06 4.6.2; open questions 13 and 23)
//! (WP3).

use netsmith_semantics::ir::{Origin, Program, Ty};
use netsmith_semantics::{
    Checked, ItemPath, LangItems, Options, SourceSet, check_fragment, default_of, print,
};

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &["12-builtin-declared"];

fn all(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn def<'a>(p: &'a Program, name: &str) -> &'a netsmith_semantics::ir::Def {
    p.defs.iter().find(|d| d.name == name).expect(name)
}

fn member_names(p: &Program, name: &str) -> Vec<String> {
    def(p, name).members.iter().map(|m| m.name.clone()).collect()
}

#[test]
fn a_built_in_member_declared() {
    let checked = fragment("part Sensor {\n    .designator: Text\n    .gain: Number\n}\n");
    assert_eq!(
        all(&checked),
        [(
            "every part has `.designator`; narrow it or give it a default, do not declare it"
                .to_string(),
            "12-builtin-declared"
        )]
    );
    // The built-in member stays, and is the only `.designator`.
    let d = def(&checked.program, "Sensor");
    let designators: Vec<_> = d.members.iter().filter(|m| m.name == "designator").collect();
    assert_eq!(designators.len(), 1);
    assert_eq!(designators[0].origin, Origin::BuiltIn);
}

#[test]
fn every_part_has_the_built_in_members() {
    let checked = fragment("part Sensor {\n    .gain: Number\n}\n");
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    assert_eq!(
        member_names(&checked.program, "Sensor"),
        [
            "gain",
            "designator",
            "mpn",
            "manufacturer",
            "package",
            "assembly",
            "fitted",
            "kind",
            "label",
            "height",
            "standoff",
            "pin_protrusion"
        ]
    );
    let p = &checked.program;
    let d = def(p, "Sensor");
    let kind = d.member(d.member_named("kind").expect("kind"));
    assert_eq!(kind.ty, Ty::Enum(p.builtins.part_kind.expect("PartKind")));
    let assembly = d.member(d.member_named("assembly").expect("assembly"));
    assert_eq!(print::ty(p, &assembly.ty), "AssemblyMode");
}

#[test]
fn a_generic_has_the_part_built_ins_and_a_module_none() {
    let checked = fragment(
        "generic Capacitor {\n    .a: Pin passive\n}\nmodule M {\n    .x: Number\n}\ninterface I {\n    .y: Number\n}\n",
    );
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    assert!(member_names(&checked.program, "Capacitor").contains(&"kind".to_string()));
    assert_eq!(member_names(&checked.program, "M"), ["x"]);
    assert_eq!(member_names(&checked.program, "I"), ["y"]);
}

#[test]
fn a_module_providing_a_generic_does_not_take_its_built_ins() {
    let checked = fragment(
        "generic Stage {\n    .gain: Number\n}\nmodule Amp provides Stage {\n    .x: Number\n}\n",
    );
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    assert_eq!(member_names(&checked.program, "Amp"), ["x", "gain"]);
}

#[test]
fn the_built_in_enums_and_definitions() {
    let checked = fragment("");
    let p = &checked.program;
    let names = |e: Option<netsmith_semantics::ids::EnumId>| -> Vec<String> {
        p.enum_(e.expect("installed"))
            .variants
            .iter()
            .map(|v| v.name.clone())
            .collect()
    };
    assert_eq!(names(p.builtins.assembly_mode), ["Fab", "Consigned", "Hand", "None"]);
    assert_eq!(names(p.builtins.pin_kind).len(), 8);
    assert_eq!(names(p.builtins.part_kind).len(), 18);
    assert!(names(p.builtins.part_kind).contains(&"BuckIc".to_string()));
    // `Process` is written in the language, in the built-in module (P9; `p12_process.rs`).
    let process = p.def(p.builtins.process.expect("Process"));
    assert_eq!(process.name, "Process");
    assert_eq!(process.module, p.builtins.module);
    assert!(process.module.is_some());
    let pin = p.def(p.builtins.pin.expect("Pin"));
    assert_eq!(
        print::def(p, p.builtins.pin.expect("Pin")),
        "(interface Pin (member .net Text (from built-in)) (member .current (q A^1) (from built-in)) (member .pin Pin (from built-in)) (member .kind PinKind (from built-in)))"
    );
    assert!(pin.module.is_none());
}

#[test]
fn a_built_in_type_is_known_without_an_import() {
    let checked = fragment(
        "generic TwoLayer provides Process {}\nmodule M {\n    .k: PartKind\n    .p: PinKind\n    .a: AssemblyMode\n    .t: Text\n    .b: Bool\n    .s: {PinKind}\n}\n",
    );
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

#[test]
fn part_board_and_mating_are_found_where_the_options_say() {
    let options = Options {
        lang: LangItems {
            part: Some(ItemPath::new("example", "Part")),
            board: Some(ItemPath::new("example", "Board")),
            mating: Some(ItemPath::new("example", "Mating")),
        },
    };
    let checked = check_fragment(
        "generic Part {\n    .temp_min: Temperature optional\n}\ngeneric Board {\n    .spare: Voltage optional\n}\ninterface Mating {}\npart R {}\nboard B {\n    .r: R\n}\n",
        &SourceSet::default(),
        &options,
    );
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    assert_eq!(p.def(p.builtins.part.expect("Part")).name, "Part");
    assert_eq!(p.def(p.builtins.mating.expect("Mating")).name, "Mating");
    let board = p.builtins.board.expect("Board");
    assert_eq!(p.def(board).name, "Board");
    let r = def(p, "R");
    let t = r.member(r.member_named("temp_min").expect("temp_min"));
    assert!(t.optional);
    assert!(matches!(t.origin, Origin::Inherited { .. }));
    // Every board provides `Board` without saying so (06 4.6.5), and has its members; a part
    // does not.
    let b = def(p, "B");
    assert!(b.provides.contains(&board));
    let spare = b.member(b.member_named("spare").expect("spare"));
    assert!(matches!(spare.origin, Origin::Inherited { from, .. } if from == board));
    assert!(!r.provides.contains(&board));
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    let mine: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .collect();
    assert!(mine.is_empty(), "{}", checked.render());
}

#[test]
fn a_parts_built_in_members_have_their_defaults() {
    let checked = fragment("part Sensor { }\n");
    let p = &checked.program;
    let value = |name: &str| default_of(p, name).map(|v| print::value(p, &v));
    assert_eq!(value("designator").as_deref(), Some("\"U\""));
    assert_eq!(value("fitted").as_deref(), Some("true"));
    assert_eq!(value("assembly").as_deref(), Some("AssemblyMode::Fab"));
    assert_eq!(value("kind").as_deref(), Some("PartKind::Ic"));
    assert_eq!(value("mpn"), None);
    assert_eq!(value("nosuch"), None);
    // The part facts of P3 3.1: a standoff of 0mm, and no height or protrusion, which are
    // unknown when not given.
    assert_eq!(value("standoff").as_deref(), Some("0"));
    assert_eq!(value("height"), None);
    assert_eq!(value("pin_protrusion"), None);
}

#[test]
fn the_part_facts_are_lengths_that_behave_as_optional() {
    let checked = fragment("part Sensor {\n    .height &= 0.93mm\n}\n");
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let d = def(p, "Sensor");
    for (name, optional) in [("height", true), ("standoff", false), ("pin_protrusion", true)] {
        let m = d.member(d.member_named(name).expect(name));
        assert_eq!(print::ty(p, &m.ty), "(q m^1)", "{name}");
        assert_eq!(m.optional, optional, "{name}");
        assert_eq!(m.origin, Origin::BuiltIn, "{name}");
    }
}

#[test]
fn a_part_fact_declared() {
    let checked = fragment("part Sensor {\n    .height: Length\n}\n");
    assert_eq!(
        all(&checked),
        [(
            "every part has `.height`; narrow it, do not declare it".to_string(),
            "12-builtin-declared"
        )]
    );
}
