//! Definitions and generics (page 06, 4.1–4.7) (WP5): what each kind holds, providers and
//! their conformance, the provider index, type arguments against their bounds, what a
//! system reaches, and a definition that contains itself.
//!
//! Each test asserts the diagnostics of this package's rules only, so a message another
//! area gives for the same source does not make it fail.
//!
//! Awaiting the owner's review (no table row gives these messages; open question 22):
//! - an interface holding a part or a module;
//! - a generic holding a part, a module or a generic with pins (06 4.3.1);
//! - `provides` written by a board or a system (06 4.4.1);
//! - a type parameter whose bound is not a generic (06 4.5.4);
//! - a provider's row that states no limit where its generic's pin has one, or a limit
//!   against another pin (06 4.4.4);
//! - a generic with a pin table or order codes;
//! - a support section outside a part;
//! - a support section that is not at the top of its part's body (review finding 1);
//! - a system holding what is not a board;
//! - a system joining two ports of one board (06 4.7.2);
//! - a chain in a system's body (06 4.7: a system holds only boards, so nothing to chain);
//! - two processes on one board;
//! - `provides` naming a part or a module (the row gives an interface's wording only);
//! - an interface providing a generic with pins;
//! - a provider's absolute limit less strict than its generic's (06 4.4.4);
//! - a generic narrowing a part's member while a module or an interface provides it (open
//!   question 13).

use netsmith_semantics::{Checked, SourceSet, check_fragment};

use crate::common::{check_proof, fragment, proof, proof_options};

const RULES: &[&str] = &[
    "06-board-in-board",
    "06-part-holds-part",
    "06-generic-holds-part",
    "06-cannot-provide",
    "06-bound-not-generic",
    "06-interface-holds-part",
    "06-generic-table",
    "06-support-outside-part",
    "06-support-not-at-top",
    "06-system-holds",
    "06-two-processes",
    "06-provides-not-generic",
    "06-interface-provides-pins",
    "06-provider-redeclares",
    "06-member-not-filled",
    "06-fill-not-provider",
    "06-provider-pin-kind",
    "06-provider-limits",
    "06-provider-kinds",
    "06-nothing-provides",
    "06-argument-bound",
    "06-generic-part-member",
    "06-system-reach",
    "06-system-chain",
    "06-contains-itself",
];

/// The diagnostics of this package's rules: message and rule.
fn mine(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(src);
    let found = mine(&checked);
    assert_eq!(found.len(), 1, "{}", checked.render());
    found.into_iter().next().expect("one")
}

fn none(src: &str) {
    let checked = fragment(src);
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

fn the_line_of(checked: &Checked, rule: &str) -> usize {
    let d = checked
        .diagnostics
        .iter()
        .find(|d| d.rule == rule)
        .unwrap_or_else(|| panic!("{rule}: {}", checked.render()));
    checked.sources.line_col(d.at).0
}

const RAIL: &str = "
interface Rail {
    .pos: Pin power
    .neg: Pin power
}
";

const COAX: &str = "
generic CoaxReceptacle {
    .signal: Pin passive
    .max_frequency: Frequency
}
";

// ---------------------------------------------------------------------------------------------
// The rows of page 06
// ---------------------------------------------------------------------------------------------

#[test]
fn a_board_in_a_board_or_a_module() {
    let src = "board Inner { }\nmodule M {\n    .inner: Inner\n}\n";
    assert_eq!(
        one(src),
        (
            "`Inner` is a board: a board is used only in a system".into(),
            "06-board-in-board"
        )
    );
    assert_eq!(one("board Inner { }\nboard Outer {\n    .inner: Inner\n}\n").1, "06-board-in-board");
}

#[test]
fn a_part_with_a_part_outside_support() {
    let src = "part Resistor {\n    .a: Pin passive\n}\npart Chip {\n    .r: Resistor\n}\n";
    assert_eq!(
        one(src),
        (
            "a part holds no parts; put the datasheet's application circuit in its support section, or make this a module".into(),
            "06-part-holds-part"
        )
    );
    let checked = fragment(src);
    assert_eq!(the_line_of(&checked, "06-part-holds-part"), 5);
}

#[test]
fn a_part_holds_a_module_neither() {
    let src = "module Stage { }\npart Chip {\n    .s: 2 x Stage\n}\n";
    assert_eq!(one(src).1, "06-part-holds-part");
}

#[test]
fn a_part_holds_parts_in_its_support_section() {
    none("part Resistor {\n    .a: Pin passive\n}\npart Chip {\n    support {\n        .rt: Resistor\n    }\n}\n");
}

#[test]
fn a_support_section_is_at_the_top_of_its_part() {
    let in_if = "part Resistor {\n    .a: Pin passive\n}\npart Chip {\n    .x: Bool\n    if .x {\n        support {\n            .rt: Resistor\n        }\n    }\n}\n";
    let msg = "a support section is written at the top of its part's body, outside every block, `if` and `match`: move it there".to_string();
    assert_eq!(one(in_if), (msg.clone(), "06-support-not-at-top"));
    // Its statements stay where they are written, under their condition.
    let checked = fragment(in_if);
    let i = checked.program.defs.iter().position(|d| d.name == "Chip").expect("Chip");
    let chip = netsmith_semantics::print::def(&checked.program, netsmith_semantics::ids::DefId::new(i));
    assert!(!chip.contains("(support "), "{chip}");
    assert!(chip.contains("(if .x ((decl .rt))"), "{chip}");
    let in_block = "part Resistor {\n    .a: Pin passive\n    .r: Resistance\n}\npart Chip {\n    .r: Resistor {\n        support {\n            .rt: Resistor\n        }\n    }\n}\n";
    assert!(mine(&fragment(in_block)).contains(&(msg, "06-support-not-at-top")));
}

#[test]
fn a_part_may_hold_a_generic_of_values() {
    none(&format!(
        "{RAIL}generic Grade {{\n    .temp: Temperature\n}}\ninterface Industrial provides Grade {{ }}\npart Chip {{\n    .grade: Grade\n    .vin: Rail\n}}\n"
    ));
}

#[test]
fn a_provider_that_declares_the_generic_member() {
    let src = format!(
        "{COAX}part AcmeMicroCoax provides CoaxReceptacle {{\n    .max_frequency: Frequency\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "`.max_frequency` is declared by CoaxReceptacle, which this part provides; do not declare it again".into(),
            "06-provider-redeclares"
        )
    );
}

#[test]
fn a_provider_whose_pin_is_of_the_wrong_kind() {
    let src = format!(
        "{COAX}part AcmeMicroCoax provides CoaxReceptacle {{\n    pins {{\n        .signal output \"SIG\" \"1\"\n    }}\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "CoaxReceptacle's `.signal` is passive, but this part's is output".into(),
            "06-provider-pin-kind"
        )
    );
}

#[test]
fn a_provider_whose_pin_is_of_the_generic_kind() {
    none(&format!(
        "{COAX}part AcmeMicroCoax provides CoaxReceptacle {{\n    pins {{\n        .signal passive \"SIG\" \"1\"\n    }}\n    .max_frequency &= 6GHz\n}}\n"
    ));
}

#[test]
fn a_pin_of_an_interface_the_generic_declares() {
    let src = format!(
        "{RAIL}generic Ic {{\n    .vin: Rail\n}}\npart Chip provides Ic {{\n    pins {{\n        .vin.pos input \"VIN\" \"1\"\n        .vin.neg power \"GND\" \"2\"\n    }}\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "Ic's `.vin.pos` is power, but this part's is input".into(),
            "06-provider-pin-kind"
        )
    );
}

#[test]
fn providers_of_more_than_one_kind() {
    let src = "generic G {\n    .signal: Pin passive\n}\npart AcmeMicroCoax provides G {\n    pins {\n        .signal passive \"S\" \"1\"\n    }\n}\nmodule CoaxStage provides G { }\n";
    assert_eq!(
        one(src),
        (
            "G is provided by parts (AcmeMicroCoax) and by modules (CoaxStage); a generic's providers are of one kind".into(),
            "06-provider-kinds"
        )
    );
}

#[test]
fn a_generic_that_nothing_provides() {
    let src = format!("{COAX}.rf: CoaxReceptacle\n");
    assert_eq!(
        one(&src),
        (
            "no part in scope provides CoaxReceptacle".into(),
            "06-nothing-provides"
        )
    );
}

#[test]
fn a_generic_with_a_provider_is_picked() {
    none(&format!(
        "{COAX}part AcmeMicroCoax provides CoaxReceptacle {{\n    pins {{\n        .signal passive \"S\" \"1\"\n    }}\n}}\n.rf: CoaxReceptacle {{ .max_frequency >= 1.61GHz }}\n"
    ));
}

#[test]
fn provides_naming_an_interface_or_a_part() {
    let src = format!("{RAIL}part X provides Rail {{ }}\n");
    assert_eq!(
        one(&src),
        (
            "`Rail` is an interface: a part joins one, and provides only a generic".into(),
            "06-provides-not-generic"
        )
    );
    assert_eq!(
        one("part Resistor { }\nmodule X provides Resistor { }\n").0,
        "`Resistor` is a part: a module holds one, and provides only a generic"
    );
}

#[test]
fn a_type_argument_that_does_not_provide_the_bound() {
    let src = "generic BuckIc {\n    .fsw: Frequency\n}\npart Resistor { }\nmodule Buck<Ic: BuckIc> {\n    .ic: Ic\n}\n.reg: Buck<Resistor>\n";
    assert_eq!(
        one(src),
        (
            "Buck's Ic must provide BuckIc, and Resistor does not".into(),
            "06-argument-bound"
        )
    );
}

#[test]
fn a_type_argument_that_provides_the_bound() {
    none("generic BuckIc {\n    .fsw: Frequency\n}\npart Lt8641 provides BuckIc { }\nmodule Buck<Ic: BuckIc> {\n    .ic: Ic\n}\n.reg: Buck<Lt8641>\n");
    // A parameter passed on, whose bound is the bound.
    none("generic BuckIc {\n    .fsw: Frequency\n}\nmodule Buck<Ic: BuckIc> {\n    .ic: Ic\n}\nmodule Two<J: BuckIc> {\n    .a: Buck<J>\n}\n");
}

#[test]
fn a_system_joining_inside_a_board() {
    let src = format!(
        "{RAIL}module Stage {{\n    .vout: Rail\n}}\nboard A {{\n    .stage: Stage\n    .out: Rail\n}}\nboard B {{\n    .input: Rail\n}}\nsystem S {{\n    .a: A\n    .b: B\n    .a.stage.vout ~ .b.input\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "a system joins a board's ports and its connectors' mating; `.a.stage` is inside the board".into(),
            "06-system-reach"
        )
    );
}

#[test]
fn a_system_joining_inside_a_board_from_a_declarations_block() {
    // Finding 8 of the review: the pass walks the lowered body, so a join in a
    // declaration's block is checked too, from the system's block.
    let src = format!(
        "{RAIL}module Stage {{\n    .vout: Rail\n}}\nboard A {{\n    .stage: Stage\n    .out: Rail\n}}\nboard B {{\n    .input: Rail\n}}\nsystem S {{\n    .b: B\n    .a: A {{\n        .stage.vout ~ b.input\n    }}\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "a system joins a board's ports and its connectors' mating; `.stage` is inside the board".into(),
            "06-system-reach"
        )
    );
}

/// A system holds only boards, so it has no parts to chain: a chain in its body is refused,
/// whatever it reaches (the reach of a chain is not reported as well).
#[test]
fn a_system_writes_no_chain() {
    let src = format!(
        "{RAIL}part Fuse {{\n    .a: Pin passive\n    .b: Pin passive\n    .resistance: Resistance\n    dc resistor(from: .a, to: .b, resistance: .resistance)\n}}\nmodule Stage {{\n    .vout: Rail\n    .f: Fuse\n}}\nboard A {{\n    .stage: Stage\n    .out: Rail\n}}\nboard B {{\n    .input: Rail\n}}\nsystem S {{\n    .a: A\n    .b: B\n    .a.stage.f ~> .b.input.pos\n    .a.out.pos ~> .b.input.pos\n}}\n"
    );
    let checked = fragment(&src);
    let message = "a system holds no parts to chain; join its boards' ports with `~`";
    assert_eq!(
        mine(&checked),
        [
            (message.to_string(), "06-system-chain"),
            (message.to_string(), "06-system-chain"),
        ],
        "{}",
        checked.render()
    );
}

#[test]
fn a_system_joining_two_boards_whole_reaches_what_each_pair_reaches() {
    // 4.7.2: `.a ~ .b` pairs `.a.p` with `.b.p`, which `.a.p ~ .b.p` written out may not join.
    let (message, rule) = one("board A {\n    .p: Pin\n}\nsystem S {\n    .a: A\n    .b: A\n    .a ~ .b\n}\n");
    assert_eq!(
        (message.as_str(), rule),
        (
            "a system joins a board's ports and its connectors' mating; `.a.p` is inside the board",
            "06-system-reach"
        )
    );
    // Two boards whose members are all ports pair ports only.
    none(&format!(
        "{RAIL}board A {{\n    .out: Rail\n}}\nsystem S {{\n    .a: A\n    .b: A\n    .a ~ .b\n}}\n"
    ));
}

#[test]
fn a_system_joining_two_ports_of_one_board() {
    // 4.7.2: a system joins ports on two boards; one board's nets are its own.
    let (message, rule) = one(&format!(
        "{RAIL}board A {{\n    .out: Rail\n    .o2: Rail\n}}\nsystem S {{\n    .a: A\n    .a.out ~ .a.o2\n}}\n"
    ));
    assert_eq!(
        (message.as_str(), rule),
        (
            "a system joins ports on two boards; `.a.out` and `.a.o2` are both on `.a`",
            "06-system-reach"
        )
    );
    // Two boards of one group are two boards.
    none(&format!(
        "{RAIL}board A {{\n    .out: Rail\n}}\nsystem S {{\n    .a: 2 x A\n    .a[0].out ~ .a[1].out\n}}\n"
    ));
}

#[test]
fn a_system_joins_ports() {
    none(&format!(
        "{RAIL}board A {{\n    .out: Rail\n}}\nboard B {{\n    .input: Rail\n}}\nsystem S {{\n    .a: A\n    .b: B\n    .c: B\n    .a.out ~ .b.input\n    .a.out.pos ~ .c.input.pos\n}}\n"
    ));
}

#[test]
fn a_system_reaches_a_connector_mating() {
    let src = format!(
        "{RAIL}interface Mating {{\n    .contacts: 4 x Pin passive\n}}\npart Socket {{\n    .mating: Mating\n}}\nboard Carrier {{\n    .slot: Socket\n}}\nboard Card {{\n    .j1: Socket\n}}\nsystem S {{\n    .carrier: Carrier\n    .card: Card\n    .carrier.slot.mating ~ .card.j1.mating\n}}\n"
    );
    let options = netsmith_semantics::Options {
        lang: netsmith_semantics::LangItems {
            part: None,
            board: None,
            mating: Some(netsmith_semantics::ItemPath::new("example", "Mating")),
        },
    };
    let checked = check_fragment(&src, &SourceSet::default(), &options);
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
    // Without `Mating` known, each connector is inside its board.
    let found: Vec<String> = mine(&fragment(&src)).into_iter().map(|(m, _)| m).collect();
    assert_eq!(
        found,
        vec![
            "a system joins a board's ports and its connectors' mating; `.carrier.slot` is inside the board",
            "a system joins a board's ports and its connectors' mating; `.card.j1` is inside the board",
        ]
    );
}

#[test]
fn a_definition_that_contains_itself() {
    assert_eq!(
        one("module A {\n    .inner: A\n}\n"),
        ("A contains itself (A > A)".into(), "06-contains-itself")
    );
    assert_eq!(
        one("module A {\n    .b: B\n}\nmodule B {\n    .a: 2 x A\n}\n").0,
        "A contains itself (A > B > A)"
    );
}

#[test]
fn a_provider_that_contains_its_generic() {
    assert_eq!(
        one("generic G {\n    .f: Frequency\n}\nmodule M provides G {\n    .g: G\n}\n").0,
        "M contains itself (M > G > M)"
    );
}

// ---------------------------------------------------------------------------------------------
// Rules with no table row
// ---------------------------------------------------------------------------------------------

#[test]
fn absolute_limits_at_least_as_strict() {
    let generic = "generic Ldo {\n    .vin: Pin power abs_max 40V from .gnd\n    .en: Pin input abs_min -0.3V from .gnd\n    .gnd: Pin power\n}\n";
    let src = format!(
        "{generic}part Chip provides Ldo {{\n    pins {{\n        .vin power \"VIN\" \"1\" abs_max 42V from .gnd\n        .en input \"EN\" \"2\" abs_min -0.2V from .gnd\n        .gnd power \"GND\" \"3\"\n    }}\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "Ldo's `.vin` has abs_max 40V, and this part's 42V is less strict; a provider's limits are at least as strict as its generic's".into(),
            "06-provider-limits"
        )
    );
    none(&format!(
        "{generic}part Chip provides Ldo {{\n    pins {{\n        .vin power \"VIN\" \"1\" abs_max 36V from .gnd\n        .en input \"EN\" \"2\" abs_min -0.3V from .gnd\n        .gnd power \"GND\" \"3\"\n    }}\n}}\n"
    ));
}

/// A row that states no limit inherits the generic's (the owner, 2026-12-22): it is quiet,
/// and the row has the generic's limit, against the part's own pin.
#[test]
fn a_provider_row_with_no_limit_inherits_the_generic_s() {
    let src = "generic G {\n    .s: Pin passive abs_max 5V from .g\n    .g: Pin passive\n}\npart P provides G {\n    pins {\n        .s passive \"S\" \"1\"\n        .g passive \"G\" \"2\"\n    }\n}\n";
    let checked = fragment(src);
    assert_eq!(mine(&checked), []);
    let p = &checked.program;
    let part = p.defs.iter().find(|d| d.name == "P").expect("P");
    let row = &part.pins[0].rows[0];
    assert_eq!(row.facts.abs_max.as_ref().map(|r| r.hi), Some(Some(5.0)));
    let from = row.facts.from.as_ref().expect("a from");
    assert!(
        matches!(from.steps.as_slice(), [netsmith_semantics::ir::Step::Member(d, m)]
            if p.def(*d).name == "P" && p.member(*d, *m).name == "g"),
        "{from:?}"
    );
    // A row that states a looser limit is still refused.
    let looser = src.replace(".s passive \"S\" \"1\"", ".s passive \"S\" \"1\" abs_max 6V from .g");
    assert_eq!(
        mine(&fragment(&looser)),
        [(
            "G's `.s` has abs_max 5V, and this part's 6V is less strict; a provider's limits are at least as strict as its generic's".into(),
            "06-provider-limits"
        )]
    );
}

#[test]
fn absolute_limits_against_another_pin() {
    // The limits come from the lowered pin rows, with the pin each is against.
    let generic = "generic Ldo {\n    .vin: Pin power abs_max 40V from .gnd\n    .gnd: Pin power\n    .en: Pin input\n}\n";
    let chip = |from: &str| {
        format!(
            "{generic}part Chip provides Ldo {{\n    pins {{\n        .vin power \"VIN\" \"1\" abs_max 42V from {from}\n        .gnd power \"GND\" \"2\"\n        .en input \"EN\" \"3\"\n    }}\n}}\n"
        )
    };
    assert_eq!(one(&chip(".gnd")).1, "06-provider-limits");
    // Review 2, finding 7: a limit against another pin does not meet the generic's.
    assert_eq!(
        one(&chip(".en")),
        (
            "Ldo's `.vin` has abs_max 40V from `.gnd`, and this part's is from `.en`; a provider's limits are against the pin its generic's are".into(),
            "06-provider-limits"
        )
    );
}

#[test]
fn an_interface_holding_a_part() {
    assert_eq!(
        one("part Resistor { }\ninterface I {\n    .r: Resistor\n}\n"),
        (
            "an interface holds no parts or modules, and `.r` is a Resistor (part); make this a module".into(),
            "06-interface-holds-part"
        )
    );
}

#[test]
fn a_generic_with_a_pin_table_or_order_codes() {
    let checked = fragment(
        "generic G {\n    .a: Pin passive\n    pins {\n        .a passive \"A\" \"1\"\n    }\n    order (.mpn) from \"g\"\n}\n",
    );
    let found: Vec<String> = mine(&checked).into_iter().map(|(m, _)| m).collect();
    assert_eq!(
        found,
        vec![
            "a generic has no pin table: G declares its pins as members (`.sw: Pin output`), and each provider's table gives them".to_string(),
            "a generic has no order codes: G is not bought, and each provider is sold by its own".to_string(),
        ],
        "{}",
        checked.render()
    );
}

#[test]
fn a_support_section_outside_a_part() {
    assert_eq!(
        one("part Resistor { }\nmodule M {\n    support {\n        .r: Resistor\n    }\n}\n"),
        (
            "only a part has a support section, and this is a module: declare its parts beside its other members".into(),
            "06-support-outside-part"
        )
    );
}

#[test]
fn a_support_section_is_lowered_apart() {
    let checked = fragment("part Resistor { }\npart Chip {\n    support {\n        .rt: Resistor\n    }\n}\n");
    let chip = checked
        .program
        .defs
        .iter()
        .find(|d| d.name == "Chip")
        .expect("Chip");
    assert_eq!(chip.support.as_ref().map(Vec::len), Some(1));
    assert!(chip.body.is_empty());
}

#[test]
fn a_system_holding_a_part() {
    assert_eq!(
        one("part Resistor { }\nsystem S {\n    .r: Resistor\n}\n"),
        (
            "a system holds boards, and `.r` is a Resistor (part); put it on a board".into(),
            "06-system-holds"
        )
    );
}

#[test]
fn two_processes_on_one_board() {
    let src = "interface JlcTwoLayer provides Process { }\nboard B {\n    .process: JlcTwoLayer\n    .other: JlcTwoLayer\n}\n";
    assert_eq!(
        one(src),
        (
            "a board has one process, and `.process` (line 3) is one already; `.other` is another".into(),
            "06-two-processes"
        )
    );
}

#[test]
fn an_interface_providing_a_generic_with_pins() {
    assert_eq!(
        one(&format!("{COAX}interface Plug provides CoaxReceptacle {{ }}\n")),
        (
            "CoaxReceptacle has pins, and an interface provides only a generic of values (such as a process); make Plug a part or a module".into(),
            "06-interface-provides-pins"
        )
    );
}

#[test]
fn a_generic_narrowing_a_part_member_a_module_provides() {
    let src = "generic Cap {\n    .kind ?= PartKind::Capacitor\n}\nmodule CapStage provides Cap { }\n";
    assert_eq!(
        one(src),
        (
            "`.kind` is a part's member, and CapStage provides Cap as a module; a generic narrows a part's member only when every provider is a part".into(),
            "06-generic-part-member"
        )
    );
    none("generic Cap {\n    .kind ?= PartKind::Capacitor\n}\npart C0603 provides Cap { }\n");
}

// ---------------------------------------------------------------------------------------------
// The index, and the proof
// ---------------------------------------------------------------------------------------------

#[test]
fn the_index_lists_every_provider_in_order() {
    let checked = fragment(
        "generic G {\n    .f: Frequency\n}\ngeneric H provides G { }\ninterface A provides H { }\ninterface B provides G { }\n",
    );
    let p = &checked.program;
    let id = |name: &str| {
        p.defs
            .iter()
            .position(|d| d.name == name)
            .map(netsmith_semantics::ids::DefId::new)
            .expect(name)
    };
    assert_eq!(p.providers.of(id("G")), &[id("A"), id("B")]);
    assert_eq!(p.providers.of(id("H")), &[id("A")]);
}

#[test]
fn every_part_of_the_proof_provides_part() {
    let checked = check_fragment("", &proof(), &proof_options());
    let p = &checked.program;
    let part = p.builtins.part.expect("Part");
    let names: Vec<&str> = p
        .providers
        .of(part)
        .iter()
        .map(|&d| p.def(d).name.as_str())
        .collect();
    assert_eq!(names, vec!["CatalogCapacitor", "CatalogResistor", "CatalogInductor"]);
}

#[test]
fn every_board_provides_board_and_only_a_board() {
    // 06 4.6.5: a board provides std's `Board` without saying so, as a part provides `Part`.
    let checked = check_fragment(
        "import proof::env::Commercial\nboard Plain { }\nboard Warm {\n    .env: Commercial\n}\nmodule M { }\n",
        &proof(),
        &proof_options(),
    );
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
    let p = &checked.program;
    let board = p.builtins.board.expect("Board");
    let names: Vec<&str> = p
        .providers
        .of(board)
        .iter()
        .map(|&d| p.def(d).name.as_str())
        .collect();
    assert_eq!(names, vec!["Plain", "Warm"]);
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert_eq!(mine(&checked), Vec::new(), "{}", checked.render());
}

// ---------------------------------------------------------------------------------------------
// Review 2
// ---------------------------------------------------------------------------------------------

#[test]
fn a_generic_holds_no_part_or_module() {
    // Finding 3: a generic holds pins, values, interfaces and relations (06 4.3.1).
    let checked = fragment(
        "part Resistor {\n    .a: Pin passive\n}\nmodule Q { }\ngeneric G {\n    .r: Resistor\n    .q: Q\n}\n",
    );
    assert_eq!(
        mine(&checked),
        [
            (
                "a generic holds pins, values, interfaces and relations, and `.r` is a Resistor (part); each provider holds its own circuit".into(),
                "06-generic-holds-part"
            ),
            (
                "a generic holds pins, values, interfaces and relations, and `.q` is a Q (module); each provider holds its own circuit".into(),
                "06-generic-holds-part"
            ),
        ]
    );
    none(&format!(
        "{RAIL}generic Process2 {{\n    .w: Length\n}}\ninterface Jlc provides Process2 {{ }}\ngeneric G {{\n    .v: Rail\n    .p: Process2\n    .s: Pin passive\n}}\n"
    ));
}

#[test]
fn a_bound_is_a_generic() {
    // Finding 12 (06 4.5.4).
    let src = "part Resistor {\n    .a: Pin passive\n}\nmodule Buck<Ic: Resistor> {\n    .x: Ic\n}\n";
    assert_eq!(
        one(src),
        (
            "a bound is a generic, and `Resistor` is a part: bound Ic by a generic that Resistor provides".into(),
            "06-bound-not-generic"
        )
    );
    none(&format!("{COAX}module Stage<C: CoaxReceptacle> {{\n    .c: C\n}}\n"));
}

#[test]
fn only_a_part_a_module_or_an_interface_provides() {
    // Finding 13 (06 4.4.1).
    let g = "generic G {\n    .f: Frequency\n}\n";
    assert_eq!(
        one(&format!("{g}board Bp provides G {{ }}\n")),
        (
            "a board provides no generic: only a part, a module, an interface or a generic provides one".into(),
            "06-cannot-provide"
        )
    );
    assert_eq!(
        one(&format!("{g}system S provides G {{ }}\n")).0,
        "a system provides no generic: only a part, a module, an interface or a generic provides one"
    );
    // A generic refines another: `.process: TwoLayer` is a process (06 3 and 4.6.1).
    none(&format!("{g}generic H provides G {{ }}\n"));
    none(&format!("{g}module M provides G {{ }}\n"));
    none(&format!("{g}interface I provides G {{ }}\n"));
}

#[test]
fn a_kind_takes_its_article() {
    // Finding 21: "a interface" was printed.
    let checked = fragment("interface I {\n    support {\n    }\n}\n");
    assert_eq!(
        mine(&checked),
        [(
            "only a part has a support section, and this is an interface: declare its parts beside its other members".into(),
            "06-support-outside-part"
        )]
    );
}

/// A system's join of two whole boards pairs ports by name (the owner, 2026-12-22): a port of
/// one board with no port of that name on the other has no partner.
#[test]
fn a_port_with_no_partner_when_two_boards_are_joined_whole() {
    let src = format!(
        "{RAIL}board A {{\n    .out: Rail\n}}\nboard B {{\n    .out: Rail\n    .extra: Rail\n}}\nsystem S {{\n    .a: A\n    .b: B\n    .a ~ .b\n}}\n"
    );
    let checked = fragment(&src);
    let all: Vec<(String, &str)> = checked
        .diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect();
    assert_eq!(
        all,
        [(
            "these have no partner: `.b.extra`; pair them in `{ }`, or leave them out with `except`"
                .to_string(),
            "05-no-partner"
        )],
        "{}",
        checked.render()
    );
}

// ---------------------------------------------------------------------------------------------
// Part members (06 4.3.1, 4.4.1; the owner's decision of 2026-12-27)
// ---------------------------------------------------------------------------------------------

/// Three diode families, a Schottky providing `Diode`, each with one catalog part.
const DIODES: &str = "
generic Diode {
    .anode: Pin passive
    .cathode: Pin passive
    .max_forward_current: Current
}
part D1 provides Diode {
    pins {
        .anode   passive \"A\" \"2\"
        .cathode passive \"K\" \"1\"
    }
}
generic Schottky provides Diode { }
part S1 provides Schottky {
    pins {
        .anode   passive \"A\" \"2\"
        .cathode passive \"K\" \"1\"
    }
}
generic Zener {
    .anode: Pin passive
    .cathode: Pin passive
}
part Z1 provides Zener {
    pins {
        .anode   passive \"A\" \"2\"
        .cathode passive \"K\" \"1\"
    }
}
";

/// A buck IC's generic whose part member is `.catch: {ty}`.
fn buck_ic(ty: &str) -> String {
    let rule = if ty.ends_with("optional") {
        "if given(.catch) {\n        .catch.max_forward_current >= 1A\n    }"
    } else {
        ".catch.max_forward_current >= 1A"
    };
    format!(
        "{DIODES}generic BuckIc {{\n    .sw: Pin power\n    .gnd: Pin power\n    .catch: {ty}\n    {rule}\n}}\n"
    )
}

/// A part of `BuckIc` whose support section says `support`.
fn provider(name: &str, support: &str) -> String {
    format!(
        "part {name} provides BuckIc {{\n    pins {{\n        .sw  power \"SW\"  \"1\"\n        .gnd power \"GND\" \"2\"\n    }}\n    support {{\n{support}    }}\n}}\n"
    )
}

const FILL: &str = "        .catch: Schottky\n        .catch.anode ~ .gnd\n        .catch.cathode ~ .sw\n";

#[test]
fn a_generic_holds_an_optional_part_member_that_a_provider_fills_or_leaves_empty() {
    let src = format!(
        "{}{}{}",
        buck_ic("Diode optional"),
        provider("Async", FILL),
        provider("Sync", "")
    );
    let checked = fragment(&src);
    assert!(checked.is_ok(), "{}", checked.render());
}

#[test]
fn a_provider_fills_a_part_member_with_the_generics_type_too() {
    let fill = "        .catch: Diode\n        .catch.anode ~ .gnd\n        .catch.cathode ~ .sw\n";
    let src = format!("{}{}", buck_ic("Diode optional"), provider("Async", fill));
    let checked = fragment(&src);
    assert!(checked.is_ok(), "{}", checked.render());
}

#[test]
fn a_required_part_member_every_provider_fills() {
    let src = format!(
        "{}{}{}",
        buck_ic("Diode"),
        provider("Async", FILL),
        provider("Sync", "")
    );
    assert_eq!(
        one(&src),
        (
            "BuckIc's `.catch` is a part every provider carries; declare it in the support section".into(),
            "06-member-not-filled"
        )
    );
    let checked = fragment(&src);
    let line = src.lines().position(|l| l.starts_with("part Sync")).expect("Sync") + 1;
    assert_eq!(the_line_of(&checked, "06-member-not-filled"), line);
    // Filled by every provider, it is quiet.
    let src = format!("{}{}", buck_ic("Diode"), provider("Async", FILL));
    let checked = fragment(&src);
    assert!(checked.is_ok(), "{}", checked.render());
}

#[test]
fn a_fill_whose_type_does_not_provide_the_members() {
    let fill = "        .catch: Zener\n        .catch.anode ~ .gnd\n        .catch.cathode ~ .sw\n";
    let src = format!("{}{}", buck_ic("Diode optional"), provider("Async", fill));
    assert_eq!(
        one(&src),
        (
            "BuckIc's `.catch` is a Diode, and Zener does not provide it".into(),
            "06-fill-not-provider"
        )
    );
}

#[test]
fn a_fill_outside_the_support_section_is_a_part_holding_a_part() {
    let src = format!(
        "{}part Async provides BuckIc {{\n    pins {{\n        .sw  power \"SW\"  \"1\"\n        .gnd power \"GND\" \"2\"\n    }}\n    .catch: Schottky\n}}\n",
        buck_ic("Diode optional")
    );
    assert_eq!(one(&src).1, "06-part-holds-part");
}

#[test]
fn optional_on_a_part_member_outside_a_generic() {
    let src = format!("{DIODES}module M {{\n    .d: Diode optional\n}}\n");
    let checked = fragment(&src);
    let found: Vec<&str> = checked
        .diagnostics
        .iter()
        .filter(|d| d.rule == "04-optional-not-value")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        found,
        ["only a value, or a generic's part member, may be optional"],
        "{}",
        checked.render()
    );
}

#[test]
fn a_part_member_of_a_generic_that_modules_provide() {
    let src = format!(
        "{RAIL}generic Stage {{\n    .out: Rail\n}}\nmodule Lin provides Stage {{ }}\ngeneric G {{\n    .s: Stage optional\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "`.s` is a Stage, which Lin (a module) provides; a generic holds a member of a generic that parts provide, and each provider holds its own circuit".into(),
            "06-generic-holds-part"
        )
    );
}

#[test]
fn a_generic_with_a_part_member_that_a_module_provides() {
    let src = format!("{}module Stage provides BuckIc {{ }}\n", buck_ic("Diode optional"));
    assert_eq!(
        one(&src),
        (
            "`.catch` is a part each provider of BuckIc fills in its support section, and Stage provides BuckIc as a module; only parts provide a generic with a part member".into(),
            "06-generic-holds-part"
        )
    );
}

#[test]
fn a_part_member_declared_again_as_a_value() {
    let outside = format!(
        "{}part Async provides BuckIc {{\n    pins {{\n        .sw  power \"SW\"  \"1\"\n        .gnd power \"GND\" \"2\"\n    }}\n    .catch: Bool\n}}\n",
        buck_ic("Diode optional")
    );
    assert_eq!(
        one(&outside),
        (
            "`.catch` is declared by BuckIc, which this part provides; do not declare it again"
                .into(),
            "06-provider-redeclares"
        )
    );
    let inside = format!(
        "{}{}",
        buck_ic("Diode optional"),
        provider("Async", "        .catch: Voltage\n")
    );
    assert_eq!(
        one(&inside),
        (
            "BuckIc's `.catch` is a Diode, and Voltage does not provide it".into(),
            "06-fill-not-provider"
        )
    );
}
