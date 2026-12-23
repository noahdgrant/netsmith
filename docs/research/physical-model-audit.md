# The physical model: an audit, and a proposed shape

Status: a proposal for the owner, written 2026-12-22. Nothing here is decided. Each verdict is a recommendation. The format and syntax questions in section 6 are the owner's.

The language reset (`language-reset-audit.md`) left these files for later: the physical file, the layout files, `pcb.toml`, `kicad.toml` and the design file. Its scope note says they "wait for the layout and fab rebuild". This document is the first step of that rebuild. It uses the language audit's method: what there is, why it grew, a verdict on each piece, and a proposed shape. It covers four areas:

- the files beside a board;
- the board model and copper connectivity;
- the stages that read them: placer, router and fab.

The reset path (`netsmith-realize`, `board build --reset`) reads none of the physical files yet; `design-seam-design.md` marks them all "Wait". Nothing in this document is load-bearing for that path today.

## 1. What there is today

| What | Count |
|---|---|
| `netsmith-pcb` | 54,700 lines, 89 files, 413 names exported, used by 9 crates |
| `netsmith-fabricate` | 41,400 lines (36,400 production), 61 files, 54 `pub mod`, 257 top-level `pub fn` |
| `netsmith-router` | 19,700 lines, plus 15,200 lines of copper editing in `netsmith-fabricate` |
| `netsmith-fab` | 19,000 lines |
| `netsmith-placer` | 13,100 lines |
| DRC (`netsmith-geom/src/drc`) | 13,400 lines, 60 rules |
| Files beside a board | 8 kinds: physical file, layout file, routes file, routes cache, `kicad.toml`, design file, pick lock, the manifest's physical keys |
| Guide | 431 KB on the physical side, 26 % of the guide, all in chapter 23 |
| Representations of one board | 8 (section 3.1) |
| Pieces of code that decide whether copper is joined | 10, with 6 hand-written union-finds (section 3.2) |
| Stage commands | 23 `board`, 12 `layout`, 17 `routes`; `board fab` takes 31 flags; 18 commands repeat the placer's flags |
| Open bugs from two models disagreeing | 7 of the 10 open physical bugs (#1765, #1767–#1771; and #1766) |

What works, and should be kept:

- **One `Design` in.** It comes in once, footprints are put on it, and the placer, router and writers read one `Board`.
- **`geom::Artwork`.** A careful and exact copper model: pad outlines, arcs, zones, teardrops, blind vias.
- **The placer.** Deterministic, with its own RNG and counted work.
- **The router's core.** Search, negotiation and rip-up.
- **Datasheet guidelines.** `LayoutRule` is data on a part that three stages read as generic rules.
- **The gate on every copper edit.** The "rule of every change" in `routes_tidy.rs`: DRC plus ratsnest.
- **Std names.** After #1783 no production code in the four stage crates reads a std definition's name.

What has grown is the number of models between the stages, the number of times each question is answered, and the files that two kinds of writer share.

## 2. The files beside a board

### 2.1 What they hold

| File | Holds | Written by | Parsed by | ADRs | Examples |
|---|---|---|---|---|---|
| `<stem>.physical.nsm` | `physical for B`, `case { }`, `case Name`, enclosure, placement requirements, keepouts, heights | people; the editor's "Require here" and drawn keepouts | old `netsmith-lang` and `netsmith-check` | 0045, 0048, 0109, 0132, 0135 | 8 files over 18 boards |
| `<stem>.pcb.toml` (layout) | `seed`; per part `at rotation side text lock source designator`; `keepouts.*.at`, `cutouts.*.at`; `waive.*` | people, the editor, `layout set/move/capture/regenerate/import`, `routes import`, `fab` (the seed) | `netsmith-pcb/src/layout.rs` | 0030, 0032, 0033 | 7, four of them only a seed |
| `<stem>.routes.toml` | per net: pad hash, lock, tracks, vias, zones (13 zone keys) | `routes` (17 verbs), the editor | `netsmith-pcb/src/routes.rs` | 0030 (a sketch), 0138 | 3, all reference copies |
| `.netsmith/routes/` | the router's copper, uncommitted | the editor, `fab --reuse-routes` | as above | 0138 | none |
| `kicad.toml` | `[[part]]` by std kind name and package, `[[member]]`, `[[library]]`, `pin_names` | people | `netsmith-kicad/src/mapping.rs` | 0016, 0097, 0104 | std 102 rows; 7 projects |
| `<stem>.design.json` | parts, nets, process, a 39-field `features` | `board build --emit-design` | `netsmith-core/src/design_file.rs` | none | 17 |
| `<stem>.lock.toml` | picks, designators, footprint hashes | `build`, `fab`, `project lock` | fabricate | 0100, 0144, 0145 | 17 |
| `netsmith.toml` physical keys | router and placer settings, models, order | people | `fabricate/src/project.rs` | 0035, 0036 | none of the 7 projects sets one |
| `layout { }` in a part; `layout "MPN" for G` | datasheet guidelines | people (std) | old parser | 0030 | 1 block in std; 0 `layout "MPN" for` anywhere |

These physical constructs have no use in any example or in std; only the guide uses them:

- `soft margin`;
- `keep N between`;
- `anchor`;
- `route one_layer`;
- a module's `physical "file"`;
- `.silk`;
- `.routing_margin`;
- a physical `defaults { }`;
- `.place.turn_step`.

### 2.2 Why the files grew

**One fact has two homes.** The rule is "requirements in the physical file, solutions in the layout file" (ADR 0048). The examples break it:

- **Exact places in the physical file.** 37 of 41 `.place.x` lines are an exact `&=`. "Fix this part here" therefore has two forms, an exact requirement and `lock = true`, and the editor offers both.
- **Two frames.** A requirement measures the body's centre, and `at` measures the footprint origin. #1764 is the result: `layout capture` rounds to 0.01 mm and breaks an exact requirement whose origin sits 0.037 mm off the body.
- **Split objects.** A keepout's size is in the physical file and its place can be in the layout file.
- **Three homes for a part's height:** the physical file, the circuit and the catalog.

**Several mechanisms for one job.**

| Job | Mechanisms |
|---|---|
| Keep parts apart or near | `.routing_margin`, `soft margin`, `keep D between`, `within D of`, `Keepout`, `near`/`away`/`keepout` guidelines, the placer's decoupling rule |
| Route a net a way | `route one_layer`, a part's `route`/`kelvin`/`vias`, `TrackImpedance`/`DiffPair`, the routes file, `track_margin`, `Rail.min_track` |
| A copper area | `Pour` in the circuit, a routes-file zone (replacing it or patching it), `Keepout .copper` |
| Fix a part | `.place.* &=`, `lock = true`, `source = "import"` |
| Where a footprint comes from | `.package` and std `kicad.toml`, a project `[[part]]`, `[[member]]`, `gen:` ids, `table =`, the new package table |

**One key, several meanings.**

- **`waive.<path.name>`** names a guideline, or, when no guideline has that name, a DRC rule.
- **`source`** "changes nothing", except that `"import"` lets two courtyards overlap.
- **The turn has two names:** `rotation` in both files, `turn` in the command line and in `layout show`.
- **`case`** is both a section and a reference.

**Files that tools and people both write.** The layout file has eight writers. It also holds a person's waivers with their reasons, and comments a person wrote.

- `routes import` rewrites it with KiCad's rotations, adds locks and drops label keys (#1763).
- It writes zone priorities one lower than they were (#1766).
- `fab` writes the seed back.

**Drift.**

- ADR 0032 documents keepout keys that the code now refuses.
- ADR 0048 calls a built feature "not built".
- ADR 0030 says a stale route is dropped, while the guide says it is kept with a warning.
- ADRs 0132, 0135 and 0138 are "proposed" but shipped.
- The routes file, used by 17 verbs, has no ADR.
- `std/layouts.nsm` documents a construct with no instance.

**Keyed by std names.** `kicad.toml` rows are keyed by the std definition's name: 162 rows over 45 names. The new package table still has a by-name level (Schottky, Zener).

### 2.3 Verdicts

| Construct | Verdict | Why |
|---|---|---|
| A physical file of its own | keep | Case and circuit are reviewed by different people (ADR 0048) |
| `case { }`, `case Name`, `enclosure` | change | One form: an enclosure the board names |
| `Outline`, `Cutout`, `MountingHole`, `Fiducial`, `Label`, `CaseModel`, `Keepout`, `polygon` | keep | Real case facts |
| Placement windows and relations | keep | Requirements from a drawing |
| An exact `.place.* &=` with no tolerance | change | A requirement carries its drawing's tolerance; an exact pose is a lock (Q1). Ends #1764 |
| `.height`, `.pin_protrusion`, `.standoff`, `.turn_step` per board | move | Facts of the part go into the part or its catalog row; the physical file keeps height limits |
| `within`, `keep between`, `soft margin`, `.routing_margin` | merge | One distance statement with a strength and two ends (Q5) |
| `route one_layer` | move | With the net's other routing requirements (Q4) |
| A module's `physical "file"`, `anchor` | cut | No use |
| Layout `parts.*` (pose, lock, side), `seed` | keep | The solution, keyed by path |
| Layout `source` | change | Provenance only; the overlap `"import"` allows becomes a waiver |
| Layout `text` and `designator { }` | merge | One label entry |
| Layout `keepouts.*.at`, `cutouts.*.at` | cut | A keepout's place is a requirement |
| Layout `waive.*` | move | A person's decision belongs in a file only people write (Q3); split guideline and rule waivers |
| Routes file tracks, vias, zones; the routes cache | keep | Hand and imported copper; ADR 0138 |
| `routes import` writing the layout file | change | It writes only parts whose place changed, keeps keys it does not own, and writes priorities as KiCad has them |
| `kicad.toml` `[[part]]`, `[[library]]`, `pin_names` | cut | `.package` plus `footprints/` (spec page 13 §4.6.1) |
| `kicad.toml` `[[member]]` | move | An instance narrows `.package` to its own land pattern |
| Package table keyed by definition name | change | Key by `.kind` and `.package` only |
| `design.json` | keep | A generated review file; its header must say it is not a source |
| The manifest's placer and router keys | keep | Tool settings, not language |
| `layout { }` guidelines in a part | keep | Datasheet knowledge with a source; respell in the new grammar |
| `layout "MPN" for G` | cut | No instance; a row's guidelines go in its order-code table |
| `panel` | move | Into the physical side: it is board-house geometry and names no net |

### 2.4 Proposed files

| File | Owns | Written by |
|---|---|---|
| `<stem>.nsm` | the circuit, and each part's own facts: package, height, protrusion, turn step, guidelines, silk default | people |
| `<stem>.physical.nsm` | what the product requires: enclosure, outline, holes, fiducials, labels, keepouts, height limits, placement windows with tolerances, distance rules, waivers with reasons, the panel | people; the editor only appends a statement the person asked for |
| `<stem>.pcb.toml` | the solution: each part's pose, lock and label, and the seed | tools and the editor; a person uses `netsmith layout` |
| `<stem>.routes.toml` | hand and imported copper | tools and the editor |
| `<stem>.lock.toml` | picks, designators, footprint hashes | tools |
| `<stem>.design.json` | a generated snapshot for review | tools |
| `footprints/*.kicad_mod` | land patterns netsmith cannot generate | people |

`kicad.toml` and `layout "MPN" for` go. Each fact has one file, and each file has one kind of writer.

## 3. The board model and connectivity

### 3.1 One board, eight representations

1. **`core::Design`**: parts, nets, `process`, and a 39-field `Features` bag. It mixes what the circuit derives (widths, currents, pairs, impedance targets) with what the physical file states (outline, keepouts, constraints). It is the seam both the old and the new front end produce.
2. **`pcb::Unplaced`**: the board before placing, with its own copy of process, rules, nets and planes.
3. **`pcb::Board`**: one type for placed and routed boards alike, with 38 fields, 11 of them verbatim copies of `Features`. It holds both `process` and the `Rules` derived from it.
4. **The layout and routes files**: their own encodings of places and copper, in the outline's frame, with `top`/`bottom` words and places rounded to 0.01 mm (in four functions).
5. **The KiCad tree**: `export::board_tree`, and the `.kicad_pcb` text.
6. **`geom::Artwork`** and the DRC's model on it. Every query that needs exact geometry goes Board → KiCad tree → Artwork (`copper.rs:246`). `board drc` and the editor's findings even print the text and parse it back (`workspace/findings.rs:448`, `fabricate/via_check.rs:224`).
7. **`fab::Board`**: a second `.kicad_pcb` reader, for the BOM and the placement file.
8. **`tools::copper` and `reference_table`**: a third and fourth reader.

The DRC also gets the board's intent through a side channel, `DrcExtras`: 36 fields filled in the fab driver (`fab.rs:4123`) and borrowed by the editor from there.

**The process** (`core::Process`, 57 fields) mixes what a board house can make with design choices: which inner layer is a plane on which net, and which outer layer is poured on which net. It has five derived copies: `pcb::Rules`, `StackLayer`, the `.kicad_pro`/`.kicad_dru` text read back into `drc::Rules`, `DrcStackup`, and `Artwork`'s stackup. A layer has four spellings (`CopperLayer`, `top`/`bottom`, `F.Cu`, an index).

### 3.2 Ten answers to "is this copper joined?"

| # | Where | Used by | Rule |
|---|---|---|---|
| 1 | `pcb/ratsnest.rs` `copper_joins` | router, `routes show`, fab's unrouted list, placer quality, editor | `Board` geometry: a pad is a box plus its centre, a track is its centre line. A pour joins only on a locked net; a zone joins pads whose centre its fill covers |
| 2 | `ratsnest.rs` `without_pour_fills` vs `of` | the router vs `routes show` | #1 with different inputs |
| 3 | `ratsnest.rs` `open_ends`, `reach_without` | `layout move`, `join_pad`, kelvin | more passes over #1 |
| 4 | `geom/drc/connect.rs` `run` | `board drc`, fab, editor | `Artwork` exact shapes, overlap by more than `JOIN` as KiCad does; a pour joins whatever touches its outline, unfilled |
| 5 | `connect.rs` `net_graph` | `track_current`, `via_current`, `pad_reaches_pour` | #4's rule written a second time |
| 6 | `geom/fill.rs` `ThermalJoin::starved` | `starved_thermal`, the router's pour pads | the computed fill, counting spokes |
| 7 | `geom/fill/regions.rs` | `board fill --islands` | fill regions, own union-find |
| 8 | `fab/connection.rs` | `board nets` length, the net table | a graph of track pieces, own union-find |
| 9 | `fab/resistance.rs` | `board resistance` | a nodal network on #8; pours not modelled |
| 10 | `pcb/track_drop.rs` | the track-drop guideline | its own tree; layers not told apart; nets with a pour or zone skipped |

The router's own `decouple.rs` and `routes_tidy.rs` `lines_of` add two more union-finds.

The joins are decided on two geometry models (boxes and centre lines; exact shapes). A pour joins copper under three different rules: by its outline, by its fill, or not at all unless the net is locked. Current flows through three models: trunk-or-branch, a tree, and a nodal network.

### 3.3 The open bugs, by cause

- **#1768: a pour joins a pad only over its centre.** #1 needs the fill to cover the pad's centre; #4 and KiCad need overlap.
- **#1769: joined in drc, open in fab.** #4 overlaps exact shapes, while #1 tests a track's ends against the pad's box.
- **#1770: fab routes GND that both pours already join.** The router starts from #2, where an outer pour on a net that is neither locked nor a plane joins nothing. `routes show`, the DRC and KiCad all say joined.
- **#1771: `starved_thermal` on a pad other copper already joins.** #6 never asks #4 whether the pad is joined another way.
- **#1767: every branch held to the whole net's current.** #5 has connectivity but no current flow; #9 has the solver it would need.
- **#1765: a zone silences the track drop.** #10 skips the net and says nothing.
- **#1766: `routes import` lowers zone priorities.** The process's pour is not a zone in the model, so export lifts every zone by one and import guesses whether to undo it.
- **#1745: a mounting hole's keepout flags its own footprint.** The owner of the keepout is lost at export, and survives only as the name prefix `"screw head of "`.
- **#1763, #1764: places.** A place has four encodings (`Placed.at` at full precision, the layout file rounded in four functions, an exact requirement, KiCad's angles).

Seven of the ten come from two models answering "is this copper joined, and what flows through it?" differently. The other three come from a fact the export loses.

### 3.4 Verdicts

| Piece | Verdict | Why |
|---|---|---|
| `core::Design` as the seam | keep; split `Features` | Net intent (classes, currents, pairs, targets) apart from the physical file's items |
| `Unplaced` and `Board` | change into staged types | One type for every stage hides which fields are valid |
| `geom::Artwork` | keep, promote | The most exact model; build it from the board, not from a KiCad tree |
| The KiCad tree as the bus between stages | cut | KiCad is an output and an import |
| `fab::Board`, `tools::copper`, `reference_table` | merge into one `.kicad_pcb` reader | Three extra parsers of one format |
| Connectivity #1–#10 | merge into one model | Section 5.2 |
| `DrcExtras` | change | The DRC reads intent from the model, not a side struct built in the fab driver |
| Pours and planes inside `Process` | change | The process says what can be made; the board says what is poured on which net. Pours, planes and zones become one kind of area, and #1766 goes |
| Layer spellings | change to one `LayerId` | Spelled as words only in files |
| A keepout's owner as a name prefix | cut; a field through to the DRC | Fixes #1745 |
| `body3d`, `generate/`, `validate`, `package_check` (13k lines) | move out of the board model | 3D to `netsmith-3d`, footprints to a library crate |

## 4. The stages

### 4.1 What each holds

| Stage | Generic machinery | Physical core | Rules for particular circuits or parts |
|---|---|---|---|
| Placer | annealer, moves, rooms, fit, legalising, labels, `explain` | walls, overlap, hole spacing, keepouts, silk, escape room, heights and faces | connector to the nearest edge; holes and fiducials to corners in a fixed rank; large parts to corners; tall parts off low faces; decoupling and termination pulls |
| Router | A* grid, negotiation, rip-up, plan, clean, polish, walk/shove | clearances, via spans, widths, pours, stitching, teardrops | line classes `Rf`, `Escape`, `Decoupling`, `Pair`, `Clock`, `Power` with `POWER_CURRENT = 0.1 A`; power pin to its capacitor first; kelvin; meanders |
| Fab | packaging, BOM/CPL, panel, Gerber viewer | DRC gate, track drop, impedance, fill | power-stage report and `switch_node_copper`; decoupling-loop report; radio notes; "nets that must be short" |

Three circuit rules are still found by name:

- **Clock nets by net name.** `route/pads.rs:523` checks the net's name for `clk`, `xin`, `xout` or `xtal`, so `sclk_en` is a clock and a clock called `ref` is not.
- **The power stage by std member names.** `core/src/regulator.rs:115` finds a buck's pins as `"vin.pos"`, `"sw.pos"` and `"fb"`. If std renames `sw`, the power-stage report and `switch_node_copper` go silent.
- **Decoupling is guessed.** `pcb/quality.rs:83` takes every two-pad capacitor between two nets that some part's power pins use. That guess drives the placer's decoupling term, the router's `Decoupling` class and fab's decoupling-loop report.

The right shape already exists: `LayoutRule`, data on a part that three stages read. These rules could be stated the same way.

### 4.2 Several mechanisms for one job

| Job | Mechanisms |
|---|---|
| A net's clearance | 4 resolvers: `pcb/board/process.rs`, `drc/rules.rs`, `drc/room.rs`, `geom/plot.rs` |
| The gap between courtyards | the placer's cost, `pcb/summary.rs`, `pcb/part_fit.rs` |
| A routing defect (duplicate way, stub, stair) | prevented by the router, repaired by `routes_tidy` (4.2k lines), counted by `net_quality` (1.1k): three definitions |
| Route one net or a region | `router/one.rs`, `fabricate/route_net.rs` (1.95k), `fabricate/route_region.rs` (1k) |
| Reach the router | `board fab`, `routes route`, `dev route`, each with its own subset of the 24 options |
| Place again | 18 commands that each run the placer, each with `--place-seeds`, `--place-budget`, `--routing-objective` |

### 4.3 The driver

`fab_board_tallied` (`fab.rs:1520-2651`) is one function of 1,130 lines with about 45 steps. Each step carries its own handling of `for_review`, `strict` and `all_refusals`. The rest of the file holds:

- the pin pass and its optimizer;
- the incomplete-board report;
- the panel and alternates;
- BOM entries;
- route margins;
- extra DRC branches;
- 1,040 lines of inline tests.

`netsmith-fab` reads back the `.kicad_pcb` file that fabricate just wrote, instead of the board model. It also holds four reports that `board nets` prints and that are not fab output: power stage, decoupling loop, resistance and the net table.

### 4.4 Determinism

- **The placer** is deterministic and counts its work.
- **The router** stops at a wall clock, 300 s by default (`route/setup.rs:184`). A board that routes in 290 s on one machine is incomplete on a slower one. It has the counts it would need (tries, searches, the rip budget).
- **Tests:** the mixed board's seeds take 110–160 s each, past the two-minute rule in AGENTS.md.

### 4.5 Drift and dead code

- `netsmith-fab/src/drc_old.rs` (128 lines) is in no `mod`.
- The router's own ADR (0133) is "proposed", and its stages S1–S11 (#431) have none.
- The router cites 67 issues; fabricate cites 46 ADRs and 176 issues.
- The panel writes S-expressions with `format!` and reads the cell outline back from text.

### 4.6 Verdicts

| Stage or module | Verdict |
|---|---|
| Placer | keep the annealer, its terms and its determinism. Move the seed search (`settle_seed`) and the layout-file faults in from fabricate. Change the edge, corner and large-part rules into one generic "pull to an edge or corner" term fed by data. Pull decoupling from declared pairs. Six entry points become `place(design, layout, options) -> Placed | Refusal` plus `place_subset` |
| Router | keep the search, negotiation, rip-up, plan, clean, pours and stitching. Classes read declared net classes, with no name test and no 0.1 A constant. The limit becomes a work count, with a wall clock only as a hang guard. Split `walk`, `shove` and `round` out into an interactive-copper module. Merge `route_net` and `route_region` into `router/one.rs` |
| Routes code | merge tidy and `net_quality` into one module of defects that both repairs and counts. Keep the "rule of every change". Cut the 17 verbs to about 9 |
| `fab.rs` | split into a list of named steps, one findings policy applied once, the pin pass, the incomplete report and the package |
| `netsmith-fab` | keep the writers and the panel. Move the four copper reports to a measure crate beside the board model, and the viewer to `netsmith-view`. Cut `drc_old.rs`. Fab takes the board model, and the `.kicad_pcb` is one output |

## 5. A proposed shape

### 5.1 One board model, with stages as types

- **`Designed`**: parts with footprints, nets, outline, areas, net intent, process.
- **`Placed`**: `Designed` plus a pose per part.
- **`Routed`**: `Placed` plus copper (tracks, vias, areas), each item on its net.
- **Fab output** is not a model. Gerbers, BOM and CPL are written from `Routed`.

The layout and routes files are edits applied to `Placed` and `Routed`. A place has one encoding, at full precision, and is rounded only when a file is written, never below the precision of a requirement. One `LayerId`. One clearance resolver.

### 5.2 One connectivity model

A `Connectivity`, built once from a `Routed` board, lives in `netsmith-geom` beside `Artwork`, below pcb, router and fab.

- **Nodes:** each pad, via, track and fill region, by layer, with exact shapes.
- **Edges:** one join rule, the DRC's `JOIN` overlap, which is KiCad's. Boxes only find candidates.
- **Pours** join by their computed fill, which the Gerbers need anyway.
- **Answers:**
  - pieces per net (the ratsnest builds its spanning tree over them);
  - unconnected items;
  - dangling copper;
  - whether a pad reaches a pour;
  - a nodal network for current, with fills modelled or the answer stating "not measured".
- **Readers:**
  - the DRC's unconnected items and fab's unrouted list (one list);
  - the router's start and end;
  - `routes show`;
  - `track_current`, `via_current`, track drop, `board resistance`, `board nets` length;
  - `starved_thermal`;
  - the editor.

It replaces about 3,500 lines across `ratsnest.rs` (the copper part), `connect.rs`, `branches.rs` (the graph), `connection.rs`, `track_drop.rs` (the graph) and the union-find copies. It should close #1765 and #1767–#1771 together. The one engineering risk is the router, which needs it incrementally: a re-join after each net, or a cheap `add_track`.

### 5.3 Circuit rules as std data

The datasheet guidelines already show the shape. Moving these to std turns stage rules into generic readers of declared data:

- **Placement hints:**
  - "at an edge", with its side, on connectors;
  - "at a corner" on holes and fiducials;
  - "near pin X" on decoupling and termination parts in a module.
- **Net classes:** a crystal's pins mark their net `clock`, an interface marks `rf` or `pair`, and a rail marks `power` with its current. These replace the name test and `POWER_CURRENT`.
- **A power stage's roles:** a buck declares its hot loop (input capacitor, the IC's vin and ground, the switch node). The check reads the declaration, not `"sw.pos"`.
- **Part or process facts that are now constants:** `RETURN_NEAR`, the default skew and the drop budget.

These stay in Rust:

- the annealer and its weights;
- the router's search;
- DRC geometry;
- fill;
- the writers;
- connectivity and current;
- the Gerber reader.

### 5.4 Contracts

| Stage | In | Out | It promises |
|---|---|---|---|
| place | `Designed`, layout file, options | `Placed`, or a refusal naming the requirement it cannot meet | the same input gives the same board on any machine; locked parts do not move; no hard fault |
| route | `Placed`, kept copper, a work budget | `Routed` and the connections left | never a DRC error; the same input and budget give the same copper |
| fab | `Routed`, sourcing | the package, or every refusal | never an orderable package for a board that fails DRC, is incomplete or lacks a part number |

### 5.5 How it gets built

As the language was:

1. A spec for the physical side, one page per file and one per stage contract, reviewed by the owner.
2. The connectivity model, first, with its bugs as its tests (#1765, #1767–#1771), on today's `Board`.
3. The staged board types and one layer id.
4. The stages on the new types.
5. The physical file in the new grammar: the reset parser gains the physical constructs of section 2.3. Then `kicad.toml` goes.
6. The commands merged, with `commands/moved.rs` entries and a migration note.

Step 2 pays for itself before the rest: it fixes six open bugs on today's model.

## 6. Questions for the owner

Files and syntax:

1. **May a requirement fix a part exactly?**
   - (a) As today, `&=` with no tolerance.
   - (b) A requirement always has a tolerance or window, and an exact pose is a lock.
   - (c) Exact is allowed, and the layout file then holds no entry for that part.

   *Recommended: (b).* One way to fix a part; ends #1764.
2. **Which frame does a place use?**
   - (a) The body's centre for requirements and the footprint origin for the layout file, as today, documented on one page.
   - (b) The body's centre in both.
   - (c) The origin in both.

   *Recommended: (a).* Drawings measure bodies; the layout file matches KiCad.
3. **Where do waivers live?**
   - (a) The layout file, as today.
   - (b) The physical file.
   - (c) Beside the part in the circuit.

   *Recommended: (b).* A waiver is a person's decision; the layout file has eight writers.
4. **Where does a net's routing requirement go** (one layer, impedance, pairs, widths, net class)?
   - (a) The circuit, which already holds `TrackImpedance` and `Rail.min_track`.
   - (b) The physical file.

   *Recommended: (a).* The circuit's checks read currents and impedances: ADR 0048's test.
5. **One distance statement, or four?** *Recommended: one,* with a strength and two ends. Three of the four have no use outside the guide. The spelling is yours.
6. **`rotation` or `turn`?** *Recommended: `turn`,* as the command line and glossary already say.
7. **One solution file, or the layout and routes files apart?** *Recommended: apart.* Copper diffs are reviewed apart from moves; both are a tool's file, edited through commands.
8. **The panel: a circuit definition (today), or a section of the physical file?** *Recommended: the physical file.*
9. **Footprints: keep `kicad.toml` keyed by std name, key it by `.kind` and `.package`, or put the land-pattern row in std beside the part?** *Recommended: in std beside the part,* with `footprints/` for a project's own.

Model and stages:

10. **Which geometry decides a join?** Exact shapes, boxes, or exact shapes with boxes as a pre-filter. *Recommended: exact, with boxes as a pre-filter.*
11. **Does a pour join by its fill or by its outline?** *Recommended: its fill,* cached, since the Gerbers need it anyway.
12. **Do pours and planes live in the process or in the board?** *Recommended: the board,* as areas on nets; the process keeps what a board house can make.
13. **Should a check say so when it cannot measure** (a track drop on a net with a zone)? *Recommended: yes,* "not measured: zone", until there is an area model.
14. **Decoupling: declared or guessed?**
    - (a) Keep the guess.
    - (b) Require `near .pin` in std and guess nothing.
    - (c) Use the declaration where there is one and the guess otherwise, with a note when it guesses.

    *Recommended: (c)* during the port, then (b).
15. **The router's limit: wall clock or work count?** *Recommended: a work count,* with a wall clock only as a hang guard, so fab is reproducible.
16. **Where do circuit reports live** (power stage, decoupling loop, radio notes)?
    - (a) Rust in the stages.
    - (b) Std checks written in netsmith over measure functions.
    - (c) Cut them.

    *Recommended: (b)* for the power stage and the decoupling loop.
17. **What does fab read: the `.kicad_pcb` it wrote, or the board model?** *Recommended: the board model,* with the cross-check still reading the file back.
18. **Commands: keep about 52 stage verbs, or merge to about 30,** with commands reading a placed or routed board from the cache instead of placing again? *Recommended: merge,* with `moved.rs` entries and a migration note.
19. **ADRs 0133 (router) and 0138 (routes cache): accept as they are, or rewrite** with the contracts of section 5.4? *Recommended: rewrite.*

## 7. Source notes

Counts were taken at commit `42177c79` with `wc -l`, `grep -c` and reads of the files named. Line numbers are at that commit. The open bugs were read with `gh issue view`. Three read-only surveys, one per area of sections 2, 3 and 4, gathered the evidence. This document merges them.
