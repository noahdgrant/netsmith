//! The plain features (design 1.3): `not_fitted`, the parts whose `.fitted` is settled
//! `false`, by designator, and `hand_fitted`, the paths of the parts whose `.assembly` is
//! `Hand` or `None`.

use netsmith_core::NotFitted;
use netsmith_realize::{Held, Realized};

use crate::common::{messages, realize_port, realize_with_std};

fn inline(src: &str) -> Realized {
    let mut realized =
        realize_with_std(src, "T", &Held::new()).unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    realized.remove(0)
}

const BOARD: &str = r#"
import std::parts::connector::Header1x2

board T {
    .fab: Header1x2 { .assembly &= AssemblyMode::Fab }
    .consigned: Header1x2 { .assembly &= AssemblyMode::Consigned }
    .hand: Header1x2
    .none: Header1x2 { .assembly &= AssemblyMode::None }
    .spare: Header1x2 { .fitted &= false; .assembly &= AssemblyMode::Fab }
    .fab.p1 ~ .consigned.p1
    .fab.p1 ~ .hand.p1
    .fab.p1 ~ .none.p1
    .fab.p1 ~ .spare.p1
    .fab.p2 ~ .consigned.p2
    .fab.p2 ~ .hand.p2
    .fab.p2 ~ .none.p2
    .fab.p2 ~ .spare.p2
}
"#;

#[test]
fn hand_and_none_are_hand_fitted_and_a_part_not_fitted_is_listed() {
    let r = inline(BOARD);
    let f = &r.design.features;
    assert_eq!(f.hand_fitted, ["hand", "none"]);
    assert_eq!(
        f.not_fitted,
        [NotFitted {
            refdes: r.designators["spare"].clone(),
            tune: None,
        }]
    );
}

#[test]
fn a_board_whose_parts_the_house_fits_lists_none() {
    let (_, realized) = realize_port("ports::led", "LedExample", "led");
    let realized = realized.unwrap_or_else(|e| panic!("{:?}", messages(&e)));
    let f = &realized[0].design.features;
    // The header is soldered by hand (its `?=`); the resistor and the LED are the house's.
    assert_eq!(f.hand_fitted, ["power_in"]);
    assert_eq!(f.not_fitted, []);
}
