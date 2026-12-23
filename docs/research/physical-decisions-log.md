# The physical side: decisions taken while the owner was away, for review

Decisions an agent took on the physical side without the owner, one short paragraph each, for the owner's final review.

## Physical spec draft

Written with the draft in `docs/spec/physical/` (2026-12-22). Each paragraph is a point the draft states as spec although neither section 7.1 of `physical-what-is-needed.md` nor the audit's answered questions 1–4 settle it. The points the draft leaves open are in `docs/spec/physical/questions.md`.

**The physical types are built in.** `Outline`, `Cutout`, `Keepout`, `HeightLimit` and `CaseModel` are known without an import and may be declared only in a physical file or an enclosure definition (P2 §4.2.3). Page 12's accepted rule is that what the tools read is built in, and the tools read these. Whether a keepout and a height limit are one type is open (question 6).

**Only lengths need a window.** The audit's answer to its question 1 (a requirement always has a tolerance; an exact pose is a lock) is applied to `.x`, `.y`, `.left`, `.right`, `.top` and `.bottom`, and to a relation between two parts. `.turn` and `.side` stay exact values, a set or a range: a turn is chosen, not measured to a tolerance (P2 §4.4.2).

**The physical file is not a module.** It is found by its source's stem, nothing imports from it, and its imports resolve as any file's (P2 §4.1). `src/main.physical.nsm` would otherwise be a module whose name breaks page 13's rule for file names.

**A part's physical facts are built-in members.** `.height`, `.standoff` (`0mm`), `.pin_protrusion` and `.turn_step` (`90deg`) join page 12's list, since the placer and the height checks read them. A board may narrow one on an instance in its circuit source (pins cut to a length); the physical file never states one (P3 §3.1). The needs document moves them to the part; where a board's own decision about them goes was not said.

**Places are kept at 1 nm.** The model holds a place as whole nanometres and a turn as whole millionths of a degree, and the layout and routes files write those numbers, so a file never rounds below a requirement's window (P4 §4.1, P7 §4). This is how requirement 6 of the needs ("rounded only when a file is written, never below a requirement's tolerance") is met with the least rule.

**The layout file loses `source`.** The audit kept it as provenance only; the needs document's list (poses, locks, one label, the seed) has no place for it, and the only thing it ever changed (an imported overlap) is a waiver now. Git keeps who wrote an entry (P4 §5).

**Stale entries are dropped on the next tool write.** The needs document says a stale entry is "dropped with a note"; the draft reads past it with a note at every build and leaves it out the next time a tool writes the file, so that a build never writes the file (P4 §4.3).

**No stage writes a committed file but the lock.** `board build` and `board fab` write the pick lock and the caches, never the layout or routes file. This is how the draft reads "one kind of writer per file": the layout file's writers are tools a person runs, not a stage that runs anyway (P1 §2.3). Where the found seed goes is open (question 21).

**A stale record of the routes file keeps its copper.** ADR 0030 drops a record whose pads moved; the guide and the code since #1328 keep it with a warning that names each open end. The draft takes the built rule (P5 §3.3).

**A placed-board cache.** `.netsmith/placed/<stem>.<board>.toml` holds the placed board, so that commands read it instead of placing again (the needs document's command merge depends on it). It follows ADR 0138's rules for keys, and no cache changes a result except `--reuse-routes` (P5 §4).

**The placer's budget is counts only.** The place budget loses its seconds (`120s+5tries` today), by requirement 1 of the needs (budgets are counts), which owner decision 3 applies to the router first (P7 §6.1).

**The hang guard is 30 minutes and gives no board.** A stage that reaches it stops with an error that says it hung; nothing of it is cached. So no output ever depends on the clock (P7 §6.4). The figure is a guess to be measured.

**Fab's findings fall into four kinds,** applied once at the end of the steps that ran: the board house's errors, requirements (`constraints`), guidelines (`guidelines`, `--strict`), notes. This is today's policy, named once (P7 §3.2).

**The KiCad import writes only what changed,** and KiCad's footprint lock is the layout entry's `lock`. A pose or a label KiCad did not move is not written, and other keys are kept (P8 §3.3–3.4; the audit's verdict on `routes import`, #1763). A round trip with no edit must change no byte of either file, held in CI on every port with a reference copy (P8 §4).

**Both tools' files go to `version = 2`.** The layout file's keys change; the routes file's priorities change meaning (#1766). A file of version 1 is read once, with errors that print the line to write in the physical file for its waivers and keepouts (P4, P5).

**A module's layout holds every part of the module or none, and its copper holds only nets inside it** (P6 §3.2). A partial layout cannot place the instance as one body, and copper on a net that leaves the module depends on the board.

## Copper connectivity

**Where the model lives and what it is built from.** `netsmith_geom::Connectivity` (`crates/netsmith-geom/src/connectivity.rs`) is built from the design rules check's copper items (`drc::model::Model`), so its nodes are the check's exact shapes and the check's item numbering, and the check reads it without a second copy. Its public constructors take an `Artwork` (`Connectivity::of`, which fills the pours, and `Connectivity::with_fills`, which takes fills the caller already has). It is built from `Artwork` and not yet from the board model; that waits for the staged board types (step 3).

**One join rule.** Two nodes of a net are joined when their copper runs into each other by more than `JOIN`, with KiCad's arc exception (issue #1542), as the check joined them before. The rule moved from `drc/connect.rs` into the model; `connect.rs` keeps only the wording of the findings.

**Pours join through their fill, piece by piece.** Each piece of a zone's fill on a layer is a node, so a piece that a track of another net cuts off is a piece of its own. The fill is the one the board file holds, else the one `fill.rs` works out, shared once per check with the pour rules (`Model::judged`). Where it cannot be worked out (the outline is not closed, or two zones of one layer overlap with one priority), the zone's outline stands in and the model says so (`Connectivity::unmeasured`, `PourReach::NotMeasured`). The check now reports as `unconnected_items` a pad the pour's outline holds but no spoke or copper joins, as KiCad does; it used to see such a pad as joined. One test changed for it (`a_pad_a_track_of_another_net_cut_off_from_its_fill_is_a_pad_island_cut`).

**`starved_thermal` stays KiCad's count (issue #1771).** It counts a relief's spokes on the fill and the pad's tracks and vias with one end in the pad, grown by half the gap, and the other on the fill, as KiCad 9's `drc_test_provider_zone_connections.cpp` does. A via is a track with both ends at its centre, so a via in the pad whose centre is on the fill counts; that is new here. Nothing else counts. KiCad 9.0.9 still reports the pad starved when a teardrop or a solid patch of its net joins it to the pour (both tried on `plane_vias`'s corner board), so a rule that cleared a pad that any copper joins to a fill disagreed with KiCad, and `kicad_drc::kicad_checks_the_fill_fab_writes_as_it_is_...` failed. The fill report and `routes join-pad` read the same count. What #1771 asks, a note that a starved pad is joined solidly another way, is left open there: it belongs in the wording of the finding, or in a rule of netsmith's own, not in KiCad's rule.

**The ratsnest reads the model, except for the router's start.** `Ratsnest::of` (fab's list of unrouted connections, `routes show`, the router's `left`) joins routed copper and zone fills by the model whenever the board has tracks, vias or fills: a pad under a wider track (#1769) and a pad that a zone's fill runs into off its centre (#1768) are joined. The router's start, `Ratsnest::without_pour_fills`, keeps the old box-and-centre-line joins, because another rework of the router is under way. #1770 is left for after it lands. The pours of an unlocked net, and the planes, are joined as before: a plane through the vias that reach it, and an unlocked net's pour not at all, since the router routes those nets in full. Whether `of` should join an unlocked net's pour by its fill is part of #1770.

**Places round to the board file's precision.** The model reads the board through the KiCad tree, which holds places to 0.1 µm. A track's end exactly at the touching distance is on either side of the join by that rounding, as it is in KiCad. One ratsnest test now tries the touch 0.2 µm past it.

**Track drop says what it does not measure (issue #1765).** A power net with tracks and a current that a plane, a pour or a zone carries is listed by `Board::track_drops_unmeasured` with `not measured: zone: ...`, and `fab` prints it as a note of the `track drop` guideline. The drop is not yet computed on the model's nodal network. That needs a fill's resistance, which is not modelled; the network gives each fill as a place of no resistance and says so.

**The current network is built, but nothing reads it yet.** `Connectivity::network` turns a net into places and conductors (each track between the places its ends join; a join on a track's middle is taken at its nearer end). `track_current`, `via_current` (#1767), `board resistance` and the track drop move onto it in a later step, with a current solver.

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
