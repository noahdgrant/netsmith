//! The placer: where the parts of a board go.
//!
//! ```text
//! Design --board_from_design--> Placed --(netsmith-router)--> Routed (with tracks and vias)
//! ```
//!
//! [`board_from_design`], [`board_from_design_placed`] and [`place_subset`] move and turn the
//! footprints by simulated annealing (ADR 0033, the header of `anneal.rs`), keeping to the
//! requirements of the physical file (ADR 0045). [`precheck`] says, before any placing, what
//! those requirements prove. [`stage::regenerate`] places one module again with the rest held (the
//! header of `regenerate.rs`). [`Quality`] measures a placement, and [`stage::routing_counts`] what the
//! objective for routing (`PlaceOptions::routing_objective`, issue #1534) asks of one.
//!
//! The board model, the options the placer is told and its refusals
//! ([`netsmith_pcb::PlaceOptions`]), and the measure of a placement ([`netsmith_pcb::Quality`])
//! are in `netsmith-pcb`; the router is `netsmith-router`. This crate depends on
//! `netsmith-pcb`, never the reverse (issue #518), and not on the router (issue #607): a change
//! to the router runs none of the placer's tests.

mod anneal;
mod board;
mod counts;
mod delegates;
mod fit;
mod labels;
mod place;
mod regenerate;

#[cfg(test)]
mod pcb_fixtures;
#[cfg(test)]
mod testlib;

/// The placer's functions that read or change a placed board, on the stage they take
/// ([`netsmith_pcb::stage::Placed`]). The crate's root has each under the same name with the
/// `&Board` it took before the staged board (`delegates.rs`), until step f of
/// `docs/research/staged-board-design.md` puts these there.
pub mod stage {
    pub use crate::counts::routing_counts;
    pub use crate::labels::settle_labels;
    pub use crate::regenerate::{module_paths, regenerate};
}

pub use board::{board_from_design, board_from_design_placed, board_where_ended, precheck};
pub use counts::RoutingCounts;
pub use delegates::{module_paths, regenerate, routing_counts, settle_labels};
pub use netsmith_pcb::{DecouplingDistance, Quality, crossings};
pub use place::{PlaceError, place_subset};
pub use regenerate::{DEFAULT_MARGIN, RegenerateError, Regenerated, in_module};
