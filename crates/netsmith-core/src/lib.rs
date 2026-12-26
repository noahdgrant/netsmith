//! Tool-independent design model: parts and the nets that join their pins.
//!
//! This is the seam between a future language front-end and the exporters.
//! It deliberately knows nothing about KiCad.

pub mod csv;
pub mod curve;
pub mod design_file;
pub mod designators;
pub mod job;
pub mod migrate;
pub mod offers;
pub mod package_sizes;
pub mod png;
pub mod supply;
pub mod timings;

mod assembly;
mod board;
mod cause;
mod design;
mod features;
mod interface;
mod note;
mod part;
mod preferred;
mod process;
mod regulator;
mod series;
mod sourced;

pub use assembly::Assembly;
pub use board::*;
pub use cause::*;
pub use design::*;
pub use features::*;
pub use interface::*;
pub use note::*;
pub use part::*;
pub use preferred::Preferred;
pub use process::*;
pub use regulator::*;
pub use series::Series;
pub use sourced::{Guideline, OldRoad, OldRoadValue, Sourced};

/// `led.nsm` has its physical file in `led.physical.nsm` (ADR 0048).
pub fn physical_file_name(source: &str) -> String {
    format!(
        "{}.physical.nsm",
        source.strip_suffix(".nsm").unwrap_or(source)
    )
}

/// The footprint a part is built with and the hash of its geometry, as a lock records it
/// (issue #1683): what a build reads of each part's footprint, by the part's path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedFootprint {
    /// Its id (`Resistor_SMD:R_0402_1005Metric`, `gen:SOT23(pins=3)`).
    pub id: String,
    /// The hash of its geometry (`netsmith_pcb::Footprint::geometry_hash`).
    pub hash: String,
}
