//! The PCB that `netsmith board fab` writes for ORBIT (`examples/orbit/`) against the original's, as
//! the parity checker (`netsmith_tools::parity`) judges it: the gate of the port's board stage. The
//! checker itself is tested in `rp2350_parity.rs`, on the RP2350A Minimal; this file only builds
//! ORBIT and gates on the must-match items of `reference/must_match.toml`.

use std::path::PathBuf;

use crate::common;

fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/orbit")
}

/// The router's default budget (see `rp2350_parity.rs`): this board routes completely in 41
/// million units of its work, a fiftieth of it, the same on every machine.
const ROUTE_BUDGET: Option<&str> = None;

/// Builds ORBIT with `netsmith board fab --locked` and no KiCad (the project needs none, ADR 0097) and
/// gates on the checker: the outline, the four plated holes, USB1, BAT1, J1, J2, SW1, SW2, BOOT0
/// and PWR1 must be `ok` on the board it writes, complete or INCOMPLETE; the committed overlay
/// must be the picture of that board.
#[test]
fn orbit_pcb_matches_the_original() {
    common::fab_matches_the_reference(&common::ParityGate {
        project: project(),
        tag: "orbit-parity-fab",
        parts: 48,
        min_ok: 129,
        route_budget: ROUTE_BUDGET,
        regenerate: "from examples/orbit run `netsmith board fab --locked`, then\n  netsmith \
                     dev parity fab/Orbit/Orbit.kicad_pcb --table \
                     reference/placements.toml --svg \
                     reference/parity-overlay.svg",
        known_failures: &[],
        waive_drc: None,
    });
}
