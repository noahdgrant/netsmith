//! Tool-independent design model: parts and the nets that join their pins.
//!
//! This is the seam between a future language front-end and the exporters.
//! It deliberately knows nothing about KiCad.

pub mod design_file;
pub mod designators;
pub mod job;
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
mod process;
mod regulator;
mod sourced;

pub use assembly::Assembly;
pub use board::*;
pub use cause::*;
pub use design::*;
pub use features::*;
pub use interface::*;
pub use note::*;
pub use part::*;
pub use process::*;
pub use regulator::*;
pub use sourced::{Guideline, OldRoad, OldRoadValue, Sourced};
