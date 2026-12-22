//! P5: `.mpn` of every fitted part (12 4.1.4; row S7). A part with no order table must state
//! its `.mpn`, unless it is not fitted; the rule is static, judged before the search.

use netsmith_elaborate::{Choices, elaborate};
use netsmith_resolve::internals::mpn_findings;
use netsmith_resolve::messages::NO_MPN;

use crate::common::{BOARDS, check_fixtures, def, mine, project, resolve_with};

const RULES: &[&str] = &[NO_MPN];

/// Row S7 of 12, as the rules table writes it.
const S7_ROW: &str = r#"`.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn"#;

fn board(extra: &str) -> String {
    format!(
        r#"
import fx::parts::Sensor
import proof::sources::Rail

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .u3: Sensor
    .s ~ .u3.vdd
{extra}}}
"#
    )
}

#[test]
fn a_fitted_part_with_no_order_and_no_mpn_is_named() {
    let (_, done) = resolve_with(&board(""), "T");
    assert_eq!(mine(&done, RULES), vec![(S7_ROW.to_string(), NO_MPN)]);
}

#[test]
fn a_part_that_is_not_fitted_needs_no_mpn() {
    let (_, done) = resolve_with(&board("    .u3.fitted &= false\n"), "T");
    assert_eq!(mine(&done, RULES), vec![]);
}

#[test]
fn a_part_that_states_its_mpn_needs_no_order() {
    let src = board("    .u3.mpn &= \"SENSOR-1\"\n    .u3.manufacturer &= \"invented\"\n");
    let (_, done) = resolve_with(&src, "T");
    assert_eq!(mine(&done, RULES), vec![]);
}

#[test]
fn its_rules_are_quiet_on_the_fixtures() {
    let checked = check_fixtures();
    assert!(checked.diagnostics.is_empty(), "{}", checked.render());
    for (module, name) in BOARDS {
        let done = elaborate(&checked, def(&checked, module, name), &Choices::none());
        let found = mpn_findings(&project(&checked), &done);
        assert!(found.is_empty(), "{module}::{name}: {found:?}");
    }
}
