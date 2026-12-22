//! Time (page 14, 4.2; WP11): `up_at` and `time_at`.
//!
//! Awaiting the owner's review (no table row gives it): a `time_at` level that is not a
//! `Voltage`.

use netsmith_semantics::Checked;

use crate::common::{check_proof, fragment};

const RULES: &[&str] = &["14-up-at", "14-level"];

fn of(checked: &Checked) -> Vec<(String, &'static str)> {
    checked
        .diagnostics
        .iter()
        .filter(|d| RULES.contains(&d.rule))
        .map(|d| (d.message.clone(), d.rule))
        .collect()
}

fn one(src: &str) -> (String, &'static str) {
    let checked = fragment(&format!("{DEFS}{src}"));
    let all = of(&checked);
    assert_eq!(all.len(), 1, "{}", checked.render());
    all.into_iter().next().expect("one")
}

const DEFS: &str = "
interface Rail {
    .pos: Pin
    .neg: Pin
}
module Io {
    .vout: Rail
}
";

#[test]
fn up_at_of_something_that_is_not_a_pin() {
    assert_eq!(
        one(".io: Io\nup_at(.io)\n"),
        (
            "up_at asks about a pin's net; `.io` is a module: write `.io.vout.pos`".into(),
            "14-up-at"
        )
    );
}

#[test]
fn time_at_of_a_level_that_is_not_a_voltage() {
    assert_eq!(
        one(".io: Io\ntime_at(.io.vout.pos, 1mA)\n"),
        (
            "time_at reads when a pin reaches a voltage; 1mA is a Current".into(),
            "14-level"
        )
    );
}

#[test]
fn up_at_and_time_at_are_times() {
    let checked = fragment(&format!(
        "{DEFS}.core: Io\n.io: Io\n.t: Time\n.t == up_at(.io.vout.pos)\ncheck min(up_at(.io.vout.pos)) >= max(time_at(.core.vout.pos, 1.8V)) + 2ms else error \"late\"\n"
    ));
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
}

#[test]
fn its_rules_are_quiet_on_the_proof() {
    let checked = check_proof();
    assert!(of(&checked).is_empty(), "{}", checked.render());
}
