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

use netsmith_semantics::ir::OrderRows;

use crate::elab::{Cx, Oracle};
use crate::model::{IOrder, InstId, InstKind, OrderRowsRef, PinSource, Slotted};
use crate::places::{self, Env, Resolved};
use crate::tree;

/// Fills `cx.board.orders`.
pub(crate) fn build(cx: &mut Cx<'_>, oracle: &dyn Oracle) {
    let program = cx.program;
    let mut done: Vec<InstId> = Vec::new();
    for k in 0..cx.board.insts.len() {
        let inst = InstId::new(k);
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
        let pin_packages = cx
            .board
            .pins
            .iter()
            .enumerate()
            .filter(|(_, p)| insts.contains(&p.owner))
            .filter_map(|(k, p)| match &p.source {
                PinSource::Row {
                    packages: Some(pk), ..
                } => Some((crate::model::PinId::new(k), pk.clone())),
                _ => None,
            })
            .collect();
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
