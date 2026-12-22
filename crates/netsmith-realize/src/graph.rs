//! What the board's graph says of its pins and nets (design 4.5): the power flow of each
//! `power` pin, from the DC elements' operands and the sign of its current; the rail nets, both
//! nets of every held pair; and the interface and module instances with their members on nets.
//! This file belongs to W2; until it lands it is a stub.

use netsmith_core::{InterfaceInstance, ModuleInstance, Part};

use crate::Cx;
use crate::model::PartTable;

/// Sets `PartPin::power_flow` of the power pins of `parts`, which are the rows of `table`.
pub(crate) fn power_flow(_cx: &mut Cx<'_>, _table: &PartTable, _parts: &mut [Part]) {}

/// Both nets of every held pair of the DC analysis (`DcResult::held`), by name, sorted and
/// deduplicated.
pub(crate) fn rail_nets(_cx: &mut Cx<'_>, _table: &PartTable) -> Vec<String> {
    Vec::new()
}

/// The interface instances, and the offers whose lines are on nets, by path, each with its own
/// pins that are on a net with a pad.
pub(crate) fn interfaces(_cx: &mut Cx<'_>, _table: &PartTable) -> Vec<InterfaceInstance> {
    Vec::new()
}

/// The module instances in the order of declaration, each with its own pins and the pins of
/// the interfaces it declares itself that are on nets.
pub(crate) fn modules(_cx: &mut Cx<'_>, _table: &PartTable) -> Vec<ModuleInstance> {
    Vec::new()
}
