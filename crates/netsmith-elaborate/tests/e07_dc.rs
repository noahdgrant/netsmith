//! DC elements (EP4; 07 4.2): one per part instance or group representative, its operands
//! resolved to pin nodes, rails by their pins' order, value slots, or `Absent`.

use netsmith_elaborate::model::{InstKind, Mult, Operand};
use netsmith_elaborate::{ChoiceKey, Choices, Elaborated, Elaborator, NoFlow, print};
use netsmith_semantics::Checked;
use netsmith_semantics::ir::DcElement;

use crate::common::{check_fixtures, def, with};

fn statements(checked: &Checked, module: &str, name: &str) -> Elaborated {
    let unit = def(checked, module, name);
    Elaborator::new(&checked.program, &checked.sources, unit)
        .statements_with(&Choices::none(), &NoFlow)
}

/// The printed DC elements.
fn dc_lines(checked: &Checked, done: &Elaborated) -> Vec<String> {
    print::board(&checked.program, &done.board)
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("(dc "))
        .map(str::to_string)
        .collect()
}

#[test]
fn bucks_elements_are_its_ic_its_resistors_and_its_capacitors() {
    let checked = check_fixtures();
    let done = statements(&checked, "src::boards::buck", "BuckSupply");
    let elements: Vec<(String, DcElement, Mult)> = done
        .board
        .dc
        .iter()
        .map(|d| (done.board.inst(d.inst).path.dotted(), d.element, d.mult.clone()))
        .collect();
    let count = |e: DcElement| elements.iter().filter(|x| x.1 == e).count();
    assert_eq!(count(DcElement::SwitchingRegulator), 1);
    let resistors: Vec<&str> = elements
        .iter()
        .filter(|x| x.1 == DcElement::Resistor)
        .map(|x| x.0.as_str())
        .collect();
    assert_eq!(
        resistors,
        [".reg.divider.rtop", ".reg.divider.rbottom", ".reg.inductor"]
    );
    let open: Vec<(&str, bool)> = elements
        .iter()
        .filter(|x| x.1 == DcElement::Open)
        .map(|x| (x.0.as_str(), matches!(x.2.factors.as_slice(), [f] if f.lo == 1)))
        .collect();
    assert_eq!(
        open,
        [
            (".reg.ic.cboot", false),
            (".reg.input_cap[0]", false),
            (".reg.input_cap[1..]", true),
            (".reg.output_cap[0]", false),
            (".reg.output_cap[1..]", true),
        ]
    );

    // The IC's: `BuckIc`'s statement, at `Zbuck`.
    let ic = done
        .board
        .dc
        .iter()
        .find(|d| d.element == DcElement::SwitchingRegulator)
        .unwrap();
    assert_eq!(done.board.inst(ic.inst).path.dotted(), ".reg.ic");
    let Operand::Pin(en) = ic.operands["enable"] else {
        panic!("{:?}", ic.operands["enable"])
    };
    assert_eq!(
        netsmith_elaborate::messages::pin_path(&checked.program, &done.board, en),
        ".reg.ic.en"
    );
    assert!(matches!(ic.operands["reverse_drop"], Operand::Value(_)));
    assert!(matches!(ic.operands["input"], Operand::Rail { .. }));
    assert_eq!(
        dc_lines(&checked, &done)[0],
        "(dc .reg.ic SwitchingRegulator (efficiency .reg.ic.efficiency) (enable .reg.ic.en) \
         (enable_delay .reg.ic.enable_delay) (enable_threshold .reg.ic.enable_threshold) \
         (input (rail .reg.ic.vin.pos .reg.ic.vin.neg)) (output (rail .reg.ic.sw.pos .reg.ic.sw.neg)) \
         (reverse_drop .reg.ic.reverse_drop) (soft_start .reg.ic.soft_start_time))"
    );
}

#[test]
fn an_ic_with_no_enable_pin_has_its_operand_absent() {
    let src = "\
import proof::sources::Rail
import proof::regulator::Buck
import src::parts::Zbuck2

board B2 {
    .input: Rail
    .reg: Buck<Zbuck2>
    .input ~ .reg.vin
}
";
    let checked = with(src);
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "B2");
    let ic = done
        .board
        .dc
        .iter()
        .find(|d| d.element == DcElement::SwitchingRegulator)
        .unwrap();
    assert_eq!(ic.operands["enable"], Operand::Absent);
}

#[test]
fn a_source_takes_a_rail_and_a_diode_its_pins() {
    let checked = check_fixtures();
    let done = statements(&checked, "src::boards::sensor_node", "SensorNode");
    let lines = dc_lines(&checked, &done);
    assert!(
        lines.contains(&"(dc .jack Source (on .jack.on) (rail (rail .jack.vout.pos .jack.vout.neg)))".to_string()),
        "{lines:#?}"
    );
    assert!(
        lines.contains(&"(dc .led Diode (anode .led.anode) (cathode .led.cathode) (current .led.current) (forward_voltage .led.forward_voltage))".to_string()),
        "{lines:#?}"
    );
}

#[test]
fn an_open_type_argument_has_its_bounds_element() {
    let checked = check_fixtures();
    let unit = def(&checked, "src::boards::buck_open", "BuckOpen");
    let buck = def(&checked, "proof::regulator", "Buck");
    let choices = Choices::none().with(ChoiceKey::provider("reg"), buck);
    let done = Elaborator::new(&checked.program, &checked.sources, unit)
        .statements_with(&choices, &NoFlow);
    // `.reg.ic: Ic` is open: a contract of `BuckIc`, with `BuckIc`'s element (design 1.3).
    let ic = done.board.inst_at("reg.ic").unwrap();
    assert_eq!(done.board.inst(ic).kind, InstKind::Contract);
    let el: Vec<DcElement> = done
        .board
        .dc
        .iter()
        .filter(|d| d.inst == ic)
        .map(|d| d.element)
        .collect();
    assert_eq!(el, [DcElement::SwitchingRegulator]);
}

/// A diode generic with two providers (so a member of it is a choice), and a buck generic whose
/// catch diode is an optional part member (06 4.3.1): `Zasync` fills it, `Zsync` does not.
const CATCH: &str = "\
import proof::sources::Rail

generic Zd {
    .forward_voltage: Voltage
    .anode: Pin passive
    .cathode: Pin passive
    dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage)
}
part Zd1 provides Zd {
    pins {
        .anode    passive  \"A\"  \"1\"
        .cathode  passive  \"K\"  \"2\"
    }
}
part Zd2 provides Zd {
    pins {
        .anode    passive  \"A\"  \"2\"
        .cathode  passive  \"K\"  \"1\"
    }
}
generic Zbk {
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .efficiency: Number
    .catch: Zd optional
    dc switching_regulator(input: .vin, output: .vout, efficiency: .efficiency, catch: .catch)
}
part Zasync provides Zbk {
    pins {
        .vin.pos   power  \"IN\"   \"1\"
        .vin.neg   power  \"GND\"  \"2\"
        .vout.pos  power  \"OUT\"  \"3\"
    }
    support {
        .catch: Zd
        .catch.anode ~ .vin.neg
        .catch.cathode ~ .vout.pos
    }
}
part Zsync provides Zbk {
    pins {
        .vin.pos   power  \"IN\"   \"1\"
        .vin.neg   power  \"GND\"  \"2\"
        .vout.pos  power  \"OUT\"  \"3\"
    }
}
board B {
    .input: Rail
    .reg: REG
    .input ~ .reg.vin
}
";

/// The regulator's `catch:` operand and the keys the run left open, for `.reg: reg`.
fn catch_of(reg: &str) -> (Operand, Vec<String>, Elaborated) {
    let checked = with(&CATCH.replace("REG", reg));
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    let done = statements(&checked, "src::t", "B");
    let ic = done
        .board
        .dc
        .iter()
        .find(|d| d.element == DcElement::SwitchingRegulator)
        .expect("the regulator's element");
    let open = done.open.iter().map(|p| p.key.inst.dotted()).collect();
    (ic.operands["catch"].clone(), open, done)
}

#[test]
fn a_provider_that_fills_no_catch_diode_has_none_to_pick() {
    let (op, open, done) = catch_of("Zsync");
    assert_eq!(op, Operand::Absent);
    assert!(done.board.inst_at("reg.catch").is_none());
    assert!(open.is_empty(), "{open:?}");
}

#[test]
fn a_provider_that_fills_its_catch_diode_names_its_support_part() {
    let (op, open, done) = catch_of("Zasync");
    let part = done.board.inst_at("reg.catch").expect("the support part");
    // A member of `Zd`, which two parts provide: its pick is a choice.
    assert_eq!(open, [".reg.catch"]);
    assert_eq!(op, Operand::Part(part));
}

#[test]
fn an_open_generics_catch_diode_waits_for_its_provider() {
    let (op, open, done) = catch_of("Zbk");
    let ic = done.board.inst_at("reg").unwrap();
    assert_eq!(done.board.inst(ic).kind, InstKind::Contract);
    assert_eq!(op, Operand::Pending(vec![ChoiceKey::provider("reg")]));
    assert!(done.board.inst_at("reg.catch").is_none());
    assert_eq!(open, [".reg"]);
}
