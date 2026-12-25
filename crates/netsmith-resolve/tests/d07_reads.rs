//! A relation that reads the DC analysis's results (07 4.2.7): the analysis and the relations
//! are one system, so a pin current stated from what the analysis gives is worked out from
//! it, and a pin current the analysis reads back is a cycle, refused with an error.

use netsmith_elaborate::model::{PinId, SlotId};
use netsmith_resolve::Resolved;
use netsmith_resolve::internals::dc::CYCLE;
use netsmith_resolve::messages::{pin_path, slot_path};
use netsmith_resolve::model::Bounds;
use netsmith_semantics::{Checked, Severity};

use crate::common::{messages, resolve_with};

/// A header with two pins and no DC statement: what its pins carry is what the board says.
/// Invented.
const HEADER: &str = r#"
/// A header with two pins and no DC statement. Invented.
part Zhdr {
    .designator ?= "J"
    pins {
        .p1  passive  "1"  "1"
        .p2  passive  "2"  "2"
    }
    order (.mpn, .package) {
        "ZHDR-2" "HDR-1x2"  source "invented for netsmith's solver tests"
    }
}
"#;

/// A board fed through a header, whose pads carry what its load draws and its return.
const FED_THROUGH_A_HEADER: &str = r#"
import proof::sources::Rail
import fx::parts::Zres

board T {
    .s: Rail { .voltage &= 5V }
    .hdr: Zhdr
    .load: Zres { .resistance &= 100ohm; .max_power &= 1W; .mpn &= "ZLOAD-100" }
    .s.pos ~ .hdr.p1
    .s.neg ~ .hdr.p2
    .s.pos ~> .load ~> .s.neg
    .hdr.p1.current &= -.load.current
    .hdr.p2.current &= .load.current
}
"#;

/// A coin cell with a header across it, whose pin is stated as what the cell gives: the cell
/// gives what the header's pin draws, so each reads the other.
const READ_BACK: &str = r#"
import fx::parts::{CoinCell, Zres}

board T {
    .cell: CoinCell
    .hdr: Zhdr
    .load: Zres { .resistance &= 100ohm; .max_power &= 1W; .mpn &= "ZLOAD-100" }
    .cell.rail.pos ~ .hdr.p1
    .cell.rail.neg ~ .hdr.p2
    .cell.rail.pos ~> .load ~> .cell.rail.neg
    .hdr.p1.current &= .cell.rail.pos.current
}
"#;

fn pin(checked: &Checked, done: &Resolved, path: &str) -> PinId {
    let board = &done.elaborated.board;
    (0..board.pins.len())
        .map(PinId::new)
        .find(|&p| pin_path(&checked.program, board, p) == path)
        .unwrap_or_else(|| panic!("no pin {path}"))
}

/// The DC analysis's bounds of the pin at `path`.
fn current(checked: &Checked, done: &Resolved, path: &str) -> Bounds {
    done.dc.pin_currents[&pin(checked, done, path)]
}

/// The resolved bounds of the slot at `path`.
fn value(checked: &Checked, done: &Resolved, path: &str) -> Bounds {
    let board = &done.elaborated.board;
    let slot = (0..board.slots.len())
        .map(SlotId::new)
        .find(|&s| slot_path(&checked.program, board, s) == path)
        .unwrap_or_else(|| panic!("no slot {path}"));
    done.values[slot.index()]
}

fn assert_point(b: Bounds, x: f64) {
    let near = |a: f64| (a - x).abs() <= 1e-9 * x.abs().max(1e-3);
    assert!(near(b.outer.lo) && near(b.outer.hi), "{b:?} against {x}");
    let inner = b.inner.expect("an inner bound");
    assert!(near(inner.lo) && near(inner.hi), "{b:?} against {x}");
}

#[test]
fn a_pin_current_stated_from_what_the_analysis_gives_is_worked_out_from_it() {
    let (checked, done) = resolve_with(&format!("{FED_THROUGH_A_HEADER}{HEADER}"), "T");
    let errors: Vec<_> = done
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    // The load draws 50 mA; the header's first pad gives it, and its second takes it back.
    assert_point(current(&checked, &done, ".load.a"), 0.05);
    assert_point(current(&checked, &done, ".hdr.p1"), -0.05);
    assert_point(current(&checked, &done, ".hdr.p2"), 0.05);
    assert_point(value(&checked, &done, ".hdr.p1.current"), -0.05);
    // So nothing more enters the board through its rail: the header carries it all.
    let rail = current(&checked, &done, ".s.pos");
    assert!(rail.outer.lo.abs() < 1e-12 && rail.outer.hi.abs() < 1e-12, "{rail:?}");
}

/// Page 07's row for a value the DC analysis reads back.
const CYCLE_MESSAGE: &str =
    "`.hdr.p1.current` reads `.cell.rail.pos.current` of the DC analysis, which reads it back";

#[test]
fn a_pin_current_the_analysis_reads_back_is_a_cycle() {
    let (checked, done) = resolve_with(&format!("{READ_BACK}{HEADER}"), "T");
    let cycles: Vec<_> = messages(&done)
        .into_iter()
        .filter(|(_, rule)| *rule == CYCLE)
        .collect();
    assert_eq!(
        cycles,
        [(
            CYCLE_MESSAGE.to_string(),
            CYCLE
        )]
    );
    assert!(!done.is_ok());
    // Neither is evaluated: the header's pin, nor what the cell gives through it.
    for path in [".hdr.p1", ".cell.rail.pos"] {
        let b = current(&checked, &done, path);
        assert!(!b.outer.lo.is_finite() || !b.outer.hi.is_finite(), "{path}: {b:?}");
    }
}
