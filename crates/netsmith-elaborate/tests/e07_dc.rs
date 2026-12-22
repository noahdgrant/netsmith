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
