//! P9: checks in cases (14 4.1.4–4.1.6). Every check is judged in the base state and again in
//! each case; in a case `voltage(...)` and the pins' currents are the case's and every other
//! value is the base state's; a check that reads a net that is off is not judged there; and a
//! finding in a case starts with its name.
//!
//! A check that reads nothing of the DC analysis has the base state's outcome in every case,
//! and is not reported again (awaiting the owner's review). The operating points are given by
//! the tests ([`Table`]).

use netsmith_elaborate::model::CaseId;
use netsmith_resolve::WarningLevel;
use netsmith_resolve::messages::CHECK;
use netsmith_resolve::model::{CaseResult, DcResult, Outcome};
use netsmith_semantics::Severity;

use crate::j09_checks::{inline, judge, net, said, volts};

/// A probe that reads a sensed voltage against its own limit, behind a resistor from the
/// supply, and a case that narrows the limit (which the judge does not read: a case's
/// narrowings reach the checks only through the DC analysis). Every part is invented.
const SRC: &str = r#"
import proof::sources::Rail
import proof::passive::Resistor

/// A probe with a sense input and a limit on it. Invented.
part Zprobe {
    .temp_min &= -40degC
    .temp_max &= 85degC
    .vdd: Rail
    .lim: Voltage
    .lim &= 2V

    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
        .sense    input  "S"    "3"
    }

    check voltage(.sense, .vdd.neg) <= .lim
        else error "{self} senses {voltage(.sense, .vdd.neg)}, above {.lim}"
    check .vdd.voltage <= 5V
        else error "{self} runs above 5V"

    order (.mpn) {
        "ZPROBE-1"  source "invented for netsmith's solver tests"
    }
}

board T {
    .s: Rail { .voltage &= 3.3V }
    .p: Zprobe
    .r: Resistor { .mpn &= "0402WGF4702TCE" }
    .s ~ .p.vdd
    .s.pos ~> .r ~> .p.sense

    case unplugged {
        .p.lim &= 1V
    }
}
"#;

/// The base state senses `base` volts and the case `unplugged` senses `case` volts, with the
/// sense net off in the case when `off`.
fn run(base: (f64, f64), case: (f64, f64), off: bool) -> Vec<(String, Severity, &'static str)> {
    let (checked, done) = inline(SRC, "T");
    let b = &done.board;
    let (sense, neg) = (net(&checked, b, ".p.sense"), net(&checked, b, ".p.vdd.neg"));
    let mut dc = DcResult::default();
    dc.voltages.insert((sense, neg), volts(base.0, base.1));
    let mut unplugged = DcResult::default();
    unplugged.voltages.insert((sense, neg), volts(case.0, case.1));
    if off {
        unplugged.off_nets.insert(sense);
    }
    let cases = [CaseResult {
        case: CaseId::new(0),
        dc: unplugged,
    }];
    let (_, diagnostics) = judge(&checked, &done, WarningLevel::Report, &dc, &cases);
    said(&diagnostics)
        .into_iter()
        .filter(|(_, severity, _)| *severity == Severity::Error)
        .collect()
}

#[test]
fn a_finding_in_a_case_starts_with_its_name_and_reads_the_case_s_voltage() {
    assert_eq!(
        run((1.0, 1.5), (2.5, 2.5), false),
        vec![(
            "in the case unplugged: T.p senses 2.5V, above 2V".to_string(),
            Severity::Error,
            CHECK
        )]
    );
}

#[test]
fn a_member_keeps_its_base_value_in_a_case() {
    // The case narrows `.lim` to 1V; the check still reads the base state's 2V, so 1.5V holds.
    assert_eq!(run((1.0, 1.5), (1.5, 1.5), false), vec![]);
}

#[test]
fn a_finding_of_the_base_state_has_no_case_name() {
    assert_eq!(
        run((2.5, 2.5), (1.0, 1.0), false),
        vec![(
            "T.p senses 2.5V, above 2V".to_string(),
            Severity::Error,
            CHECK
        )]
    );
}

#[test]
fn a_check_on_a_net_that_is_off_is_not_judged_in_the_case() {
    assert_eq!(run((1.0, 1.5), (2.5, 2.5), true), vec![]);
}

#[test]
fn a_check_whose_voltage_has_no_value_is_not_evaluated() {
    let (checked, done) = inline(SRC, "T");
    let (judged, diagnostics) = judge(&checked, &done, WarningLevel::Report, &DcResult::default(), &[]);
    assert!(
        !diagnostics.iter().any(|d| d.severity == Severity::Error),
        "{:?}",
        said(&diagnostics)
    );
    let whys: Vec<&str> = judged
        .findings
        .iter()
        .filter(|f| f.message.contains("senses"))
        .filter_map(|f| match &f.outcome {
            Outcome::NotEvaluated { why, .. } => Some(why.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(whys, ["the operating point gives no value it reads"]);
}

/// A pull-up into an open-drain pin with a logic-level check, and a case that changes nothing.
/// Every part is invented.
const LOGIC: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

/// A part with an open-drain output and a logic check on it. Invented.
part Zod {
    .vdd: Rail
    .vdd.current &= 1mA
    pins {
        .vdd.pos  power       "VDD"  "1"
        .vdd.neg  power       "GND"  "2"
        .out      open_drain  "OUT"  "3"
    }
    check voltage(.out, .vdd.neg) <= 0.4V or voltage(.out, .vdd.neg) >= 3V
        else error "{self} sits between the levels"
    order (.mpn) {
        "ZOD-1" source "invented"
    }
}

board T {
    .s: Rail { .voltage &= 3.3V }
    .u: Zod
    .r: Zres { .resistance &= 4.7kohm +/- 1%; .max_power &= 1W; .mpn &= "ZRES-1"; .manufacturer &= "invented" }
    .s ~ .u.vdd
    .s.pos ~> .r ~> .u.out

    case alt {
        .s.voltage &= 3.3V
    }
}
"#;

#[test]
fn in_a_case_a_driven_pin_is_judged_in_each_of_its_states() {
    let (_, done) = crate::common::resolve_with(LOGIC, "T");
    let between: Vec<&str> = done
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("sits between"))
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(between, Vec::<&str>::new());
}
