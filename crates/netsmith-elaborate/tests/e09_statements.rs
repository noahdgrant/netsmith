//! The instantiated statements (EP4; pages 04, 09, 10 4.2, 11 4.5, 14 4.1): relations with
//! their guards, aggregates over groups with their tails, `for`, inlined functions, checks
//! with `{self}`, accepts, cases and orders, with the branches decided by a fixed oracle.

use netsmith_elaborate::model::{
    Board, BranchState, Design, IExpr, IPiece, IRelation, InstId, SlotId,
};
use netsmith_elaborate::{Choices, Elaborated, Elaborator, NoFlow, Oracle, messages, print};
use netsmith_semantics::Checked;
use netsmith_semantics::ids::{BranchId, DefId};
use netsmith_semantics::ir::{AggKind, Program, RelOp};

use crate::common::{BOARDS, check_fixtures, def, with};

/// An oracle with fixed answers: branches by the instance's path, the definition's name and
/// the branch's index. Everything else is undecided.
struct Fixed<'p> {
    program: &'p Program,
    branches: Vec<(&'static str, &'static str, usize, BranchState)>,
}

impl Oracle for Fixed<'_> {
    fn branch(&self, board: &Board, inst: InstId, def: DefId, branch: BranchId) -> BranchState {
        let path = board.inst(inst).path.dotted();
        let name = &self.program.def(def).name;
        self.branches
            .iter()
            .find(|(p, d, b, _)| *p == path && d == name && *b == branch.index())
            .map_or(BranchState::Undecided, |(_, _, _, s)| s.clone())
    }

    fn value(&self, _: &Board, _: SlotId) -> Design {
        Design::Either
    }
}

/// The statements of `name` in `module`, the branches decided by `oracle`.
fn statements(checked: &Checked, module: &str, name: &str, oracle: &dyn Oracle) -> Elaborated {
    let unit = def(checked, module, name);
    Elaborator::new(&checked.program, &checked.sources, unit)
        .statements_with(&Choices::none(), oracle)
}

fn buck(checked: &Checked, oracle: &dyn Oracle) -> Elaborated {
    statements(checked, "src::boards::buck", "BuckSupply", oracle)
}

/// The relations whose source text is `text`.
fn written<'a>(done: &'a Elaborated, text: &str) -> Vec<&'a IRelation> {
    done.board
        .relations
        .iter()
        .filter(|r| r.written.text == text)
        .collect()
}

fn show(checked: &Checked, done: &Elaborated, e: &IExpr) -> String {
    print::expr(&checked.program, &done.board, e)
}

#[test]
fn a_sum_over_a_group_has_a_term_per_member_and_the_tail() {
    let checked = check_fixtures();
    let done = buck(&checked, &NoFlow);
    let r = written(
        &done,
        "sum(c in .output_cap: c.effective_capacitance) >= .ic.min_output_capacitance",
    );
    assert_eq!(r.len(), 1);
    let IExpr::Agg { kind, terms, tail } = &r[0].left else {
        panic!("{:?}", r[0].left)
    };
    assert_eq!(*kind, AggKind::Sum);
    assert_eq!(terms.len(), 1);
    let (mult, body) = tail.as_ref().expect("a tail");
    let [factor] = mult.factors.as_slice() else {
        panic!("{mult:?}")
    };
    assert_eq!(factor.lo, 1);
    assert_eq!(done.board.counts[factor.count.index()].lo, 1);
    assert_eq!(
        show(&checked, &done, body),
        ".reg.output_cap[1..].effective_capacitance"
    );
    assert_eq!(
        show(&checked, &done, &r[0].left),
        "(sum (.reg.output_cap[0].effective_capacitance) (tail #1 1 .reg.output_cap[1..].effective_capacitance))"
    );
    // `count(.output_cap)` counts the explicit member and the tail.
    let ripple = written(&done, ".output_ripple == .ripple / (8 * .ic.fsw * sum(c in .output_cap: c.effective_capacitance))\n        + .ripple * (.output_esr else 0ohm) / count(.output_cap)");
    assert_eq!(ripple.len(), 1);
    assert!(
        show(&checked, &done, &ripple[0].right).contains("(count (true) (tail #1 1 true))"),
        "{}",
        show(&checked, &done, &ripple[0].right)
    );
}

#[test]
fn a_for_over_a_group_gives_a_relation_per_member_and_one_for_the_tail() {
    let checked = check_fixtures();
    let done = buck(&checked, &NoFlow);
    let r = written(&done, "c.max_voltage >= max(.vin.peak) * .voltage_margin");
    let lefts: Vec<String> = r.iter().map(|r| show(&checked, &done, &r.left)).collect();
    assert_eq!(
        lefts,
        [
            ".reg.input_cap[0].max_voltage",
            ".reg.input_cap[1..].max_voltage"
        ]
    );
    assert!(r.iter().all(|r| r.op == RelOp::AtLeast && r.guard.is_none()));
    assert_eq!(done.board.inst(r[0].written.scope).path.dotted(), ".reg");
}

#[test]
fn a_relation_in_an_arm_the_flow_leaves_open_is_guarded() {
    let checked = check_fixtures();
    let p = &checked.program;
    let text = ".reverse_drop ?= 0.4V..1.2V";

    let open = buck(&checked, &NoFlow);
    let r = written(&open, text);
    assert_eq!(r.len(), 1);
    assert_eq!(
        show(&checked, &open, r[0].guard.as_ref().expect("a guard")),
        "(not .reg.ic.reverse_blocks)"
    );

    let taken = Fixed {
        program: p,
        branches: vec![(".reg.ic", "BuckIc", 0, BranchState::Taken(0))],
    };
    let done = buck(&checked, &taken);
    let r = written(&done, text);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].guard, None, "a taken arm guards nothing");

    let not_taken = Fixed {
        program: p,
        branches: vec![(".reg.ic", "BuckIc", 0, BranchState::Taken(1))],
    };
    assert!(written(&buck(&checked, &not_taken), text).is_empty());
}

#[test]
fn a_match_arm_left_open_is_guarded_by_its_variants() {
    let src = "\
enum Mode {
    Low
    High
}

board M {
    .mode: Mode
    .v: Voltage
    match .mode {
        Mode::Low => { .v <= 1V }
        Mode::High => { .v <= 5V }
    }
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "M", &NoFlow);
    let guards: Vec<String> = done
        .board
        .relations
        .iter()
        .map(|r| show(&checked, &done, r.guard.as_ref().expect("a guard")))
        .collect();
    assert_eq!(
        guards,
        [
            "(match .mode ((0) true) ((1) false))",
            "(match .mode ((0) false) ((1) true))"
        ]
    );
}

#[test]
fn a_function_is_inlined_and_a_field_is_a_match_over_the_variants() {
    let src = "\
import proof::passive::Capacitor

fn twice(x: Voltage): Voltage = 2 * x
fn margin(a: Voltage, b: Voltage): Voltage = twice(a) - b

board F {
    .c: Capacitor
    .v: Voltage
    .v == margin(.c.max_voltage, 1V)
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "F", &NoFlow);
    let r = written(&done, ".v == margin(.c.max_voltage, 1V)");
    assert_eq!(r.len(), 1);
    assert_eq!(show(&checked, &done, &r[0].right), "(- (* 2 .c.max_voltage) 1)");

    // `Capacitor`'s `.temp_min ?= .dielectric.temp_min`: C0G, X5R, X7R.
    let r = written(&done, ".temp_min ?= .dielectric.temp_min");
    assert_eq!(r.len(), 1);
    assert_eq!(
        show(&checked, &done, &r[0].right),
        "(match .c.dielectric ((0) 218.15) ((1) 218.15) ((2) 218.15))"
    );
    assert_eq!(
        show(&checked, &done, r[0].guard.as_ref().expect("a guard")),
        "(given .c.dielectric)"
    );
}

#[test]
fn a_relation_through_a_group_that_waits_is_not_evaluated() {
    let src = "\
board W {
    .n: Number
    .vals: .n x Voltage
    sum(v in .vals: v) <= 5V
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "W", &NoFlow);
    assert!(written(&done, "sum(v in .vals: v) <= 5V").is_empty());
    let printed = print::board(&checked.program, &done.board);
    assert!(
        printed.contains("(not-evaluated . (count .n))"),
        "{printed}"
    );
}

#[test]
fn parts_checks_run_at_every_part_with_self_its_path() {
    let checked = check_fixtures();
    let p = &checked.program;
    let done = buck(&checked, &NoFlow);
    let inductor = done.board.inst_at("reg.inductor").unwrap();
    let checks: Vec<_> = done
        .board
        .checks
        .iter()
        .filter(|c| c.inst == inductor)
        .collect();
    assert_eq!(checks.len(), 5);
    assert!(checks.iter().all(|c| p.def(c.def).name == "Part"));
    assert_eq!(
        messages::self_path(p, &done.board, checks[0].inst),
        "BuckSupply.reg.inductor"
    );
    let IPiece::SelfPath(path) = &checks[0].message[0] else {
        panic!("{:?}", checks[0].message)
    };
    assert_eq!(path.dotted(), ".reg.inductor");
    assert_eq!(
        show(&checked, &done, &checks[0].cond),
        "(>= .reg.inductor.temp_max .reg.inductor.temp_min)"
    );
    assert_eq!(
        show(&checked, &done, checks[0].guard.as_ref().expect("a guard")),
        "(and (given .reg.inductor.temp_min) (given .reg.inductor.temp_max))"
    );
    // The tail's part has them too.
    let tail = done.board.inst_at("reg.output_cap[1..]").unwrap();
    assert!(done.board.checks.iter().any(|c| c.inst == tail));
}

#[test]
fn an_accept_names_the_check_instances_it_accepts() {
    let src = "\
generic G {
    .f: Frequency
    check margin: .f <= 1Hz else warning \"{self} is fast\"
}

part P provides G {
    .a: Pin passive
    check other: .f >= 0Hz else warning \"{self} is negative\"
    order (.mpn) {
        \"P-1\"  source \"invented for netsmith's elaboration tests\"
    }
}

board A {
    .p: P
    .q: P
    accept .p.margin \"checked by hand\"
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "A", &NoFlow);
    assert_eq!(done.board.accepts.len(), 1);
    let a = &done.board.accepts[0];
    assert_eq!(a.reason, "checked by hand");
    let named: Vec<(String, String)> = a
        .checks
        .iter()
        .map(|c| {
            let c = &done.board.checks[c.index()];
            (
                done.board.inst(c.inst).path.dotted(),
                checked.program.def(c.def).name.clone(),
            )
        })
        .collect();
    // `.p`'s check named `margin`, which its generic declares; none of `.q`'s.
    assert_eq!(named, [(".p".to_string(), "G".to_string())]);
}

#[test]
fn a_cases_narrowing_is_kept_out_of_the_base() {
    let checked = check_fixtures();
    let done = statements(&checked, "src::boards::sensor_node", "SensorNode", &NoFlow);
    assert_eq!(done.board.cases.len(), 1);
    let case = &done.board.cases[0];
    assert_eq!(case.name, "unplugged");
    assert_eq!(case.narrowings.len(), 1);
    let r = &done.board.relations[case.narrowings[0].index()];
    assert_eq!(r.case.map(|c| c.index()), Some(0));
    assert_eq!(r.op, RelOp::Narrow);
    assert_eq!(show(&checked, &done, &r.left), ".jack.on");
    // No relation of the base states it.
    let base: Vec<_> = done
        .board
        .relations
        .iter()
        .filter(|r| r.case.is_none() && show(&checked, &done, &r.left) == ".jack.on")
        .map(|r| r.op)
        .collect();
    assert_eq!(base, [RelOp::Default], "only `Zjack`'s `.on ?= true`");
}

#[test]
fn a_groups_order_covers_every_member() {
    let checked = check_fixtures();
    let done = buck(&checked, &NoFlow);
    let printed = print::board(&checked.program, &done.board);
    let orders: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(order "))
        .collect();
    let insts: Vec<&str> = orders
        .iter()
        .map(|l| &l["(order (".len()..l.find(')').unwrap()])
        .collect();
    assert_eq!(
        insts,
        [
            ".reg.ic",
            ".reg.ic.cboot",
            ".reg.divider.rtop",
            ".reg.divider.rbottom",
            ".reg.inductor",
            ".reg.input_cap[0] .reg.input_cap[1..]",
            ".reg.output_cap[0] .reg.output_cap[1..]",
        ]
    );
    assert!(
        orders[0].starts_with("(order (.reg.ic) Zbuck inline (.reg.ic.mpn .reg.ic.package)"),
        "{}",
        orders[0]
    );
    assert!(
        orders[6].contains("Capacitor (catalog \"capacitor\") (.reg.output_cap[0].mpn "),
        "{}",
        orders[6]
    );
    // Every member's column slots, each a column of the order (finding 15).
    assert!(
        orders[6].contains(") (.reg.output_cap[1..].mpn "),
        "{}",
        orders[6]
    );
    let (_, done) = crate::common::board("src::boards::buck", "BuckSupply", &Choices::none());
    let order = &done.board.orders[6];
    assert_eq!(order.columns.len(), order.insts.len());
    for (k, row) in order.columns.iter().enumerate() {
        for slot in row.iter().flatten() {
            let class = done.board.class(done.board.slot(*slot).class);
            assert_eq!(class.from_order.map(|o| o.index()), Some(6), "member {k}");
        }
    }
}

#[test]
fn a_pin_in_some_packages_only_is_listed_with_its_order() {
    let src = "\
import proof::sources::Rail
import src::parts::Ldo9

board L {
    .u: Ldo9
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "L", &NoFlow);
    let printed = print::board(&checked.program, &done.board);
    let order = printed
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("(order (.u)"))
        .expect("an order");
    assert!(
        order.contains(" (only .u.sense \"DFN-8-EP\"))"),
        "{order}"
    );
}

/// EP4 reports nothing of its own; on the fixtures, building the statements adds no
/// diagnostic to the tree's.
#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for (module, name) in BOARDS {
        let done = statements(&checked, module, name, &NoFlow);
        assert!(done.diagnostics.is_empty(), "{name}: {:#?}", done.diagnostics);
    }
}

/// A function's parameter read through a field (`d.temp_min` of a `Dielectric`) is the field
/// of the argument: of a member, a match over its variants; of a variant, its value.
#[test]
fn a_function_reads_a_field_of_its_parameter() {
    let src = "\
import proof::passive::Dielectric

fn low(d: Dielectric): Temperature = d.temp_min

board F {
    .d: Dielectric
    .t: Temperature
    .t == low(.d)
    .u: Temperature
    .u == low(Dielectric::X5R)
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "F", &NoFlow);
    let r = written(&done, ".t == low(.d)");
    assert_eq!(
        show(&checked, &done, &r[0].right),
        "(match .d ((0) 218.15) ((1) 218.15) ((2) 218.15))"
    );
    let r = written(&done, ".u == low(Dielectric::X5R)");
    assert_eq!(show(&checked, &done, &r[0].right), "218.15");
}

#[test]
fn an_aggregate_over_a_group_of_values_or_pins_keeps_its_tail() {
    let src = "\
import proof::sources::Rail
import proof::passive::Capacitor

module Stage {
    .v: Rail
    .caps: 1..3 x Capacitor
    .v.pos ~> .caps ~> .v.neg
}

board T {
    .v: 1..4 x Voltage
    .p: 1..4 x Pin
    .w: 2..4 x Voltage
    .stages: 1..4 x Stage
    .total: Voltage
    .total == sum(x in .v: x)
    .n: Number
    .n == count(x in .p: true)
    .m: Voltage
    .m == min(x in .v: x)
    .k: Number
    .k == count(.w)
    .c: Capacitance
    .c == sum(s in .stages: sum(c in s.caps: c.capacitance))
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "T", &NoFlow);
    let right = |text: &str| {
        let r = written(&done, text);
        assert_eq!(r.len(), 1, "{text}");
        show(&checked, &done, &r[0].right)
    };
    assert_eq!(right(".total == sum(x in .v: x)"), "(sum (.v[0]) (tail #0 1 .v[1..]))");
    assert_eq!(right(".n == count(x in .p: true)"), "(count (true) (tail #1 1 true))");
    assert_eq!(right(".m == min(x in .v: x)"), "(min (.v[0]) (tail #0 1 .v[1..]))");
    assert_eq!(
        right(".k == count(.w)"),
        "(count (true true) (tail #2 2 true))"
    );
    // A tail inside a tail: the inner sum is of one stage, its tail the inner group's own.
    assert_eq!(
        right(".c == sum(s in .stages: sum(c in s.caps: c.capacitance))"),
        "(sum ((sum (.stages[0].caps[0].capacitance) (tail #4 1 .stages[0].caps[1..].capacitance))) \
         (tail #3 1 (sum (.stages[1..].caps[0].capacitance) (tail #5 1 .stages[1..].caps[1..].capacitance))))"
    );
}

/// A statement waits for an index the flow does not give, labelled as an index; and for a
/// count of a group in a module, read where the group is (finding 10).
#[test]
fn a_statement_waits_for_an_index_or_a_count_by_what_it_is() {
    let src = "\
module M {
    .n: Number
    .vals: .n x Voltage
}

board W {
    .i: Number
    .vs: 4 x Voltage
    .x: Voltage
    .x == .vs[.i]
    .m: M
    .y: Voltage
    .y == .m.vals[0]
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "W", &NoFlow);
    let printed = print::board(&checked.program, &done.board);
    // The board's last line closes the board too.
    let waits: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(not-evaluated"))
        .map(|l| if l.matches(')').count() > l.matches('(').count() { &l[..l.len() - 1] } else { l })
        .collect();
    assert_eq!(
        waits,
        [
            "(not-evaluated .m (count .m.n))",
            "(not-evaluated . (index .i))",
            "(not-evaluated . (count .m.n))",
        ],
        "{printed}"
    );
}

/// An `accept` in an arm the flow leaves to the solver accepts only under its arm's
/// condition (finding 5).
#[test]
fn an_accept_in_an_open_arm_is_guarded() {
    let src = "\
module M {
    .x: Voltage
    check low: .x <= 3V else warning \"x is high\"
}
board T {
    .m: M
    .b: Bool
    if .b {
        accept .m.low \"reviewed\"
    }
    accept .m.low \"always\"
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "T", &NoFlow);
    let printed = print::board(&checked.program, &done.board);
    let accepts: Vec<&str> = printed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(accept"))
        .collect();
    assert_eq!(
        accepts,
        [
            // `!0` is `Board`'s note on a board with no environment (06 4.6.5).
            "(accept (!1) (guard .b) \"reviewed\")",
            "(accept (!1) \"always\"))"
        ],
        "{printed}"
    );
}

/// Each system board's case names its instance and its board (finding 18).
#[test]
fn a_case_names_its_instance_and_its_board() {
    let src = "\
import proof::sources::Rail

board A {
    .s: Rail
    .on: Bool
    case backup { .on &= false }
}
system S {
    .a: A
    .b: A
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "S", &NoFlow);
    let cases: Vec<(String, String, String)> = done
        .board
        .cases
        .iter()
        .map(|c| {
            (
                c.name.clone(),
                done.board.inst(c.inst).path.dotted(),
                done.board.inst(c.board).path.dotted(),
            )
        })
        .collect();
    assert_eq!(
        cases,
        [
            ("backup".to_string(), ".a".to_string(), ".a".to_string()),
            ("backup".to_string(), ".b".to_string(), ".b".to_string()),
        ]
    );
}
