//! Time (P7; 14 4.2, design 3.9): a source's `rise`, regulators started by their input and
//! their enable and risen over their `soft_start`, page 14's power-up check judged both ways,
//! and the times that are not given, each with its reason.
//!
//! Awaiting the owner's review: the reasons a time is not given (no rule of their own; the
//! judge prints them as why a check is not evaluated):
//! - ``.core` gives no soft_start, so when its output comes up is not known``;
//! - ``the enable of `.core` is driven by `.mcu.gpio`: its time is the firmware's``;
//! - ``.x` is pulled up through `.r`, and its RC time needs the capacitance on it, which no
//!   DC statement gives`` (open question 9);
//! - ``.x` is pulled up from two nets, `.a` and `.b```;
//! - ``no DC statement brings `.x` up``, ``.x` is the low side of its supply: it does not
//!   rise``, ``the voltage of `.x` is not stated, so when it rises past a voltage is not
//!   known``, ``.x` comes up only after itself``.
//!
//! Every part here is invented.

use netsmith_elaborate::model::NetId;
use netsmith_resolve::Resolved;
use netsmith_resolve::messages::pin_path;
use netsmith_resolve::model::{Bounds, Origin, Outcome, TimeAnswer};
use netsmith_semantics::Checked;

use crate::common::{BOARDS, resolve_board, resolve_with, with_resolved};

/// A 5 V source that rises over `.rise`, and a regulator with an enable, a threshold, a delay
/// and a soft-start. Invented.
const PARTS: &str = r#"
import proof::sources::Rail

/// A supply that rises over its `.rise`. Invented.
part Zsrc {
    .rail: Rail
    .rail.voltage &= 5V
    .rise: Time
    .rise &= 1ms

    pins {
        .rail.pos  power  "+"  "1"
        .rail.neg  power  "-"  "2"
    }

    dc source(rail: .rail, rise: .rise)

    order (.mpn) {
        "ZSRC-1"  source "invented for netsmith's solver tests"
    }
}

/// A regulator with an enable. Invented.
part Zen {
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .quiescent_current: Current
    .quiescent_current &= 50uA
    .threshold: Voltage
    .threshold &= 1V
    .delay: Time
    .delay ?= 0s
    .soft: Time optional

    pins {
        .vin.pos   power  "IN"   "1"
        .vin.neg   power  "GND"  "2"
        .vout.pos  power  "OUT"  "3"
        .en        input  "EN"   "4"
    }

    dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current,
                        enable: .en, enable_threshold: .threshold,
                        enable_delay: .delay, soft_start: .soft)

    order (.mpn) {
        "ZEN-1"  source "invented for netsmith's solver tests"
    }
}

/// A part whose `.gpio` drives. Invented.
part Zgpio {
    .vdd: Rail
    pins {
        .vdd.pos  power   "VDD"  "1"
        .vdd.neg  power   "GND"  "2"
        .gpio     output  "IO"   "3"
    }
    order (.mpn) {
        "ZGPIO-1"  source "invented for netsmith's solver tests"
    }
}
"#;

/// Page 14 2's power-up order: IO comes up at least 2 ms after CORE. IO's enable is CORE's
/// output, so it starts when CORE crosses 1 V and waits `delay`.
fn sequenced(delay: &str) -> String {
    format!(
        r#"{PARTS}
board Seq {{
    .src: Zsrc
    .core: Zen {{ .vout.voltage &= 1.2V; .soft &= 1ms }}
    .io: Zen {{ .vout.voltage &= 3.3V; .soft &= 1ms; .delay &= {delay} }}
    .src.rail ~ .core.vin
    .src.rail ~ .io.vin
    .core.vout.pos ~ .io.en

    check min(up_at(.io.vout.pos)) >= max(up_at(.core.vout.pos)) + 2ms
        else error "IO must come up 2 ms after CORE: CORE is up by {{max(up_at(.core.vout.pos))}}, IO from {{min(up_at(.io.vout.pos))}}"
}}
"#
    )
}

/// The net of the pin at `path`.
fn net(checked: &Checked, done: &Resolved, path: &str) -> NetId {
    let b = &done.elaborated.board;
    let pin = (0..b.pins.len())
        .map(netsmith_elaborate::model::PinId::new)
        .find(|&p| pin_path(&checked.program, b, p) == path)
        .unwrap_or_else(|| panic!("no pin {path}"));
    b.pin(pin).net
}

fn time(checked: &Checked, done: &Resolved, path: &str) -> TimeAnswer {
    let n = net(checked, done, path);
    done.times
        .get(&n)
        .cloned()
        .unwrap_or_else(|| panic!("no time for {path}"))
}

fn given(t: TimeAnswer) -> Bounds {
    match t {
        TimeAnswer::Given(b) => b,
        TimeAnswer::NotGiven(why) => panic!("not given: {why}"),
    }
}

fn reason(t: TimeAnswer) -> String {
    match t {
        TimeAnswer::NotGiven(why) => why,
        TimeAnswer::Given(b) => panic!("given: {b:?}"),
    }
}

/// The bounds are exact and `lo..hi`, to a part in 1e9.
fn exact(b: Bounds, lo: f64, hi: f64) {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1e-12 + a.abs().max(b.abs()));
    let inner = b.inner.unwrap_or_else(|| panic!("no inner bound: {b:?}"));
    assert!(near(b.outer.lo, lo) && near(b.outer.hi, hi), "{b:?}, want {lo}..{hi}");
    assert!(near(inner.lo, lo) && near(inner.hi, hi), "{b:?}, want exact");
}

/// The findings of the board's own checks (not std's `Part`'s, which every part here leaves
/// with no temperature range, nor std's note on a board with no environment), as (outcome,
/// message).
fn checks(done: &Resolved) -> Vec<(Outcome, String)> {
    done.judged
        .findings
        .iter()
        .filter(|f| matches!(f.origin, Origin::Check(_)) && f.inst.0.is_empty())
        .filter(|f| !f.message.ends_with(crate::j09_checks::NO_ENVIRONMENT))
        .map(|f| (f.outcome.clone(), f.message.clone()))
        .collect()
}

#[test]
fn a_source_with_a_rise_is_up_after_it() {
    let (checked, done) = resolve_with(&sequenced("3ms"), "Seq");
    // It reaches its whole 5 V at 1 ms.
    exact(given(time(&checked, &done, ".src.rail.pos")), 1e-3, 1e-3);
    // A source with no rise is up at power-on: the fixtures' supplies.
    let (checked, done) = resolve_board("fx::boards::logger", "Logger");
    exact(given(time(&checked, &done, ".usb.vbus.pos")), 0.0, 0.0);
    exact(given(time(&checked, &done, ".cell.rail.pos")), 0.0, 0.0);
}

#[test]
fn a_regulator_starts_after_its_input_and_its_enable_and_rises_over_its_soft_start() {
    let (checked, done) = resolve_with(&sequenced("3ms"), "Seq");
    // CORE's enable is not joined: it follows its input, up at 1 ms, and rises over 1 ms.
    exact(given(time(&checked, &done, ".core.vout.pos")), 2e-3, 2e-3);
    // IO starts when CORE crosses its 1 V threshold, 1 ms + 1 ms * 1V / 1.2V, waits 3 ms,
    // and rises over 1 ms.
    let io = 1e-3 + 1e-3 / 1.2 + 3e-3 + 1e-3;
    exact(given(time(&checked, &done, ".io.vout.pos")), io, io);
}

#[test]
fn page_14s_power_up_check_holds_with_3ms_of_delay_and_fails_with_1ms() {
    let (_, done) = resolve_with(&sequenced("3ms"), "Seq");
    assert!(checks(&done).is_empty(), "{:?}", checks(&done));
    let (_, done) = resolve_with(&sequenced("1ms"), "Seq");
    let found = checks(&done);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, Outcome::Fails);
    assert!(
        found[0].1.starts_with("IO must come up 2 ms after CORE: CORE is up by 2ms, IO from "),
        "{found:?}"
    );
}

#[test]
fn a_ramp_is_a_function_of_the_stated_ranges() {
    // A rise of 0.5ms..1ms to 4.75V..5.25V: up when it first reaches 4.75V, at
    // rise * 4.75V / V, earliest at 0.5ms * 4.75 / 5.25 and latest at 1ms.
    let src = sequenced("3ms")
        .replace(".rail.voltage &= 5V", ".rail.voltage &= 4.75V..5.25V")
        .replace(".rise &= 1ms", ".rise &= 0.5ms..1ms");
    let (checked, done) = resolve_with(&src, "Seq");
    exact(
        given(time(&checked, &done, ".src.rail.pos")),
        0.5e-3 * 4.75 / 5.25,
        1e-3,
    );
}

#[test]
fn a_regulator_with_no_soft_start_is_not_given_and_the_check_says_why() {
    let src = sequenced("3ms").replace(
        ".core: Zen { .vout.voltage &= 1.2V; .soft &= 1ms }",
        ".core: Zen { .vout.voltage &= 1.2V }",
    );
    let (checked, done) = resolve_with(&src, "Seq");
    let why = "`.core` gives no soft_start, so when its output comes up is not known";
    assert_eq!(reason(time(&checked, &done, ".core.vout.pos")), why);
    // IO's enable is CORE's output: its time is not given either, for the same reason.
    assert_eq!(reason(time(&checked, &done, ".io.vout.pos")), why);
    let found = checks(&done);
    assert_eq!(found.len(), 1, "{found:?}");
    match &found[0].0 {
        Outcome::NotEvaluated { waits, why: w } => {
            assert!(waits.is_empty(), "{waits:?}");
            assert_eq!(w, why);
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn an_enable_an_output_pin_drives_is_not_given() {
    let src = sequenced("3ms")
        .replace(".core.vout.pos ~ .io.en", ".mcu: Zgpio\n    .src.rail ~ .mcu.vdd\n    .mcu.gpio ~ .io.en");
    let (checked, done) = resolve_with(&src, "Seq");
    assert_eq!(
        reason(time(&checked, &done, ".io.vout.pos")),
        "the enable of `.io` is driven by `.mcu.gpio`: its time is the firmware's"
    );
    // CORE is not touched.
    exact(given(time(&checked, &done, ".core.vout.pos")), 2e-3, 2e-3);
}

#[test]
fn a_pull_up_is_not_given_until_open_has_a_capacitance() {
    // Open question 9: the RC time needs `open`'s capacitance, which no DC statement gives,
    // so a pin pulled up through a resistor is not given. Once it does, this test becomes
    // `R * C * ln(Vs / (Vs - v))` over the ranges.
    let src = sequenced("3ms")
        .replace("import proof::sources::Rail", "import proof::sources::Rail\nimport proof::passive::Resistor")
        .replace(
            ".core.vout.pos ~ .io.en",
            ".pull: Resistor { .mpn &= \"0402WGF4702TCE\" }\n    .core.vout.pos ~> .pull ~> .io.en",
        );
    let (checked, done) = resolve_with(&src, "Seq");
    let why = reason(time(&checked, &done, ".io.vout.pos"));
    assert!(
        why.ends_with(
            "is pulled up through `.pull`, and its RC time needs the capacitance on it, which no DC statement gives"
        ),
        "{why}"
    );
}

#[test]
fn a_pin_pulled_up_from_two_nets_is_not_given() {
    let src = sequenced("3ms")
        .replace("import proof::sources::Rail", "import proof::sources::Rail\nimport proof::passive::Resistor")
        .replace(
            ".core.vout.pos ~ .io.en",
            ".pa: Resistor { .mpn &= \"0402WGF4702TCE\" }\n    .pb: Resistor { .mpn &= \"0402WGF2202TCE\" }\n    .core.vout.pos ~> .pa ~> .io.en\n    .src.rail.pos ~> .pb ~> .io.en",
        );
    let (checked, done) = resolve_with(&src, "Seq");
    let why = reason(time(&checked, &done, ".io.vout.pos"));
    assert!(why.contains("is pulled up from two nets, "), "{why}");
}

#[test]
fn a_supplys_low_side_does_not_rise() {
    let (checked, done) = resolve_with(&sequenced("3ms"), "Seq");
    let why = reason(time(&checked, &done, ".src.rail.neg"));
    assert!(why.ends_with("is the low side of its supply: it does not rise"), "{why}");
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    // Time reports nothing of its own: it only answers. On every fixture board, every net a
    // source holds is up at power-on (none states a rise), and no check is left not evaluated
    // for a time.
    for &(module, name) in BOARDS {
        with_resolved(module, name, move |done| {
            assert!(!done.times.is_empty(), "{module}::{name}");
            for (outcome, message) in checks(done) {
                if let Outcome::NotEvaluated { why, .. } = &outcome {
                    assert!(!why.contains("soft_start"), "{module}::{name}: {message}: {why}");
                }
            }
            for t in done.times.values() {
                if let TimeAnswer::Given(b) = t {
                    assert!(b.outer.lo >= 0.0, "{module}::{name}: {b:?}");
                }
            }
        });
    }
}
