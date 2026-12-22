//! P8: a part's own order codes (07 4.3.4; row S4). The solver picks one row whose values hold
//! for the whole design; when none is left, `no order code of Ldo9 fits: ...` lists the
//! nearest rows and why each fails.
//!
//! Awaiting the owner's review: every word of S4 after its prefix (`the nearest, X, fails
//! because ...; Y fails because ...`, and a filter's `.u.vout.voltage is 3.234V..3.366V in
//! this row, and the board states 2.5V`).

use netsmith_resolve::messages::NO_ORDER_CODE;

use crate::common::{mine, resolve_with};

/// Row S4 of 07, as the rules table writes it.
const S4_ROW: &str = r#"no order code of Ldo9 fits: ..."#;

/// Page 07's `Ldo9` (invented, as the page says) and its `Probe`, with `extra` in the LDO's
/// block, and its output joined to a rail of the board's own (`.out`, elaborate's finding):
/// the rails' grounds share the LDO's GND pin and the board's ground net.
fn probe(extra: &str) -> String {
    format!(
        r#"
import proof::sources::Rail

/// A fixed-output LDO in two packages. Invented (page 07's example).
part Ldo9 {{
    .designator &= "U"
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg
    .dropout: Voltage
    .quiescent_current: Current
    .vin.voltage >= .vout.voltage + .dropout

    dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)

    pins "DFN-8-EP" {{
        .vout.pos power      "OUT"   "1" "2"
        .sense    input      "SENSE" "3"
        .vin.neg  power      "GND"   "4" "9"
        .nc       no_connect "NC"    "5"
        .en       input      "EN"    "6"
        .vin.pos  power      "IN"    "7" "8"   abs_max 6V from .vin.neg
    }}
    pins "SOT-23-5" {{
        .vin.pos  power      "IN"  "1"   abs_max 6V from .vin.neg
        .vin.neg  power      "GND" "2"
        .en       input      "EN"  "3"
        .nc       no_connect "NC"  "4"
        .vout.pos power      "OUT" "5"
    }}

    order (.mpn, .package, .vout.voltage, .dropout, .quiescent_current) {{
        "LDO9-33-DFN" "DFN-8-EP" 3.3V +/- 2% ..250mV 1uA..5uA  source "invented (page 07's example)"
        "LDO9-33-SOT" "SOT-23-5" 3.3V +/- 2% ..250mV 1uA..5uA  source "invented (page 07's example)"
    }}
}}

board Probe {{
    .input: Rail {{ .voltage &= 5V +/- 5%; .pos.net &= "VIN" }}
    .u: Ldo9 {{ {extra} }}
    .input ~ .u.vin
    .u.en ~ .u.vin.pos
    .u.sense ~ .u.vout.pos
    .out: Rail {{ .pos.net &= "OUT" }}
    .u.vout ~ .out
}}
"#
    )
}

#[test]
fn no_order_code_fits_a_narrowing_no_row_meets() {
    let (_, done) = resolve_with(&probe(".vout.voltage &= 2.5V"), "Probe");
    let found = mine(&done, &[NO_ORDER_CODE]);
    assert_eq!(found.len(), 1, "{found:?}");
    let prefix = S4_ROW.trim_end_matches("...");
    assert!(found[0].0.starts_with(prefix), "{found:?}");
    assert_eq!(
        found[0].0,
        "no order code of Ldo9 fits: the nearest, LDO9-33-DFN, fails because \
         .u.vout.voltage is 3.234V..3.366V in this row, and the board states 2.5V; \
         LDO9-33-SOT fails because .u.vout.voltage is 3.234V..3.366V in this row, and the \
         board states 2.5V"
    );
    assert!(done.picks.is_empty(), "{:?}", done.picks);
}

#[test]
fn a_package_narrowing_picks_its_order_code() {
    // `.u.sense` is in the DFN package only: with it left open, the SOT-23-5 row is picked.
    let src = probe(r#".package &= "SOT-23-5""#).replace("    .u.sense ~ .u.vout.pos\n", "");
    let (_, done) = resolve_with(&src, "Probe");
    assert_eq!(mine(&done, &[NO_ORDER_CODE]), vec![]);
    let mpns: Vec<&str> = done.picks.iter().map(|p| p.mpn.as_str()).collect();
    assert_eq!(mpns, ["LDO9-33-SOT"]);
    // Joined to the board's output rail, it leaves no row (07 4.1.3).
    let (_, done) = resolve_with(&probe(r#".package &= "SOT-23-5""#), "Probe");
    assert_eq!(
        mine(&done, &[NO_ORDER_CODE]),
        vec![(
            "no order code of Ldo9 fits: the nearest, LDO9-33-DFN, fails because .u.package is \
             \"DFN-8-EP\" in this row, and the board states \"SOT-23-5\"; LDO9-33-SOT fails \
             because the board joins .u.sense, which only DFN-8-EP has"
                .to_string(),
            NO_ORDER_CODE
        )]
    );
}

#[test]
fn the_first_order_code_that_holds_is_picked() {
    let (_, done) = resolve_with(&probe(""), "Probe");
    assert_eq!(mine(&done, &[NO_ORDER_CODE]), vec![]);
    let mpns: Vec<&str> = done.picks.iter().map(|p| p.mpn.as_str()).collect();
    assert_eq!(mpns, ["LDO9-33-DFN"]);
}

#[test]
fn a_relation_no_order_code_meets_refuses_every_row() {
    // 2.9V in: no row leaves its dropout below the input.
    let src = probe("").replace(".voltage &= 5V +/- 5%", ".voltage &= 2.9V +/- 1%");
    let (_, done) = resolve_with(&src, "Probe");
    let found = mine(&done, &[NO_ORDER_CODE]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].0.starts_with(
            "no order code of Ldo9 fits: the nearest, LDO9-33-DFN, fails because .u.vin.voltage \
             must be at least .u.vout.voltage + .u.dropout"
        ),
        "{found:?}"
    );
}
