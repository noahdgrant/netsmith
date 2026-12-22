//! `Join::interfaces`: the interfaces a join joins whole, for elaboration's shared values (05
//! 4.2.2) and `ends` (10 4.3.5). Elaboration's design, 1.5 item 1.

use netsmith_semantics::ir::{Join, Place, Program, Step, Stmt};
use netsmith_semantics::source::ModulePath;

use crate::common::{check_proof, proof, proof_options};

/// A place's member names, `.ic.vin`.
fn text(program: &Program, place: &Place) -> String {
    place
        .steps
        .iter()
        .map(|s| match s {
            Step::Member(d, m) => format!(".{}", program.member(*d, *m).name),
            Step::Field(..) => ".<field>".to_string(),
            Step::Index(_) => "[i]".to_string(),
        })
        .collect()
}

/// The joins of a definition's body, by their two sides as text.
fn joins<'p>(program: &'p Program, module: &str, name: &str) -> Vec<(String, String, &'p Join)> {
    let def = program
        .def_named(&ModulePath::parse(module), name)
        .unwrap_or_else(|| panic!("no {name} in {module}"));
    program
        .def(def)
        .body
        .iter()
        .filter_map(|s| match s {
            Stmt::Join(j) => Some((text(program, &j.left), text(program, &j.right), j)),
            _ => None,
        })
        .collect()
}

fn pairs(program: &Program, list: &[(Place, Place)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(l, r)| (text(program, l), text(program, r)))
        .collect()
}

#[test]
fn bucks_rail_join_has_one_interface_pair() {
    let checked = check_proof();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let all = joins(p, "proof::regulator", "Buck");
    let (_, _, join) = all
        .iter()
        .find(|(l, r, _)| l == ".ic.vin" && r == ".vin")
        .expect("Buck joins .ic.vin ~ .vin");
    assert!(join.whole);
    assert_eq!(
        pairs(p, &join.interfaces),
        [(".ic.vin".to_string(), ".vin".to_string())]
    );
    assert_eq!(
        pairs(p, &join.pairs),
        [
            (".ic.vin.pos".to_string(), ".vin.pos".to_string()),
            (".ic.vin.neg".to_string(), ".vin.neg".to_string())
        ]
    );
    // A pin join holds no interface.
    let (_, _, pin) = all
        .iter()
        .find(|(l, r, _)| l == ".divider.top" && r == ".vout.pos")
        .expect("Buck joins .divider.top ~ .vout.pos");
    assert!(pin.interfaces.is_empty());
}

/// An `own` member of interface type is left out (05 4.2.2), and a join by name records the
/// same-kind interfaces it meets.
#[test]
fn a_join_records_interfaces_at_depth_less_own_and_by_name() {
    let src = r#"
import proof::sources::Rail
interface Inner {
    .a: Pin passive
}
interface Outer {
    .inner: Inner
    .kept: Inner own
    .b: Pin passive
}
module Hub {
    .x: Outer
    .y: Outer
    .x ~ .y
}
module Port {
    .supply: Rail
    .s: Pin passive
}
module Other {
    .supply: Rail
    .s: Pin passive
}
module Both {
    .p: Port
    .q: Other
    .p ~ .q
}
"#;
    let checked = netsmith_semantics::check_fragment(src, &proof(), &proof_options());
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let example = "example";
    let hub = joins(p, example, "Hub");
    assert_eq!(
        pairs(p, &hub[0].2.interfaces),
        [
            (".x".to_string(), ".y".to_string()),
            (".x.inner".to_string(), ".y.inner".to_string())
        ]
    );
    let both = joins(p, example, "Both");
    assert!(!both[0].2.whole);
    assert_eq!(
        pairs(p, &both[0].2.interfaces),
        [(".p.supply".to_string(), ".q.supply".to_string())]
    );
}
