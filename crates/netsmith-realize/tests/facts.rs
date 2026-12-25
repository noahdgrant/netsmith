//! The part facts (P3 3.1): `.height`, `.standoff` and `.pin_protrusion` of every part, as the
//! design's `heights`, `standoffs` and `protrusions`. A fact that is not given is not listed,
//! never zero (P3 3.1.2).

use netsmith_core::{PartHeight, PartStandoff};
use netsmith_realize::{Held, Realized};

use crate::common::{messages, realize_with_std};

fn inline(src: &str) -> Realized {
    let mut realized =
        realize_with_std(src, "T", &Held::new()).unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    realized.remove(0)
}

/// A part whose one row gives no height, so its height is what the board states.
const BOARD: &str = r#"
part Box {
    pins { .p1 passive "1" "1"; .p2 passive "2" "2" }
    order (.mpn, .manufacturer, .package) { "BOX-1" "Acme" "SOT-23" source "a row of this test" }
}

board T {
    .tall: Box
    .tall.height &= 8.9mm
    .tall.standoff &= 1.5mm
    .tall.pin_protrusion &= 0.2mm..0.4mm
    .plain: Box
    .range: Box { .height &= 2mm..2.5mm; .standoff &= 0.5mm..1mm }
    .tall.p1 ~ .plain.p1
    .tall.p2 ~ .plain.p2
    .tall.p1 ~ .range.p1
    .tall.p2 ~ .range.p2
}
"#;

#[test]
fn a_stated_fact_is_listed_and_one_not_given_is_not() {
    let r = inline(BOARD);
    let f = &r.design.features;
    assert_eq!(
        f.heights,
        [
            PartHeight {
                path: "range".into(),
                height: 2.5,
            },
            PartHeight {
                path: "tall".into(),
                height: 8.9,
            },
        ],
        "`.plain` states no height, so it has none: unknown, not zero"
    );
    assert_eq!(
        f.standoffs,
        [
            PartStandoff {
                path: "range".into(),
                standoff: 0.5,
            },
            PartStandoff {
                path: "tall".into(),
                standoff: 1.5,
            },
        ],
        "a standoff of 0mm, the default, is not listed"
    );
    assert_eq!(f.protrusions.len(), 1);
    let p = &f.protrusions[0];
    assert_eq!(p.path, "tall");
    assert!((p.length - 0.4).abs() < 1e-9, "the most of the range: {}", p.length);
    assert!(
        p.source.ends_with("t.nsm:11"),
        "the line that narrows it: {}",
        p.source
    );
    assert!(r.row_heights.is_empty(), "no height here is a row's");
}

#[test]
fn a_height_the_picked_row_gives_is_the_rows() {
    let r = inline(
        r#"
import std::parts::passive::Resistor

board T {
    .r: Resistor { .resistance &= 10kohm +/- 1%; .package &= "0402" }
    .stated: Resistor { .resistance &= 10kohm +/- 1%; .package &= "0402"; .height &= 0mm..1mm }
    .r.a ~ .stated.a
    .r.b ~ .stated.b
}
"#,
    );
    let heights: Vec<(&str, f64)> = r
        .design
        .features
        .heights
        .iter()
        .map(|h| (h.path.as_str(), h.height))
        .collect();
    // UNI-ROYAL's 0402 rows are 0.4 mm at most (std-next/catalogs/resistor.csv).
    assert_eq!(heights, [("r", 0.4), ("stated", 0.4)]);
    assert_eq!(r.row_heights, ["r"], "the statement makes `.stated`'s its own");
}

#[test]
fn a_height_the_board_states_narrows_the_rows() {
    let src = r#"
import std::parts::connector::Header1x2

board T {
    .a: Header1x2 { .height &= 2mm..2.5mm }
    .b: Header1x2
    .a.p1 ~ .b.p1
    .a.p2 ~ .b.p2
}
"#;
    let (_, done) = crate::common::resolve_with_std(src, "T");
    assert_eq!(
        crate::common::errors(&done),
        [(
            "no order code of Header1x2 fits: the nearest, PH2.54-1X2P-H25, fails because .a.height is 8.9mm in this row, and the board states 2mm..2.5mm".to_string(),
            "07-no-order-code"
        )],
        "a row's height is a narrowing of `.height`, as every cell is (08 4.1.4)"
    );
}
