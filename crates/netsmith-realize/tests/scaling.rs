//! What the stage does grows with the board (design 6.4): a group of 16 capacitors is twice
//! the work of a group of 8, counted in `Work`, never timed (AGENTS.md).

use netsmith_realize::{Held, Work};

use crate::common::{messages, realize_with};

/// The work of a board with a group of `n` capacitors across a rail.
fn work(n: u32) -> Work {
    let src = format!(
        r#"
import proof::sources::Rail

/// A capacitor of one row. Invented.
part Zgrow {{
    .designator ?= "C"
    pins {{
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }}
    dc open(a: .a, b: .b)
    order (.mpn) {{
        "ZGROW-1"  source "invented for netsmith's design-stage tests"
    }}
}}

board T {{
    .s: Rail {{ .voltage &= 3.3V }}
    .caps: 1..32 x Zgrow
    .s.pos ~> .caps ~> .s.neg
    count(.caps) >= {n}
}}
"#
    );
    let done = realize_with(&src, "T", &Held::new()).unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].design.parts.len(), n as usize);
    done[0].work
}

#[test]
fn a_group_twice_as_large_is_twice_the_work() {
    let (small, large) = (work(8), work(16));
    println!("8: {small:?}\n16: {large:?}");
    assert_eq!(small.parts, 8);
    assert_eq!(large.parts, 2 * small.parts);
    assert_eq!(large.pins, 2 * small.pins);
    // The tail is all but the group's first member.
    assert_eq!((small.copies, large.copies), (7, 15));
    // The group is in parallel on the rail: its nets are the rail's two, whatever its size.
    assert_eq!((small.nets, large.nets), (2, 2));
}
