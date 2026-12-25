//! The parity checker of the RP2350A Minimal port (`netsmith_tools::parity`): small boards written as
//! KiCad text stand for what `fab` writes, and the checker must pass a copy of the reference's
//! must-match items and fail, naming the item, each way that a board can differ. One test runs
//! the checker on Raspberry Pi's own board against itself, which proves that it reads a real
//! KiCad 10 file. One more builds the example with `fab` and gates on the checker.

use std::path::PathBuf;

use crate::common;

fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/rp2350_minimal")
}

// ---- review of the checker (#372): each way a board that is not interchangeable passed -------

/// The router's work budget in the test. The router needs 124 million units of its work to
/// finish this board (about 30 s of a debug build), and the tests of a slice share the CPU, so the
/// test does not wait for it: the board file is written either way, marked INCOMPLETE when the
/// budget is spent, and the checker reads the places of the parts, which the placer fixes before
/// the router starts. A count, so the board the test gets is the same on every machine.
/// Placement takes about 3 s. Small, because the gate reads no copper: with 20 million units the
/// test took up to 2 minutes on CI.
const ROUTE_BUDGET: Option<&str> = Some("100k");

/// Builds the example with `netsmith board fab`, with no KiCad (the project needs none, ADR 0097) and
/// the router stopped after [`ROUTE_BUDGET`], and gates on the checker: every must-match item
/// must be `ok` on the board it writes, complete or INCOMPLETE. Any other failure of `fab` (no
/// board written, a requirement not met, a design that does not build) fails the test.
#[test]
fn rp2350_minimal_pcb_matches_raspberry_pi() {
    common::fab_matches_the_reference(&common::ParityGate {
        project: project(),
        tag: "rp2350-parity-fab",
        parts: 43,
        min_ok: 225,
        route_budget: ROUTE_BUDGET,
        regenerate: "from examples/rp2350_minimal run `netsmith board fab --locked`, then\n  netsmith \
                     dev parity fab/Rp2350Minimal/Rp2350Minimal.kicad_pcb \
                     --svg reference/parity-overlay.svg",
        known_failures: &[],
        waive_drc: Some(
            "the RP2350's footprint is Raspberry Pi's, whose nine vias in the exposed pad have a \
             0.175 mm ring where JLCPCB asks 0.18 mm (README, The reproduction)",
        ),
    });
}
