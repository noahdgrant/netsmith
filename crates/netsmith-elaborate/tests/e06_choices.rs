//! Choices and the cache (EP6; 06 4.3.2, 4.5.4; 13 4.4; design 1.3, open questions 11 and
//! 12): the contract view, the open choice points and their candidates, the keys a chosen
//! provider opens, and an `Elaborator` that keeps its layouts and its finished runs. Work is
//! counted through `Work`, never timed.

use netsmith_elaborate::model::{BranchState, Design, InstId, InstKind};
use netsmith_elaborate::{ChoiceKey, Choices, Elaborated, Elaborator, NoFlow, messages, print};
use netsmith_semantics::Checked;
use netsmith_semantics::ids::{DefId, ParamId};

use crate::common::{BOARDS, board, board_with, check_fixtures, def, mine};

/// EP6's rule codes.
const RULES: &[&str] = &["06-not-a-provider"];

const BUCK_OPEN: (&str, &str) = ("src::boards::buck_open", "BuckOpen");

fn open(done: &Elaborated) -> Vec<String> {
    done.open.iter().map(|p| print::key(&p.key)).collect()
}

fn names(checked: &Checked, defs: &[DefId]) -> Vec<String> {
    defs.iter()
        .map(|d| checked.program.def(*d).name.clone())
        .collect()
}

/// The design value of the class of the slot at `path`.
fn design(checked: &Checked, done: &Elaborated, path: &str) -> Design {
    let b = &done.board;
    let slot = (0..b.slots.len())
        .map(netsmith_elaborate::model::SlotId::new)
        .find(|s| messages::slot_path(&checked.program, b, *s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    b.class(b.slot(slot).class).design.clone()
}

fn buck_open() -> (Checked, DefId) {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, BUCK_OPEN.0, BUCK_OPEN.1);
    (checked, unit)
}

/// With no choice, `.reg` is an instance of `BuckConverter` itself, and its key is open with
/// the one provider as its candidate (open question 11).
#[test]
fn an_open_generic_member_is_its_contract() {
    let (checked, done) = board(BUCK_OPEN.0, BUCK_OPEN.1, &Choices::none());
    let reg = done.board.inst(done.board.inst_at("reg").expect("a .reg"));
    assert_eq!(reg.kind, InstKind::Contract);
    let converter = def(&checked, "proof::regulator", "BuckConverter");
    assert_eq!((reg.def, reg.stands_for), (converter, Some(converter)));
    assert_eq!(open(&done), ["reg/Provider"]);
    assert_eq!(done.open[0].generic, converter);
    assert_eq!(names(&checked, &done.open[0].candidates), ["Buck"]);
}

/// Choosing `Buck` opens its type argument, among the providers of its bound (open question
/// 12); choosing that too leaves nothing open.
#[test]
fn a_chosen_module_opens_its_type_argument() {
    let (checked, unit) = buck_open();
    let buck = def(&checked, "proof::regulator", "Buck");
    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    let with_buck = Choices::none().with(ChoiceKey::provider("reg"), buck);
    let done = e.run(&with_buck);
    assert_eq!(open(&done), ["reg/Arg(0)"]);
    assert_eq!(done.open[0].generic, def(&checked, "proof::regulator", "BuckIc"));
    assert_eq!(names(&checked, &done.open[0].candidates), ["Zbuck", "Zbuck2"]);
    let ic = done.board.inst(done.board.inst_at("reg.ic").expect("a .reg.ic"));
    assert_eq!(ic.kind, InstKind::Contract);

    let zbuck2 = def(&checked, "src::parts", "Zbuck2");
    let done = e.run(&with_buck.with(ChoiceKey::arg("reg", ParamId::new(0)), zbuck2));
    assert!(done.open.is_empty(), "{:?}", open(&done));
    let ic = done.board.inst(done.board.inst_at("reg.ic").expect("a .reg.ic"));
    assert_eq!((ic.kind, ic.def), (InstKind::Part, zbuck2));
}

const NESTED: &str = r#"
import src::parts::Zopen

generic Stage {
    .en: Pin input
}

module Wrap provides Stage {
    .z: Zopen
    .en ~ .z.en
}

board Nested {
    .s: Stage
}
"#;

/// A provider's own generic members open keys below it, found as the run goes.
#[test]
fn a_providers_generic_member_opens_a_key_below_it() {
    let (checked, done) = board_with(NESTED, "Nested", &Choices::none());
    assert_eq!(open(&done), ["s/Provider"]);
    assert_eq!(names(&checked, &done.open[0].candidates), ["Wrap"]);

    let wrap = def(&checked, "src::t", "Wrap");
    let chosen = Choices::none().with(ChoiceKey::provider("s"), wrap);
    let unit = def(&checked, "src::t", "Nested");
    let done = netsmith_elaborate::elaborate(&checked, unit, &chosen);
    assert_eq!(open(&done), ["s.z/Provider"]);
    assert_eq!(names(&checked, &done.open[0].candidates), ["Zopen1", "Zopen2"]);
    assert_eq!(done.open[0].generic, def(&checked, "src::parts", "Zopen"));
}

/// A second run with the same choices, or with choices that differ only at keys the run never
/// reached, is the first run, with no new work.
#[test]
fn a_run_with_the_same_choices_does_no_new_work() {
    let (checked, unit) = buck_open();
    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    let first = e.run(&Choices::none());
    let work = e.work();
    assert!(work.instances > 0 && work.statements > 0 && work.layouts > 0);
    assert_eq!(e.run(&Choices::none()), first);
    assert_eq!(e.work(), work, "the same choices: no new work");

    // `reg.ic` is never reached while `.reg` is open.
    let zbuck = def(&checked, "src::parts", "Zbuck");
    let unread = Choices::none().with(ChoiceKey::provider("reg.ic"), zbuck);
    assert_eq!(e.run(&unread), first);
    assert_eq!(e.work(), work, "a pick at a key not reached changes nothing");

    let buck = def(&checked, "proof::regulator", "Buck");
    e.run(&Choices::none().with(ChoiceKey::provider("reg"), buck));
    assert!(e.work().instances > work.instances, "a pick at a key read is a new run");
}

/// A change of provider redoes the run, but only the layouts it has not seen: those of the
/// board, the rails and the other parts are kept. A run again with layouts all kept computes
/// none.
#[test]
fn a_change_of_provider_keeps_the_layouts() {
    let (checked, unit) = buck_open();
    let buck = def(&checked, "proof::regulator", "Buck");
    let ic = ChoiceKey::arg("reg", ParamId::new(0));
    let base = Choices::none().with(ChoiceKey::provider("reg"), buck);
    let zbuck = base.clone().with(ic.clone(), def(&checked, "src::parts", "Zbuck"));
    let zbuck2 = base.with(ic, def(&checked, "src::parts", "Zbuck2"));

    let mut fresh = Elaborator::new(&checked.program, &checked.sources, unit);
    fresh.run(&zbuck2);
    let alone = fresh.work();

    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    e.run(&zbuck);
    let before = e.work();
    e.run(&zbuck2);
    let after = e.work();
    println!(
        "layouts: Zbuck2 alone {}, after Zbuck {}",
        alone.layouts,
        after.layouts - before.layouts
    );
    assert_eq!(after.instances - before.instances, alone.instances, "the run is redone");
    assert!(
        after.layouts - before.layouts < alone.layouts,
        "the layouts Zbuck's run made are kept"
    );

    // The tree again, outside the cache of runs: every layout is kept.
    e.statements_with(&zbuck, &NoFlow);
    assert_eq!(e.work().layouts, after.layouts);
    assert!(e.work().instances > after.instances);
}

/// In the contract view what needs the inside of an open generic waits for its key: the
/// contract's values, and a condition that reads one.
#[test]
fn the_contract_view_leaves_its_inside_pending() {
    let (checked, unit) = buck_open();
    let done = netsmith_elaborate::elaborate(&checked, unit, &Choices::none());
    let reg = ChoiceKey::provider("reg");
    assert_eq!(
        design(&checked, &done, ".reg.output_ripple"),
        Design::Pending(vec![reg.clone()])
    );
    // The board states it: known whatever the provider.
    assert!(matches!(design(&checked, &done, ".reg.vout.voltage"), Design::Known(_)));

    let buck = def(&checked, "proof::regulator", "Buck");
    let done = netsmith_elaborate::elaborate(
        &checked,
        unit,
        &Choices::none().with(ChoiceKey::provider("reg"), buck),
    );
    assert_eq!(
        design(&checked, &done, ".reg.ic.vref"),
        Design::Pending(vec![ChoiceKey::arg("reg", ParamId::new(0))])
    );
    // Buck's own default is not the IC's to state.
    assert!(matches!(design(&checked, &done, ".reg.voltage_margin"), Design::Known(_)));

    let src = r#"
import proof::sources::Rail
import proof::regulator::BuckConverter

board Waits {
    .input: Rail { .voltage &= 12V +/- 10% }
    .reg: BuckConverter { .vout.voltage &= 3.3V +/- 3% }
    .input ~ .reg.vin
    .n: Number
    if .reg.output_ripple <= 10mV {
        .n &= 1
    }
}
"#;
    let (_, done) = board_with(src, "Waits", &Choices::none());
    let states: Vec<&BranchState> = done
        .board
        .branches
        .iter()
        .filter(|b| b.inst == InstId::BOARD)
        .map(|b| &b.state)
        .collect();
    assert_eq!(states, [&BranchState::Pending(vec![reg])]);
}

/// A pick that does not provide its key's generic is refused: the key stays open (awaiting
/// the owner's review: the spec has no message for it).
#[test]
fn a_pick_that_is_not_a_provider_is_refused() {
    let (checked, unit) = buck_open();
    let resistor = def(&checked, "proof::passive", "Resistor");
    let done = netsmith_elaborate::elaborate(
        &checked,
        unit,
        &Choices::none().with(ChoiceKey::provider("reg"), resistor),
    );
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.reg` is a BuckConverter, and Resistor does not provide it".to_string(),
            "06-not-a-provider"
        )]
    );
    assert_eq!(open(&done), ["reg/Provider"]);
    assert_eq!(
        done.board.inst(done.board.inst_at("reg").expect("a .reg")).kind,
        InstKind::Contract
    );

    let buck = def(&checked, "proof::regulator", "Buck");
    let done = netsmith_elaborate::elaborate(
        &checked,
        unit,
        &Choices::none()
            .with(ChoiceKey::provider("reg"), buck)
            .with(ChoiceKey::arg("reg", ParamId::new(0)), resistor),
    );
    assert_eq!(
        mine(&done, RULES),
        [(
            "`.reg` takes a type argument that provides BuckIc, and Resistor does not".to_string(),
            "06-not-a-provider"
        )]
    );
    assert_eq!(open(&done), ["reg/Arg(0)"]);
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    for (module, name) in BOARDS {
        let unit = def(&checked, module, name);
        let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
        let done = e.run(&Choices::none());
        assert!(mine(&done, RULES).is_empty(), "{name}: {:?}", mine(&done, RULES));
        // Every first candidate of every point reached, chosen: still quiet.
        let mut choices = Choices::none();
        let mut done = done;
        while let Some(p) = done.open.first() {
            assert!(!choices.picks.contains_key(&p.key), "{name}: a key chosen stays open");
            choices = choices.with(p.key.clone(), p.candidates[0]);
            done = e.run(&choices);
            assert!(mine(&done, RULES).is_empty(), "{name}: {:?}", mine(&done, RULES));
        }
    }
}

/// A group of generics is one choice, and so are its members' type arguments and the
/// generics inside its members: the members are one part (02 rule 5; finding 6).
#[test]
fn a_groups_members_share_their_choices_at_every_depth() {
    let src = "\
import proof::regulator::{BuckConverter, Buck}
import src::parts::Zopen

module Holder {
    .z: Zopen
}

board T {
    .regs: 2 x BuckConverter
    .hs: 1..3 x Holder
}
";
    let checked = crate::common::with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let unit = def(&checked, "src::t", "T");
    let buck = def(&checked, "proof::regulator", "Buck");
    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    let done = e.run(&Choices::none().with(ChoiceKey::provider("regs"), buck));
    assert_eq!(open(&done), ["regs/Arg(0)", "hs.z/Provider"]);
    let zbuck = def(&checked, "src::parts", "Zbuck");
    let done = e.run(
        &Choices::none()
            .with(ChoiceKey::provider("regs"), buck)
            .with(ChoiceKey::arg("regs", ParamId::new(0)), zbuck),
    );
    for path in ["regs[0].ic", "regs[1].ic"] {
        let ic = done.board.inst(done.board.inst_at(path).expect(path));
        assert_eq!((ic.kind, ic.def), (InstKind::Part, zbuck), "{path}");
    }
}

/// In the contract view, an optional pin of the open generic may be missing from the
/// provider, and a member in an arm that waits for a choice may be there or not: both wait
/// for the choice, neither is "not given" (findings 20 and 21).
#[test]
fn what_a_provider_may_lack_or_an_open_arm_may_declare_is_pending() {
    let src = "\
import proof::sources::Rail
import proof::regulator::BuckIc
import src::ldo::Enable

generic G {
    .mode: Enable
    .mode ?= Enable::Tied
    match .mode {
        Enable::Tied => { }
        Enable::External => { .x: Voltage }
    }
}

part P provides G {
    .mode &= Enable::External
    .x &= 1V
    order (.mpn) {
        \"P1\"  source \"invented for netsmith's elaboration tests\"
    }
}

part P2 provides G {
    .mode &= Enable::External
    .x &= 1V
    order (.mpn) {
        \"P2\"  source \"invented for netsmith's elaboration tests\"
    }
}

board T {
    .in: Rail
    .ic: BuckIc
    .in ~ .ic.vin
    check given(.ic.en) else warning \"no enable\"
    .w: G
    .y: Voltage
    .y >= .w.x
}
";
    let (checked, done) = board_with(src, "T", &Choices::none());
    let printed = print::board(&checked.program, &done.board);
    let find = |start: &str| -> String {
        printed
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no {start} in {printed}"))
            .to_string()
    };
    assert!(
        find("(check .").contains("(pending ic/Provider)"),
        "{}",
        find("(check .")
    );
    assert!(
        find("(dc .ic ").contains("(enable (pending ic/Provider))"),
        "{}",
        find("(dc .ic ")
    );
    assert!(
        printed.contains("(relation @0 . (>= .y (pending w/Provider)))"),
        "{printed}"
    );
}

/// A lone part provider is no choice (`choices.rs`; every family is a generic, the owner's
/// decision of 2026-12-24): `.r: Resistor`, whose one provider is std's catalog part, is that
/// part, with the generic's defaults, and no key is open. A project's own part that provides
/// `Resistor` makes it a choice, with both candidates.
#[test]
fn a_lone_part_provider_is_no_choice() {
    let lone = "import proof::passive::Resistor\n\nboard T {\n    .r: Resistor\n}\n";
    let (checked, done) = board_with(lone, "T", &Choices::none());
    assert!(done.open.is_empty(), "{:?}", open(&done));
    let catalog = def(&checked, "proof::passive", "CatalogResistor");
    let r = done.board.inst(done.board.inst_at("r").expect("r"));
    assert_eq!((r.kind, r.def), (InstKind::Part, catalog));
    assert_eq!(
        design(&checked, &done, ".r.designator"),
        Design::Known(netsmith_semantics::ir::Value::Text("R".into()))
    );

    let two = format!(
        "{lone}
/// A four-pad shunt. Invented.
part Shunt provides Resistor {{
    pins {{
        .a  passive  \"1\"  \"1\"
        .b  passive  \"2\"  \"2\"
    }}
    order (.mpn, .resistance, .max_power) {{
        \"SHUNT-10M\" 10mohm +/- 1% 1W  source \"invented for netsmith's elaboration tests\"
    }}
}}
"
    );
    let (checked, done) = board_with(&two, "T", &Choices::none());
    assert_eq!(open(&done), ["r/Provider"]);
    assert_eq!(
        names(&checked, &done.open[0].candidates),
        ["CatalogResistor", "Shunt"]
    );
}
