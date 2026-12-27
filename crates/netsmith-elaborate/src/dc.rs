//! DC elements (07 4.2): one per part instance, or per group representative with its
//! multiplicity, its operands resolved to pin nodes, rails, slots or `Absent`.
//!
//! - An instance's DC statement is its own definition's, or else the first of the generics
//!   it provides that has one (`tree::run_defs`): `Zbuck`'s is `BuckIc`'s. An open generic
//!   member (a contract) has its generic's, as the rest of the board sees it (design 1.3).
//! - An operand that names a pin is `Pin`; a rail is `Rail` with its two pins in the order
//!   its interface declares them (checker open question 4); a value is `Value`; an optional
//!   member the instance does not have (`Zbuck2`'s `.en`) is `Absent`, and one of an open
//!   generic, which a provider may lack, is `Pending` with the provider's key. A switching
//!   regulator's `catch:` is `Part`, the diode's instance: `Absent` where a provider fills no
//!   catch diode, and `Pending` in an open generic. An optional operand the statement does
//!   not write is left out of `operands`.
//! - A tail's element has the tail's multiplicity: the solver scales its terms by the
//!   product of `n - lo` over the tails it is inside (`Mult`).
//!
//! The equations an element writes are the solver's (design 1.5, item 4).
//!
//! This file belongs to EP4.

use std::collections::BTreeMap;

use netsmith_semantics::ir::Ty;

use crate::elab::{Cx, Oracle};
use crate::model::{IDc, InstId, Operand, Slotted};
use crate::places::{self, Env, Resolved};
use crate::tree;

/// Fills `cx.board.dc` from the DC statement of every part instance (its own, or the one of a
/// generic it provides).
pub(crate) fn build(cx: &mut Cx<'_>, oracle: &dyn Oracle) {
    let program = cx.program;
    for k in 0..cx.board.insts.len() {
        let inst = InstId::new(k);
        let def = cx.board.inst(inst).def;
        let Some(stmt) = tree::run_defs(program, def)
            .into_iter()
            .find_map(|d| program.def(d).dc.first())
        else {
            continue;
        };
        let env = Env::at(inst);
        let mut operands = BTreeMap::new();
        for (name, place) in &stmt.operands {
            let op = match places::resolve(cx, oracle, &env, place) {
                Resolved::Pin(p) => match places::open_optional(program, &cx.board, p) {
                    Some(key) => Operand::Pending(vec![key]),
                    None => Operand::Pin(p),
                },
                Resolved::Slot(s) => Operand::Value(s),
                // A switching regulator's catch diode is a part (07 4.2.3).
                Resolved::Inst(i) if *name == "catch" => Operand::Part(i),
                Resolved::Pending(keys) if *name == "catch" => Operand::Pending(keys),
                Resolved::Inst(i) | Resolved::Element(i, _) => match rail(cx, i) {
                    Some(op) => op,
                    None => continue,
                },
                _ => Operand::Absent,
            };
            operands.insert(*name, op);
        }
        let mult = cx.board.inst(inst).mult.clone();
        cx.board.dc.push(IDc {
            inst,
            element: stmt.element,
            operands,
            mult,
            at: stmt.at,
        });
    }
}

/// A rail operand: the instance's two pins, in the order its definition declares them.
fn rail(cx: &Cx<'_>, inst: InstId) -> Option<Operand> {
    let i = cx.board.inst(inst);
    let d = cx.program.def(i.def);
    let mut pins = d
        .members
        .iter()
        .enumerate()
        .filter(|(_, m)| m.ty == Ty::Pin)
        .filter_map(|(k, _)| match &i.members[k] {
            Slotted::Pin(p) => Some(*p),
            _ => None,
        });
    let pos = pins.next()?;
    let neg = pins.next()?;
    Some(Operand::Rail { pos, neg })
}
