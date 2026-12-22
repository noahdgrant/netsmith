//! Where each part comes from (design 1.3, `Sourcing`): its manufacturer and part number, from
//! its pick or its settled `.mpn` and `.manufacturer`, the picked row's suppliers, and its
//! `.assembly` and `.fitted`. This file belongs to W1.
//!
//! `.assembly` is stated when something other than the built-in default sets it: a narrowing,
//! a default in force (`?=`), or a cell of the picked row.

use netsmith_core::Assembly;
use netsmith_elaborate::model::{InstId, SlotId, Slotted};
use netsmith_resolve::model::Pick;
use netsmith_semantics::ir::Origin;

use crate::model::PartTable;
use crate::parts::{settled, settled_text, settled_variant};
use crate::{Cx, Sourcing};

/// One [`Sourcing`] per row of `table`, in its order.
pub(crate) fn sourcing(cx: &mut Cx<'_>, table: &PartTable) -> Vec<Sourcing> {
    table
        .rows
        .iter()
        .map(|row| {
            let inst = row.part.inst;
            let pick = pick_of(cx, inst);
            Sourcing {
                refdes: row.refdes.clone(),
                manufacturer: pick
                    .and_then(|p| p.manufacturer.clone())
                    .or_else(|| settled_text(cx, inst, "manufacturer")),
                mpn: pick
                    .map(|p| p.mpn.clone())
                    .or_else(|| settled_text(cx, inst, "mpn")),
                suppliers: pick.map(|p| p.suppliers.clone()).unwrap_or_default(),
                assembly: settled_variant(cx, inst, "assembly")
                    .and_then(Assembly::from_variant)
                    .unwrap_or(Assembly::Fab),
                assembly_stated: assembly_stated(cx, inst, pick),
                not_fitted: settled(cx, inst, "fitted").bool() == Some(false),
            }
        })
        .collect()
}

/// The pick of the order that picks a row for `inst`: its own, or its group's.
fn pick_of<'a>(cx: &Cx<'a>, inst: InstId) -> Option<&'a Pick> {
    let orders = &cx.board().orders;
    cx.resolved
        .picks
        .iter()
        .find(|p| orders[p.order.index()].insts.contains(&inst))
}

/// Whether a narrowing, a default or the picked row's cell sets the part's `.assembly`, not
/// the built-in default alone.
fn assembly_stated(cx: &Cx<'_>, inst: InstId, pick: Option<&Pick>) -> bool {
    let Some(slot) = builtin_slot(cx, inst, "assembly") else {
        return false;
    };
    let board = cx.board();
    let class = board.class(board.slot(slot).class);
    if class.narrowed.is_some() || !class.narrowings.is_empty() || class.default.is_some() {
        return true;
    }
    // A column of the order: stated when the picked row's cell is not empty.
    let (Some(order), Some(pick)) = (class.from_order, pick) else {
        return false;
    };
    let order = &board.orders[order.index()];
    order
        .insts
        .iter()
        .position(|&i| i == inst)
        .and_then(|k| order.columns.get(k))
        .and_then(|cols| cols.iter().position(|c| *c == Some(slot)))
        .and_then(|col| pick.cells.get(col))
        .is_some_and(|cell| cell.is_some())
}

/// The slot of the built-in member `name` of the part `inst` (12 2.1): a member the language
/// declares, or one the part inherits from the language's `Part`.
fn builtin_slot(cx: &Cx<'_>, inst: InstId, name: &str) -> Option<SlotId> {
    let program = cx.program();
    let i = cx.board().inst(inst);
    let m = program.def(i.def).members.iter().position(|m| {
        m.name == name
            && match &m.origin {
                Origin::BuiltIn => true,
                Origin::Inherited { from, .. } => Some(*from) == program.builtins.part,
                _ => false,
            }
    })?;
    match i.members.get(m)? {
        Slotted::Value(s) => Some(*s),
        _ => None,
    }
}
