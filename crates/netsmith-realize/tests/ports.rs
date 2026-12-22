//! The ported examples (design 6.1): each checks, elaborates and resolves with no error, and
//! picks the part numbers its example's committed lock records when it prefers them.

use std::collections::BTreeMap;

use crate::common::{PORTS, errors, example_picks, resolve_board, resolve_port};
use netsmith_resolve::Resolved;

/// Each part's picked part number, by its path.
fn picks(done: &Resolved) -> BTreeMap<String, String> {
    let board = &done.elaborated.board;
    let mut out = BTreeMap::new();
    for pick in &done.picks {
        for &inst in &board.orders[pick.order.index()].insts {
            out.insert(board.inst(inst).path.0.clone(), pick.mpn.clone());
        }
    }
    out
}

#[test]
fn every_port_resolves_with_no_error() {
    for &(module, name, _) in PORTS {
        let done = resolve_board(module, name);
        assert!(done.elaborated.is_ok(), "{module}::{name} elaborates: {:?}", errors(&done));
        assert_eq!(errors(&done), Vec::new(), "{module}::{name} resolves");
    }
}

#[test]
fn every_port_can_pick_what_its_example_locks() {
    for &(module, name, stem) in PORTS {
        let done = resolve_port(module, name, stem);
        assert_eq!(errors(&done), Vec::new(), "{module}::{name} resolves");
        assert_eq!(picks(&done), example_picks(stem), "{module}::{name}");
    }
}
