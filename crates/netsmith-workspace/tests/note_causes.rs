//! Each note of a build has a cause (issue #192): the tool that makes the note says it, the
//! editor sends it as `Problem.cause`, and the Problems dock groups the notes by it. One
//! invented board for each kind of note; the causes that only a solver or a design-stage test can
//! reach (a level with no value, a pin the model cannot judge, a track width, a bank) are tested
//! there (`netsmith-solve` `levels::`, `bus_clock::`; `netsmith-design` `guidelines::`, `bank::`).
//!
//! The tests that build through the pipeline directly take the old road (`legacy::`), against
//! `std-old/` and the old catalogs, until PR 2 of the switch deletes it (switch plan 3.2); the
//! editor's tests here take the new road.

use netsmith_pipeline::Built;
use netsmith_pipeline::legacy::outcome_with;
use netsmith_check::Loader;
use netsmith_core::Cause;
use netsmith_solve::Catalogs;

fn built(src: &str, catalogs: &Catalogs) -> Built {
    let outcome = outcome_with("invented.nsm", src, &Loader::std(), catalogs, None)
        .unwrap_or_else(|e| panic!("{}", netsmith_pipeline::render_problems(&e)));
    outcome.boards.into_iter().next().expect("one board")
}

/// The notes of the board, each with its cause.
fn noted(b: &Built) -> Vec<(&str, Cause)> {
    assert_eq!(b.notes.len(), b.note_causes.len());
    b.notes
        .iter()
        .map(String::as_str)
        .zip(b.note_causes.iter().copied())
        .collect()
}

fn cause_of(b: &Built, has: &str) -> Cause {
    let found: Vec<_> = noted(b)
        .into_iter()
        .filter(|(n, _)| n.contains(has))
        .collect();
    assert_eq!(found.len(), 1, "{has}: {:#?}", noted(b));
    found[0].1
}

/// A constant-power load behind a series resistor, with the resistor's own rating check
/// (`drop * current <= max_power`), and `extra` in the board.
fn rated(extra: &str) -> String {
    format!(
        r#"import std::mfg::jlcpcb::TwoLayer
import std::parts::passive::Resistor
import std::sources::Rail

board Circle {{
    .process: TwoLayer {{ .stackup.thickness &= 1.6mm }}
    .supply: Rail {{
        .voltage &= 9V..16V
        .pos.net &= "VBATT"
        .neg.net &= "GND"
    }}
    .r1: Resistor {{ .resistance &= 10ohm +/- 1% }}
    .load: Rail {{
        .pos.net &= "VLOAD"
        .neg.net &= "GND"
    }}
    .supply.neg ~ .load.neg
    .supply.pos ~> .r1 ~> .load.pos
    .load.voltage == .supply.voltage - .r1.drop
    .load.current == 0.5W / .load.voltage{extra}
}}
"#
    )
}

const OUTLINE_STAGE: &str = r#"import std::parts::passive::Resistor
import std::sources::Rail

/// A step-down stage in outline: a resistor from the input to the output, and a
/// divider from the output to ground. The resistor is joined with `~`, not a chain, so
/// what it carries is not modelled.
module Stage {
    .vin: Rail
    .vout: Rail
    .loose: Resistor { .resistance &= 1ohm +/- 1% }
    .r_top: Resistor { .resistance &= 100kohm +/- 1% }
    .r_bottom: Resistor { .resistance &= 100kohm +/- 1% }

    .vin.pos ~ .loose.a
    .loose.b ~ .vout.pos
    .vin.neg ~ .vout.neg
    // The divider's chain ends on its middle, so it sets no current of its own (ADR 0113) and
    // the top resistor's current is the balance's to set.
    .vout.pos ~> .r_top ~> .r_bottom.a
    .r_bottom.b ~ .vout.neg
}

board Supply {
    .input: Rail {
        .voltage &= 5V +/- 5%
        .pos.net &= "VIN"
        .neg.net &= "GND"
    }
    .stage: Stage { .vout.voltage &= 3.3V +/- 3% }
    .output: Rail {
        .pos.net &= "3V3"
        .neg.net &= "GND"
        .current &= 0A..2A
    }
    .input ~ .stage.vin
    .stage.vout ~ .output
}
"#;

const BOARD: &str = r#"
import std::parts::connector::Header1x2
import std::parts::passive::Resistor
import std::sources::Rail
import std::mfg::jlcpcb::TwoLayer

module Limit {
    .supply: Rail
    .limit: Resistor { .resistance &= 45.8kohm..46kohm }
    .supply.pos ~> .limit ~> .supply.neg
}

board Invented {
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
    }
    .supply: Rail {
        .voltage &= 5V +/- 5%
        .pos.net &= "VCC"
        .neg.net &= "GND"
    }
    .charge: Limit
    .supply ~ .charge.supply
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
}
"#;

#[test]
fn a_check_that_waits_on_a_value_nothing_states_is_not_stated() {
    // What the output draws is not stated: the resistor's power cannot be judged.
    let src = OUTLINE_STAGE.replace("        .current &= 0A..2A\n", "");
    let b = built(&src, &Catalogs::jlcpcb());
    assert_eq!(cause_of(&b, "stage.loose.max_power"), Cause::NotStated);
}

#[test]
fn a_pin_the_balance_does_not_model_is_a_gap_of_the_parts_model() {
    let src = OUTLINE_STAGE.replace("        .current &= 0A..2A\n", "");
    let b = built(&src, &Catalogs::jlcpcb());
    assert_eq!(cause_of(&b, "is incomplete"), Cause::PartModel);
}

#[test]
fn values_that_depend_on_each_other_are_a_circle() {
    let b = built(&rated(""), &Catalogs::jlcpcb());
    assert_eq!(cause_of(&b, "depend on each other"), Cause::Circular);
}

#[test]
fn a_part_the_catalog_says_is_out_of_stock_is_a_pick() {
    let mut catalogs = Catalogs::jlcpcb();
    netsmith_solve::migrate::add_to(&mut catalogs, 
            "resistor",
            "catalogs/resistor.csv",
            "lcsc,mpn,resistance,max_power,package,library,stock,source\n\
             C99,ZZR-459,45.9kohm +/- 0.1%,150mW,0603,Extended,0,https://example.invalid/zzr-459\n",
        )
        .unwrap();
    let b = built(BOARD, &catalogs);
    assert_eq!(cause_of(&b, "states a stock of 0"), Cause::Pick);
}
