//! The instance tree and places (EP1; pages 02, 06 4.1.2, 4.4.1, 4.5.4, 07b 2, 12 2; the
//! contract view of design 1.3), with the branches and the counts decided by a fixed oracle.

use netsmith_elaborate::model::{Board, BranchState, Design, InstId, InstKind, SlotId};
use netsmith_elaborate::{ChoiceKey, Choices, Elaborated, Elaborator, NoFlow, Oracle, messages, print};
use netsmith_semantics::consts::ConstRange;
use netsmith_semantics::ids::{BranchId, DefId, ParamId};
use netsmith_semantics::ir::{Program, Value};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, check_fixtures, def, mine, with};

/// EP1's rule codes.
const RULES: &[&str] = &["02-index-past-end", "02-group-count"];

/// An oracle with fixed answers: branches by the instance's path, the definition's name and
/// the branch's index, and values by the slot's path. Everything else is undecided.
struct Fixed<'p> {
    program: &'p Program,
    branches: Vec<(&'static str, &'static str, usize, BranchState)>,
    values: Vec<(&'static str, Value)>,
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

    fn value(&self, board: &Board, slot: SlotId) -> Design {
        let path = messages::slot_path(self.program, board, slot);
        self.values
            .iter()
            .find(|(p, _)| *p == path)
            .map_or(Design::Either, |(_, v)| Design::Known(v.clone()))
    }
}

fn number(n: f64) -> Value {
    Value::Range(ConstRange::single(n))
}

/// The tree of `name` in `module` with `choices`, built with `oracle`.
fn tree(
    checked: &Checked,
    module: &str,
    name: &str,
    choices: &Choices,
    oracle: &dyn Oracle,
) -> Elaborated {
    let unit = def(checked, module, name);
    Elaborator::new(&checked.program, &checked.sources, unit).tree_with(choices, oracle)
}

/// The printed board's lines that start with `what`, less a pin's net: until the nets are
/// built each pin has a net of its own.
fn lines(checked: &Checked, done: &Elaborated, what: &str) -> Vec<String> {
    print::board(&checked.program, &done.board)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(what))
        .map(|l| match (l.starts_with("(pin "), l.find(" (net ")) {
            (true, Some(i)) => {
                let end = i + l[i + 1..].find(')').expect("a net's index closes") + 2;
                format!("{}{}", &l[..i], &l[end..])
            }
            _ => l.to_string(),
        })
        .collect()
}

fn open(done: &Elaborated) -> Vec<String> {
    done.open.iter().map(|p| print::key(&p.key)).collect()
}

#[test]
fn indicator_has_its_three_parts() {
    let checked = check_fixtures();
    let done = tree(&checked, "src::boards::indicator", "Indicator", &Choices::none(), &NoFlow);
    assert_eq!(
        lines(&checked, &done, "(inst"),
        [
            "(inst . Indicator board)",
            "(inst .supply Rail interface)",
            "(inst .led Zled part)",
            "(inst .r1 CatalogResistor part (stands-for Resistor))",
        ]
    );
    assert!(done.open.is_empty());
    // Every pin is a node with its four built-in slots; a part's pins have their rows.
    let pins = lines(&checked, &done, "(pin");
    assert_eq!(
        pins,
        [
            "(pin .supply.pos port)",
            "(pin .supply.neg port)",
            "(pin .led.anode row 0:0)",
            "(pin .led.cathode row 0:1)",
            "(pin .r1.a row 0:0)",
            "(pin .r1.b row 0:1)",
        ]
    );
    let slots = lines(&checked, &done, "(slot .led.anode.");
    assert_eq!(
        slots,
        [
            "(slot .led.anode.net Text (class 33))",
            "(slot .led.anode.current Current (class 34))",
            "(slot .led.anode.pin Pin (class 35))",
            "(slot .led.anode.kind PinKind (class 36))",
        ]
    );
}

#[test]
fn every_part_has_the_slots_of_its_facts() {
    // P3 3.1: a part's height, standoff and pin protrusion are built-in slots, the height and
    // the protrusion optional (unknown when not given), the standoff not.
    let checked = check_fixtures();
    let done = tree(&checked, "src::boards::indicator", "Indicator", &Choices::none(), &NoFlow);
    let facts: Vec<String> = lines(&checked, &done, "(slot .led.")
        .into_iter()
        .filter(|l| ["height", "standoff", "pin_protrusion"].iter().any(|f| l.contains(&format!(".led.{f} "))))
        .map(|l| l.split(" (class").next().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        facts,
        [
            "(slot .led.height Length optional",
            "(slot .led.standoff Length",
            "(slot .led.pin_protrusion Length optional",
        ]
    );
}

/// `Buck<Zbuck>`: `.ic: Ic` is `Zbuck` (06 4.5.4), standing for `BuckIc`, with its `support`
/// capacitor (06 4.1.2); each capacitor group is one explicit member and a tail whose count
/// is a variable 1..8 (02).
#[test]
fn buck_puts_its_type_argument_in() {
    let checked = check_fixtures();
    let done = tree(&checked, "src::boards::buck", "BuckSupply", &Choices::none(), &NoFlow);
    assert_eq!(
        lines(&checked, &done, "(inst"),
        [
            "(inst . BuckSupply board)",
            "(inst .env Commercial interface)",
            "(inst .input Rail interface)",
            "(inst .reg Buck<Zbuck> module (group .input_cap 1 #0 tail) (group .output_cap 1 #1 tail))",
            "(inst .reg.ic Zbuck part (stands-for BuckIc))",
            "(inst .reg.ic.cboot CatalogCapacitor part (stands-for Capacitor) support)",
            "(inst .reg.ic.vin Rail interface)",
            "(inst .reg.ic.sw Rail interface)",
            "(inst .reg.divider FeedbackDivider module)",
            "(inst .reg.divider.rtop CatalogResistor part (stands-for Resistor))",
            "(inst .reg.divider.rbottom CatalogResistor part (stands-for Resistor))",
            "(inst .reg.inductor CatalogInductor part (stands-for Inductor))",
            "(inst .reg.input_cap[0] CatalogCapacitor part (stands-for Capacitor))",
            "(inst .reg.input_cap[1..] CatalogCapacitor part (stands-for Capacitor) (tail #0 1))",
            "(inst .reg.output_cap[0] CatalogCapacitor part (stands-for Capacitor))",
            "(inst .reg.output_cap[1..] CatalogCapacitor part (stands-for Capacitor) (tail #1 1))",
            "(inst .reg.vin Rail interface)",
            "(inst .reg.vout Rail interface)",
            "(inst .out Rail interface)",
        ]
    );
    assert_eq!(
        lines(&checked, &done, "(count"),
        ["(count .reg.input_cap 1..8)", "(count .reg.output_cap 1..8)"]
    );
    assert!(done.open.is_empty(), "{:?}", open(&done));
    // A tail's pins and slots have its multiplicity.
    let tail: Vec<String> = lines(&checked, &done, "(pin .reg.output_cap[1..]");
    assert_eq!(
        tail,
        [
            "(pin .reg.output_cap[1..].a row 0:0 (tail #1 1))",
            "(pin .reg.output_cap[1..].b row 0:1 (tail #1 1))",
        ]
    );
    // `Zbuck`'s pins: a row each, and `.sw.neg`, which `BuckIc` joins to `.vin.neg` inside
    // itself, is left for the nets to make an alias.
    assert_eq!(
        lines(&checked, &done, "(pin .reg.ic."),
        [
            "(pin .reg.ic.cboot.a row 0:0)",
            "(pin .reg.ic.cboot.b row 0:1)",
            "(pin .reg.ic.vin.pos row 0:0)",
            "(pin .reg.ic.vin.neg row 0:1)",
            "(pin .reg.ic.sw.pos row 0:2)",
            "(pin .reg.ic.sw.neg port)",
            "(pin .reg.ic.fb row 0:3)",
            "(pin .reg.ic.en row 0:4)",
            "(pin .reg.ic.bst row 0:5)",
        ]
    );
}

/// The contract view (design 1.3): with no choice `.reg` is `BuckConverter` itself; with
/// `Buck` chosen, its parameter is a choice of its own (open question 12), and with that
/// chosen too the tree is `buck`'s.
#[test]
fn buck_open_is_a_contract_until_chosen() {
    let checked = check_fixtures();
    let p = &checked.program;
    let m = "src::boards::buck_open";
    let done = tree(&checked, m, "BuckOpen", &Choices::none(), &NoFlow);
    assert_eq!(
        lines(&checked, &done, "(inst"),
        [
            "(inst . BuckOpen board)",
            "(inst .env Commercial interface)",
            "(inst .input Rail interface)",
            "(inst .reg BuckConverter contract (stands-for BuckConverter))",
            "(inst .reg.vin Rail interface)",
            "(inst .reg.vout Rail interface)",
            "(inst .out Rail interface)",
        ]
    );
    assert_eq!(open(&done), ["reg/Provider"]);
    let buck = def(&checked, "proof::regulator", "Buck");
    assert_eq!(done.open[0].candidates, [buck]);
    assert!(lines(&checked, &done, "(pin .reg.").iter().all(|l| l.ends_with(" contract)")));

    let with_buck = Choices::none().with(ChoiceKey::provider("reg"), buck);
    let done = tree(&checked, m, "BuckOpen", &with_buck, &NoFlow);
    assert_eq!(open(&done), ["reg/Arg(0)"]);
    let names: Vec<&str> = done.open[0].candidates.iter().map(|d| p.def(*d).name.as_str()).collect();
    assert_eq!(names, ["Zbuck", "Zbuck2"]);
    let insts = lines(&checked, &done, "(inst .reg");
    assert_eq!(
        insts[..2],
        [
            "(inst .reg Buck<T0> module (stands-for BuckConverter) (group .input_cap 1 #0 tail) (group .output_cap 1 #1 tail))",
            "(inst .reg.ic BuckIc contract (stands-for BuckIc))",
        ]
    );

    let zbuck = def(&checked, "src::parts", "Zbuck");
    let both = with_buck.with(ChoiceKey::arg("reg", ParamId::new(0)), zbuck);
    let done = tree(&checked, m, "BuckOpen", &both, &NoFlow);
    assert!(done.open.is_empty());
    let insts = lines(&checked, &done, "(inst .reg");
    assert_eq!(
        insts[..3],
        [
            "(inst .reg Buck<Zbuck> module (stands-for BuckConverter) (group .input_cap 1 #0 tail) (group .output_cap 1 #1 tail))",
            "(inst .reg.ic Zbuck part (stands-for BuckIc))",
            "(inst .reg.ic.cboot CatalogCapacitor part (stands-for Capacitor) support)",
        ]
    );
}

/// An offer is an instance whose pins are lines, less those inside its `own` members (open
/// question 1); a `Pin` offer and a taker are pins that are lines (07b 2).
#[test]
fn offers_and_takers_have_lines() {
    let checked = check_fixtures();
    let done = tree(&checked, "src::boards::sensor_node", "SensorNode", &Choices::none(), &NoFlow);
    let mcu = lines(&checked, &done, "(inst .mcu");
    assert_eq!(
        mcu,
        [
            "(inst .mcu Zmcu part)",
            "(inst .mcu.vdd Rail interface)",
            "(inst .mcu.twim0 I2c offer)",
            "(inst .mcu.twim0.levels Levels interface)",
            "(inst .mcu.twim0.levels.reference Rail interface)",
            "(inst .mcu.twim1 I2c offer)",
            "(inst .mcu.twim1.levels Levels interface)",
            "(inst .mcu.twim1.levels.reference Rail interface)",
        ]
    );
    let pins: Vec<String> = lines(&checked, &done, "(pin")
        .into_iter()
        .filter(|l| l.contains(" line ") || l.contains(".twim0.levels"))
        .collect();
    assert_eq!(
        pins,
        [
            "(pin .mcu.gpio line 0)",
            "(pin .mcu.adc line 1)",
            "(pin .mcu.twim0.sda line 2)",
            "(pin .mcu.twim0.scl line 3)",
            "(pin .mcu.twim0.levels.reference.pos port)",
            "(pin .mcu.twim0.levels.reference.neg port)",
            "(pin .mcu.twim1.sda line 4)",
            "(pin .mcu.twim1.scl line 5)",
            "(pin .status line 6)",
        ]
    );
    let b = &done.board;
    let offers: Vec<(String, Vec<usize>)> = b
        .offers
        .iter()
        .map(|o| {
            let path = messages::member_path(&checked.program, b, o.part, o.member);
            (path, o.lines.iter().map(|l| l.index()).collect())
        })
        .collect();
    assert_eq!(
        offers,
        [
            (".mcu.gpio".to_string(), vec![0, 6]),
            (".mcu.adc".to_string(), vec![1]),
            (".mcu.twim0".to_string(), vec![2, 3]),
            (".mcu.twim1".to_string(), vec![4, 5]),
        ]
    );
    // Every line's `.pin` is its node's.
    for line in &b.lines {
        assert_eq!(b.pin(line.node).part_pin, line.pin_slot);
        assert!(line.offer.index() < b.offers.len());
    }
    assert_eq!(b.insts.iter().filter(|i| i.kind == InstKind::Offer).count(), 2);
}

/// An optional pin a part's tables leave out is not given (`Zbuck2` has no `.en`).
#[test]
fn a_part_without_an_optional_pin_does_not_have_it() {
    let checked = check_fixtures();
    let buck = def(&checked, "proof::regulator", "Buck");
    let zbuck2 = def(&checked, "src::parts", "Zbuck2");
    let choices = Choices::none()
        .with(ChoiceKey::provider("reg"), buck)
        .with(ChoiceKey::arg("reg", ParamId::new(0)), zbuck2);
    let done = tree(&checked, "src::boards::buck_open", "BuckOpen", &choices, &NoFlow);
    let ic = lines(&checked, &done, "(inst .reg.ic ");
    assert_eq!(ic, ["(inst .reg.ic Zbuck2 part (stands-for BuckIc) (not-given .en))"]);
    assert!(lines(&checked, &done, "(pin .reg.ic.en").is_empty());
}

/// An optional pin of an interface inside a part, which the part's tables leave out and its
/// body joins to nothing, is not given either (04 4.2.2): `.b.link.rts` here, while `.a`'s,
/// which has a row, is a pin.
#[test]
fn a_parts_interface_without_an_optional_pin_does_not_have_it() {
    let checked = with(
        "interface Link {
    .tx: Pin
    .rts: Pin optional
}

part A {
    .link: Link
    pins {
        .link.tx passive \"TX\" \"1\"
        .link.rts passive \"RTS\" \"2\"
    }
    order (.mpn) { \"A-1\" source \"a part of this test\" }
}

part B {
    .link: Link
    pins {
        .link.tx passive \"TX\" \"1\"
    }
    order (.mpn) { \"B-1\" source \"a part of this test\" }
}

board T {
    .a: A
    .b: B
    .a.link ~ .b.link
}
",
    );
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = tree(&checked, "src::t", "T", &Choices::none(), &NoFlow);
    assert_eq!(
        lines(&checked, &done, "(inst .b.link "),
        ["(inst .b.link Link interface (not-given .rts))"]
    );
    assert_eq!(lines(&checked, &done, "(pin .a.link.rts").len(), 1);
    assert!(lines(&checked, &done, "(pin .b.link.rts").is_empty());
}

const LDO: &str = "\
import proof::sources::Rail
import src::ldo::{Ldo, Enable, Zldo}

board T {
    .input: Rail
    .reg: Ldo<Zldo> { .enable &= Enable::External }
    .input ~ .reg.vin
}
";

/// A member declared in an arm waits for its branch (11 4.3.7): undecided, then made or
/// absent as the oracle decides. A branch is listed at the instance whose definition holds it.
#[test]
fn a_member_in_an_arm_waits_for_its_branch() {
    let checked = with(LDO);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let p = &checked.program;
    let undecided = tree(&checked, "src::t", "T", &Choices::none(), &NoFlow);
    assert_eq!(
        lines(&checked, &undecided, "(inst .reg "),
        ["(inst .reg Ldo<Zldo> module (undecided .control 0:1))"]
    );
    assert!(lines(&checked, &undecided, "(branch .reg ").contains(&"(branch .reg Ldo 0 undecided)".to_string()));

    let external = Fixed {
        program: p,
        branches: vec![(".reg", "Ldo", 0, BranchState::Taken(1))],
        values: Vec::new(),
    };
    let done = tree(&checked, "src::t", "T", &Choices::none(), &external);
    assert_eq!(
        lines(&checked, &done, "(inst .reg "),
        ["(inst .reg Ldo<Zldo> module)"]
    );
    assert_eq!(
        lines(&checked, &done, "(pin .reg.control"),
        ["(pin .reg.control port)"]
    );
    assert!(lines(&checked, &done, "(branch .reg ").contains(&"(branch .reg Ldo 0 (taken 1))".to_string()));

    let tied = Fixed {
        program: p,
        branches: vec![(".reg", "Ldo", 0, BranchState::Taken(0))],
        values: Vec::new(),
    };
    let done = tree(&checked, "src::t", "T", &Choices::none(), &tied);
    assert_eq!(
        lines(&checked, &done, "(inst .reg "),
        ["(inst .reg Ldo<Zldo> module (absent .control 0:1))"]
    );
}

const LANES: &str = "\
board L {
    .width: Number
    .lanes: .width x Pin
    .a: Pin
    .width &= 4
    .lanes[5] ~ .a
}
";

/// A group whose count is a member waits for it (02 rule 7), and once it has members an
/// index past them is 02's error (rule 6).
#[test]
fn a_member_count_group_waits_then_refuses_an_index_past_its_end() {
    let checked = with(LANES);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let waiting = tree(&checked, "src::t", "L", &Choices::none(), &NoFlow);
    assert_eq!(
        lines(&checked, &waiting, "(inst"),
        ["(inst . L board (waiting .lanes))"]
    );
    assert_eq!(waiting.board.not_evaluated.len(), 1);
    assert!(mine(&waiting, RULES).is_empty());

    let four = Fixed {
        program: &checked.program,
        branches: Vec::new(),
        values: vec![(".width", number(4.0))],
    };
    let done = tree(&checked, "src::t", "L", &Choices::none(), &four);
    assert_eq!(
        lines(&checked, &done, "(inst"),
        ["(inst . L board (group .lanes 4 .width))"]
    );
    assert_eq!(
        lines(&checked, &done, "(pin .lanes"),
        [
            "(pin .lanes[0] port)",
            "(pin .lanes[1] port)",
            "(pin .lanes[2] port)",
            "(pin .lanes[3] port)",
        ]
    );
    assert!(done.board.not_evaluated.is_empty());
    assert_eq!(
        mine(&done, RULES),
        [("`.lanes` is a group of 4, `[0]` to `[3]`".to_string(), "02-index-past-end")]
    );
    assert_eq!(netsmith_semantics::diag::line_of(&checked.sources, done.diagnostics[0].at), 6);

    let half = Fixed {
        program: &checked.program,
        branches: Vec::new(),
        values: vec![(".width", number(2.5))],
    };
    let done = tree(&checked, "src::t", "L", &Choices::none(), &half);
    assert_eq!(
        mine(&done, RULES),
        [("a group's count is a whole number of at least 1".to_string(), "02-group-count")]
    );
}

/// A stackup of `.layers` copper layers and one layer of dielectric fewer, as the built-in
/// `Stackup` has them (P9 3.4).
const LAYERS: &str = "\
interface Dielectric {
    .thickness: Length
}

interface Layers {
    .layers: Number
    .count: Number
    .count == .layers - 1
    .dielectrics: .count x Dielectric
}

board S {
    .stackup: Layers
    .stackup.layers &= 4
    .stackup.dielectrics[2].thickness &= 0.2mm
}
";

/// A count an equation works out from values the design states is known before the solve
/// (02 rule 7, the reading taken): the group has its members, and the statements about them
/// are evaluated.
#[test]
fn an_equation_of_known_values_gives_a_count() {
    let (checked, done) = crate::common::board_with(LAYERS, "S", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(inst .stackup "),
        ["(inst .stackup Layers interface (group .dielectrics 3 .stackup.count))"]
    );
    assert_eq!(lines(&checked, &done, "(inst .stackup.dielectrics[").len(), 3);
    assert!(done.board.not_evaluated.is_empty(), "{:?}", done.board.not_evaluated);
    assert!(mine(&done, RULES).is_empty(), "{:?}", mine(&done, RULES));
}

/// A count whose equation reads a member with no value, or one that another equation works
/// out, still waits (02 rule 7), and a narrowing to one number still gives it as before.
#[test]
fn a_count_an_equation_does_not_settle_waits() {
    let unstated = LAYERS.replace("    .stackup.layers &= 4\n", "");
    let (checked, done) = crate::common::board_with(&unstated, "S", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(inst .stackup "),
        ["(inst .stackup Layers interface (waiting .dielectrics))"]
    );
    assert_eq!(done.board.not_evaluated.len(), 2, "{:?}", done.board.not_evaluated);

    let chained = LAYERS.replace(
        "    .stackup.layers &= 4\n",
        "    .copper: Number\n    .copper &= 4\n    .stackup.layers == .copper\n",
    );
    let (checked, done) = crate::common::board_with(&chained, "S", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(inst .stackup "),
        ["(inst .stackup Layers interface (waiting .dielectrics))"]
    );

    let narrowed = LAYERS.replace(
        "    .stackup.layers &= 4\n",
        "    .stackup.count &= 5\n",
    );
    let (checked, done) = crate::common::board_with(&narrowed, "S", &Choices::none());
    assert_eq!(
        lines(&checked, &done, "(inst .stackup "),
        ["(inst .stackup Layers interface (group .dielectrics 5 .stackup.count))"]
    );
}

/// A count an equation works out to 0 is 02's error, as a narrowing's is.
#[test]
fn an_equation_that_gives_no_members_is_an_error() {
    let one = LAYERS
        .replace(".stackup.layers &= 4", ".stackup.layers &= 1")
        .replace("    .stackup.dielectrics[2].thickness &= 0.2mm\n", "");
    let (_, done) = crate::common::board_with(&one, "S", &Choices::none());
    assert_eq!(
        mine(&done, RULES),
        [("a group's count is a whole number of at least 1".to_string(), "02-group-count")]
    );
}

/// A run with no choices and with the first round's oracle reaches every choice point each
/// fixture board has, and counts its instances.
#[test]
fn the_tree_counts_its_work() {
    let checked = check_fixtures();
    let unit = def(&checked, "src::boards::indicator", "Indicator");
    let mut e = Elaborator::new(&checked.program, &checked.sources, unit);
    let done = e.tree_with(&Choices::none(), &NoFlow);
    assert_eq!(e.work().instances, done.board.insts.len() as u64);
    // Zled, Resistor, Rail and the board: one layout each.
    assert_eq!(e.work().layouts, 4);
    e.tree_with(&Choices::none(), &NoFlow);
    assert_eq!(e.work().layouts, 4, "the layouts are kept between runs");
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    for (module, name) in BOARDS {
        let done = tree(&checked, module, name, &Choices::none(), &NoFlow);
        assert!(mine(&done, RULES).is_empty(), "{name}: {:?}", mine(&done, RULES));
        let unit = def(&checked, module, name);
        let done = netsmith_elaborate::elaborate(&checked, unit, &Choices::none());
        assert!(mine(&done, RULES).is_empty(), "{name}: {:?}", mine(&done, RULES));
    }
}

/// A part's row for a member of a group whose count is a member gives that pin its row once
/// the count is known and the group is built (02 rule 7, 07 4.1.1): the header's contacts are
/// rows, and the rail it joins to them inside itself is their alias (07 4.1.4).
#[test]
fn a_row_of_a_group_that_waited_gives_its_pin() {
    let (checked, done) = crate::common::board("src::boards::pair", "Carrier", &Choices::none());
    let printed = print::board(&checked.program, &done.board);
    let pin = |path: &str| {
        printed
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with(&format!("(pin {path} ")))
            .unwrap_or_else(|| panic!("no pin {path} in {printed}"))
            .to_string()
    };
    assert_eq!(pin(".slot.mating.contacts[0]"), "(pin .slot.mating.contacts[0] row 0:0 (net 0))");
    assert_eq!(pin(".slot.mating.contacts[3]"), "(pin .slot.mating.contacts[3] row 0:3 (net 3))");
    assert!(pin(".slot.power.pos").contains(" alias .slot.mating.contacts[0] "), "{}", pin(".slot.power.pos"));
}

/// A stage of capacitors, grouped on the board: a tail inside a tail (findings 3, 12, 16).
const STAGES: &str = "\
import proof::sources::Rail
import proof::passive::Capacitor

module Stage {
    .v: Rail
    .caps: 1..3 x Capacitor
    .v.pos ~> .caps ~> .v.neg
}

board B {
    .stages: 1..4 x Stage
}
";

#[test]
fn a_tail_inside_a_tail_is_the_product_of_both() {
    let (checked, done) = crate::common::board_with(STAGES, "B", &Choices::none());
    // The stages' grounds are not joined, so the board has two nets named GND (the owner,
    // 2026-12-22); that is the only fault.
    let rules: Vec<&str> = done.diagnostics.iter().map(|d| d.rule).collect();
    assert_eq!(rules, ["05-one-name-two-nets"], "{:?}", done.diagnostics);
    // `.stages[1..].caps[1..]` stands for `(n0 - 1) * (n2 - 1)` capacitors: both factors.
    assert_eq!(
        lines(&checked, &done, "(inst .stages[1..].caps"),
        [
            "(inst .stages[1..].caps[0] CatalogCapacitor part (stands-for Capacitor) (tail #0 1))",
            "(inst .stages[1..].caps[1..] CatalogCapacitor part (stands-for Capacitor) (tail #0 1 #2 1))",
        ]
    );
    assert_eq!(
        lines(&checked, &done, "(pin .stages[1..].caps[1..]"),
        [
            "(pin .stages[1..].caps[1..].a row 0:0 (tail #0 1 #2 1))",
            "(pin .stages[1..].caps[1..].b row 0:1 (tail #0 1 #2 1))",
        ]
    );
    // One count of the inner group stands for every stage of the tail (02 rule 5).
    assert_eq!(
        lines(&checked, &done, "(count"),
        [
            "(count .stages 1..4)",
            "(count .stages[0].caps 1..3)",
            "(count .stages[1..].caps 1..3)",
        ]
    );
    // A net all of whose pins are in the tail stands for one net per stage of it; one with a
    // pin outside every tail is one.
    assert_eq!(
        lines(&checked, &done, "(net "),
        [
            "(net 0 \"net-stages[0].caps[0].a\" derived .stages[0].v.pos .stages[0].caps[0].a .stages[0].caps[1..].a)",
            "(net 1 \"GND\" default .stages[0].v.neg .stages[0].caps[0].b .stages[0].caps[1..].b)",
            "(net 2 \"net-stages[1..].caps[0].a\" derived (tail #0 1) .stages[1..].v.pos .stages[1..].caps[0].a .stages[1..].caps[1..].a)",
            "(net 3 \"GND\" default (tail #0 1) .stages[1..].v.neg .stages[1..].caps[0].b .stages[1..].caps[1..].b)",
        ]
    );
}
