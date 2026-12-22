//! Group tails expanded (design 4.2, 6.4): a tail stands for as many parts as resolve's count
//! leaves it, each with its index in its path; tails inside tails multiply; a group of one is
//! its explicit member.

use netsmith_realize::{Held, Realized};

use crate::common::{messages, realize_with};

/// A part of one row, a 10 uF capacitor in 0402, that a group's count is picked for.
const PAD: &str = r#"
import proof::sources::Rail

part Pad {
    .designator ?= "C"
    .kind ?= PartKind::Capacitor
    pins "0402" {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    .value: Capacitance
    dc open(a: .a, b: .b)
    order (.mpn, .manufacturer, .value, .package) {
        "X1" "Acme" 10uF "0402" source "a test's row" lcsc "C1" basic
    }
}
"#;

/// Realizes the board `T` of `body` beside [`PAD`], which must realize with no error.
fn realize(body: &str) -> Realized {
    let src = format!("{PAD}\nboard T {{\n{body}\n}}\n");
    let mut done =
        realize_with(&src, "T", &Held::new()).unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(done.len(), 1);
    done.remove(0)
}

/// Each part's designator and path, in the design's order.
fn names(r: &Realized) -> Vec<(&str, &str)> {
    r.design
        .parts
        .iter()
        .map(|p| (p.refdes.as_str(), p.path.as_str()))
        .collect()
}

#[test]
fn a_tail_of_three_is_three_parts() {
    let r = realize(
        "    .s: Rail { .voltage &= 3.3V }
    .caps: 1..8 x Pad
    .s.pos ~> .caps ~> .s.neg
    sum(c in .caps: c.value) >= 25uF",
    );
    assert_eq!(
        names(&r),
        [("C1", "caps[0]"), ("C2", "caps[1]"), ("C3", "caps[2]")]
    );
    // `caps[1]` and `caps[2]` are copies of one elaborated instance, the tail.
    assert_ne!(r.origins[0], r.origins[1]);
    assert_eq!(r.origins[1], r.origins[2]);
    assert_eq!(r.work.copies, 2);
    assert_eq!(r.work.parts, 3);
    assert_eq!(r.work.pins, 6);
    for part in &r.design.parts {
        let pads: Vec<&str> = part.pins.iter().map(|p| p.pads[0].as_str()).collect();
        assert_eq!(pads, ["1", "2"], "{}", part.path);
    }
}

#[test]
fn a_group_of_one_is_its_first_member() {
    let r = realize(
        "    .s: Rail { .voltage &= 3.3V }
    .caps: 1..8 x Pad
    .s.pos ~> .caps ~> .s.neg
    sum(c in .caps: c.value) >= 5uF",
    );
    assert_eq!(names(&r), [("C1", "caps[0]")]);
    assert_eq!(r.work.copies, 0);
}

#[test]
fn tails_inside_tails_multiply() {
    // Three stages of two capacitors each: `stages[1..].caps[1..]` stands for two parts, one
    // in each stage of the tail, and the parts are numbered by path.
    let src = format!(
        "{PAD}
module Stage {{
    .vin: Rail
    .caps: 1..3 x Pad
    .vin.pos ~> .caps ~> .vin.neg
    sum(c in .caps: c.value) >= 15uF
}}

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .stages: 1..4 x Stage {{ .vin ~ s }}
    count(.stages) >= 3
}}
"
    );
    let r = realize_with(&src, "T", &Held::new()).unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(
        names(&r[0]),
        [
            ("C1", "stages[0].caps[0]"),
            ("C2", "stages[0].caps[1]"),
            ("C3", "stages[1].caps[0]"),
            ("C4", "stages[1].caps[1]"),
            ("C5", "stages[2].caps[0]"),
            ("C6", "stages[2].caps[1]"),
        ]
    );
    // `stages[0].caps[1..]` is one copy, `stages[1..].caps[0]` two, `stages[1..].caps[1..]`
    // two.
    assert_eq!(r[0].work.copies, 5);
}
