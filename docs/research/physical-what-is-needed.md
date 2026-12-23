# The physical side: what is needed, and where it belongs

Status: written 2026-12-22. The owner decided section 7 the same day; the answers are in section 7.1, and where they differ from the text above, they win. The other verdicts remain recommendations. It comes before the questions of `physical-model-audit.md` section 6. That audit asked where each existing piece should go; this document asks first whether each piece is needed at all.

## 1. The goal and the test

netsmith is an agent-first hardware-as-code tool. It is open source, usable without an agent, and built to do what Altium and KiCad cannot. KiCad is never required, but netsmith imports from KiCad and exports to it.

The owner confirmed nine bets:

| | Bet |
|---|---|
| A | **Intent to board.** The circuit's currents, voltages and impedances become widths, clearances, pairs and checks, with no rules typed by hand |
| B | **Real parts.** The solver picks real catalog parts, and the pick is locked and reviewable |
| C | **Proven circuit checks**, written in std |
| D | **Regenerate on change.** Edit the circuit and the layout updates around what is pinned |
| E | **Mechanical requirements.** Case, connector positions and heights, which the placer meets or refuses with a reason |
| F | **Reusable modules**, with a proven interface and their layout |
| G | **CI for hardware.** Build, check and diff on every change |
| H | **Fab with no KiCad** |
| I | **Agent tooling.** Skills, MCP, and machine-readable answers with causes |
| K | Import from KiCad and export to it |

**The test.** A piece stays if it serves a bet. netsmith must work fully without KiCad (decision 1), so doing what KiCad also does is no reason to cut a piece that working without KiCad needs.

**The principle for files.** A person states only what the tool cannot know: the circuit, the product's mechanical facts, and the decisions that override the tool. Everything else is output or cache.

## 2. What each bet needs, and where it stands

| Bet | The minimum it needs | Today | The gap |
|---|---|---|---|
| A | Each circuit quantity reaches the board as data with its cause. One clearance resolver. A DRC that names the quantity behind each finding | partly: widths from current (IPC-2221), parallel vias, impedance measured after routing; on the reset path only widths | four clearance resolvers; three current models (#1767); net classes guessed by name (`route/pads.rs:523`, `POWER_CURRENT`); DC current only, with no RMS or peak in the spec; no example has a pair, impedance target or length group |
| B | A pick fixes package, footprint and height; the lock hashes the footprint; a changed pick shows in review | met (lock, `locks` job) | height has three homes; footprints go through `kicad.toml` keyed by std names |
| C | Copper checks are std checks over measurement functions, on one connectivity model, and say "not measured" when they cannot measure | partly: they exist as Rust in fab | ten answers to "is this joined?" (seven open bugs); a buck found by std pin names; decoupling guessed; a zone silences a check without a word (#1765) |
| D | Parts keep their identity across an edit. Unchanged parts and copper stay. New parts are placed around the kept ones. A removed part's entry is dropped with a note. Deterministic | partly: `layout regenerate` per module; copper carried in the editor and with `--reuse-routes` | **only locked entries are obstacles**: unlocked entries are pasted on after annealing, so a new part is placed blind to them (`pcb/layout.rs:878-916`). A stale entry is an error (`LayoutError::Stale`), so a rename breaks the build. The annealer is not stable under small changes (orbit's layout file notes that renumbering "changes every arrangement") |
| E | Requirements with their drawing's tolerance. The placer meets them or refuses before any copper, naming the line, and the conflicting lines where it can prove them | met on the old path (`explain.rs`, `placement-failure.txt`); missing on the reset path | exact `&=` requirements (#1764); heights reported after placing, not refused; only pairwise conflicts proved |
| F | A module carries a relative placement, and optionally copper, in its own frame. An instance places it as a group and can regenerate it | **missing**: a module's `physical "file"` exists with no user; layout and routes files are keyed by full instance path | the largest new build: a module frame, a group move in the annealer, copper relative to the module |
| G | Byte-identical output on any machine; checks with exit codes and JSON; a diff of circuit, BOM, placement and copper | partly: `board compare --ref` diffs circuit, BOM and moves; CI jobs for designs, locks, lint | **the router stops on a 300 s wall clock**, so one input can give a complete board on one machine and an incomplete one on another. `check-no-kicad.sh` already skips two examples for routing time. No copper diff |
| H | Generated footprints for common packages; native Gerbers, drill, BOM, CPL and DRC; an independent Gerber check; no KiCad library bytes redistributed | met for the examples (22 generator families, `check-no-kicad.sh`, the own Gerber reader) | `--portable` and 3D models copy KiCad library bytes (CC BY-SA); #12 (board-house checks); #843 (no real quote yet) |
| I | Every answer machine-readable with a cause chain; refusals name the input to change; one entry point per job | largely met: MCP, `--format json`, `--frame`, 21 skills | 69 commands with 530 flags; 17 commands run the placer again; answers from different models disagree, which an agent cannot see |
| K | Export a `.kicad_sch` and `.kicad_pcb` that pass KiCad's ERC and DRC; import placement and copper without loss; a round trip on a real board | partly: export, `layout import`, `routes import`, footprint import, ports with parity | round trip tested only on `led` (3 nets); #1763, #1766, #1745 lose facts on import or export |

D, E and F together are the claim no other tool makes, and D and F are the two furthest from real.

## 3. What every bet needs: eight requirements

1. **Determinism by work, not time.** The placer, router and fill take budgets that are counts, and the same input gives the same bytes on any machine. A wall clock is only a hang guard. (D, G, H)
2. **One connectivity model:**
   - exact shapes decide a join, with boxes only as a pre-filter;
   - pours join through their fill;
   - current is computed on a nodal network.

   The router, the DRC, fab and the std measurement functions all read it. (A, C, I; it closes #1765, #1767–#1771)
3. **Intent is declared, never guessed by name.** Net classes, decoupling pairs, hot loops and edge or corner hints are declared as data in std. (A, C, F)
4. **A cause on every answer.** Each finding or refusal leads to a requirement line, a circuit quantity or a catalog row. A check that cannot measure says so. (I, C)
5. **Identity that survives an edit.** Parts are keyed by path, and renames are reconciled. Nothing is keyed by a designator. (D, F, G)
6. **One encoding of a place, and one layer id.** A place is kept at full precision and rounded only when a file is written, never below a requirement's tolerance. (D, E, K)
7. **Staged board types: `Designed`, `Placed`, `Routed`.** KiCad is an output and an import, not the bus between stages, and fab reads the model. (all)
8. **One kind of writer per file.** People write the sources; tools write their own files. (D, G)

## 4. What a person states, and the surface that follows

| File | S / O / D / C | Holds |
|---|---|---|
| `<stem>.nsm` | stated | The circuit, and each part's own facts: package, height, protrusion, turn step, datasheet guidelines |
| `<stem>.physical.nsm` | stated | What the product requires: one enclosure form, outline, holes, cutouts, keepouts (whole), height limits, placement windows with tolerances, one distance rule, the panel, waivers with reasons |
| `netsmith.toml` | stated | The project, orders, models and policy (`guidelines`, `constraints`, `pins`, `lock`) |
| `footprints/*.kicad_mod` | stated | Only land patterns netsmith cannot generate |
| `<stem>.pcb.toml` | override | Poses, locks, one label override, the seed. A pose is output until someone locks it |
| `<stem>.routes.toml` | override | Imported or hand copper, with locks |
| `<stem>.lock.toml` | derived, frozen | Picks, designators, footprint hashes |
| `<stem>.design.json` | derived | A generated file for review, marked as such |
| `.netsmith/routes/` | cache | The router's copper |

Constructs **cut** from the files:

- the whole of `kicad.toml`;
- `layout "MPN" for`;
- the layout file's `keepouts`, `cutouts` and `waive`;
- `soft margin`, `keep between`, `.routing_margin`;
- `anchor`, a module's `physical "file"` (unless it is reshaped for F; see decision 4);
- `.silk`, the physical `defaults { }`;
- the 24 placer and router weights in the manifest. None of the seven projects sets one.

Constructs **moved**:

- a part's height, protrusion, standoff and turn step go from the physical file to the part;
- `route one_layer` goes to the net, in the circuit.

Each of these has between 0 and 4 uses in the examples (section 2.1 of the audit).

**Commands: about 30, down from 69.** The commands that duplicate others merge:

- `add-track`, `add-via` and `add-zone` into `routes add`;
- `sites` and `check-via` into `fanout`;
- `layout import` and `routes import` into one KiCad import;
- `copper`, `fill` and `resistance` into `nets`;
- `layout show`, `layout parts` and `board show`;
- `view editor-3d` into `view 3d`;
- `layout move` and `layout capture` into `layout set`;
- `join-pad`, `tidy` and `widen` into `routes route`.

`board fab` goes from 31 flags to about 8; ten of its flags appear in no example or script. Placer flags leave the commands, because a command reads the placed board from the cache instead of placing again. `--frame` gets one default.

**The editor's job:**

- **Show** what the tool derived, with its causes: rules, widths, findings, the fit in the case, the diff against git.
- **Let a person state** what only they know: "require here", a keepout, a height limit.
- **Let a person override** a pose: drag, lock, accept a regenerate.

About 12 of its 68 backend calls edit the layout. Hand routing is the largest of them (decision 1).

## 5. The pieces: needed, rework, merge, cut

Production lines, with tests excluded:

| Crate | Lines |
|---|---|
| pcb | 41.1k |
| fabricate | 36.4k |
| geom | 20.2k |
| router | 16.2k |
| 3d | 16.2k |
| fab | 14.9k |
| kicad | 10.4k |
| placer | 8.4k |
| **Total** | **164k** |

**Needed as they are, or nearly.** These are where the bets already stand:

- the annealer and its determinism;
- the router's search, negotiation and rip-up;
- `geom::Artwork`, plotting, Gerbers, drill and fill;
- the DRC's rules (fab gate, board-house rules, marks, stackup);
- footprint generators and checks;
- the lock;
- the Gerber viewer;
- 3D and STEP (case fit, mechanical export);
- the schematic export;
- impedance;
- datasheet guidelines (`LayoutRule`);
- the routes cache and copper carry.

**Needed, but rework:**

- **`pcb::Board` into staged types**, with one clearance resolver and one layer id.
- **The KiCad export as an output only.** Internal queries stop going through the printed board file.
- **The layout and routes files, with one writer kind each.**
  - Unlocked entries become obstacles.
  - Stale entries are dropped with a note.
- **The router:**
  - classes from declared data;
  - a work budget instead of the clock.
- **`fab.rs`:** the 1,130-line driver function becomes a list of named steps, with one findings policy applied once.
- **The power-stage and decoupling reports:** they read declared roles, as std checks over measurement functions.
- **`panel.rs`:** it stops building S-expressions with `format!`.
- **The placement requirements:** evaluated in one place, not three (`pcb/constraints.rs`, `pcb/explain.rs`, `geom/drc/constraints.rs`).

**Merge, saving about 6–8k lines:**

| Merge | Lines |
|---|---|
| Ten connectivity answers into one model | about 3.5k replaced |
| `route_net` and `route_region` into `router/one.rs` | 2.3k |
| `routes_tidy` and `net_quality`: one definition of each defect, which both repairs and counts | 4.9k |
| `pcb/svg.rs` and `pcb/picture.rs`: two 2D board renderers | 1.8k |
| `pcb/fill_islands` and `geom/fill/regions` | 0.9k |
| Three `.kicad_pcb` readers into one | |

**Cut, about 9.8k lines:**

| | What | Lines |
|---|---|---|
| Safe now | `fab/drc_old.rs`, which is dead | 129 |
| | `Scorecard` in `fab/score.rs`, reached only from one example program and one test | about 930 |
| | `migrate_offers.rs`, after one release | 335 |
| No users | kelvin routing (`pcb/kelvin.rs` and `router/kelvin.rs`): no part or example states it | 679 |
| | `fill_islands_compare.rs` (one flag) | 414 |
| | `fabricate/picture.rs` (`dev route --stages`) | 337 |
| Owner's call (section 7) | hand routing in the editor: `walk`, `shove`, `round` | 1,948 |
| | the hand-copper helpers `fanout`, `via_sites`, `via_check`, `move_via` | 2,523 |
| | Altium and Eagle footprint import | 2,320 |
| | `exclusive.rs` (Windows KiCad under WSL) | 217 |

Move the KiCad witness (`crosscheck`, `kicad_drc`, `kicad`, 1.8k lines) out of the fab crate into a test-support crate. KiCad must never be required, and the witness is for tests and CI.

The guide shrinks with the code. Chapter 23 is 431 KB in one section. At least 23 KB of it describes constructs with no use, and 41 KB describes tuning of the router. The route skill names the hand-copper verbs 23 times.

## 6. Where the pieces belong

| Crate | Owns | Comes from |
|---|---|---|
| `netsmith-core` | `Design`, with `Features` split into net intent and physical items; `PartKind` | as today |
| board model (`netsmith-pcb`, slimmed) | `Designed`, `Placed`, `Routed`; `LayerId`; the one clearance resolver; requirement evaluation; the layout and routes files as edits on the staged types | `pcb` without generators, 3D bodies, renderers and reports |
| `netsmith-geom` | geometry, `Artwork` built from the model, fill, **Connectivity**, the DRC | as today, plus connectivity |
| footprints (new crate) | the generators, `validate`, `package_check`, footprint hashes, the package table keyed by `.kind` and `.package` | `pcb/generate`, `kicad/packages` |
| `netsmith-placer` | `place` and `place_subset`; the seed search; layout-file faults | plus `settle_seed` from fabricate |
| `netsmith-router` | `route` with a work budget; carry and kept copper; one net or region | plus `route_net`, `route_region` |
| measure (new crate) | copper measurements that std checks call: nets, lengths, resistance, track drop, hot loop, decoupling loop | `fab/connection`, `resistance`, `net_table`, `power_stage`, `decoupling_loop`, `pcb/track_drop` |
| `netsmith-fab` | the writers from `Routed`: Gerber, drill, BOM, CPL, panel; the Gerber reader | `fab` without the reports and the witness |
| `netsmith-kicad` | import and export only: schematic, board, footprints, libraries; one `.kicad_pcb` reader | plus `pcb/export`, `layout_kicad`, `routes_import` |
| `netsmith-3d` | scenes, case fit, STEP in and out, glTF | plus `pcb/body3d` |
| `netsmith-fabricate` | the driver as a list of steps; project, lock, order | without the copper editing, which goes to the router, the board model and measure |
| dev or test support | the KiCad witness; scorecards | from `fab` |

The rule this table follows:

- a stage crate holds one stage;
- the board model holds only the model;
- measurements are functions std calls;
- KiCad code exists only at the edge.

## 7. Decisions for the owner

1. **Hand routing in the editor** (walkaround, shove, via drags: about 4.5k lines of Rust, 1.6k of page code, and most of the route skill). Under bet K a person can route by hand in KiCad and import the result, so this re-does what KiCad does well.
   - (a) Cut it.
   - (b) Keep a minimal form: delete, lock and route a net again.
   - (c) Keep it all.

   *Recommended: (b).* An agent never needs a mouse. A person fixing one net in the browser keeps the "route this again" button, which is the router's job anyway.
2. **Altium and Eagle footprint import** (2.3k lines, untouched since 2026-11-19, never tested on a real Altium file, #1444). Cut it, or keep it? *Recommended: cut.* The goal names KiCad as the format to exchange with.
3. **Determinism first.** Replace the router's 300 s clock with a work budget before any other rework, so CI (G) and regeneration (D) stand on the same bytes on every machine? *Recommended: yes.*
4. **F, the module with its layout.** It is missing, and it is the largest new build. Options:
   - (a) Design it now, in the physical spec, as a module frame, a group placement and copper relative to the module.
   - (b) Leave it until D works.
   - (c) Drop "with their layout" from F.

   *Recommended: (a) in the spec, (b) in the build order.* Its shape decides how the layout file keys parts.
5. **The panel and 3D.**
   - The panel (1.4k lines) serves H weakly until a real order exists (#843).
   - 3D is 16k lines, of which E needs case fit and heights, and STEP out serves mechanical CAD.

   Keep both, or freeze the panel? *Recommended: keep 3D, freeze the panel* (no new work) until an order needs it.
6. **The command line.** Merge 69 commands to about 30, with `moved.rs` entries and a migration note? *Recommended: yes, after the board model's rework,* because the merges depend on reading a placed board from the cache.
7. **Order of work.**
   1. Connectivity, on today's model: it fixes six bugs now.
   2. The work budget.
   3. The staged types.
   4. The physical spec, covering files, the module frame and stage contracts.
   5. The cuts and merges.
   6. The commands.

   *Recommended as listed.*

After these, the audit's 19 questions shrink. Questions 1–4 (exact places, frames, waivers, net routing) are already answered and fit this proposal. Questions 9, 12, 15, 17 and 18 are answered by sections 3–6. Questions 5–8, 10, 11, 13, 14, 16 and 19 remain, and most of them become spec questions.

### 7.1 Decided by the owner, 2026-12-22

1. **Hand routing stays.** netsmith must work fully without KiCad: it is an independent tool, not a front end to one. Hand routing in the editor (walkaround, shove, via drags) and the hand-copper commands are kept, and they are reworked onto the shared connectivity model with the rest of the router. Doing what KiCad also does is a reason to keep a piece when the piece is needed to work without KiCad. The test of section 1 is amended to say so.
2. **The Altium and Eagle footprint readers are frozen.** They will be needed later, but not for a while. The code stays, compiles and keeps its tests; it gets no new work until it is needed, and then it is reworked onto the new import design.
3. **The router's work budget comes first**, before any other rework. A wall clock remains only as a hang guard.
4. **A module's layout (F) is specified now and built later**, after regeneration (D) works. Its shape decides how the layout file keys parts.
5. **3D is kept and reworked with the model. The panel is frozen** until an order needs it.
6. **The commands merge to about 30** after the board model's rework, with `moved.rs` entries and a migration note.
7. **The order of work is as listed:**
   1. the work budget;
   2. connectivity on today's model;
   3. the staged board types;
   4. the physical spec;
   5. the cuts and merges;
   6. the commands.

So section 5's cut list loses three rows: hand routing (`walk`, `shove`, `round`), the hand-copper helpers (`fanout`, `via_sites`, `via_check`, `move_via`), and the Altium and Eagle import, which is frozen instead. The panel is frozen, not reworked.

## 8. Source notes

Counts were taken at `ad45752c`, with `wc -l` over production code (tests excluded), `grep` over `examples/`, `std/` and `.agents/skills/`, and `gh issue view`. Three read-only surveys gathered the evidence: the stage code by module, the files and commands, and each bet's minimum. This document merges them.
