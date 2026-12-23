---
status: accepted
---

# The router stops on a count of its work, never on a clock

The router stopped at a wall-clock deadline (`--route-timeout`, 300 s by default). One board could then route completely on a fast machine and be INCOMPLETE on a slow one, or on a busy CI runner, and the copper of a board the clock cut short changed from run to run. That breaks the bet that CI for hardware stands on: the same input gives the same bytes on any machine. The owner decided on 2026-12-22 (`docs/research/physical-what-is-needed.md`, 7.1 decision 3) that a work budget comes first, before any other rework, with a wall clock kept only as a hang guard. Test 3 (it rejects the obvious alternative), and test 1 (`--route-timeout` is gone from the command line).

The budget (`RouteOptions::work_budget`, `--route-budget`, `route_budget` in `netsmith.toml`) is a count of one unit: a state a search takes from its queue, or a flood from its stack. The searches are where the router's time goes, and the count tracks it within a factor of four over the examples (1.2 to 4.4 million units a second in a debug build). A search asks for each unit, and when none is left it stops at that state; everything after it is decided by the same count, so where a run stops, and its copper, are the same on every machine. A run that needs exactly its budget is not stopped. The default, 2 billion, is sixteen times what the hungriest example that routes completely needs (rp2350_minimal, 124 million, all in the trial at the track margin, which gets a quarter).

The wall clock is a hang guard of an hour (`RouteOptions::hang_guard`). Past it the router stops and reports that it hung, and `fab` says so as a fault of the router to report, never as a result to order from.

Rejected:

- **A count of searches** (the spec draft's first option). A search over a window of a few cells and one over the whole board count the same, so the count would track the cost of a run poorly; the rip-up rounds and the negotiation already bound their searches by count, and the budget is above them.
- **A clock that is only slower** (a longer timeout). It moves the machine at which a board fails; it does not remove it.
- **No budget at all.** The router's own counts bound every stage, but a change to one of them could make a run unbounded in practice, and a person needs a number to raise or lower.
- **One budget shared by the pin optimizer's rounds** from the first failure, as the time budget was. Each round's route now has the whole budget and the rounds are bounded by their count (3), so the pins and the copper are the same on every machine.

Cost. A run's length still depends on the machine; only its result does not. A board near its budget can be tipped over by a change to the router that does more work for the same copper, which then shows as a failure in CI, not on one person's laptop. `--route-timeout` is an error that names `--route-budget`. In `routing-report.json` a line the budget stopped is `out-of-budget` (was `out-of-time`).

Left open:

- The placer's budget still has seconds (`--place-budget 120s`); it should become counts only, as the router's has.
- The memo of searches makes a repeated search free, so the unit counts what the router did, not what a cold run would do.
