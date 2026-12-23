//! The router's work budget (`RouteOptions::work_budget`): a count of work, the states its
//! searches take from their queues, and never a time. These tests assert on the count and on
//! the copper, never on a duration: the same board and budget give the same copper and the same
//! count however fast the machine, and however slow a listener is.

use std::time::Duration;

use crate::seeded::Seeded;
use crate::common;
use crate::guard;

use netsmith_pcb::stage::Routed;
use netsmith_router::{RouteOptions, Routing, Stage, route_with};

use common::hard_boards;

/// Routed 44 of the hard boards needs a rip-up, so its run is more than one pass of searches.
fn board() -> Routed {
    hard_boards(45).remove(44).seeded()
}

fn routed(budget: Option<u64>, progress: Option<fn(&str)>) -> (Routed, Routing) {
    let mut board = board();
    let routing = route_with(
        &mut board,
        RouteOptions {
            work_budget: budget,
            hang_guard: Some(guard::GUARD),
            progress,
            ..RouteOptions::default()
        },
    );
    assert!(!routing.hung, "the router hung");
    (board, routing)
}

/// A listener that takes its time over every message: the wall clock of the run changes, and
/// nothing it routes may.
fn slow(_: &str) {
    std::thread::sleep(Duration::from_millis(20));
}

#[test]
fn the_same_board_and_budget_give_the_same_copper_and_the_same_work() {
    let (whole, full) = routed(None, None);
    assert!(!full.stopped, "no budget, no stop");
    assert!(full.left.is_empty(), "{:?}", full.left.lines);
    assert!(full.work > 0);
    let (again, second) = routed(None, Some(slow));
    assert_eq!(second.work, full.work);
    assert_eq!(again, whole, "a slow listener changed the copper");

    // A budget the run needs all of stops nothing: the stop is the count, not the clock.
    let (exact, at_budget) = routed(Some(full.work), None);
    assert!(!at_budget.stopped);
    assert_eq!(at_budget.work, full.work);
    assert_eq!(exact, whole);
}

#[test]
fn the_budget_stops_the_router_at_its_count_and_the_copper_is_the_same_each_time() {
    let (_, full) = routed(None, None);
    let half = full.work / 2;
    let (a, first) = routed(Some(half), None);
    let (b, second) = routed(Some(half), Some(slow));
    // It stopped at the very unit the budget allows: no search takes a state past it.
    assert!(first.stopped && !first.hung);
    assert_eq!(first.work, half);
    assert_eq!(second.work, half);
    // And the same copper, byte for byte, with the lines it did not reach left.
    assert_eq!(a, b);
    assert_eq!(first.left, second.left);
    assert_eq!(a.ratsnest().len(), first.left.len());
}

#[test]
fn a_budget_of_nothing_routes_nothing_and_names_the_budget_for_every_line() {
    let (board, routing) = routed(Some(0), None);
    assert!(routing.stopped && !routing.hung);
    assert_eq!(routing.work, 0);
    assert!(board.tracks.is_empty());
    assert!(!routing.why.is_empty());
    assert!(routing.why.iter().all(|w| w.stage == Stage::OutOfBudget));
    assert_eq!(
        Stage::OutOfBudget.to_string(),
        "not finished, the work budget was spent"
    );
}

#[test]
fn a_hang_guard_that_has_passed_stops_the_router_and_says_it_hung() {
    let mut board = board();
    let routing = route_with(
        &mut board,
        RouteOptions {
            hang_guard: Some(Duration::ZERO),
            ..RouteOptions::default()
        },
    );
    assert!(routing.stopped && routing.hung);
}
