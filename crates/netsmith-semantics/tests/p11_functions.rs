//! User functions (page 11, 4.5; WP9): signatures and bodies, purity, recursion, and the
//! types of arguments and results at the declaration and at each call.
//!
//! Beyond the table (awaiting the owner's review): the messages of a question in a function,
//! a result of the wrong type, a call with the wrong number or type of values, and a
//! parameter named twice.

use netsmith_semantics::ir::{Stmt, TExpr, TExprKind, Ty};
use netsmith_semantics::{Checked, ModulePath, Options, SourceFile, SourceSet, check};

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &[
    "11-function-member",
    "11-function-question",
    "11-function-recursion",
    "11-function-result",
    "11-function-arguments",
    "11-parameter-twice",
];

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
    let all = mine(&checked);
    assert_eq!(all.len(), 1, "{}", checked.render());
    all.into_iter().next().expect("one")
}

fn quiet(src: &str) -> Checked {
    let checked = fragment(src);
    assert!(mine(&checked).is_empty(), "{}", checked.render());
    checked
}

const PARALLEL: &str = "fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)\n";

// ---------------------------------------------------------------------------------------------
// The table's rows
// ---------------------------------------------------------------------------------------------

#[test]
fn a_function_that_reads_a_member() {
    assert_eq!(
        one("fn f(): Voltage = .vin.voltage"),
        (
            "a function reads only its arguments; pass .vin.voltage as one".to_string(),
            "11-function-member"
        )
    );
}

#[test]
fn a_function_that_calls_itself() {
    assert_eq!(
        one("fn f(x: Number): Number = f(x)"),
        (
            "`f` calls itself; a function is a formula, not a loop".to_string(),
            "11-function-recursion"
        )
    );
}

#[test]
fn a_function_that_calls_itself_through_another_is_one_error() {
    let src = "fn f(x: Number): Number = g(x)\nfn g(x: Number): Number = h(x) + 1\nfn h(x: Number): Number = f(x)\n";
    let checked = fragment(src);
    let all = mine(&checked);
    assert_eq!(
        all,
        vec![(
            "`f` calls itself; a function is a formula, not a loop".to_string(),
            "11-function-recursion"
        )],
        "{}",
        checked.render()
    );
    let d = checked
        .diagnostics
        .iter()
        .find(|d| d.rule == "11-function-recursion")
        .expect("one");
    let notes: Vec<&str> = d.related.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(notes, ["and `g` calls `h`", "and `h` calls `f`"]);
}

#[test]
fn functions_that_call_others_without_a_loop_are_quiet() {
    quiet(&format!(
        "{PARALLEL}fn three(a: Resistance, b: Resistance, c: Resistance): Resistance = parallel(parallel(a, b), c)\n"
    ));
}

// ---------------------------------------------------------------------------------------------
// Purity beyond the table
// ---------------------------------------------------------------------------------------------

#[test]
fn a_function_that_asks_a_question() {
    assert_eq!(
        one("fn f(a: Pin, b: Pin): Voltage = voltage(a, b)"),
        (
            "a function asks no question about the circuit; pass voltage(a, b) as one".to_string(),
            "11-function-question"
        )
    );
}

#[test]
fn a_function_reads_the_members_of_an_argument_and_aggregates_over_a_set() {
    let src = "generic Cap {\n    .capacitance: Capacitance\n}\n\
               fn total(cs: 1.. x Cap): Capacitance = sum(c in cs: c.capacitance)\n\
               fn one_cap(c: Cap): Capacitance = c.capacitance\n";
    let checked = quiet(src);
    assert!(checked.is_ok(), "{}", checked.render());
    let total = checked
        .program
        .fns
        .iter()
        .find(|f| f.name == "total")
        .expect("total");
    // The parameter, then the aggregate's binder: recorded with the function.
    let names: Vec<&str> = total.binders.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["cs", "c"]);
    let Some(TExpr {
        kind: TExprKind::Aggregate { binder, .. },
        ..
    }) = &total.body
    else {
        panic!("an aggregate: {:?}", total.body);
    };
    assert_eq!(binder.index(), 1);
}

#[test]
fn a_bare_name_that_is_not_a_parameter_is_reported_once() {
    let checked = fragment("fn f(a: Number): Number = b");
    assert!(mine(&checked).is_empty(), "{}", checked.render());
    assert_eq!(
        checked
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        ["`b` is not a parameter of this function"]
    );
}

// ---------------------------------------------------------------------------------------------
// Types at the declaration
// ---------------------------------------------------------------------------------------------

#[test]
fn the_signature_and_the_body_are_typed() {
    let checked = quiet(PARALLEL);
    let f = &checked.program.fns[0];
    assert_eq!(f.binders.len(), 2);
    assert!(matches!(f.ret, Ty::Quantity(_)));
    assert!(matches!(f.binders[0].ty, Ty::Quantity(_)));
    let body = f.body.as_ref().expect("a body");
    assert_eq!(body.ty, f.ret);
}

#[test]
fn a_formula_of_another_type_than_the_result() {
    assert_eq!(
        one("fn tau(r: Resistance, c: Capacitance): Time = r"),
        (
            "`tau` gives a Time, and its formula is a Resistance".to_string(),
            "11-function-result"
        )
    );
}

#[test]
fn a_parameter_named_twice() {
    assert_eq!(
        one("fn f(a: Number, a: Number): Number = a"),
        (
            "`a` is already a parameter of `f`".to_string(),
            "11-parameter-twice"
        )
    );
}

// ---------------------------------------------------------------------------------------------
// Types at each call
// ---------------------------------------------------------------------------------------------

fn relation_right(checked: &Checked) -> &TExpr {
    let def = checked
        .program
        .defs
        .iter()
        .find(|d| d.name == "Example")
        .expect("Example");
    def.body
        .iter()
        .find_map(|s| match s {
            Stmt::Relation(r) => Some(&r.right),
            _ => None,
        })
        .expect("a relation")
}

#[test]
fn a_call_is_typed_by_the_result() {
    let checked = quiet(&format!(
        "{PARALLEL}.r1: Resistance\n.r2: Resistance\n.r: Resistance\n.r == parallel(.r1, .r2)\n"
    ));
    assert!(checked.is_ok(), "{}", checked.render());
    let right = relation_right(&checked);
    assert!(matches!(right.kind, TExprKind::Call(..)), "{right:?}");
    assert!(matches!(right.ty, Ty::Quantity(_)));
}

#[test]
fn a_call_with_a_value_of_the_wrong_type() {
    assert_eq!(
        one(&format!(
            "{PARALLEL}.r1: Resistance\n.v: Voltage\n.r: Resistance\n.r == parallel(.r1, .v)\n"
        )),
        (
            "`parallel` takes a Resistance for `b`, and this is a Voltage".to_string(),
            "11-function-arguments"
        )
    );
}

#[test]
fn a_call_with_the_wrong_number_of_values() {
    assert_eq!(
        one(&format!("{PARALLEL}.r1: Resistance\n.r: Resistance\n.r == parallel(.r1)\n")),
        (
            "`parallel` takes 2 values, and this has 1".to_string(),
            "11-function-arguments"
        )
    );
}

#[test]
fn a_part_is_given_where_its_generic_is_wanted() {
    let src = "generic Cap {\n    .capacitance: Capacitance\n}\n\
               module Ceramic provides Cap {\n    .capacitance: Capacitance\n}\n\
               fn cap_of(c: Cap): Capacitance = c.capacitance\n\
               .c1: Ceramic\n.total: Capacitance\n.total == cap_of(.c1)\n";
    quiet(src);
}

#[test]
fn a_function_of_another_file_is_called_when_imported() {
    let mut set = SourceSet::default();
    for (path, text) in [
        ("src::maths", PARALLEL),
        (
            "src::board",
            "import src::maths::parallel\nmodule M {\n    .a: Resistance\n    .b: Resistance\n    .r: Resistance\n    .r == parallel(.a, .b)\n}\n",
        ),
        (
            "src::other",
            "module N {\n    .a: Resistance\n    .r: Resistance\n    .r == parallel(.a, .a)\n}\n",
        ),
    ] {
        set.modules.insert(
            ModulePath::parse(path),
            SourceFile {
                name: format!("{}.nsm", path.replace("::", "/")),
                text: text.to_string(),
            },
        );
    }
    let checked = check(&set, &Options::default());
    assert!(mine(&checked).is_empty(), "{}", checked.render());
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["`parallel` is not imported; it is in `src::maths`"],
        "{}",
        checked.render()
    );
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(mine(&checked).is_empty(), "{}", checked.render());
}
