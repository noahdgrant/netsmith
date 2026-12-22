//! Connections (page 05, 4.1–4.6): joins and their pairs, chains, reach, net names and
//! `unused` (WP6).
//!
//! Awaiting the owner's review (no table row gives these messages):
//! - a value joined, a group joined to what is not a group of its type, a map or `except`
//!   naming a member deeper than one level;
//! - a value in a chain, and an inline group whose name the block already has;
//! - a part of a support section joined from outside it (06 4.1.2; open question 20).
//!
//! The name of an inline chain group's members (open question 19) is the recommended scheme:
//! the element type in lower snake case, then the paths of the links before and after it,
//! `.v.pos ~> 2 x Capacitor ~> .v.neg` naming `.capacitor_v_pos_v_neg`.

use netsmith_semantics::{Checked, Program, print};

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "05-pin-against-interface",
    "05-no-partner",
    "05-map-same-kind",
    "05-join-value",
    "05-join-group",
    "05-map-depth",
    "05-chain-no-dc",
    "05-group-not-alone",
    "05-chain-value",
    "05-inline-name-taken",
    "05-net-outside-board",
    "05-join-inside",
    "06-support-join",
];

const PARTS: &str = "
interface Rail {
    .voltage: Voltage
    .current: Current own
    .pos: Pin
    .neg: Pin
}
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
    dc open(a: .a, b: .b)
}
part Mcu {
    .vdd: Pin power
    .gnd: Pin power
    .en: Pin input
}
";

fn with_parts(src: &str) -> String {
    format!("{PARTS}{src}")
}

/// Every diagnostic of the check: its message and rule.
fn all(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

/// The one diagnostic of this page's rules (and the support join's); other pages' rules,
/// such as a generic with no provider, are left to their own tests.
fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(src);
    let all: Vec<_> = all(&checked)
        .into_iter()
        .filter(|(_, rule)| rule.starts_with("05-") || *rule == "06-support-join")
        .collect();
    assert_eq!(all.len(), 1, "{}", checked.render());
    all.into_iter().next().expect("one")
}

fn clean(src: &str) -> Checked {
    let checked = fragment(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    checked
}

/// The body of a definition, printed.
fn body(p: &Program, name: &str) -> Vec<String> {
    let d = p
        .defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no {name}"));
    d.body.iter().map(|s| print::stmt(p, d, s)).collect()
}

// ---------------------------------------------------------------------------------------------
// The rows of the table
// ---------------------------------------------------------------------------------------------

#[test]
fn a_pin_against_an_interface() {
    let src = with_parts("module M {\n    .supply: Rail\n    .r1: Resistor\n    .supply ~ .r1.a\n}\n");
    assert_eq!(
        one(&src),
        (
            "`.supply` is a Rail and `.r1.a` is a pin: name the Rail's pin, `.supply.pos`".into(),
            "05-pin-against-interface"
        )
    );
}

#[test]
fn a_pin_against_a_part_names_its_pin_of_the_same_name() {
    let src = with_parts("module M {\n    .r1: Resistor\n    .r2: Resistor\n    .r1.b ~ .r2\n}\n");
    assert_eq!(
        one(&src).0,
        "`.r2` is a Resistor and `.r1.b` is a pin: name the Resistor's pin, `.r2.b`"
    );
}

const HEADERS: &str = "
part Header {
    .gpio4: Pin
    .gpio5: Pin
    .gnd: Pin
    .vdd: Pin
}
part Chip {
    .io4: Pin
    .io5: Pin
    .gnd: Pin
    .vdd: Pin
}
";

#[test]
fn a_member_with_no_partner() {
    let src = format!(
        "{HEADERS}module M {{\n    .header: Header\n    .chip: Chip\n    .header ~ .chip {{ .gpio4 ~ .io4 }}\n}}\n"
    );
    assert_eq!(
        one(&src),
        (
            "these have no partner: `.header.gpio5` (did you mean `{ .gpio5 ~ .io5 }`?), `.chip.io5`; pair them in `{ }`, or leave them out with `except`".into(),
            "05-no-partner"
        )
    );
}

#[test]
fn two_groups_of_different_counts_joined() {
    // 05 4.3.3 with 12 4.3.2: groups join `[i]` to `[i]`, and the join is strict.
    assert_eq!(
        one("module M {\n    .a: 4 x Pin\n    .b: 3 x Pin\n    .a ~ .b\n}\n"),
        (
            "`.a` is a group of 4 and `.b` a group of 3; a join pairs `[i]` with `[i]`, so these have no partner: `.a[3]`".into(),
            "05-no-partner"
        )
    );
    clean("module M {\n    .a: 3 x Pin\n    .b: 3 x Pin\n    .a ~ .b\n}\n");
    // A count the solver picks is known only after the solve.
    clean("module M {\n    .a: 1..4 x Pin\n    .b: 3 x Pin\n    .a ~ .b\n}\n");
}

#[test]
fn a_map_and_except_pair_ports_of_different_kinds() {
    let src = format!(
        "{HEADERS}module M {{\n    .header: Header\n    .chip: Chip\n    .header ~ .chip {{ .gpio4 ~ .io4; .gpio5 ~ .io5 }} except {{ .vdd }}\n}}\n"
    );
    let checked = clean(&src);
    assert_eq!(
        body(&checked.program, "M")[2],
        "(~ .header .chip (pairs (.header.gpio4 .chip.io4) (.header.gpio5 .chip.io5) (.header.gnd .chip.gnd)))"
    );
}

#[test]
fn a_map_on_two_interfaces_of_one_kind() {
    let src = with_parts("module M {\n    .a: Rail\n    .b: Rail\n    .a ~ .b { .pos ~ .neg }\n}\n");
    assert_eq!(
        one(&src),
        (
            "two Rails join whole, pin by pin; a map is for ports of different kinds".into(),
            "05-map-same-kind"
        )
    );
}

#[test]
fn a_part_in_a_chain_with_no_dc_statement() {
    let src = with_parts("module M {\n    .v: Rail\n    .u1: Mcu\n    .v.pos ~> .u1 ~> .v.neg\n}\n");
    assert_eq!(
        one(&src),
        (
            "`.u1` (Mcu) has no DC statement, so a chain cannot pass through it; join its pins with `~`".into(),
            "05-chain-no-dc"
        )
    );
}

#[test]
fn a_group_that_is_not_alone_between_two_pins() {
    let src = with_parts(
        "module M {\n    .v: Rail\n    .r: Resistor\n    .decoupling: 2 x Capacitor\n    .v.pos ~> .r ~> .decoupling ~> .v.neg\n}\n",
    );
    assert_eq!(
        one(&src),
        (
            "`.decoupling` is a group; in a chain it stands alone between two pins, each member in parallel".into(),
            "05-group-not-alone"
        )
    );
}

#[test]
fn a_net_named_outside_a_board() {
    let src = with_parts("module M {\n    .supply: Rail\n    .supply.pos.net &= \"VCC\"\n}\n");
    assert_eq!(
        one(&src),
        (
            "only a board names a net: name it where the board uses this module".into(),
            "05-net-outside-board"
        )
    );
}

#[test]
fn a_board_names_a_net_and_an_interface_offers_one() {
    let src = with_parts(
        "interface Gnd {\n    .p: Pin\n    .p.net ?= \"GND\"\n}\nboard B {\n    .supply: Rail { .pos.net &= \"3V3\" }\n    .supply.neg.net &= \"GND\"\n}\n",
    );
    clean(&src);
}

const BUCK: &str = "
part Ic {
    .fb: Pin
    .vin: Rail
}
module Buck {
    .ic: Ic
    .vin: Rail
    .ic.vin ~ .vin
}
";

#[test]
fn a_join_inside_a_module() {
    let src = with_parts(&format!(
        "{BUCK}module M {{\n    .reg: Buck\n    .x: Pin\n    .reg.ic.fb ~ .x\n}}\n"
    ));
    assert_eq!(
        one(&src),
        (
            "`.reg.ic` is a part inside the module `Buck`; a join reaches only its ports".into(),
            "05-join-inside"
        )
    );
}

// ---------------------------------------------------------------------------------------------
// What a join and a chain lower to
// ---------------------------------------------------------------------------------------------

#[test]
fn two_interfaces_of_one_kind_join_whole_leaving_own_alone() {
    let src = with_parts(
        "interface Pair {\n    .rail: Rail\n    .theirs: Rail own\n    .sig: Pin\n}\nmodule M {\n    .a: Pair\n    .b: Pair\n    .a ~ .b\n}\n",
    );
    let checked = clean(&src);
    assert_eq!(
        body(&checked.program, "M")[2],
        "(~ .a .b whole (pairs (.a.rail.pos .b.rail.pos) (.a.rail.neg .b.rail.neg) (.a.sig .b.sig)))"
    );
}

#[test]
fn ports_of_different_kinds_join_by_name_at_every_depth() {
    let src = with_parts(&format!("{BUCK}module M {{\n    .supply: Rail\n    .reg: Buck\n    .reg ~ .supply_side\n    .supply_side: Side\n}}\ninterface Side {{\n    .vin: Rail\n}}\n"));
    let checked = clean(&src);
    assert_eq!(
        body(&checked.program, "M")[2],
        "(~ .reg .supply_side (pairs (.reg.vin.pos .supply_side.vin.pos) (.reg.vin.neg .supply_side.vin.neg)))"
    );
}

#[test]
fn a_join_reaches_a_part_passed_as_a_type_argument() {
    let src = with_parts(
        "generic BuckIc {\n    .fb: Pin\n}\npart Lt8641 provides BuckIc {\n    .pg: Pin\n}\nmodule Buck<T: BuckIc> {\n    .ic: T\n}\nmodule M {\n    .reg: Buck<Lt8641>\n    .x: Pin\n    .reg.ic.fb ~ .x\n}\n",
    );
    clean(&src);
}

#[test]
fn a_value_does_not_join() {
    let src = with_parts("module M {\n    .a: Rail\n    .b: Rail\n    .a.voltage ~ .b.voltage\n}\n");
    assert_eq!(
        one(&src),
        (
            "`.a.voltage` is a value: only pins and interfaces join; relate values with `==`"
                .into(),
            "05-join-value"
        )
    );
}

#[test]
fn a_chain_lowers_to_its_links() {
    let src = with_parts(
        "module M {\n    .v: Rail\n    .r: Resistor\n    .c: 2 x Capacitor\n    .v.pos ~> .r ~> .v.neg\n    .v.pos ~> .c ~> .v.neg\n}\n",
    );
    let checked = clean(&src);
    let b = body(&checked.program, "M");
    assert_eq!(b[3], "(~> .v.pos .r .v.neg)");
    assert_eq!(b[4], "(~> .v.pos .c .v.neg)");
}

#[test]
fn an_inline_group_is_named_from_its_type_and_the_chains_ends() {
    let src = with_parts(
        "board B {\n    .v: Rail\n    if true {\n        .v.pos ~> 2 x Capacitor { .a ~ .b } ~> .v.neg\n    }\n}\n",
    );
    let checked = fragment(&src);
    let p = &checked.program;
    let d = p.defs.iter().find(|d| d.name == "B").expect("B");
    let m = d
        .member_named("capacitor_v_pos_v_neg")
        .expect("the inline group is a member");
    assert_eq!(print::ty(p, &d.member(m).ty), "(2 x Capacitor)");
    assert_eq!(d.member(m).arms.len(), 1);
    let found = checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .count();
    assert_eq!(found, 0, "{}", checked.render());
}

#[test]
fn an_inline_group_lowers_to_a_declaration_and_a_link() {
    let src = with_parts("module M {\n    .v: Rail\n    .v.pos ~> 2 x Capacitor { .a ~ .b } ~> .v.neg\n}\n");
    let checked = clean(&src);
    let b = body(&checked.program, "M");
    assert_eq!(
        b[1],
        "(decl .capacitor_v_pos_v_neg (~ .a .b (pairs (.a .b))))"
    );
    assert_eq!(b[2], "(~> .v.pos (inline .capacitor_v_pos_v_neg) .v.neg)");
}

#[test]
fn one_inline_group_name_in_two_exclusive_arms_is_one_member() {
    // Review finding 11, open question 15.
    let src = with_parts(
        "module M {\n    .v: Rail\n    .big: Bool\n    if .big {\n        .v.pos ~> 2 x Capacitor ~> .v.neg\n    } else {\n        .v.pos ~> 2 x Capacitor ~> .v.neg\n    }\n}\n",
    );
    let checked = clean(&src);
    let p = &checked.program;
    let d = p.defs.iter().find(|d| d.name == "M").expect("M");
    let named: Vec<_> = d
        .members
        .iter()
        .filter(|m| m.name == "capacitor_v_pos_v_neg")
        .collect();
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].arms.len(), 2);
    let b = body(p, "M");
    assert_eq!(
        b[2],
        "(if .big ((decl .capacitor_v_pos_v_neg) (~> .v.pos (inline .capacitor_v_pos_v_neg) .v.neg)) ((decl .capacitor_v_pos_v_neg) (~> .v.pos (inline .capacitor_v_pos_v_neg) .v.neg)))"
    );
}

#[test]
fn an_inline_group_name_twice_in_one_arm_is_taken() {
    let src = with_parts(
        "module M {\n    .v: Rail\n    if true {\n        .v.pos ~> 2 x Capacitor ~> .v.neg\n        .v.pos ~> 2 x Capacitor ~> .v.neg\n    }\n}\n",
    );
    assert_eq!(one(&src).1, "05-inline-name-taken");
}

#[test]
fn an_inline_group_whose_name_is_taken() {
    let src = with_parts(
        "module M {\n    .v: Rail\n    .capacitor_v_pos_v_neg: Pin\n    .v.pos ~> 2 x Capacitor ~> .v.neg\n}\n",
    );
    assert_eq!(one(&src).1, "05-inline-name-taken");
}

#[test]
fn a_chain_through_a_generic_needs_the_generics_dc_statement() {
    let src = with_parts(
        "generic Tvs {\n    .a: Pin\n    .b: Pin\n}\nmodule M {\n    .v: Rail\n    .t: Tvs\n    .v.pos ~> .t ~> .v.neg\n}\n",
    );
    assert_eq!(
        one(&src).0,
        "`.t` (Tvs) has no DC statement, so a chain cannot pass through it; join its pins with `~`"
    );
}

#[test]
fn unused_lowers_its_paths_at_any_depth() {
    let src = with_parts(&format!("{BUCK}module M {{\n    .reg: Buck\n    unused .reg.ic.fb\n}}\n"));
    let checked = clean(&src);
    assert_eq!(body(&checked.program, "M")[1], "(unused .reg.ic.fb)");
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
fn the_proof_joins_whole_and_by_name() {
    let checked = check_proof();
    let p = &checked.program;
    let b = body(p, "Buck");
    assert!(
        b.iter().any(|s| s
            == "(~ .ic.vin .vin whole (pairs (.ic.vin.pos .vin.pos) (.ic.vin.neg .vin.neg)))"),
        "{b:#?}"
    );
    assert!(
        b.iter()
            .any(|s| s == "(~> .vin.pos .input_cap .vin.neg)"),
        "{b:#?}"
    );
}
