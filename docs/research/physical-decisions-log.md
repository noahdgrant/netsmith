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

## Placer work budget

**The unit is one move the annealer tries, or one pose a legalising pass tries a part at** (`netsmith_core::job::spend`). Both are where the placer's time goes; on a crowded board a legalising pass tries thousands of poses for one part (issue #766), so a count of moves alone would leave the budget blind to it. A try (one run in a fixed outline), the old unit of `5tries`, was dropped: a run on a crowded board costs a hundred times one on a small board, and `place_seeds` already bounds the tries by count. The 300 probe moves that set a run's first temperature are not counted; they are fixed and small.

**The budget stops exactly, and nothing in the placer reads a clock.** The move or pose a unit is refused for is not made; the run ends there and is judged as any run that ends short, and `job::spent` stops any retry, shared-face run or seed after it. A run that needs exactly its budget is not stopped (only the unit past it is refused), so `--place-budget N` with the N `fab` printed gives the same placement. The annealer's look at the clock every 256 moves (`ASK_EVERY`) and the legalising pass's look at each part are gone.

**The default is 30 million units, and every run has one** (the default was no limit). Measured with a debug build on 2026-12-22 (`board fab --place-budget none`, `NETSMITH_TIMINGS=1`): enclosure_sensor 1,793,528 units (`fab.place` 61.6 s), power_manifold_charger 531,146 (20.7 s), orbit 257,658 (10.3 s), easyduino_esp32s3 233,595 (11.4 s), rp2350_minimal 206,105, outline_and_pours 36,618, buck_converter 33,071, the other single-file examples 9,063 to 15,214. A board that no seed places (50 0805 resistors on 12 x 16 mm, all 8 seeds) spends 3,584,504. So the default is 16 times the hungriest example and 8 times that failing search, and no example stops on it: every committed placement and layout-file seed is the same as with no limit. A debug build does 20,000 to 30,000 units a second, so the whole default is about 20 minutes there.

**The hang guard is an hour, for the router and the placer alike** (`netsmith_core::job::DEFAULT_HANG_GUARD`; the router's `DEFAULT_HANG_GUARD` is now that constant). The spec draft said 30 minutes and #1790 an hour. A debug build takes 11 minutes to spend the router's default budget and about 20 to spend the placer's, and a CI runner can be half as fast as the laptop measured, so 30 minutes is too close to a run that would end. An hour is three to five times what a debug build needs, which only a hang meets. The spec page (`07-stage-contracts.md`, section 6) now says an hour. The guard is read every 1024 units, so the placer stops at a counted unit when it fires, and the seed search then gives no board: `the placer hung: 60 min with no end; this is a fault of the placer, not a result` (`PlaceFailure::Hung`). The editor reports it as an internal error.

**`--place-budget` keeps its name; its old values are errors.** Its name already says budget and matches `--route-budget`, so it was not renamed as `--route-timeout` was. `commands/moved.rs` has a table of flags whose value changed unit (`RETIRED_VALUES`): a value with `s`, `m`, `min`, `try` or `tries`, or one with a `+`, is dropped with its flag and the error names the new unit. A bare number was seconds before and is a count now, so the parser refuses anything under 10k with the same reason; 10k is less than one run on a board of four parts (2,000 moves at least, plus the legalising), so no real budget is refused. In `netsmith.toml`, `place_budget` is now an integer, and a string (the old `"120s"`) is an error that says the unit changed, from a deserializer of its own, so it does not read as a plain type error.

**The work is printed and kept.** `fab` says `Board: the placer did N units of work of its budget of B` for each board, also before a refusal that no seed places it, and `layout::Seeds::work` carries the count. `Seeds::report` says `placed nothing in a budget of B units` when the budget ran out. `Seeding::from(seeds)` (the layout commands and the editor) and `FabOptions::default` now carry the default budget and the hang guard, where they had no limit.

**The solver's searches spend a unit for each trial**, where they counted a try: `job::spend_try` is gone. No caller limits the solver, so nothing changes there.

## Keepout owner (#1745)

**A part's keepout is a rule area of its footprint.** The export writes every keepout a part carries (`BoardKeepout.part`) inside that part's footprint in the `.kicad_pcb`, not as a board-level rule area; the board's own keepouts stay at board level. The owner is then data in the one file both checks read: netsmith's DRC already excuses a zone's owner footprint, and KiCad 9's check does the same (measured with kicad-cli 9 on the issue's board: board-level, KiCad flags `Footprint H1` and `NPTH pad of H1`; in the footprint with pads allowed, nothing). It survives KiCad's own load and save (checked with `pcbnew.LoadBoard`/`SaveBoard`), and `routes import` reads only board-level zones, so the head no longer shows up there as "a rule area left out". Carrying the owner in the artwork model alone was the other option; it would leave KiCad's check flagging the hole, so the two checks would disagree.

**An owned rule area allows pads.** KiCad flags a footprint's own pads inside its own rule area (the hole's NPTH pad, measured), so `pads` is `allowed` for a keepout a part carries; `footprints` still keeps every other part, pads and all, out. A board keepout still forbids pads when it forbids parts. Cost: KiCad reports `lib_footprint_mismatch` on the hole, since its footprint now differs from the library's; netsmith already ignores that rule (`netsmith-fab/src/kicad_drc.rs`), as every footprint it writes differs from KiCad's stock library.

**The head is named by its member, not a prefix.** `HEAD_ZONE = "screw head of "` is gone; the keepout is `hole.head_diameter`, the same `<part>.<member>` path every keepout a part carries has. The finding still says "the screw head of `hole`": `netsmith_core::head_of` reads the member, as `underside_of` reads `.underside_keepout`. Ownership never depends on the name. Adding a kind field to `Keepout` was the alternative, but it touches more than 100 constructors to change one message's wording.

**Pictures match a keepout by name and owner.** `rule_areas_to_draw` used to draw every footprint rule area. Now it leaves out one whose name and owner footprint match a part's keepout, so the head is drawn once, as a keepout, and not again as a footprint's rule area.

## Router start on the shared model (#1770)

**Pours join by their fill from the start, on the ratsnest and on the router's start alike.** `Ratsnest::of` (`routes show`, fab's list of unrouted connections, the editor) now joins an outer pour of a net that no routes file locks and that has no plane by the pour's fill, computed as the Gerbers fill it round the copper the board has, joined by `netsmith_geom::Connectivity`. The router starts from `Ratsnest::router_start`, which is the same list. On a board with no plane the two are equal, so `routes show` and the router agree. This is the owner's rule (audit questions 10 and 11) and the audit's question 3 recommendation for a two-layer board with full pours ("fill first"). The router's start also joins its kept copper by the model now, not by boxes and centre lines.

**A plane's net keeps the route-then-remove way.** A plane net's outer pours join nothing at the router's start, as before: each pad gets its own via, and `pour_pads` takes out the vias the pour makes redundant once the board is routed and stitched. `Ratsnest::of` still fills them only to reach a via. This is the one place the router's start and `routes show` differ, and only on a board with a plane and vias already on it. A locked net's pour still joins its layer whole.

**A pad the pour's fill starves keeps its line.** A pad the fill joins by fewer than two spokes and tracks (`ThermalJoin::starved`, KiCad's count with the via in the pad that #1789 added, and the unjoinable pads) is not joined by that fill, on both lists. The check fails the board on `starved_thermal`, so the pad needs a join of its own, and the router routes it. This list may say "to route" for a pad KiCad's connection check counts as connected. That is on purpose: the list is what the board still needs, not KiCad's unconnected count. The rule applies only to the fills this change adds. A zone's fill and a plane net's pour fill join as before.

**The router mends the fill it cuts, after each try.** The fill at the start is the fill round the pads and the kept copper. A track of another net laid later can cut a pad off it. So each net whose fill made lines needless keeps its full shortest tree as held lines, after the lines that share vias (`Router::held_from`). These lines are not in any order. At the end of each try (`Router::mend_pours`), the fills are worked out again round the try's copper, and each held line whose two pads the board with that copper (`Ratsnest::of_with_pieces`) does not join is routed, shortest tree first, at the loose room and then the tight room. A held line that cannot be routed is a failed line of the try, so the try is judged with it. The held lines are a spanning tree of the net, so the lines routed join every pad that the fill no longer does. This is deterministic: one fill a try, and the searches are counted by the work budget like any other. An alternative was rejected: routing the poured net last against a fill updated after each net. It needs the fill inside the search loop, which costs a fill per net per try, and the mend gives the same answer at a fill per try.

**A decoupled supply net with a pour keeps the lines the ratsnest gave it.** `decouple::lines` builds a decoupled net's tree again over every pad. For a net whose pour's fill already joins some pads, it would route what the fill joins, so such a net is left as the ratsnest has it.

**The cost is a fill when a poured net still has lines.** The fills are worked out only when the cheap first pass (`Ratsnest::without_pour_fills`, boxes and no fill) leaves a line on such a net. A board with no pour, or one whose poured nets are already joined by copper, costs what it did.

## Branch currents (#1767)

**One solver, on the connectivity model's network.** `Network::currents` (`crates/netsmith-geom/src/current.rs`) solves the DC current in each conductor of a net's `Connectivity::network`. The pins whose current the design knows (`branches`, the stated `.current`, then `pin_currents`) are the draws; every other pad of the net is a supply; the pads of one pin are one place, since the part joins them. Each draw is taken as anything from nothing up to its current, so a conductor is held to the sum over the draws of the magnitude of its share of each: a worst case, not one operating point. A conductor's conductance is its width times its layer's copper (`TrackSizing`'s outer or inner copper) over its length; the resistivity drops out.

**Blocks, then a direct solve.** The network falls apart into biconnected blocks (Tarjan, without recursion). A track that closes no loop carries all that the copper past it draws, whatever its resistance, so most of a net needs no solve. A loop is solved by node voltages with Gaussian elimination, one right-hand side for each place it feeds, and a loop of more than 400 places (`MAX_LOOP_PLACES`) is not measured, which bounds the work by a count. Nets are small, so a dense solve was chosen over a sparse or iterative one: no iteration cap is needed.

**What is not measured falls back to the pieces rule, and says so.** Copper of a block with two supplies on different sides (between two pads of unknown current), copper both of whose ends are one place (a fill or a pad covers it), copper that leads to no pad (unfinished copper: drawn a step at a time, it is held as it will be once joined), a piece with no supply, and a loop past the cap all keep today's rule (`current_through`), and the finding ends with `not measured: ...`. A loop that meets a fill is held to all that the draws past it take, which is a sound bound (a resistive network's flow runs from supplies to draws and never round a loop) and the finding says `not measured: zone`. The test is "the block holds a fill's place", which is conservative: two tracks that both end at one via in a fill are taken as a loop through the fill, though the fill does not part their current. Telling those apart needs the network to keep which node each conductor's end joins; left for when the track drop moves onto the network.

**A via group carries what changes layer through it.** Each via's place sums, for each cut of its barrel between two layers, the signed currents of the tracks above the cut that meet it, and takes the worst cut; a group adds its places. A via in a pad or a fill, where current also changes layer through the pad or the fill, and a via met on fewer than two layers, keep the pieces rule. Vias of a group in series on one way (rare) are counted twice: conservative.

**The net's whole current still caps it (#1584)**, as before: a measured current at or above a net current known in full holds the copper to the net's.

**`board resistance` keeps its own network.** It models what the connectivity network does not: each via's barrel between layers with its resistance, a point per layer for each via, and each leg into a pad measured to the pad's centre (`leg_length`). Moving it onto `Connectivity::network` needs those in the network first (a via as a conductor per layer pair, legs), which is larger than this issue; its nodal solver and this one stay separate until then. The track drop's tree (`pcb/track_drop.rs`) is also left as it is.

## Fab witness

**`scripts/fab-witness` runs both binaries in the same folders and normalises only two things.** It fabs the examples `check-no-kicad.sh` fabs (it reads that script's `skipped` and `no_fab` lists, so there is one list) with KiCad hidden the same way, each as `board fab --save-placed` and `board drc --format json` (once for each board of a source of several, which `drc` refuses without `--board`), and compares every file, the files written beside the sources included. Each binary runs in one copy of the examples at one path and writes to one output path, and the result is moved aside after, so no path needs normalising. Two things are: the `key` of `.fab-record.json`, which hashes the executable on purpose (an order never reuses an older build's package), and the version string, only when the two binaries print different ones. The text `fab` and `drc` print is kept but not compared, since it holds stage times; their exit codes are compared. A run of one binary twice is `same` for all 14 examples, so nothing else in the package depends on the clock or the machine. Its self-test (`scripts/fab-witness-test`) uses stub binaries and runs in seconds; it is not in CI, and neither is the witness (the design's question 6.3).

## Staged board design

Taken while writing `docs/research/staged-board-design.md` (2026-12-23), the plan for step 3 of the owner's order of work. Its open questions (section 6) are not here.

**A stage contains the one before, reached by accessors, not `Deref`.** `Routed` holds a `Placed`, which holds a `Designed`, and code reaches them with `routed.placed()` and `placed.designed()`. A signature then states the least stage it reads, which is the point of the types. `Deref` would let a `&Routed` pass silently where a `&Placed` is asked for, and a reader would not see which stage a function needs.

**A `Routed` may hold no copper.** The router starts from `Routed::seed`, which holds the routes file's copper only, as `FixedCopper` works today. The DRC of a placed board, in the editor and in `board drc`, takes `Routed::unrouted`. P7 2 calls a `Routed` valid when it lists the connections it leaves, so an empty one is valid.

**The design is shared, not copied.** `Designed` holds an `Arc<Design>` and reads net intent through it, which removes the 13 clones of `Features` (`unplaced.rs:111-124`) and keeps a board's clone for a trial cheap. `Rules` are derived from the process and cached, never stored or serialized. The two things that changed a board's rules or intent for one run, fab's trial track width (`fab.rs:4075`) and `routes route --corner`, become `RouteOptions` fields.

**`LayerId` is today's `CopperLayer`, renamed and moved to `netsmith-geom`.** The variants are `Top`, `Inner(u8)` and `Bottom`, with no layer count in the id, so `Bottom` is still `Bottom` after a stackup change and a routes file stays valid. It lives in geom because geom depends on no netsmith crate and both the board model and `Artwork` need it. KiCad names and the words of the files are made only at the edges.

**Poses are `i64` nanometres and `i64` millionths of a degree. Copper stays `f64` mm in this rework.** `i32` would also fit (±2.1 m, as KiCad), but `i64` needs no overflow care in sums. Only the placer makes places off a whole nanometre, so this is the one step that may move output, by at most 0.5 nm, and it is planned as its own reviewed step (g). Copper is left for P5's routes file version 2 (open question 1).

**`Artwork` from the model keeps KiCad's 0.1 µm for now.** The builder rounds what it emits as `fmt_num` does, so it equals the tree's `Artwork` field for field. The switch then moves no DRC join and no Gerber byte. A footprint's land pattern is still read from its KiCad source (`Footprint::source`), parsed once in its own frame, since a stated footprint is KiCad format by decision.

**`netsmith_fab::package` takes an `Artwork`, not a path.** fab then still depends on no board crate, stops reading its own output back from disk, and loses its second `.kicad_pcb` reader (`fab/src/board.rs`). The BOM and placement rows come from `Artwork::footprints`.

**One self-contained `Placed` JSON, versioned, for `dev route` and the test fixtures.** `<board>.placed.json` goes to format 2, and the four `*.board.json` fixtures become files of the same format, written by the same `pcb_fixtures` test. The placed-board cache holds poses only, because the build gives the design.

**The migration's witness is a script that compares two binaries.** No committed file holds a placed or routed output, so `scripts/fab-witness OLD NEW` fabs every example that `check-no-kicad.sh` fabs and compares every file byte for byte. It is not a committed check yet (open question 3).

## Layer id (steps a1, a2)

Taken while doing steps a1 and a2 of `docs/research/staged-board-design.md` (2026-12-23). Both are refactors: `scripts/fab-witness` finds every fab output of every example the same before and after.

**The variants are declared in today's order: `Top`, `Bottom`, `Inner(n)`.** The design lists them as `{Top, Inner(u8), Bottom}`. Keeping the old order keeps the derived `Hash` and the discriminants, so nothing that hashes a layer can move output. No `Ord` is derived, so the order is not observable otherwise.

**The JSON keeps `Front` and `Back` by `serde(rename)`, with no alias for `Top` and `Bottom`.** Format 1 holds only the old spellings, and an alias would be a second spelling that nothing writes. Format 2 (step d) chooses the spelling.

**`CopperLayer` is gone, with no deprecated alias.** Every use was renamed in the same change. The rename is checked by the compiler, since the old variant names no longer exist. `netsmith-pcb` re-exports `LayerId`, so other crates keep importing it from pcb until they are touched.

**`position` and `at_position` keep their names.** The design's `index(count)` is today's `position`. Renaming it would add churn to a mechanical step and help no reader.

**The serialized forms stay strings, written through `serde(with)`.** A plane's and a zone's layers are written as KiCad names, a keepout's as the files' words, by adapters next to the types (`board/features.rs`), so the fixtures do not change. Reading a name or a word that names no layer is an error.

**What stays a string, each converted once at its edge.** These stay strings: the layers of a footprint's pads and keepouts, because a stated footprint is KiCad text by decision. `Artwork`'s layer names and the code that reads them (`copper.rs`, `fill_report.rs`, the picture's colours) wait for step e, which builds the `Artwork` from the model. The stackup's names in the board file and the impedance notes stay, and so do `RouteZone::layers` (the routes file's form, checked by `RouteZone::check`) and `core`'s `Keepout::layers` and `Pour::layer` (the design's output, read in `unplaced.rs`). The design's word list (`copper_layer_names`) is kept as a wrapper over `LayerId::all`, since it checks source text.

**A layer past `inner30` or `In30.Cu` names no layer.** The removed `routes::kicad_layer` and `routes::layer_word` took any number above 0. `of_word` and `of_name` take 1 to 30, KiCad's limit. The only visible change is the error for a routes file zone on `inner31`: it now says what a layer is, not that the board lacks it. No process has 32 copper layers.

**`LayerId::all(count)` is the one list of a board's layers, top first.** `Board::copper_layers` gives it, and `layout::copper_layers` (words, for the files and the editor) and the design's word list are made from it.

**`Board::zoned`, `replaced`, `cut_by` and `track_widths_on` take a `LayerId`, and `inner_layers` gives them.** A caller that holds a KiCad name read from the `Artwork` converts it once: `fill_source`, `via_pockets::source_word` and the impedance notes' closure.

**`process_zone_uuid` keeps taking a KiCad name.** Its key is hashed into the uuid of the zone, which KiCad keeps, so the key must stay `<board>/zone/In1.Cu` byte for byte. The importer calls it with the name it read.
