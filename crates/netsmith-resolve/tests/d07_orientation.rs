//! `voltage(a, b)` and `voltage(b, a)` are one quantity of opposite signs (10 4.3.3): a part
//! whose `.bias == voltage(.a, .b)` is wired the other way round across a rail has the
//! negative of the rail's voltage, whichever of the two is declared first. Only one
//! orientation of a pair is an alias (`graph::alias::orientations`), the one the rail names.

use crate::common::{messages, resolve_with};

/// A board with a part across a 5 V rail, its `.a` on the rail's `neg`, the part declared
/// before the rail or after it.
fn board(part_first: bool) -> String {
    let (part, rail) = (
        ".p: Across",
        ".supply: Rail { .voltage &= 5V +/- 5% }",
    );
    let (first, second) = if part_first { (part, rail) } else { (rail, part) };
    format!(
        r#"
import proof::sources::Rail

part Across {{
    pins {{
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }}
    dc open(a: .a, b: .b)
    .bias: Voltage
    .bias == voltage(.a, .b)
    .bias >= 0V
    order (.mpn) {{
        "ACROSS-1" source "a part of this test"
    }}
}}

board T {{
    {first}
    {second}
    .p.a ~ .supply.neg
    .p.b ~ .supply.pos
}}
"#
    )
}

#[test]
fn a_part_wired_the_other_way_round_has_the_rails_negative_voltage() {
    for part_first in [false, true] {
        let (_, done) = resolve_with(&board(part_first), "T");
        let said: Vec<String> = messages(&done).into_iter().map(|(m, _)| m).collect();
        assert!(
            said.iter()
                .any(|m| m.contains("must be at least 0V, but -5.25V can be below 0V")),
            "part first: {part_first}: {said:#?}"
        );
    }
}
