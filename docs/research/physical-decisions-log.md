# Decisions on the physical side, for the owner's review

The decisions the agents took on their own while carrying out the owner's plan (`physical-what-is-needed.md`, section 7.1), one short paragraph each, so that the owner can review them at the end.

## Router work budget

**The unit is one state a search takes from its queue** (or the flood before a search from its stack). The searches are where the router's time goes, and the count follows it within a factor of four over the examples, measured with a debug build on 2026-12-22 (`board fab --route-budget none`, `NETSMITH_TIMINGS=1`, units over the seconds of `fab.route`): 4.4 million units a second on orbit, 3.9 on rp2350_minimal, 3.7 on buck_converter and linear_regulator, 3.1 on enclosure_sensor, 2.6 on power_manifold_charger, 1.2 on easyduino_esp32s3. A count of searches, the other choice (and the spec draft's first option, question 31), was rejected: a search of a few cells and one of the whole board count the same, so it would track the cost of a run far worse. The searches remembered by the router's memo are free, as they are in time.

**The default budget is 2 billion units.** What the examples need, unbounded: rp2350_minimal 124 million (all in the trial at the track margin, which gets a quarter of the budget), orbit 41 million, easyduino_esp32s3 20 million, enclosure_sensor 11 million, the single-file examples under half a million each; power_manifold_charger, which does not route completely, ends on the router's own counts after 711 million (123 million in the trial). So the trial has four times what the hungriest example needs and no example stops on the budget, while a run that does not finish ends on the counts well inside it. A debug build spends the whole budget in about eleven minutes.

**The budget stops exactly.** A search asks the meter for each unit; when none is left it stops at that state, the router is out of budget, and the lines not reached are `out-of-budget`. A run that needs exactly its budget is not stopped (the budget is spent only when a unit past it is asked for), so `--route-budget N` with the N a run printed gives the same copper. The report of the lines left looks past the budget for 32 lines, as it looked past the time, and that work is not counted.

**The hang guard is an hour, and a hang is a fault, not a result.** Past it the router stops and sets `Routing::hung`; `fab` says `the router hung ...; this is a fault of the router, please report it` in place of the budget's message, `dev route` and the editor say it too. An hour is five times what a debug build takes to spend the default budget, so only a hang meets it.

**`--route-timeout` is retired, not renamed.** Its value was seconds and the new one is a count, so `commands/moved.rs` gets a table of retired flags: the old flag and its value are dropped from the line it writes back (the default budget then applies) and the error says what replaced it and that the unit changed. `0` meant no limit for the timeout; the budget spells it `none`, and takes `k`, `M` and `G` because the counts are large.

**The budget is also a key of `netsmith.toml`** (`route_budget`, an integer), read by `fab`, `order`, `dev route`, `view pcb --route` and the editor, with the flag winning. A project whose board needs more than the default must be able to say so once, or CI and a person's machine would route it with different budgets.

**The margin trial gets a quarter of the budget, and the route at the least track what the trial left** (as it got a quarter of the time), and `Routing::work` of the result is the two together. `carry::reroute`'s second run, round the parts that moved, keeps the whole budget, as it kept the whole time.

**The pin optimizer no longer has a clock.** Its rounds shared the route timeout from the first failure, and its search was cut by the same clock, so the pins, and with them the copper, depended on the machine. Each round's route now has the whole budget and the rounds stay bounded by their count (3); the search is bounded by a count of 10000 candidates scored (`pin_swap::MAX_SCORES`), asked before each one as the clock was. `pin_swap::Clock`, `Budget`, `remake_timeout` and `REMAKE_FLOOR` are gone, and with them the two tests that moved a fake clock. A pin run that does not route can now take up to five routes of the whole budget.

**`routes route` and the editor's preview of a track's crossed nets get the default budget and the hang guard**, which they did not have (their work was bounded by their own counts only).

**Two parity gates route with a small budget, two with the default.** rp2350_minimal and power_manifold_charger take `--route-budget 20M`: the gate reads the places of the parts, and a count keeps the INCOMPLETE board the same on every machine. easyduino_esp32s3 and orbit route completely well inside the default, so they get no flag.

**rp2350_minimal is fabbed by `check-no-kicad.sh` again; power_manifold_charger is not.** rp2350_minimal was skipped because the router needed 35 s of a 60 s run and a stopped run exits 1; with the budget it routes completely on every machine (about a minute of the debug binary in all). power_manifold_charger does not route completely in any budget (16 connections left when its counts end), so it stays in `no_fab`, with its reason rewritten in counts.

**`Stage::OutOfTime` is `Stage::OutOfBudget`**, `out-of-budget` in `routing-report.json` and `not finished, the work budget was spent` in `routing-failure.txt`: the old words would name a cause that no longer exists. A program that read `out-of-time` has to read the new word (in `docs/MIGRATING.md`).
