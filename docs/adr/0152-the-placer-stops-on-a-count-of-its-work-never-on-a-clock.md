---
status: accepted
---

# The placer stops on a count of its work, never on a clock

The place budget (`--place-budget`, `place_budget` in `netsmith.toml`, issue #764) could be seconds (`120s`, `2m`), tries (`5tries`) or both. A budget of seconds cut a run short at a different move on a fast machine and a slow one, so one board could place on a laptop and fail in CI, and the layout file's seed that `fab` writes depended on the machine. ADR 0151 made the router stop on a count and left the placer open; the owner's plan (`docs/research/physical-what-is-needed.md`, section 3 requirement 1) asks the same of every stage. Test 3 (it rejects the obvious alternatives) and test 1 (`--place-budget 120s` is an error).

The budget is a count of one unit: a move the annealer tries, or a pose a legalising pass tries a part at (`netsmith_core::job::spend`). These are where the placer's time goes; the poses count too because on a crowded board a legalising pass tries thousands of poses for one part (issue #766). The move or pose a unit is refused for is not made: the run ends there, is judged as any run that ends short, and no retry and no seed after it is begun. Nothing in the placer reads a clock, so a board and a budget give the same placement and the same count on every machine, and a run that needs exactly its budget is not stopped. A try is no longer a unit: tries differ in size by a hundred times, and the seeds (`place_seeds`) already bound them by count.

The default is 30 million units, and every run has one (it was no limit). The hungriest example, enclosure_sensor, needs 1.8 million, so no example stops on it and every committed placement is unchanged. A debug build does about 25,000 units a second, so the whole default is about 20 minutes there. `--place-budget` takes `k`, `M`, `G` and `none`, as `--route-budget` does, and refuses less than 10k: that is less than one run on a board of four parts, and it catches a number of seconds written as before.

The wall clock is a hang guard, the same for the router and the placer: an hour (`netsmith_core::job::DEFAULT_HANG_GUARD`). Past it the placer stops and gives no board, and `fab` says `the placer hung: 60 min with no end; this is a fault of the placer, not a result`. The spec draft had 30 minutes. That is under three times the 11 minutes a debug build takes to spend the router's default, and a CI runner can be half as fast as a laptop. An hour is five times that, so only a hang meets it.

Rejected:

- **Keep tries and drop only seconds.** A try is deterministic, but a person who wants a bound on cost cannot set one with it: a try on a crowded board costs a hundred times one on a small board.
- **Count only the annealer's moves.** The legalising passes would then be unbounded by the budget, and on a crowded board they are much of the work.
- **No default budget.** As ADR 0151 says for the router: the placer's own counts bound a run, but a person needs a number to raise or lower, and CI and a laptop need the same one.
- **A new flag name** (as `--route-timeout` became `--route-budget`). `--place-budget` already names a budget and matches `--route-budget`. Its old values are errors that say the unit changed (`commands/moved.rs`, the parser, the manifest), and only a bare number below 10k could be read wrongly. The parser refuses it.

Cost. A run's length still depends on the machine; only its result does not. A board near its budget can tip over when a change to the placer does more work for the same placement, and it then fails in CI. `place_budget = "120s"` in `netsmith.toml` and `--place-budget 5tries` are errors that name the new spelling (`docs/MIGRATING.md`).
