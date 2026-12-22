//! Orders (07 4.3; 08): one per part instance or group, with its column slots, where its rows
//! are, and the pins that exist only in some packages (07 4.1.3).
//!
//! - A part instance whose definition (or a generic it provides) has an `order` table has an
//!   [`IOrder`]. The members of a group of parts are one row (02 rule 5), so a group has one
//!   order for every member, explicit and tail, with every member's column slots.
//! - `pin_packages` lists every pin of the order's instances whose row exists only in some
//!   packages: the solver keeps a row whose package has them all joined (design 1.4).
//!
//! This file belongs to EP4.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_semantics::ir::OrderRows;

use crate::elab::{Cx, Oracle};
use crate::model::{IOrder, InstId, InstKind, OrderRowsRef, PinId, PinSource, Slotted};
use crate::places::{self, Env, Resolved};
use crate::tree;

/// Fills `cx.board.orders`.
pub(crate) fn build(cx: &mut Cx<'_>, oracle: &dyn Oracle) {
    let program = cx.program;
    let mut done: BTreeSet<InstId> = BTreeSet::new();
    // The pins with a row only in some packages, by owner, in the board's order.
    let mut by_owner: BTreeMap<InstId, Vec<(PinId, BTreeSet<String>)>> = BTreeMap::new();
    for (k, p) in cx.board.pins.iter().enumerate() {
        cx.work.steps += 1;
        if let PinSource::Row {
            packages: Some(pk), ..
        } = &p.source
        {
            by_owner
                .entry(p.owner)
                .or_default()
                .push((PinId::new(k), pk.clone()));
        }
    }
    for k in 0..cx.board.insts.len() {
        let inst = InstId::new(k);
        cx.work.steps += 1;
        if done.contains(&inst) {
            continue;
        }
        let i = cx.board.inst(inst);
        if i.kind != InstKind::Part {
            continue;
        }
        let Some((table_of, table)) = tree::run_defs(program, i.def)
            .into_iter()
            .find_map(|d| program.def(d).order.as_ref().map(|t| (d, t)))
        else {
            continue;
        };
        let insts = members_of_group(cx, inst);
        done.extend(&insts);
        let mut columns = Vec::with_capacity(insts.len());
        for &member in &insts {
            let env = Env::at(member);
            let mut row = Vec::with_capacity(table.columns.len());
            for c in &table.columns {
                row.push(match places::resolve(cx, oracle, &env, c) {
                    Resolved::Slot(s) => Some(s),
                    _ => None,
                });
            }
            columns.push(row);
        }
        let rows = match &table.rows {
            OrderRows::Inline(_) => OrderRowsRef::Inline,
            OrderRows::Catalog(f) => OrderRowsRef::Catalog(f.clone()),
        };
        let mut pin_packages: Vec<(PinId, BTreeSet<String>)> = insts
            .iter()
            .filter_map(|i| by_owner.get(i))
            .flatten()
            .cloned()
            .collect();
        // In the board's order of pins, as a walk of every pin gives them.
        pin_packages.sort_by_key(|(p, _)| *p);
        pin_packages.dedup_by_key(|(p, _)| *p);
        cx.board.orders.push(IOrder {
            insts,
            table_of,
            columns,
            rows,
            pin_packages,
        });
    }
}

/// The instances one row is picked for with `inst`: every member of the group it is a member
/// of, or itself.
fn members_of_group(cx: &Cx<'_>, inst: InstId) -> Vec<InstId> {
    let i = cx.board.inst(inst);
    if let Some((parent, member)) = i.parent
        && let s @ Slotted::Group(_) = cx.board.inst(parent).member(member)
    {
        let list = tree::children(s);
        if list.contains(&inst) {
            return list;
        }
    }
    vec![inst]
}
