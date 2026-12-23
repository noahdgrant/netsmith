# Design: staged board types (`Designed`, `Placed`, `Routed`)

> Status: the working plan, written 2026-12-23. This is step 3 of the owner's order of work (`physical-what-is-needed.md` 7.1, decision 7). The choices made here are logged in `physical-decisions-log.md` under "Staged board design". The questions of section 6 are the owner's. Nothing here is built.

The physical side has one board type for every stage, `netsmith_pcb::Board` (`crates/netsmith-pcb/src/board.rs:170-308`). It has 38 public fields and 101 public methods in 17 files. A field that a stage has not filled yet holds a default (empty `tracks`, empty `labels`), so no type says which fields hold real values (audit 3.4). Thirteen of the fields are clones of `Features` (`board/unplaced.rs:111-124`). The audit counted 11, but the code at its commit already had 13. Everything that needs exact geometry prints the board as a KiCad tree and reads it back (`copper.rs:244-249`).

This plan replaces `Board` with three types, each the one before with more filled in (P7 2, needs 3.7). It gives one layer id, keeps poses at full precision, builds `Artwork` from the model, and gets there in steps that each leave every output byte the same, except one step that is marked as changing them.

References: `P7 4` is `docs/spec/physical/07-stage-contracts.md` section 4, `needs` is `physical-what-is-needed.md`, and `audit` is `physical-model-audit.md`. Counts were taken at `9995c254` with `grep` over `crates/*/src`, tests excluded unless named.

---

## 1. The types

### 1.1 Shape

```rust
// netsmith-pcb (the board model, needs 6)
pub struct Designed {
    design: Arc<netsmith_core::Design>, // read for net intent, never copied
    pub process: Process,               // the one copy; Rules are derived from it
    pub edge: BoardEdge,                // outline, corner radius and polygon in one
    pub cutouts: Vec<BoardCutout>,
    pub keepouts: Vec<BoardKeepout>,
    pub areas: Areas,                   // pours and planes: the areas on nets the design states
    pub parts: Vec<Part>,               // footprint and physical facts, no pose
    pub nets: Vec<BoardNet>,
    pub impedance_widths: Vec<TargetWidth>, // solved once from process + targets
    pub overhang: BTreeMap<String, Overhang>,
    pub pinned: BTreeSet<String>,
}
pub struct Placed {
    designed: Designed,
    pub poses: Vec<Pose>,               // one per `designed.parts`, same order
    pub labels: Vec<LabelPlace>,        // the placer's designator places
    pub imported: BTreeSet<String>,     // layout entries from a KiCad import
    pub waivers: Vec<RuleWaiver>,       // the layout file's, until P2 moves them
}
pub struct Routed {
    placed: Placed,
    pub copper: Copper,                 // tracks, vias, teardrops, zones, `fixed`
}
pub struct Pose { pub at: [i64; 2] /* nm */, pub turn: i64 /* µdeg */, pub side: Side,
                  pub reference_side: ReferenceSide, pub designator: Option<DesignatorPlace> }
```

1. **Each stage contains the one before it,** reached with `routed.placed()` and `placed.designed()`, not through `Deref`. A function's signature then names the least stage it reads. An implicit `Deref` would let a `&Routed` pass where `&Placed` is asked for and hide that (decision log).
2. **A `Routed` may have no copper.** The router starts from `Routed::seed(placed, routes_file)`, which holds only the routes file's copper. That is how `fixed` works today (`board.rs:283-286`): the first `fixed.tracks` tracks are the file's. The router then fills the rest (`route_with(&mut Board)`, `router/src/route.rs:1927`, becomes `route_with(&mut Routed)`). The editor's findings and `board drc` on a board that is placed but not routed use `Routed::unrouted(placed)`. P7 2 accepts this: a `Routed` lists the connections it leaves.
3. **`Unplaced` becomes `Designed` plus the placer's options.** `Unplaced` (`board/unplaced.rs:8-28`) holds the process, rules, nets, planes, overhang, pinned and polygon, which is `Designed`, plus `base`/`placement: PlaceOptions`, which are the placer's input and stay its own. `Unplaced::into_board` becomes `Placed::new(designed, poses)`.
4. **The design is shared, not copied.** `Designed` holds an `Arc<Design>`, so a clone of a board for a trial (`fab.rs:4074`, the router's tries) costs a pointer. Net intent is read through it (`designed.intent().net_widths`). When `Features` is split into net intent and physical items (needs 6), only the accessor changes.

### 1.2 Where each of `Board`'s 38 fields goes

| # | Field | Goes to | Why |
|---|---|---|---|
| 1 | `name` | `Designed`, from `design.name` | A design fact |
| 2-4 | `outline`, `corner_radius`, `polygon` | `Designed::edge`, one `BoardEdge` (the type `export.rs:18` already uses) | Three fields for one edge; `Board::edge` already joins them |
| 5 | `cutouts` | `Designed` | From the physical file |
| 6 | `pours` | `Designed::areas` | An area on a net that the design states (P7 2) |
| 7 | `keepouts` | `Designed`, with `layers: Vec<LayerId>` | From the physical file and footprints |
| 8 | `parts` (27 fields of `Placed`, `board/placed.rs:100-160`) | Split: `Designed::parts` (refdes, path, kind, footprint, height, standoff, margins, protrusion, layout, contacts...) and `Placed::poses` (`at`, `rotation`, `side`, `reference_side`, `designator`) | A pose does not exist before placing (P7 2.1) |
| 9 | `nets` | `Designed` | The nets with their pads |
| 10 | `rules` | **Derived** (`Rules::for_process`, `board/load.rs:28`), cached and not serialized | A second copy of the process (audit 3.1). Its one mutation outside tests, the trial width (`fab.rs:4075`), becomes `RouteOptions::track_width` |
| 11 | `process` | `Designed` | The one copy |
| 12 | `planes` | `Designed::areas`, `layer: LayerId` | An area on a net |
| 13-15 | `tracks`, `vias`, `teardrops` | `Routed::copper` | Copper |
| 16-24, 26-29 | `net_widths`, `net_clearances`, `rail_nets`, `impedance_targets`, `pairs`, `length_groups`, `track_paths`, `corner`, `net_routes`, `net_currents`, `branch_currents`, `pin_currents`, `pad_pours` | **Cut**: read from the design | The 13 verbatim clones (`unplaced.rs:111-124`). `routes route --corner` becomes a `RouteOptions` field, as the width does |
| 25 | `impedance_widths` | `Designed` | Solved once from the stackup and the targets (`unplaced.rs:45-46`); a result, not a copy |
| 30 | `not_fitted` | **Cut**: `designed.not_fitted(refdes)` reads `features.not_fitted` | A projection of a design field |
| 31-32 | `overhang`, `pinned` | `Designed` | The requirements' answer before placing (`constraints.rs:696, 806`): known before any pose |
| 33 | `imported` | `Placed` | Written by the layout file (`layout.rs:900`). It goes with P4's `source` cut |
| 34-35 | `fixed`, `zones` | `Routed::copper` | Written by the routes file |
| 36 | `drc_waivers` | `Placed` for now | The layout file's (`layout.rs:1282`). P2 moves waivers to the physical file, and then they go to `Designed` |
| 37 | `labels` | `Placed` | The placer's output (`placer/src/labels.rs`) |
| 38 | `switching_regulators` | **Cut**: `designed.regulators()`, computed once and cached | `netsmith_core::switching_regulators(design)` of the design (`unplaced.rs:139`) |

So 13 fields go to `Designed`, 3 and the poses to `Placed`, 5 to `Routed`, and 16 are cut or derived.

### 1.3 One layer id

Today a copper layer has five spellings in the model alone:

| Spelling | Where |
|---|---|
| `CopperLayer::{Front, Back, Inner(u8)}` | `Track`, `Teardrop`, `BoardPour`, `ViaSpan` (`board/features.rs:9`) |
| KiCad names, `"In1.Cu"` | `Plane::layer` (`features.rs:113`), `BoardZone::layers` (`:168`) |
| Words, `"top"`, `"inner1"` | `BoardKeepout::layers` (`:205`), `core::Pour::layer` (matched in `unplaced.rs:62`) |
| An index into `Artwork::copper` | `geom::Via::span` (`artwork.rs:226-236`) |
| `String` names | All of `Artwork` |

`CopperLayer` is named in 76 source files (440 uses), and KiCad's `"F.Cu"`/`"B.Cu"` strings appear 136 times in `netsmith-pcb/src` and 259 times in `netsmith-geom/src`.

**`LayerId` is today's `CopperLayer`, renamed `{Top, Inner(u8), Bottom}` and moved to `netsmith-geom`** (pcb re-exports it). It is counted from the top, as P7 4.3 says, and it does not depend on the layer count: `Bottom` stays `Bottom` when a board goes from 2 to 4 layers, so a routes file stays valid. `index(count)` gives a place in an array. It lives in geom because geom depends on no netsmith crate and both pcb and `Artwork` need it. KiCad's names are produced only by `export.rs`, the importers and `Artwork::parse`. The words `top`/`inner1`/`bottom` are produced only by the file readers and writers.

### 1.4 One place encoding

| Today | Precision |
|---|---|
| `Placed::at: Pt` (f64 mm, KiCad's sheet frame, `ORIGIN` = (20, 20) mm, `placement.rs:21`) | full |
| The layout file: four functions round to 0.01 mm: `pcb/layout.rs:921` (`capture`), `fabricate/layout_move.rs:227`, `fabricate/regenerate.rs:204`, `workspace/keepouts.rs:287` | 10 µm |
| The routes file: `(v * 1e6).round() / 1e6` (`fabricate/routes.rs:331, 1036, 1592`; `tools/routes_import.rs:537`) | 1 nm |
| The KiCad tree: `fmt_num` writes four decimals (`netsmith-sexp/src/lib.rs:264`) | 0.1 µm |

**The pose holds the place as whole nanometres in an `i64`, and the turn as whole millionths of a degree in an `i64`** (P7 4.1). On whether nanometres fit:

- An `i32` of nanometres spans ±2.1 m. That is KiCad's own internal unit and range, so either type holds any board.
- `i64` is chosen so that sums and differences of places never need an overflow check.
- Every nanometre count below 2^53 is exact as an `f64`, and `nm as f64 / 1e6` is correctly rounded. Code that does geometry keeps working in `f64` mm through `pose.at_mm()`.
- A translation by whole nanometres is exact, which the frame change of question 6.2 needs.
- The routes file already writes nanometres, and KiCad reads them.

**Only poses move to nanometres in this rework.** Copper stays `f64` mm. The router's geometry is `f64` throughout, and its output is already rounded to nanometres when the routes file is written. Whether copper follows is question 6.1.

**The four rounding functions go when P4's layout file version 2 lands,** which writes 1 nm (P4 4.1). Until then they stay, since the committed layout files of the seven examples must read back the same.

---

## 2. Who reads which stage

### 2.1 Readers by crate

A file counts when it names `netsmith_pcb::Board` as a type. Borrows are the `&Board` and `&mut Board` it contains.

| Crate | Files | Borrows | Least stage | What it reads |
|---|---|---|---|---|
| `netsmith-pcb` (itself) | 27 | 124 | all three | Its methods (2.2); `ratsnest`, `quality`, `copper`, `fill_report`, `export` |
| `netsmith-fabricate` | 39 | 199 | `Placed`: `layout`, `layout_move`, `layout_kicad`, `regenerate`, `part_layout`, `placed` (`dev route`'s file), `board3d`, `system3d`, `pin_swap`, `footprint_check`, `system_areas` (11). `Routed`: `fab`, `drc`, `routes*`, `route_net*`, `route_region`, `routes_tidy*`, `net_quality`, `net_table`, `net_resistance`, `net_currents`, `power_stage`, `decoupling_loop`, `track_drop`, `via_*`, `move_via`, `fanout`, `join_pad`, `kept_routes`, `picture`, `pcb_picture`, `gerber_compare`, `order` (28) | |
| `netsmith-router` | 27 | 89 | `Routed` (it is built from a `Placed`) | Every pass after the search mutates copper (`arcs`, `loops`, `meander`, `stitch`, `pour_pads`, `teardrop`: 47 `&mut Board` across router, fabricate, placer and workspace) |
| `netsmith-placer` | 8 | 21 | `Designed` in, `Placed` out | `board_from_design*` (`placer/src/board.rs:20, 65`); `Quality::of` reads poses and nets, no copper |
| `netsmith-workspace` | 4 | 29 | Both | `pcb.rs` holds a placed `Board` (`:162`) and `RoutedBoard { start, board }` (`:183-184`): a `Placed` and a `Routed`. `findings.rs` runs the DRC on either, so it takes `Routed` |
| `netsmith-tools` | 3 | 25 | `Routed` | `routes_import` (writes copper), `parity` |
| `netsmith-cli` | 4 | 6 | `layout`: `Placed`; `routes`, `fill`, `nets`: `Routed` | |
| `netsmith-3d` | 3 | 9 | `Placed`; `Routed` to draw copper (`scene3d.rs`) | |
| `netsmith-pipeline` | 1 | 3 | `Placed` | `heights.rs` |
| `netsmith-fab`, `-geom`, `-kicad`, `-editor` | 0 | 0 | none | `netsmith-fab` does not depend on pcb at all: it reads the written `.kicad_pcb` (`fab/src/lib.rs:845`, `package(pcb: &Path, ...)`) |

Outside pcb, 89 files hold 381 borrows.

### 2.2 The functions, by the stage they need

| Stage | Functions |
|---|---|
| `Designed` | About 60 of the 101 methods: the clearance and width resolver (`board/process.rs`: `track_width*`, `clearance*`, `least_width*`, `net_classes`, `rf_nets`, `one_layer_nets`, `signal_layers`), `spans.rs` (via spans and offers), `pairs.rs` (`diff_pairs`, `pair_skew`), `targets.rs` (`target_track_widths`, `pair_couplings`), most of `queries.rs` (`outline_shape`, `edge`, `keepout_areas`, `height_areas`), `before_placing` and `constraint_plan` (they already take the `Design`) |
| `Placed` | `Quality::of` (`quality.rs:292`), `check_placement`, `placement_problems_of`, `imported_overlaps` (`board/check.rs`), `explain_requirements`, `hangs`, `heights_*` (`reports.rs`), `as_laid_out*` (`laid_out.rs`), `conflict.rs`, `part_fit`, `BoardLayout::capture` (`layout.rs:650`), the ratsnest before routing (`Ratsnest::of` on a seed), the KiCad export of a placed board (`layout_kicad`, `--save-placed`), and 3D without copper |
| `Routed` | The DRC (`drc_extras`, `fab.rs:4132`, 36 fields; `drc_check`), fill and pours (`copper`, `zone_fills`, `fill_report`, `fill_islands`), `Connectivity`, the ratsnest after routing, `vias_in_pads` and the other `vias_*` reports, `track_drops*`, `impedance_findings`, `zoned`/`replaced`/`zone_lift`/`cut_by` (they read `zones`), the net table, resistance, power stage and decoupling loop, `routes_hash` (`router/src/kept.rs:113`), the fab package, and the KiCad export of a routed board |

The export takes `&Placed`, since a placed board's `.kicad_pcb` is a real output. A `Routed` passes its copper as an extra argument (`kicad_pcb(placed, Some(&copper))`), so that one writer serves both.

---

## 3. `Artwork` built from `Routed`

### 3.1 Today

`Artwork` (`geom/src/artwork.rs:397`) is the exact model that the DRC, `Connectivity`, plotting, Gerbers, drill and fill read. It is reached in three ways:

1. **Through the tree in memory:** `copper::artwork(board)` = `Artwork::from_sexp(&export::board_tree(board))` (`copper.rs:244-249`). It is called by `copper.rs` (5), `ratsnest.rs:598`, `fill_report.rs:454`, `fill_islands.rs:143`, `part_geometry.rs:219`, and, as `copper_artwork`, by `router/meander.rs` (4), `router/teardrop.rs`, `router/walk.rs`, `fabricate/routes_tidy.rs` (2) and `fabricate/join_pad.rs`.
2. **Through printed text, parsed back:** `Artwork::parse(&kicad_pcb(board))` in `fabricate/net_table.rs:12`, `net_resistance.rs:24`, `power_stage.rs:26`, `decoupling_loop.rs:77` and `workspace/findings.rs:621`. The DRC is reached the same way: `drc_check(&kicad_pcb(b), Some(&kicad_pro(b)), &extras)` in `workspace/findings.rs:448`, `fabricate/via_check.rs:224`, `fabricate/routes.rs:169` and `routes_tidy.rs:1351`, and `drc::check` parses the text again (`geom/src/drc/mod.rs:1297-1330`).
3. **Through the file on disk:** `fab` writes `<board>.kicad_pcb`, and `netsmith_fab::package` reads it back for the Gerbers, drill, BOM and CPL (`fab/src/lib.rs:845`). It also has a second `.kicad_pcb` reader for the BOM and CPL (`fab/src/board.rs`, 279 lines).

The rules travel as text too: the DRC's `Rules::from_project(kicad_pro)` and `plot_rules_of(Some(&kicad_pro(board)))` (`copper.rs:281`).

### 3.2 The change

`netsmith_pcb::artwork(&Routed) -> Artwork` builds the model directly. The builder must live in pcb, because geom knows no board.

- **Footprints:** a footprint's land pattern exists only as its KiCad source (`Footprint::source: Sexp`, `footprint.rs:361`). This is acceptable: a stated footprint file is KiCad format by decision (needs 4). The footprint's part of `Artwork` (pads with their primitives, graphics, texts) is parsed once per footprint in its own frame, by geom's existing footprint reader, and cached on the `Footprint`. The pose then places it. The export's own transforms (flipping, `file_orientation`, `export.rs:490-576`) are the reference that the placing must reproduce.
- **Copper:** tracks, vias, teardrops and zones map one to one, with `LayerId` to `Artwork`'s names at this one place.
- **Precision:** in this step the builder rounds every coordinate it emits to 0.1 µm, as `fmt_num` does. The `Artwork` then equals the one the tree gives, field for field, and no DRC join, fill or Gerber byte moves. Dropping that rounding is question 6.4.
- **Rules:** `drc::Rules` and `plot::Rules` are built from `Designed::process` by a function in pcb that has the same contents as `kicad_pro`/`kicad_dru`. The DRC is then `drc_check_artwork(&art, &rules, &extras, ..)`, which is already public (`geom/src/lib.rs:80`, `drc/mod.rs:1368`).
- **fab:** `netsmith_fab::package` takes an `&Artwork` and the BOM entries in place of a path, so fab still does not depend on pcb. The `.kicad_pcb` that `fab` writes becomes an output beside the Gerbers. `fab::Board`'s BOM and placement rows are read from `Artwork::footprints`.

**What it removes:**

- the round trip through the tree for every query that needs exact geometry;
- printing and parsing the board in 5 query sites and 4 DRC sites;
- reading the fab package's own output back from disk;
- reading `.kicad_pro` text for the rules;
- `fab/src/board.rs`, one of the three extra `.kicad_pcb` readers (audit 3.4).

It meets P7 2.4: no query of the model goes through printed KiCad text. `board_tree` remains as the exporter only. The equality test that proves the step (5, step e) is also the test that keeps the exporter and the model in agreement.

---

## 4. Serialization

| What | Today | Becomes |
|---|---|---|
| `dev route`'s `<board>.placed.json` (`fabricate/src/placed.rs:22-34`, `FORMAT = 1`) | A whole `Board` with `track_margin` | A versioned, self-contained `Placed` (the `Designed` with its design, and the poses), `FORMAT = 2`. A file of format 1 is refused with the message that exists today ("save it again") |
| `crates/netsmith-pcb/tests/fixtures/*.board.json` (4 files, 104 KB, read by pcb's unit tests, 5 fabricate test files and 2 of its unit-test modules) | A placed `Board`, no copper, written by `placer/src/pcb_fixtures.rs` | `*.placed.json` in the same `PlacedFile` format, written by the same test. Then there is one serialized form for both |
| The placed-board cache (`.netsmith/placed/`, decisions log) | Not built | Poses only, keyed as ADR 0138 keys the routes cache: the `Designed` comes from the build, so the cache never holds a stale design |
| A routed board | Never serialized whole | Stays that way. `Routed` is the `Placed` plus the routes file (`<stem>.routes.toml`, the stable format of hand and imported copper, P5) plus the router's cache (`router/src/kept.rs:57`, `Kept`). The `.kicad_pcb` is an output |
| `Rules` and the 16 cut fields | Serialized | Not serialized: they are derived |

**Stable formats:** the layout file, the routes file and the routes cache keep their own versions (P4, P5, ADR 0138). The `Placed` JSON is versioned but is not a user format: it is for `dev route` and tests, and its doc says so. The audit's recommendation (`Placed` versioned, `Routed` as the routes file) holds.

`LayerId` keeps today's serde spellings (`Front`, `Back`, `Inner`) in the JSON until format 2. The fixtures therefore do not change in step a.

---

## 5. Migration

Each step is a pull request that can be merged alone. The witness of each step is named in its row.

**Step 0: the witness.** No committed file holds a placed or routed output today. The `designs` and `locks` jobs stop before placing, and `check-no-kicad.sh` checks only that every example fabs. So step 0 adds `scripts/fab-witness OLD_BIN NEW_BIN`. It fabs every example that `check-no-kicad.sh` fabs (the same list, read the same way) with each binary, with `--save-placed` and `board drc --format json`. It then compares every file byte for byte: `.kicad_pcb`, Gerbers, drill, BOM, CPL, `fab-notes.txt`, `routing-report.json`, the placed JSON and the DRC's JSON. Nothing in the fab output holds a clock (grep finds `SystemTime::now` only in `fab/src/exclusive.rs`). The router stops on counted work, so the bytes are the same on any machine. It runs locally and is named in each step's pull request. Whether to make it a CI job is question 6.3.

| Step | What | Files | Risk | Proof |
|---|---|---|---|---|
| **a1** | Rename `CopperLayer` to `LayerId` (`Top`/`Bottom`), move it to geom, re-export from pcb, with serde aliases | `pcb/board/features.rs` and the 76 files that name it (mechanical) | Low | Compiles; witness 0 diff; fixtures unchanged (`pcb_fixtures` fails if not) |
| **a2** | `Plane::layer`, `BoardZone::layers` and `BoardKeepout::layers` become `LayerId`. KiCad names and words are made and read only in `export.rs`, `layout.rs`, `routes.rs`, `routes_import.rs` and `unplaced.rs:62` | Those, and the string compares in pcb (136) and fabricate (6) | Medium: a missed `== "F.Cu"` compiles | Witness 0 diff; the `kicad` job (the KiCad witness, `crosscheck` and `kicad_drc`); grep for `"[FB]\.Cu"` outside the edge files is empty |
| **b** | Add `Designed`, `Placed` and `Routed` as newtypes around `Board`, each with `board()` and `board_mut()`. The stage boundaries return them: `into_board` returns `Placed`, `route_with` takes `&mut Routed`, and `Routed::seed` and `Routed::unrouted` exist | `pcb/board.rs`, `board/unplaced.rs`, `placer/src/board.rs`, `router/src/route.rs`, `fabricate/src/fab.rs`, `workspace/src/pcb.rs` | Low | Witness 0 diff; no test changes |
| **c1** | pcb's own functions take the least stage (2.2). `impl Board` blocks become `impl Designed/Placed/Routed`, and `Board` delegates | `pcb/src/board/*.rs`, `ratsnest.rs`, `quality.rs`, `copper.rs`, `fill_report.rs`, `export.rs` | Low | Witness 0 diff |
| **c2-c6** | Readers, one crate per pull request: placer, router, fabricate (split into the `Placed` files, then `routes*`, then the reports and `fab`), then workspace, cli, tools, 3d and pipeline together | 2.1's files | Low each; fabricate is the largest (199 borrows) | Witness 0 diff; that crate's tests unchanged |
| **d** | Cut the 16 fields. `Designed` holds `Arc<Design>`, `rules` is derived, and the trial width and `--corner` go to `RouteOptions`. The fixtures and `placed.json` go to format 2 | `pcb/board.rs`, `unplaced.rs`, `board/process.rs` (reads `self.net_widths` and so on), `fabricate/src/fab.rs:4060-4090`, `placed.rs`, `placer/src/pcb_fixtures.rs` | Medium: a reader of a copy that a test had changed on the board, not on the design | Witness 0 diff; the fixtures' diff only removes keys (reviewed); `rg 'design.features.*clone' crates/netsmith-pcb` is empty |
| **e** | `artwork(&Routed)` built from the model, with the 0.1 µm rounding (3.2). A test asserts it equals `Artwork::from_sexp(&board_tree(..))` on the 4 fixtures and on every example's routed board. Then the callers switch: the 5 query sites, the 4 DRC sites (to `drc_check_artwork` with rules from the model), and `netsmith_fab::package` takes the `Artwork`. `fab/src/board.rs` goes | New `pcb/src/artwork.rs`, `copper.rs:244`, the sites listed in 3.1, `fab/src/lib.rs:780-870`, `fabricate/src/fab.rs` | Medium-high: footprint transforms, custom pads, rule areas | The equality test, then witness 0 diff and the `kicad` job. It can split: e1 is the builder and the equality test, e2 is the query sites, e3 is the DRC and fab |
| **f** | Delete `Board` and `Unplaced`. The newtypes own their fields (1.1), and `parts` splits into `Part` and `Pose` (still `f64` here) | `pcb/board.rs`, `board/placed.rs`, everything that called `board()` | Medium: a large mechanical diff | Witness 0 diff; `rg '\bBoard\b' crates/netsmith-pcb/src/board.rs` finds only docs |
| **g** | Poses in nanometres and millionths of a degree (1.4). The placer rounds the poses it makes; the layout file, requirements and imports already give whole nanometres | `Pose`, the placer's output (`placer/src/place.rs`), `at_mm()` readers | **The one step that may change output:** a place the annealer left off a whole nanometre moves by at most 0.5 nm. That can flip a `fmt_num` digit or a join exactly at `JOIN` | Witness diff reviewed: every changed coordinate within 1 nm; the DRC counts and the routing report unchanged; the `pcb_fixtures` diff reviewed |

After step g, P4's layout file version 2 replaces the four rounding functions (1.4) as part of the layout-file work, not of this plan.

**Order.** a1 and a2 are independent of b. c needs b, d needs c, f needs d, and g needs f. e needs only b and can run beside c and d. The batch rule of `AGENTS.md` applies: steps c2-c6 fit one batch.

---

## 6. Open questions for the owner

1. **Copper in nanometres too?** Tracks, vias and zones are `f64` mm in the model. The routes file already writes them in nanometres. *Recommended:* not in this rework. Do it with P5's routes file version 2, as one reviewed change to the router's output, because the router's search and its geometry are `f64` throughout.
2. **The model's frame.** The model works in KiCad's sheet frame (the outline's corner at `ORIGIN` (20, 20) mm), and the files subtract it. P1 3 puts the origin at the outline's corner. *Recommended:* keep the sheet frame inside the model for this rework, and move to the board frame with question 1. In whole nanometres the move is exact, and only the KiCad edge then adds the offset.
3. **The witness as a check.** `scripts/fab-witness` compares two binaries locally. Should it be a committed check like the `designs` job: a hash file per example, `<stem>.fab.sum`, with `--update` and a reviewed diff? *Recommended:* a script for this migration. Decide on a committed check after it: it would make every router or fill change update the example files, as a pick does with the lock.
4. **The 0.1 µm rounding in `Artwork`.** Step e keeps KiCad's printed precision so that no byte moves. *Recommended:* keep it while the KiCad file is the external witness (the `kicad` job runs KiCad's DRC on that file), and revisit with question 1. Dropping it would move DRC joins at the edge and Gerber coordinates by up to 0.05 µm.
5. **`dev route`'s self-contained placed file.** It needs `Placed` to serialize its whole design. *Recommended:* keep it as the one self-contained, versioned JSON, shared with the fixtures. The alternative, rebuilding the design from the source at `dev route` time, would make router experiments depend on the front end.

Questions this plan does not need answered: the spelling of a layer in `.nsm` (P1 question 27) concerns files, not `LayerId`. The members of `Process` (P1 5) do not change here, and `Designed` holds today's `core::Process`. The one clearance resolver (P7 4.4) is `Designed`'s `process.rs` methods after step c1. Merging them is the cut-and-merge step, not this one.
