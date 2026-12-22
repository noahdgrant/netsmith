//! Cases (14 4.1): each case's narrowings, kept out of the base flow (14 4.1.2).
//!
//! One [`ICase`] per case of each instance that runs a definition with cases, in the board's
//! order. Its relations are built as `relations.rs` builds the base's, with their `case`, so
//! the flow and the solver tell them from the base by it.
//!
//! This file belongs to EP4.

use std::collections::BTreeMap;

use netsmith_semantics::ir::Stmt;
use netsmith_semantics::ir::walk::Section;

use crate::elab::{Cx, Oracle, Placed};
use crate::model::{CaseId, ICase, InstId};
use crate::relations;

/// Fills `cx.board.cases`, and the relations of their narrowings with their `case`.
pub(crate) fn build(cx: &mut Cx<'_>, stmts: &[Placed<'_>], oracle: &dyn Oracle) {
    // The case of each (instance, definition, index), in the order first listed.
    let mut seen: BTreeMap<(InstId, netsmith_semantics::ids::DefId, usize), CaseId> =
        BTreeMap::new();
    let branches = crate::lower::Branches::new(cx, stmts);
    for s in stmts {
        let Section::Case(k) = s.section else {
            continue;
        };
        let owner = s.env.owner();
        let id = match seen.get(&(owner, s.def, k)) {
            Some(&id) => id,
            None => {
                let case = &cx.program.def(s.def).cases[k];
                let id = CaseId::new(cx.board.cases.len());
                cx.board.cases.push(ICase {
                    name: case.name.clone(),
                    inst: owner,
                    board: crate::system::board_root(&cx.board, owner),
                    narrowings: Vec::new(),
                    at: case.at,
                });
                seen.insert((owner, s.def, k), id);
                id
            }
        };
        if matches!(s.stmt, Stmt::Relation(_)) {
            let made = relations::relation(cx, oracle, &branches, s, Some(id));
            cx.board.cases[id.index()].narrowings.extend(made);
        }
    }
}
