# Plan: the switch to the new language

> Status: the working plan, written 2026-12-24. The owner's decision (`checker-open-questions.md`, "The owner's answers, 2026-12-24") is one breaking release, a clean cut. **PR 1** comes when every example has a passing port. It makes the reset road the default and moves the examples, std (`std-next/` becomes `std/`) and the guide to the new language, with a `docs/MIGRATING.md` entry. **PR 2** follows it and deletes the old checker, solver and old `std/`, with no `--legacy` road. Nothing here is built. Section 9 holds the owner's questions. Every other choice is settled in place, with its reason.

Sizes: **S** is under 300 changed lines, **M** 300 to 1,500, **L** 1,500 to 5,000 and **XL** over 5,000. Counts of lines are of the tree at `ce84ec96`.

---

## 1. The shape of the work

Most of the work can land before PR 1, on the reset road behind the hidden flag, as the ports and std-next did. PR 1 should then be mostly moves and a flip, and PR 2 only deletions. Three rules follow, and the rest of the plan applies them.

1. **Anything that works on both roads lands before PR 1, in its own pull request.** This covers the lock, the physical file, std embedded in the binary, the formatter, the linter, the editor's views and the tests' sources (section 2). Each is reviewed alone and is tested on the reset road.
2. **PR 1 is one squash-merged pull request, assembled on one integration branch** (`switch`) from a few branches cut at fixed points (section 7). It is the only pull request that changes what a user's source means.
3. **PR 2 changes no behaviour.** Every command, flag and file format that goes is gone in PR 1, so PR 2 deletes only unreachable code and the old road's own tests. `scripts/fab-witness PR1 PR2` must say `same` for every example. That is PR 2's proof, and it is why PR 2's title is `refactor:` with no `!`.

**Release 0.12.0 ships before PR 1.** Release-please's pull request #1777 is open. Merging it first gives users one last release of the old language to pin while they move (settled: it costs nothing, and MIGRATING can name it).

---

## 2. Before PR 1: the prerequisites

Each item is a pull request, or a few, against main. Items in the same track touch the same files and run in order. Different tracks touch different files and run side by side.

### 2.1 Track F: the ports (blocking)

The gate is "every example has a passing port". These are the ports:

| Example | Port | State |
|---|---|---|
| `led`, `status_indicator`, `linear_regulator`, `buck_converter`, `led_panel`, `two_boards` | `crates/netsmith-realize/tests/fixtures/ports/<stem>.nsm`, with its lock and design file | done |
| `carrier_and_cards` | `ports/carrier_and_cards.nsm` | done. It has no lock and no design file, because its invented parts have no KiCad symbol, the same as its example (`no_design` in `check-example-designs.sh`) |
| `enclosure_sensor` | `projects/enclosure_sensor/` | done |
| `power_manifold_charger` | `projects/power_manifold_charger/` | ported, with no lock and no design file. Since `f4c50347`, areas (P9 4.8) are built, so the reset road can build `FourLayer` now. **To do:** its lock and design file, with `scripts/check-example-designs.sh --update` (S) |
| `four_layer`, `six_layer`, `ten_layer`, `outline_and_pours` | `ports/` | pull request #1847, open |
| `two_buck` (184 lines) | none | **to do**, M |
| `schematic_bench` (511 lines, one file) | none | **to do**, M |
| `rp2350_minimal` (761 lines, 10 files, catalogs, case) | none | **to do**, L |
| `easyduino_esp32s3` (774 lines, 10 files) | none | **to do**, L |
| `orbit` (1,054 lines, 16 files) | none | **to do**, L |

**The KiCad ports.** The ports of `rp2350_minimal`, `easyduino_esp32s3` and `orbit` must hold three things, not just the parity test:
- every designator of the old lock;
- every net name a routes file or layout file names: `reference/agent/main.routes.toml` and `main.pcb.toml`;
- the parity tests of `netsmith-tools` (`tests/{orbit,easyduino,rp2350_minimal}.rs`, about 7,400 lines).

Otherwise `crates/netsmith-cli/tests/reproduce.rs` breaks at PR 1, since it requires the reproduction to carry the original's copper on the same nets. Each port adds a test that every net name of its `reference/agent/*.routes.toml` is a net of the new design (S each). These ports are project folders under `tests/fixtures/projects/`, and their catalogs (`catalogs/*.csv`) are rewritten in page 08's format. Their `offers/lcsc.csv` folds into each row's `lcsc` and `lcsc_class` columns, as std-next's catalogs did.

**The ports' test time.** Done (2026-12-25): realize's `ports::`, `parity::` and `skeleton::` tests of every port, and the pipeline's `reset::` and `reset_lock::` ones, are one test per port (`each_port!` in each crate's `tests/common/mod.rs`, which a new port joins by one line), so that no test is the time of every port. The slowest is `two_buck`'s resolve with no lock, about a minute on a debug build.

### 2.2 Track A: the pipeline's road (blocking; `crates/netsmith-pipeline/src/reset.rs`, `reset/`, `lib.rs`)

**Built** (2026-12-24): A1 to A7, in one pull request. The choices made while building it are section 6's items 16 to 25.

**A1. Embed std in the binary** (M, blocking, the largest risk in section 8).
- **The problem.** `reset::std_root()` reads `std-next/` from `CARGO_MANIFEST_DIR/../..`, the checkout the crate was built in. A release binary, or `cargo install`, run on another machine finds no std.
- **The fix.** Embed it as `netsmith-check/build.rs` embeds the old std (53 lines: every `.nsm` under the folder becomes `(module, display, include_str!)`), with the catalogs of `std-next/catalogs/` as well. Put the `build.rs` in `netsmith-pipeline`, or in a small `netsmith-std` crate if another crate needs std without the pipeline (the linter, the editor's completion).
- **What stays.** `NETSMITH_RESET_STD` stays, as an override for the tests.
- **The test.** A test checks that the embedded set equals the folder.

**A2. A road for each call, not for the process** (S).
- **The problem.** `reset::choose` is a static `Mutex`, so two tests in one test binary cannot take different roads.
- **The fix.** Add the road to `outcome_with`'s inputs: a field of `Loader`, or a new `outcome_with_road`. `choose` and `NETSMITH_RESET` then only set the default.
- **Why first.** Track H needs this to move tests one file at a time.

**A3. The reset road reads the project's `netsmith.toml`** (M).
- **Today.** `reset::sources_of` loads the file's folder and the `catalogs/` folder beside it. It reads no manifest. That is why the enclosure port writes `catalog_dirs = []`.
- **The change.** Read `[project] catalog_dirs` (page 13 4.6; `netsmith-semantics/src/manifest.rs` already parses it), `top_level`, the channels, the strict-guidelines setting and `[dependencies]`.
- **Git dependencies.** No example has a dependency. The old `Loader`'s git dependencies (ADR 0137) are kept for the reset road, with one test.

**A4. A board with no process has no layout** (S, settled).
- **The change.** P9 4.7 and its section 6 say `Settings::process` becomes an override for the tests, and `two_layer()` goes once the ports state `.process: TwoLayer`. Every port that states no process adds the line, and so does the `init` template (J1).
- **Why settled.** The spec says so, and a hidden default is a second way to choose a process (ADR 0001).
- **For MIGRATING.** It names this as a change that is not an error: such a board builds a schematic and no layout.

**A5. Footprint hashes in the new lock** (S, settled).
- **The gap.** The old lock keeps `[Board.footprints]`, a hash per part (ADR 0145). The new `BoardLock` has no such table.
- **The change.** Add the table, written by `settle_lock` from the export's footprints.
- **Why settled.** Dropping it would reverse ADR 0145 for no gain. Page 13 leaves the lock's format to the tool.

**A7. Which files the road loads** (S to M, blocking, settled).
- **The problem.** `sources_of` loads the whole folder of the file built, as `SourceSet::from_dir` (`crates/netsmith-semantics/src/project.rs:79`) does: it loads every `*.nsm` file, recursively. That works for `ports/`, which has no subfolders and no physical files. In `examples/` it breaks in two ways:
  - **Physical files.** It would parse `outline_and_pours.physical.nsm`, `led_panel.physical.nsm` and `src/main.physical.nsm` as modules of the new language (`main.physical`), which fails.
  - **Subfolders.** Building `examples/led.nsm` would load every project folder below `examples/` (`examples::orbit::src::main` and so on).
- **The change.**
  - `from_dir` skips `*.physical.nsm`. Page 13's file table makes the physical file a file of its own.
  - A file in a project (a `netsmith.toml` above it) loads the project's module roots as the manifest gives them (A3).
  - A file in no project loads its own folder without descending into subfolders.

**A6. Say when the file is in the old language** (S, settled).
- **The change.** When the new parser fails on a file that `netsmith_lang::parse` reads cleanly, add one note: `this file is in the language of netsmith 0.12 and before; see docs/MIGRATING.md`.
- **Why settled.** `netsmith-lang` stays after PR 2 (C1), so the check costs nothing, and it is the one hint a user with an old project gets.

### 2.3 Track B: one lock everywhere (blocking)

**Built** (2026-12-25): the table and B2, in one pull request. The choices made while building it are section 6's items 31 to 38.

- **The problem.** Both locks are `<stem>.lock.toml`. `pick_lock::open` and `read` refuse the new format ("it has no `version`"). Every command that places a board opens the old lock first. On a port, `board fab --reset` works only because `fab.rs:489` skips the open.
- **The fix.** Move every reader to `netsmith_resolve::read_lock` and `write_lock`, and `Outcome::reset_lock` (M to L in all):

| Where | Lines | What it does with the lock |
|---|---|---|
| `crates/netsmith-cli/src/commands/common.rs:538` `with_placed_board` | 889 | `layout`, `routes`, `board drc/rules/check-footprint/copper/fill/nets/resistance`, `view 3d`, `view pcb`, `schematic`, `dev board3d`. One fix covers all of them |
| `commands/lock.rs`, `crates/netsmith-pipeline/src/pick_lock.rs` `refresh_with` | 546, 2128 | `project lock --check/--update`. `--update` rewrites the new lock, which `settle_lock` never does, since it only notes "remove it to record them" |
| `commands/schematic.rs` | 353 | `view schematic` |
| `crates/netsmith-fabricate/src/order.rs` (1183, 1274) | 1993 | `project order` |
| `crates/netsmith-workspace/src/{analysis.rs:537, sidecars.rs:111/128, release.rs:151, swap.rs:167-200}` | | the editor |
| `crates/netsmith-tools/src/compare.rs` | 327 | `board compare` |
| `commands/lint.rs:78` | 180 | `project lint` |

**B2. The old lock and the pin file at the switch** (S, settled).
- A `version = 2` lock is read as the old format. `project lock --update` turns it into the new one, taking each part's `mpn` by path as a held pick and its designators. Ports already do this from their examples' locks (batch 4: "The ports hold the example's picks by path").
- Any other command that meets an old lock stops with a one-line error naming `project lock --update`.
- The old `<stem>.pins.toml` is cut (page 13: one lock per source, with the pins). `--update` folds it into the lock's `[Board.pins]`. No example has a pin file.

### 2.4 Track C: the physical files (blocking)

**Built** (2026-12-25): C0, then C1 with C2 and C4, in one pull request. C3 is built (2026-12-25, #1858). The choices made while building them are section 6's items 39 to 46, and C3's are items 55 to 58.

- **The problem.** On the reset road no physical file is read. `adapt` (`reset.rs:603`) leaves every site empty, and `Outcome.panels` is empty. If nothing is done, every board whose outline is in its physical file gets no outline: `netsmith-pcb/src/board.rs:131` `outline_box` gives an infinite box. It loses its cutouts, keepouts, height limits, holes, fiducials, labels, case models and every `.place` requirement, and the editor's "require here" and keepout drawing write a file nobody reads. Seven examples have a physical file:
  - `outline_and_pours` (41 lines)
  - `led_panel` (10)
  - `enclosure_sensor` (119)
  - `orbit` (100)
  - `easyduino_esp32s3` (70)
  - `rp2350_minimal` (97, with case models)
  - `power_manifold_charger` (32)
- **The decision.** The task says the physical files stay in the old form for now. So the new road reads the old form through a bridge. P2 (draft) is built later and replaces the bridge.

**C0. A guard, first** (S). The reset road warns when a `<stem>.physical.nsm` is beside the source and nothing reads it yet, so `--reset` fabs stop looking right while they are wrong.

**C1. The bridge** (L, about 2,000 to 3,000 lines with tests), `crates/netsmith-pipeline/src/reset/physical.rs`.
- **What reads the file.** It parses the file with `netsmith-lang`, as `crates/netsmith-fabricate/src/physical.rs::attach` does today. So `netsmith-lang` is kept after PR 2, for this file only; the owner named the checker, the solver and `std/`.
- **What it resolves against.** Paths, against the realized design's part paths. The ports keep the old paths and designators, so the paths are the same.
- **What it fills.** `Design.features` (outline, cutouts, keepouts, height limits, pours from the case), the constraint sites `adapt` leaves empty (`constraint_sites`, `offset_sites`, `pin_distance_sites`, `keep_apart_sites`, `soft_margin_sites`, `protrusion_sites`, `case_model_sites`, `model_sites`, `logo_sites`), and the parts the case section declares (`MountingHole`, `Fiducial`, `Label`). Those parts are parts with no net and `AssemblyMode::None`. The design gains them with footprints from `netsmith_kicad::package_row` and designators from the lock.
- **What it ports.** What `netsmith-check/src/module_physical.rs` (601 lines) and `netsmith-design/src/features.rs` (2,565) do today, against the new design rather than the old `Model`.

**C2. The bridge owns the old physical vocabulary** (settled).
- **The problem.** Physical files import `std::pcb::{Outline, Cutout, Keepout, UndersideKeepout, CaseModel}` and `std::parts::mechanical::{MountingHole, Fiducial, Label}`. The new std has no `std::pcb`, and old `std/` is deleted in PR 2.
- **The choice.** The bridge knows these names itself, as a fixed table: an `import std::pcb::X` in a physical file is accepted by name, and the mechanical parts are the new std's definitions.
- **Why.** Writing `std::pcb` into the new std now would freeze a std interface that P2 is about to reshape (P2 section 6: `HeightLimit`, `Side`, `.turn`). The table goes with the bridge.
- **The enclosure file.** `enclosure_sensor` keeps its case as an enclosure definition (ADR 0132) in a plain source file, `src/case.nsm`, which its physical file imports (`import src::case::SensorCase`). The new parser rejects it, and the road would load it (A7). **Settled:** it becomes `src/case.physical.nsm`, as P2's own example names an enclosure file (`src/sensor_case.physical.nsm`). The bridge reads it through the physical file's import. It is the only enclosure file in `examples/` and in the recipes' fixtures.

**C3. The panel** (S or M, owner question 1). `panel LedPanel { ... }` is circuit syntax of the old language, which the new parser does not read. **Built:** the bridge reads the board's `.panel: VCutPanel { ... }` member (P2 4.6) into the `PanelSpec` the old road gives `fab`, with std's figures, and the `led_panel` port states it in `led_panel.physical.nsm`.

**C4. The files keyed by designator stay as they are.** These are `<stem>.pcb.toml` (the layout file) and the routes file. They are TOML keyed by board name and designator, read by `fab.rs:847-856` and `layout::board_file` on both roads. Since the ports keep the old designators, the files stay valid. `parity::the_designators_are_the_old_locks` holds the designators until PR 1.

### 2.5 Track D: the formatter and the linter (`netsmith-syntax`, `netsmith-lint`)

**D1. A formatter for the new language** (M, about 1,500 lines).
- **Today.** `netsmith-syntax/src/print.rs` prints an S-expression for tests. There is no formatter, and no `code_fingerprint`, which the editor uses to skip a re-analysis when only comments changed (`crates/netsmith-workspace/src/lib.rs:192, 228, 1292`).
- **The change.** Write `netsmith_syntax::format` and `fingerprint` on the model of `netsmith-lang/src/format.rs` (1,321 lines). It keeps comments: `netsmith-syntax/src/comments.rs` already holds them.
- **Who uses it.** `project fmt` (`commands/fmt.rs`, 152), the editor's format command (`workspace/src/lib.rs:1912`) and `scripts/check-example-fmt.sh` move to it at PR 1.
- **Physical files** keep `netsmith_lang::format`, which survives with the bridge.

**D2. The linter on the new tree** (M). `netsmith-lint` (1,790 lines) reads the old tree, `Model` and catalogs through `netsmith_check::check_with`. It becomes a linter over `netsmith-syntax`'s tree and `netsmith-semantics`' checked program. Rule by rule:

| Rule | Lines | Becomes | Why |
|---|---|---|---|
| `naming` | 214 | cut | page 02 makes naming a language rule, and `netsmith-semantics/src/naming.rs` reports it as an error |
| `unused_import` | 101 | ported | page 13 section 5 gives it to the linter, and nothing in semantics does it |
| `unused_definition` | 329 | ported, over the IR and the elaborated board | still meaningful |
| `redundant` (with `redundant/attributes.rs`) | 644 | cut now, an issue to derive it again | it reads `defaults {}` blocks and attributes, which the spec cut. A narrowing that a row or a `&=` already gives is a new rule to define over resolve's rows |
| `suppress` (`// lint: off`) | 89 | ported onto `netsmith-syntax/src/comments.rs::lint_offs` | page 12 keeps the comment |

Each rule keeps a page in the spec's chapter of its construct. Its tests (`crates/netsmith-lint/tests/rules.rs`) are rewritten in the new language, and std lints clean (`tests/standard_library.rs` over the new std). Cutting `redundant` drops a check users had, so it is part of owner question 3.

**D2 is built** (`netsmith_lint::reset`, `netsmith project lint --reset`). What it settled:
- **The two kept rules** are described on the spec page of their construct: `unused_import` in page 13 4.2.5, `unused_definition` in a "Lint" section of page 06. `// lint: off` is page 13 4.5.4. The tests are `crates/netsmith-lint/tests/reset.rs`. The old `rules.rs` and `standard_library.rs` stay with the old road until PR 2.
- **`naming` belongs to the checker.** `netsmith-semantics/src/naming.rs` reports the style as an error, so the linter has nothing to add.
- **A cut rule named in `// lint: off` or in `[lint] off` is refused on the reset road, with why** (the naming style is page 02's, and `redundant` read constructs that are gone). A misspelt rule is refused as before. At PR 1 that is a MIGRATING line: a project with `off = ["naming"]` deletes the word.
- **`// lint: off` keeps the old road's two forms.** At the end of a line it covers that line, and alone on a line it covers the next one. Page 13 4.5.4 now says so.
- **Members are judged over the checked program, not an elaborated board.** A member with pins is used when a join, a chain, `unused` or an offer names it, or when its type is a module that joins its own pins. A value member is used when any path names it. The old rule read the old model's nets. The new one needs no choices of the solve.
- **The manifest's `environment` and the physical files are not read.** Page 13 4.6.2 cut the key, and the reset road has no physical file of its own yet (C1). A definition only a physical file names would be reported. No port has one.
- **std-next and every port lint clean** with no change to them: each port file on its own, and each project's `src/` whole.


### 2.6 Track E: the editor (`crates/netsmith-workspace`, `crates/netsmith-editor/web`, `scripts/editor-verify-js`)

The editor reaches the reset road through `analysis.rs:555` (`outcome_observed`). Whatever reads `Built.design` or `Built.sourcing` already works on it: schematic, PCB, routes, fills, Gerbers, findings, BOM, build, fab, orders and the parts list. The rest, per file:

| File (lines) | What it does with the old crates | On the reset road | Work |
|---|---|---|---|
| `analysis.rs` (1,285) | Checks with the old checker after a failed build (812) and checks every module file no board imports (914) | Gives wrong problems on new source | port to `netsmith_semantics::check`, M |
| `definition.rs` (464), `outline.rs` (255) | Go to definition, the hover card and the outline, from the old tree | missing | port to `netsmith-syntax`'s tree and the checked program's spans, M |
| `system.rs` (263) | The system and board view | refuses (123) | port to elaborate and resolve, M |
| `power.rs` (45) and `netsmith-pipeline/src/power.rs` (910) | The power tree | empty | port to resolve's DC result (`DcResult`, the held and fed pairs), M |
| `solved.rs` (105) | Solved values for each part | done (#1863): `of_reset`, from resolve's settled values | |
| `compare.rs` (915) | The digest of `board compare` | partial (855: no modules, no interfaces) | port, M |
| `swap.rs` (617) | Swap to a nearby row | done (#1864): `swap_reset.rs`, the rows `netsmith_resolve::nearby` lists, held in the lock | |
| `sidecars.rs` (153), `pinwrite.rs` (363) | The pin file | empty | move to the lock's `[Board.pins]` (B2), M |
| `keepouts.rs` (477), `required.rs` (462) | Write the physical file | the edits land but nothing reads them | unchanged; C1 reads them |
| `files.rs` (276) | `Loader::std`, `physical_file_name` | | port with A1, S |
| `lib.rs` (1,945) | the format command and the fingerprint | | D1 |

**E is built as far as the release needs** (`crates/netsmith-workspace/src/reset_source.rs`, tested in `tests/reset_source.rs`). On the reset road the workspace has:
- **go to definition and the hover card**, from `netsmith-syntax`'s tree and `netsmith-semantics`' checked program, and **the outline** of the tree from the same check;
- **the new std in the file tree**, the formatter's **format command** and its **fingerprint**;
- **no old checker's problems**: a module is checked with the project's `src/`, and the pin map waits for B2;
- **the compare's modules and ports**;
- **the power tree** (`netsmith-pipeline/src/power/reset.rs`, tested in `tests/reset_power.rs`), read from the resolve's operating point, and the compare's rails from it. A board's rails are its held and fed pairs and its `Rail`s; a system's tree has the mates between them. `Built.power` is still empty on this road: the build reports no power notes;
- **the system view and the board view** (`netsmith-workspace/src/reset_system.rs`, tested in `tests/reset_system.rs`), read from the traces of a system's boards, which share its resolve: a system's boards with their ports, the ports a mate carries, each mate's contacts and the grounds the mates join; a board's members and the nets they share. The analysis lists a system by its boards, a panel comes from the physical file, a part is mapped by the package table as `fab` maps it, and the pick lock is the road's.
- **the solved values of a part's card** (`solved::of_reset`, tested in `tests/reset_solved.rs` and the `part-card-reset` recipe), read from the resolve's settled range of each value member's slot: a value no `&=` of its class states, as the old road's `narrowed_at` is empty. The row's catalog is the family of the order the resolve picked a row of.
- **the swap to a nearby row and `board swap`** (`swap_reset.rs`, tested in `tests/reset_swap.rs` and the `bom-swap-reset` recipe). For any part the resolve picked a row of, `netsmith_resolve::nearby` lists the three rows nearest the pick that the order's filters also leave, and `judge_nearby` resolves the board again with each in its place, every other choice locked. Use this writes the part's entry of the lock beside the source, held (`held = "chosen with the swap"`), and leaves the source alone. The BOM offers Swap on the parts of `Bom.swaps`.

What is left is an issue each: the recipes' fixtures (#1865). The pin file is B2's, and the keepouts and requirements C1's.

**E-web. The highlighter and completion know the old words** (S). Done in PR 1, since it changes what is shown.
- `web/src/nsm.ts:62` `KEYWORDS` lists `panel`, `enclosure`, `catalog`, `bridge`, `required` and `optional`. Lines 35 to 40 list `peripheral`, `shared` and `lines`.
- `web/src/source/symbols.ts:11` has `DEFINITION_KINDS`, and `web/src/source/complete.ts` completes from `KEYWORDS`.
- They take the new parser's words: the top-level ones are `part`, `interface`, `generic`, `module`, `board`, `system`, `enum`, `fn` and `import` (`netsmith-syntax/src/parse/mod.rs:126`). The statement words are `check`, `accept`, `if`, `match`, `for`, `case`, `unused`, `pins`, `order`, `offer`, `dc` and `support` (`parse/stmt.rs:29`).
- They keep the physical file's words for `.physical.nsm`.

**E-recipes. The browser recipes** (L in all, spread over many pull requests).
- **What they read.** There are 121 recipes in `scripts/editor-verify-js/recipes`. Each picks a project from the table in `cli.mjs:33-110`, which has 35 entries. Ten of them are old examples. The rest are the 35 `.nsm` fixtures and 9 `.physical.nsm` fixtures in `fixtures/`, plus 4 generators that write old source inline (`fixtures/big.mjs`, `gitrepo.mjs`, `refresh.mjs`, `tree.mjs`).
- **How they move.** Before PR 1, each fixture is rewritten in the new language, and its entry in `cli.mjs` starts the editor with `NETSMITH_RESET=1` (one new field in the table). PR 1 then drops the field.
- **Waiting recipes.** The recipes of a view that waits for a port (`pin-map`, `pin-lock`, `pin-budget`) move with that view's port. `bom-swap` stays on the old road with its fixture, whose swap writes a value no row has into the source; the reset road's swap is `bom-swap-reset`, on the `led` port (#1864). `power-tree` and `power-issues` moved with the power tree (#1861), and `system`, `system-view` and `system-mates` with the system view (#1862).
- **Physical recipes.** The `pcb-3d-case*`, `pcb-keepout*`, `pcb-constraints`, `pcb-height`, `pcb-polygon`, `pcb-windows` and `panel` recipes move after C1.

### 2.7 Track G: the catalog tools (M to L)

- **What changes.** `std-next/catalogs/` (26 files, page 08's format) replaces `data/jlcpcb/catalog/` (25 files) at PR 1, as `std-next/README.md` says. The new rows carry the LCSC code and class inline. They drop `name`, `label`, `price`, `stock`, `date`, `checked` and `notes`. `height` stays, as the part fact of P3 3.1.
- **What must move.** The tools that write catalogs move to the new format before PR 1:
  - `netsmith-catalog/src/refresh/` (`targets.rs:7` `STD_DIR = "data/jlcpcb/catalog"`);
  - `netsmith-fabricate/src/{refresh.rs, search.rs, package_check.rs}`;
  - `commands/{catalog.rs (654), catalog_search.rs (243), catalog_check.rs (122)}`, where `catalog_check` reads `netsmith_solve::built_in_files()`;
  - `scripts/release-catalog-rows`.
- **What happens to the data.** Price and stock leave the row. A refresh writes them to the project's cache, or nowhere. `data/offers/lcsc.csv` (400 lines) and `data/jlcpcb/considered.csv` (44) are folded into the rows or kept as evidence. `data/jlcpcb/README.md` stays the index of sources: AGENTS.md's rule that a part number needs a recorded source holds, through each row's `source` column.
- **The split** (with PR 2 in mind). The supply code (`netsmith-catalog`'s refresh, search, supply and stock modules, and `netsmith_solve::Channel` and `Library`) is cut loose from `netsmith-check`, `netsmith-design`, `netsmith-lang` and `netsmith-solve`. PR 2 can then delete those four.
- **Heights.** Done (P3 3.1; items 59 to 64). Every part has `.height`, `.standoff` and `.pin_protrusion`, built in. The 13 catalogs whose rows had a height carry it as a `height` column, word for word with today's cell, and each row's `source` already held its evidence. The ports' own parts carry their examples' heights in their order rows. `netsmith-realize` writes them into the design's `heights`, `standoffs` and `protrusions`. The reset road names a row's height as the row's (`Built::catalog_heights`), so the 3D view, the height limits, the case check and `fab-notes.txt` read what they read on the old road. The parity test's `heights` exception is gone.

### 2.8 Track H: the tests' sources (XL in all, spread over many pull requests)

About 90,000 lines of tests outside the old crates feed old source, inline or from `examples/`:

| Crate | Size | Notes |
|---|---|---|
| `netsmith-cli/tests` | about 31,800 lines | almost every file. Those that read `examples/` follow the examples at PR 1. Those with inline source (`layout.rs` 854, `import_footprint.rs` 1,005, `constraints.rs` 778, and more) need it rewritten |
| `netsmith-fabricate/tests` | about 22,500 lines | 64 of 80 files |
| `netsmith-tools/tests` | about 13,500 lines | 13 of 21 files, the guide's runner among them |
| `netsmith-workspace/tests` | about 7,600 lines | 13 of 41 files. 40 files feed old source, mostly `led` (28 times), `outline_and_pours` (18) and `two_boards` (8) |
| `netsmith-lint/tests` | | 2 of 3 files |

**The tactic.** Each test file is its own small pull request before PR 1:
- **Inline source.** Rewrite it in the new language.
- **The road.** Take the reset road for that file only: `.env("NETSMITH_RESET", "1")` on the `netsmith` it starts, or A2's road for a library call.
- **Old-language behaviour.** A test of that behaviour through the binary is not ported. It is marked for deletion in PR 1. Examples are a checker message through `board check`, `defaults {}` or `migrate-offers`.
- **What it buys.** PR 1 then drops the environment variables (one `sed`), and its diff stays reviewable.

**Files that read `examples/`.** These follow the examples only at PR 1. Their expected values (designators, net names, counts) are held to the ports beforehand by pointing them at `tests/fixtures/ports` under the reset road. This covers the placer's (`netsmith-placer/tests/common/mod.rs:14-19`), the router's and `netsmith-core/tests/design_file.rs`, which read `examples/*.design.json`.

**The checklist** (2026-12-25) of the files of `netsmith-cli/tests` and `netsmith-fabricate/tests` that feed old source, with each file's size in lines and what stands in its way. Take an item, move it, and tick it in the same pull request. A moved file takes the reset road for its own runs only: `--reset` on `board build` and `board fab` (which also carries `--locked` to the road), `.env("NETSMITH_RESET", "1")` on any other command, and `Language::Reset` given to `outcome_in` for a library call. A file whose test is of something the new language dropped is deleted, and its row says why. Not listed: the files that feed no source (the catalog, refresh and search tests, and the router's tests of `led.board.json`), and `reset_road.rs` and `catalog_reset.rs`, which are on the reset road already. The blockers named most often:

- **B, merged in #1859.** The commands that place the board (`layout`, `routes`, `board rules`, `board drc`, `view`) and `project lock` read the new lock on the reset road since #1859, so the rows that name it are free to move, with `NETSMITH_RESET=1`.
- **C1.** The reset road reads no physical file.
- **A part of the project.** The reset road maps a part to a footprint by its package (`netsmith_kicad::package_row`) or the project's `kicad.toml`, so an invented part states its package in its order table, and its pads must be the footprint's.

**`crates/netsmith-cli/tests`**: 98 files; 60 left, 20,931 lines.

- [ ] `orbit_parity.rs` (37): reads `examples/`; a parity gate on the example's reference, so it follows the example at PR 1.
- [ ] `easyduino_parity.rs` (38): reads `examples/`; a parity gate on the example's reference, so it follows the example at PR 1.
- [ ] `power_manifold_parity.rs` (41): reads `examples/`; a parity gate on the example's reference, so it follows the example at PR 1.
- [ ] `rp2350_parity.rs` (46): reads `examples/`; a parity gate on the example's reference, so it follows the example at PR 1.
- [x] `layout_parts_pads.rs` (48): moved, to the `led` port and its lock.
- [x] `pins.rs` (53): moved. The pin file is the lock's `[Board.pins]` on the reset road (page 13), so the test builds once and then shows `--locked` refusing a pin the lock holds.
- [x] `emit_design.rs` (65): moved, to the `two_boards` port.
- [ ] `case_model_files.rs` (76): inline source, reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`; `board check` of a case model.
- [x] `stock_note.rs` (81): deleted. A catalog row has no `stock` on the reset road (2.7, section 6 item 28), so no file states a stock for the build to note.
- [x] `routing_weights.rs` (83): moved, to the `led` port.
- [ ] `catalog_check.rs` (87): inline source; catalog rows, to rewrite in page 08's format.
- [ ] `port_skeleton.rs` (91): inline source; some tests already on the reset road.
- [x] `routes_fanout.rs` (97): moved, to the `led` port and its lock. The vias land where they did.
- [x] `routing_objective.rs` (97): moved, to the `linear_regulator` port and its lock.
- [x] `resistance.rs` (104): moved, to the `led` port and its lock.
- [ ] `timings.rs` (104): reads `examples/`; the reset road prints no `timing:` line for check, solve, design, power or export.
- [ ] `dependency_lock.rs` (118): inline source, reads `examples/`; `project lock` (B).
- [ ] `panel.rs` (118): reads `examples/`; a physical file (C1); catalog rows, to rewrite in page 08's format; `project order` (B).
- [x] `board_rules.rs` (121): moved, to the `led` port and its lock.
- [ ] `own_lands.rs` (121): inline source, an old fixture or the guide; catalog rows, to rewrite in page 08's format.
- [ ] `hold_up.rs` (126): inline source, an old fixture or the guide; quotes the guide, so it moves with the guide at PR 1; catalog rows, to rewrite in page 08's format; `std::checks::HoldUp` has no std-next successor yet.
- [x] `case_import.rs` (127): moved. The physical file it writes is in the old form the bridge reads (C1).
- [ ] `part_from_symbol.rs` (128): inline source, reads `examples/`; some tests already on the reset road.
- [x] `view_pcb.rs` (136): moved, to the `led` port and its lock.
- [x] `strapped_levels.rs` (139): moved. A plain pin has no levels in the new language, so the mode pins are `Logic` lines.
- [ ] `scenario.rs` (142): inline source; `scenario` becomes `case` (page 14), but a board's own rail has no `.on` to turn off, and the note of what the cell powers has no successor.
- [ ] `charge_time.rs` (143): inline source, an old fixture or the guide; catalog rows, to rewrite in page 08's format.
- [x] `dxf.rs` (143): moved. The physical file it writes is in the old form the bridge reads (C1).
- [ ] `burst_load.rs` (145): inline source, an old fixture or the guide.
- [ ] `fab_pair_skew.rs` (146): inline source; a physical file (C1); a command that places the board (B).
- [x] `layout_capture.rs` (147): moved, to the `linear_regulator` port, in the project's `src/` (13 4.1.1).
- [x] `divider_levels.rs` (148): moved. std's `Logic` check words the errors.
- [ ] `portable.rs` (153): reads `examples/`; a physical file (C1); `project order` (B).
- [ ] `swap.rs` (164): reads `examples/`; catalog rows, to rewrite in page 08's format.
- [ ] `lint.rs` (166): inline source, an old fixture or the guide; some tests already on the reset road.
- [ ] `power_issues.rs` (166): inline source; the old power model's findings (E).
- [x] `copper.rs` (170): moved, to the `outline_and_pours` and `led` ports and their locks, with the example's physical and layout files, which the bridge reads in their old form (C1).
- [x] `lock_footprints.rs` (171): moved, to the `led` port. The reset road's lock writes a member's key bare, puts the footprints before the picks, and words `lock --check` as `build` does and names each footprint to record, so those expected texts change.
- [x] `project_show.rs` (175): moved, to the `led`, `two_boards` and `led_panel` ports, with the panel's physical file; the editor's server takes the reset road (#1862).
- [ ] `guidelines.rs` (178): inline source, an old fixture or the guide.
- [x] `layout_fit_progress.rs` (178): moved, with the source in the project's `src/` (13 4.1.1).
- [x] `gerber_against_pcb.rs` (187): moved, to the `led` and `outline_and_pours` ports and their locks, with the example's physical and layout files beside them.
- [x] `statement_order.rs` (187): moved, to the `status_indicator` port and its lock. Page 05 4.5.4 now names an unnamed net after its part pin whose path sorts first (#1869), so the reversed port names its nets as the port does; a note's file is compared by its name, as the reset road writes it with each run's folder.
- [ ] `load_switch.rs` (189): inline source.
- [ ] `fmt.rs` (195): inline source; some tests already on the reset road; a physical file (C1).
- [x] `pour_replaced.rs` (200): moved, to the `outline_and_pours` port and its lock, with the example's physical and layout files (C1).
- [ ] `module_underside.rs` (208): inline source; a physical file (C1); a command that places the board (B). Not moved: also waits for the part heights (#1880) and an underside keepout of a part: std-next has no `std::pcb`, and a use cannot add `.underside_keepout`.
- [x] `check_footprint.rs` (209): moved, to the `led` port and its lock.
- [ ] `compare.rs` (214): inline source.
- [ ] `model_artwork.rs` (217): reads `examples/`; a physical file (C1).
- [x] `layout_kicad.rs` (219): moved, to the `linear_regulator` port, in the project's `src/` (13 4.1.1).
- [ ] `compare_ref.rs` (220): inline source, reads `examples/`.
- [ ] `migrate_offers.rs` (221): reads `examples/`; catalog rows, to rewrite in page 08's format; tests `catalog migrate-offers`, which goes in PR 1 (section 6 item 2): delete it then.
- [ ] `emit_solved.rs` (227): inline source.
- [x] `routes_route.rs` (229): moved, to the `led` and `four_layer` ports and their locks. The inner layer is made a signal layer by taking out its `Plane` (P9 4.8), where the example set `.inner2.use`.
- [x] `system_layout.rs` (236): moved, its inline boards in the new language, each in a file of its own (not the `two_boards` port); the regulator is std's `LinearRegulator`, whose IC is `regulator.ic`. Two faults it found are fixed: a member reads the layout file beside its own file (`netsmith_fabricate::layout::defined_in`), and a board whose rail states `.current &= 0mA..50mA` builds in its system, where the sum of two ranges that cancel had stopped the search and the export had said there is no KiCad symbol for a `CatalogLdo` (`checker-open-questions.md`, 2026-12-25).
- [ ] `own_part.rs` (239): inline source, an old fixture or the guide; a library call: give `outcome_in` `Language::Reset`.
- [x] `release.rs` (245): moved, to the `led` port.
- [ ] `layout_heights.rs` (255): inline source; a physical file (C1); a command that places the board (B).
- [x] `view_gerber.rs` (257): moved, to the `led` port and its lock.
- [ ] `track_drop.rs` (263): inline source, an old fixture or the guide; a physical file (C1); a command that places the board (B). Not moved: `board nets` on the reset road lists no track drop for a rail whose current is what a header's pins carry (the second `Rail` of the old source draws nothing, 12 4.2).
- [x] `check_placement.rs` (265): moved, with the source in the project's `src/` (13 4.1.1); the invented module has an order table with its package, `kicad.toml`'s `mod`.
- [x] `layout_regenerate.rs` (266): moved, to the `linear_regulator` port, in the project's `src/` (13 4.1.1); the three-module board is rewritten in the new language.
- [ ] `order.rs` (270): reads `examples/`; catalog rows, to rewrite in page 08's format; `project order` (B).
- [ ] `lock_designators.rs` (277): inline source, reads `examples/`; a physical file (C1); `project lock` (B). Not moved: the reset road's `project lock --update` numbers every part by path again, where the old road kept the recorded designators and only `--renumber` renumbered.
- [ ] `order_lock.rs` (289): reads `examples/`; catalog rows, to rewrite in page 08's format; `project order` (B).
- [ ] `nets.rs` (291): inline source, reads `examples/`; a command that places the board (B). Not moved: std-next has no `DiffPair` or `LengthGroup`: the track and pair interfaces wait for the layout spec (`std-next/GAPS.md`).
- [ ] `step_model.rs` (294): reads `examples/`; a physical file (C1); a command that places the board (B). Not moved: the bridge refuses a part's `.model` (`.power_in.model.file`) in the physical file.
- [ ] `explain.rs` (295): inline source.
- [ ] `system_areas.rs` (307): inline source; a physical file (C1); a command that places the board (B).
- [x] `board_views.rs` (315): moved, to the `led`, `two_boards` and `led_panel` ports; the editor's server takes the reset road (#1862). The board with a rail nothing supplies is a module's rail that a connector's contact draws from.
- [ ] `pin_export.rs` (318): inline source; catalog rows, to rewrite in page 08's format.
- [ ] `route.rs` (321): reads `examples/`.
- [x] `layout_move.rs` (331): moved, with the source in the project's `src/` (13 4.1.1).
- [ ] `hand_picks.rs` (355): inline source, reads `examples/`; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`; `project lock` (B).
- [ ] `board_pins.rs` (360): inline source; a command that places the board (B).
- [ ] `net_currents.rs` (383): inline source; a command that places the board (B); catalog rows, to rewrite in page 08's format.
- [ ] `schematic_export.rs` (385): inline source, reads `examples/`; a command that places the board (B); catalog rows, to rewrite in page 08's format; `project order` (B).
- [ ] `pin_swaps.rs` (394): inline source; a physical file (C1).
- [ ] `pick_lock.rs` (402): reads `examples/`; `project lock` (B). Not moved: tests the old lock's catalog rows (`row =`, `sku =`, `version = 2`) and their refusals; the reset road's lock (page 13) records a part's manufacturer and part number, so the file is rewritten to it, not moved.
- [x] `view.rs` (413): moved, to the `led` port.
- [x] `layout_placement.rs` (457): moved, with the source in the project's `src/` (13 4.1.1); the invented module has an order table with its package, `kicad.toml`'s `mod`.
- [x] `fill.rs` (464): moved, to the `outline_and_pours` port and its lock, with the example's physical and layout files (C1). The pour's clearance is a member of the port's `Pour`, and a board with no top pour drops the `Pour` and its join (P9 4.8).
- [x] `drc.rs` (465): moved, to the `led` port and its lock. The reset road times its stages as the old one does (`timing: check`, `solve`, `design` and `export`), so its test still shows from them that `board drc` routes nothing.
- [ ] `output.rs` (466): inline source, reads `examples/`, an old fixture or the guide; a physical file (C1); `project lock` (B).
- [ ] `schematic.rs` (479): inline source; some tests already on the reset road.
- [ ] `for_review.rs` (494): inline source; a physical file (C1); a command that places the board (B); catalog rows, to rewrite in page 08's format; `project order` (B).
- [ ] `project.rs` (627): inline source, reads `examples/`; some tests already on the reset road; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `case_fit.rs` (680): inline source, reads `examples/`; a physical file (C1); a command that places the board (B).
- [ ] `constraints.rs` (778): inline source; a physical file (C1); a command that places the board (B); catalog rows, to rewrite in page 08's format; `project order` (B).
- [ ] `reproduce.rs` (783): reads `examples/`; a command that places the board (B); follows the KiCad ports (2.1).
- [x] `mcp.rs` (819): moved, to the `led` port.
- [x] `layout.rs` (854): moved, with the source in the project's `src/` (13 4.1.1).
- [ ] `frame.rs` (967): inline source, reads `examples/`; a physical file (C1); a command that places the board (B). Not moved: the bridge reads no polygon outline (`polygon_outline.physical.nsm`).
- [ ] `import_footprint.rs` (1005): inline source, an old fixture or the guide; catalog rows, to rewrite in page 08's format.
- [ ] `lock_refresh.rs` (1112): inline source, reads `examples/`; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`; `project lock` (B).
- [ ] `routes.rs` (1290): reads `examples/`; a command that places the board (B). Not moved: `heavy_rail` puts 1.1 to 1.2 A on VCC with a second `Rail`, which draws nothing on the reset road (12 4.2). A header that draws it adds a part, and the vias the tests place then land on its pads.
- [ ] `board3d.rs` (2091): inline source, reads `examples/`; a physical file (C1); a command that places the board (B); `project order` (B).

**`crates/netsmith-fabricate/tests`**: 63 files; 62 left, 21,563 lines.

- [ ] `module_physical.rs` (83): inline source; a physical file (C1).
- [ ] `hdi.rs` (94): an old fixture or the guide; a library call: give `outcome_in` `Language::Reset`.
- [x] `root_spelling.rs` (94): moved, with `outcome_in` and `Language::Reset`.
- [ ] `via_group.rs` (101): an old fixture or the guide; a library call: give `outcome_in` `Language::Reset`.
- [ ] `impedance_reference.rs` (105): reads `examples/`; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `case_model_files.rs` (108): inline source, reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`; `board check` of a case model.
- [ ] `curve_files.rs` (113): inline source; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `fab_environment.rs` (114): inline source; catalog rows, to rewrite in page 08's format.
- [ ] `track_drop.rs` (131): inline source, an old fixture or the guide; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `enclosure_sensor.rs` (134): reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `routing_margin.rs` (140): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `two_buck.rs` (140): reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `step_model.rs` (141): inline source, reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `alternates.rs` (145): inline source; a physical file (C1); `panel`, of the old language only; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `impedance_target.rs` (149): inline source, reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `hole_diameter.rs` (152): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `row.rs` (155): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `providers_fab.rs` (179): inline source; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `marks.rs` (188): inline source; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `part_layout.rs` (195): inline source, an old fixture or the guide; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `route_length.rs` (195): inline source, an old fixture or the guide; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `channel_outputs.rs` (198): inline source; catalog rows, to rewrite in page 08's format.
- [ ] `no_room.rs` (198): inline source, an old fixture or the guide; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `fab_no_part_number.rs` (218): inline source; catalog rows, to rewrite in page 08's format.
- [ ] `pins.rs` (224): inline source, an old fixture or the guide; a library call: give `outcome_in` `Language::Reset`.
- [ ] `route_region.rs` (230): reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `kicad_load.rs` (233): reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `height_growth.rs` (234): inline source; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `part_channels.rs` (250): inline source; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `pin_export.rs` (252): inline source, an old fixture or the guide; a library call: give `outcome_in` `Language::Reset`.
- [ ] `can_bus.rs` (262): inline source; a library call: give `outcome_in` `Language::Reset`.
- [ ] `consigned.rs` (264): inline source, an old fixture or the guide; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `soft_margin.rs` (267): inline source, an old fixture or the guide; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `logo.rs` (269): inline source, reads `examples/`; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `order.rs` (279): reads `examples/`; catalog rows, to rewrite in page 08's format.
- [ ] `order_reuse.rs` (282): inline source, reads `examples/`; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `protrusion.rs` (283): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `placed_cache.rs` (287): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `dependencies.rs` (293): inline source; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `model_table.rs` (299): reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `git_dependencies.rs` (325): inline source; a library call: give `outcome_in` `Language::Reset`.
- [ ] `screw_head.rs` (332): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `poured_kicad_board.rs` (335): reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `keep_apart.rs` (346): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `underside_keepout.rs` (346): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `panel.rs` (354): inline source, reads `examples/`; a physical file (C1); `panel`, of the old language only; catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `charger_models.rs` (370): inline source, reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `catalog_height.rs` (382): inline source; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `own_part.rs` (385): inline source, an old fixture or the guide; catalog rows, to rewrite in page 08's format.
- [ ] `relations.rs` (397): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `constraints.rs` (411): inline source, an old fixture or the guide; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `height_unknown.rs` (426): inline source; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `precheck.rs` (561): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `route_net.rs` (576): reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `height.rs` (630): inline source; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.
- [ ] `overhang.rs` (737): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `pcb_picture.rs` (758): inline source; a library call: give `outcome_in` `Language::Reset`.
- [ ] `power_manifold_parts.rs` (775): inline source, reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `pin_swaps.rs` (790): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `power_manifold_ics.rs` (927): inline source, reads `examples/`; a library call: give `outcome_in` `Language::Reset`.
- [ ] `conflicts.rs` (958): inline source; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `kicad_drc.rs` (1391): inline source, reads `examples/`; a physical file (C1); a library call: give `outcome_in` `Language::Reset`.
- [ ] `fab.rs` (1467): inline source, reads `examples/`; a physical file (C1); catalog rows, to rewrite in page 08's format; a library call: give `outcome_in` `Language::Reset`.

**H-proc. The test helpers that make a process** (S to M, needed before PR 2).
- **Where.** `crates/netsmith-placer/src/testlib.rs:69`, `crates/netsmith-placer/tests/common/mod.rs:90` (9 files use it), `crates/netsmith-router/src/testlib.rs`, `crates/netsmith-router/tests/designators.rs:53` and `crates/netsmith-pcb/src/rules.rs:~703` (`#[cfg(test)]`).
- **What they do.** They make a process by checking inline old source that imports `std::mfg::jlcpcb::TwoLayer`/`FourLayer`.
- **The change.** Take it from the new std through `reset::process::process_of`, or from committed JSON such as `reset/two_layer.json`.
- **A cleanup with it.** `netsmith-3d/Cargo.toml`'s unused dev-dependencies on `netsmith-check`, `netsmith-design` and `netsmith-solve` go.

### 2.9 Track J: what writes source (`netsmith-tools`)

- **J1** (S). `project init` (`crates/netsmith-tools/src/init.rs`, 504 lines) writes `include_str!("../../../examples/led.nsm")` as `src/main.nsm`. At PR 1 that file is the port, with `.process: TwoLayer` (A4). `crates/netsmith-tools/build.rs` copies the guide's chapters and 13 skills into a new project. `crates/netsmith-tools/tests/project.rs:62-100` lists them and follows the guide's new chapters (section 5).
- **J2** (M). `import port skeleton` (`port_skeleton.rs`, 909 lines) and `import part from-symbol` (`part_draft.rs`, 306) write old-language `part` blocks and read pin tables with `netsmith_lang::parse`. They write page 07's pin tables. They can be written before PR 1 and tested by checking their output with `netsmith_semantics`.
- **J3** (none). `import dxf`, `import case model` and `import case place` write the physical file, which keeps its old form.

---

## 3. PR 1: the switch

PR 1 assumes that sections 2.1 to 2.9 have landed, apart from what each section marks for PR 1. It is a `feat!:` pull request.

### 3.1 The command line

| What | Where | Change | Size |
|---|---|---|---|
| `--reset` on `board build` | `crates/netsmith-cli/src/commands/build.rs:87` (declared), `:94` (`choose`), `:283` (`chosen()`), `:724` (test literal) | delete the flag. The reset branch becomes the only branch | S |
| `--reset` on `board fab` | `commands/fab.rs:176`, `:202`, `:489` (skips the old lock, `add_packages`), `:1164` | same | S |
| `NETSMITH_RESET` | read only at `crates/netsmith-pipeline/src/reset.rs:81` | gone. `chosen()` and `choose()` are deleted. `outcome_observed` (`lib.rs:505`) always takes the reset road, and the old body moves to `legacy::outcome_observed`, which only the old road's own tests call (PR 2 deletes the module) | S |
| `NETSMITH_RESET_STD` | `reset.rs:99` | kept, for the tests (A1) | none |
| `schematic arrange --reset` | `commands/schematic_layout.rs:115`, `crates/netsmith-workspace/src/schematic_file.rs:1000/1026/1106` | **unrelated** ("drop the `at` entries"). It stays | none |
| `project migrate-offers` | `commands/migrate_offers.rs` (94), `netsmith-fabricate/src/migrate_offers.rs` (390) | the command goes in PR 1, so PR 2 changes no behaviour. Its spelling joins `commands/moved.rs` as a retired command naming MIGRATING. The MIGRATING entry says old offers files are folded into the catalog rows | S |
| `project fmt`, `project lint` | `commands/fmt.rs`, `commands/lint.rs` | switch to D1 and D2 | S |
| `board pins` | `commands/pins.rs` (555, `netsmith_check::PinFile`) | reads the lock's pins (B2) | S |
| the table of commands | `docs/language/27-commands.md`, `crates/netsmith-cli/tests/cli_table.rs` | rows for the commands that went | S |

- **Only these two flags.** Only `build` and `fab` read `--reset`. `board check` and `board explain` (through `run_build`), `project order`, `view schematic`, every command through `with_placed_board`, the editor's commands and the MCP server (`commands/mcp.rs`, `crates/netsmith-cli/src/mcp/`, 1,979 lines) build through `outcome_with`, `outcome_observed` or `build_with`, so they follow the default with no change. The MCP server starts the binary as a child (`mcp/run.rs:72`) and drops hidden flags (`tools.rs:189`).
- **Untouched commands.** `dev route`, `dev parity`, `view gerber`, `import footprint` and `import kicad-libs` touch neither road. `dev board3d` follows the fix in `with_placed_board` (B).
- **No moved.rs entry for `--reset` (settled).** It was hidden and never documented outside `docs/research`, so it gets no entry. It was not moved or renamed, only removed. An entry is risky as well: `RETIRED` matches the flag on any command and would catch `schematic arrange --reset`, and it takes the next argument as the flag's value.

### 3.2 The pipeline

- **The flip.** `reset.rs`'s module comment, `STD_DIR = "std"` and `std_set` read the embedded std (A1).
- **The ports' test paths.** The pipeline's `reset::` tests (`tests/reset.rs` 898 lines, `tests/reset_mfg.rs` 313) take their ports from `examples/`, not `crates/netsmith-realize/tests/fixtures/ports`.
- **The old road's tests** (27 files, about 9,900 lines: `alternates`, `build`, `crystal_3225`, `defaults`, `erc`, `ic_symbols`, `kicad_rows`, `layouts_file`, `load_switch`, `lt8641`, `mosfet_drive`, `open_circle`, `part_layout`, `pinout`, `portable`, `power_references`, `providers`, `search_budget`, `series_rails`, `std_additions`, `std_generics`, `stock_note`, `supply_levels`, `system_process`, `unknown_currents`, `usb_c_sink`, `values`) keep running in PR 1 against `std-old/` through `legacy::`. PR 2 deletes them.
- **`kicad_rows`** checks every std part against `std/kicad.toml`. It is ported to the new std in PR 1 (S): all 45 kinds of `std/kicad.toml` have a definition in `std-next/`.

### 3.3 std, its KiCad mapping and the catalogs

This is the first step of PR 1, and it is serial.

1. **The moves.**
   - `git mv std std-old`, then repoint the old road's readers:
     - `crates/netsmith-check/build.rs:10` (`../../std`);
     - `crates/netsmith-check/src/checker.rs:267` (`std/prelude.nsm`);
     - the module load of `std::mfg::stackup` (`checker.rs:1195`);
     - `crates/netsmith-fabricate/src/fab.rs:5018-5020` (`include_str!` of `std/mfg/{acme,jlcpcb}.nsm`, in its tests).
   - `git mv std-old/kicad.toml std-old/libs std-next/`. The mapping and netsmith's own library are shared by both roads, and `crates/netsmith-kicad/src/mapping.rs:64` includes `../../../std/kicad.toml`, so after the next step it reads the same path.
   - `git mv std-next std`.
   - `std-next/README.md` and `GAPS.md` move with it. The README's "At the switch" paragraph is rewritten.
2. **Settled: `std/kicad.toml` stays at the switch.** Page 13 cuts `kicad.toml` (rule 6: the symbol from `.kind` and the pin table, the footprint from `.package`), but `physical-model-audit.md` section 5 orders that cut after the physical file's new grammar. The reset road maps by `reset::add_packages` over the same `Mapping` today. Rows for kinds the new std no longer has are pruned in PR 2 (none are missing today).
3. **The catalogs.** `std/catalogs/` (the old `std-next/catalogs/`) is std's catalogs. `data/jlcpcb/catalog/` stays until PR 2 only because `netsmith-solve/build.rs` embeds it for the old road's tests. Every tool that writes catalogs points at `std/catalogs/` (G).
4. **The tests named after std-next.** `crates/netsmith-realize/tests/std_next*.rs` (8 files) become `std_*.rs`. The `std-next` path inside them, and inside `crates/netsmith-resolve/tests/d07_point.rs` and `crates/netsmith-semantics/tests/p12_process.rs`, becomes `std`.

### 3.4 The examples

This is serial, and right after 3.3.

**The moves.**
- **A single-file port.** `ports/<stem>.nsm`, `.lock.toml` and `.design.json` replace `examples/<stem>.{nsm,lock.toml,design.json}` with `git mv` over the old files, so each file's history is the port's.
- **A project port.** `projects/<name>/src/*` and `projects/<name>/catalogs/*` replace `examples/<name>/src/*.nsm`, the lock and design file beside each `top_level` source, and `examples/<name>/catalogs/*`. The port's `netsmith.toml` workaround (`catalog_dirs = []`, the comment about `--reset`) is dropped, and the example's own `netsmith.toml` is kept.
- **Single-file sources in projects.** `enclosure_sensor`'s source is `enclosure_sensor.nsm` at the project's root in the example, but `src/enclosure_sensor.nsm` in the port. **Settled:** the example takes the port's layout (`src/`), so the reset road's module root is `src`, as in every other project. Its `top_level`, physical file, `kicad.toml` paths and README move with it.
- **Afterwards.** `crates/netsmith-realize/tests/fixtures/{ports,projects}/` are then empty and deleted.

**What stays as it is.** `*.physical.nsm`, `*.pcb.toml`, the routes files, `kicad.toml`, `libs/`, `reference/` (the KiCad originals, `must_match.toml`, `parts.toml`, `placements.toml`, `reference/agent/*`), `case/`, LICENSE files and READMEs. READMEs have their source excerpts rewritten.

**What goes.** `examples/*/offers/` is folded into the rows (G).

**The committed files that change, and who reviews what.**

| Files | Change | Review |
|---|---|---|
| every `examples/**/<stem>.lock.toml` (18 locks) | old format (`version = 2`, `[B.parts]`, `[B.footprints]`, `[B.providers]`) to the new one (`[B.designators]`, `[B.picks]`, A5's footprints) | the designators and part numbers are unchanged: `parity::the_designators_are_the_old_locks` and the ports' locks held them before PR 1 |
| every `examples/**/<stem>.design.json` (17 files) | the ports' design files | each difference is an exception of the parity test, logged in `checker-open-questions.md` (batches 2 to 5): currents and least widths, the lists of interfaces and modules, `provides` lists, derived net names, `declared_kind` |
| `examples/**/*.nsm` | the ports' sources | as reviewed in their pull requests |
| `reference/agent/*.routes.toml`, `*.pcb.toml` | **none** | `reproduce.rs` must pass unchanged. A failure is a port fault, not a file to bless |

**What leaves with the old road.** The realize tests that compare against it are deleted in PR 1:
- `crates/netsmith-realize/tests/parity.rs`, since after the move it compares the new road's design files with themselves;
- `parity::the_designators_are_the_old_locks`, since the old locks are gone;
- `ports::every_port_can_pick_what_its_example_locks`.

`ports.rs` keeps only `every_port_resolves_with_no_error`, over `examples/`.

**`scripts/fab-witness`.** PR 1 is not a refactor, so `fab-witness` is not a pass/fail gate for it. It is the review artifact: `scripts/fab-witness <main before PR 1> <PR 1>` is run by hand, and its list of changed files is pasted into PR 1's description, so a person reviews every fab output that moved. After PR 1 it is a gate again: `fab-witness <PR 1> <PR 2>` must say `same` for PR 2 (section 1).

### 3.5 The scripts and CI

| File | Lines | Change |
|---|---|---|
| `scripts/check-example-designs.sh` | 230 | drop the reset half: lines 24-33, the `NETSMITH_RESET_PORTS_DIR` and `NETSMITH_RESET_PROJECTS_DIR` loop near 161-186, and the `--reset` flag. Every example builds on the one road. `no_design` keeps `carrier_and_cards.nsm` |
| `scripts/check-example-designs-test` | | drop its cases for the port folders |
| `scripts/check-example-locks.sh` (108), `-test` | | unchanged in form. `project lock --check` reads the new lock (B) |
| `scripts/check-example-lint.sh` (91), `-test` | | unchanged in form. The linter is D2's |
| `scripts/check-example-fmt.sh` (98), `-test` | | `project fmt --check` over the examples, the new `std/` and the physical files (`netsmith_lang::format` for those) |
| `scripts/check-no-kicad.sh` (231) | | its `skipped` list, if a port cannot fab yet (it should be empty: the gate) |
| `scripts/fab-witness` (317), `-test` | | reads `check-no-kicad.sh`'s lists. No change |
| `scripts/reproductions` | | no change. Its output must not change |
| `scripts/ci-changes` (360) | | `example_readers` (lines 199-232) drops `netsmith-lang`, `netsmith-check`, `netsmith-solve` and `netsmith-design` from the `led`, `status_indicator`, `linear_regulator`, `two_boards`, `carrier_and_cards` and the `*_layer` rows, and adds `netsmith-realize` and `netsmith-pipeline` where the ports' tests now read `examples/`. The `crates/netsmith-realize/tests/fixtures/*` and `std-next/*` rules (294-299) go. `std/*` keeps `all`, and its comment says that `locks` and `designs` read it. Line 57's note on the formatter names `netsmith-syntax` |
| `scripts/ci-changes-test` (585) | | follows `ci-changes` (it pins `std-next` today) |
| `scripts/ci-kicad-tests` (175), `scripts/ci-test-slices` (85), `scripts/ci-recipe-slices` (20) | | the names of the deleted and renamed tests, then a rebalance of the slices |
| `.github/workflows/ci.yml` | 970 | `locks` (555-594) and `designs` (596-620) keep their steps. Their comments name the new linter and formatter. No job is added or removed |

### 3.6 The guide, the spec and the other docs

This track is drafted on its own branch from the start (section 7). Owner question 2 decides its shape. The recommendation: **the language is documented once, in the spec, and the guide keeps only what is not the language.**
- **Why.** The guide has 21,800 lines and 656 runnable blocks. The spec is 2,743 lines, and its 53 blocks are already tested (`crates/netsmith-syntax/tests/spec_examples.rs`, `crates/netsmith-semantics/tests/spec_examples.rs` and `rules_tables.rs`). Two documents of one language would be two places for one fact (ADR 0001).

| Chapter (lines, runnable blocks) | Spec page | Verdict | Size |
|---|---|---|---|
| 01 how to read (11) | | rewritten: the new fence words | S |
| 02 quick start (53, 1) | 06, 13 | rewritten as the tutorial: the LED board end to end, from `project init` to `board fab` | M |
| 03 definitions (171, 5) | 06 | replaced by 06 | |
| 04 members (232, 11) | 02 | replaced by 02 | |
| 05 values (258, 11) | 01 | replaced by 01 (`±` is cut) | |
| 06 enums (104, 5) | 03 | replaced by 03 | |
| 07 narrowing and relations (1,196, 39) | 04, 11 | replaced by 04 and 11. Its `defaults {}` section is cut | |
| 08 connections (471, 14), 09 nets and net names (188, 8) | 05 | replaced by 05 (`?~` is cut) | |
| 10 parts (824, 24) | 06, 07, 12 | replaced | |
| 11 pins, packages and ties (2,177, 78) | 07, 07b, 09, P3 | replaced. `tie` is a `check` (09). `pads` is P3's | |
| 12 catalogs (731, 23) | 08 | replaced. How to add a row goes to the `netsmith-dev-add-part` and `netsmith-pick-parts` skills | |
| 13 interfaces (33), 14 generics and providers (695, 25), 16 modules (201, 7), 17 systems and ports (1,394, 26) | 06, 08, 13, 05 | replaced | |
| 15 attributes (64, 2) | 12: "the language has no attributes" | deleted. MIGRATING lists each attribute's replacement | |
| 18 panels (116, 5) | P2 4.6 (frozen) | owner question 1 | S |
| 19 load current (546, 14), 20 capacitors (204, 8), 21 the process (369, 15), 22 the environment (448, 13) | 10, 12, 14, P9 | **rewritten**, as sections of the standard parts chapter: they show how to use std's `Rail`, `Capacitor`, the processes and `Environment`, not language constructs | L |
| 23 the shape of a board (3,724, 141, 50 of them physical) | P2 to P7 (drafts) | **kept**, since the physical file keeps its old form. The circuit half of each pair of blocks is rewritten in the new language | L |
| 24 imports (96), 25 comments (115) | 13 | replaced by 13 | |
| 26 projects and `netsmith.toml` (457) | 13 | light edit: `catalog_dirs`, no `offers/`, the lock's new tables, no pin file | S |
| 27 commands (473) | | the rows of removed commands. `cli_table.rs` holds it | S |
| 28 standard parts (6,117, 171) | the proof, `std/` | rewritten from the new std, the largest single item. It can be split by std module (passive, regulator, connector, mcu, mfg, and so on) over several agents | XL |
| 29 the standard library (275) | | regenerated from the new std | S |

**Around the chapters:**

- **`docs/LANGUAGE.md`** (the index) lists the spec pages first, then the guide's chapters. The chapters are renumbered. `guide.rs` checks that the index links every chapter in order, and `crates/netsmith-tools/tests/project.rs` follows the new list.
- **`crates/netsmith-tools/tests/guide.rs`** (1,241 lines, M) runs the guide's blocks through the reset road (`reset::outcome`, `std_set`, `sources_of`), formats with D1 and lints with D2.
  - **Its fence words.** It keeps `nsm`, `nsm-physical`, `nsm-fragment`, `csv`, `toml`, `text`, `fails`, `warns`, `notes`, `lints`, `file=`, `catalogs=` and `module=`. The words that name old stages (`solve`, `evaluate`, `report`, `stock`, `picks`, `place`, `refused`, `circular`, `started`, `generics`) are kept only where the new road gives the same output, each re-blessed with `GUIDE_BLESS=1`.
  - **Its other checks.** The test that every `std::a::B` name the guide uses exists reads the new `std/`. The test that the skills are well formed is unchanged.
- **The spec, `docs/spec/`.**
  - `README.md:3` ("Until the rebuild replaces it ... Nothing in this folder is implemented yet") is rewritten.
  - The status column becomes the release that implemented each page.
  - The 20 pages' "Changes from today's language" sections are the raw material of the MIGRATING entry. In PR 1 they move into MIGRATING and leave the pages, since "today" no longer means the old language.
- **`docs/MIGRATING.md`** (M to L). One entry under _Unreleased_, "The language is the spec's (ADR 0156)".
  - **The order of the entry.** It starts with the one-step path:
    1. pin 0.12.0;
    2. rewrite the sources by the spec;
    3. `project lock --update`, which converts the old lock (B2);
    4. review the lock's diff.
  - **The tables.** Then come the old-to-new tables, built from the 20 "Changes from today" sections, in the format of `MIGRATING.md`'s own entries (`- **What changed (ref).**`, a paragraph, then `| Old | New |`).
  - **Changes with no error.** A board with no process has no layout (A4). Picks may move. Net widths follow the DC analysis.
  - **The commands.** `migrate-offers` is gone, and `--reset` is gone too, since the scripts used it.
- **ADRs** (`docs/adr/`, M).
  - **The gap.** `scripts/adr-check` and `docs/adr/README.md` let a superseded ADR name only an ADR (`superseded by ADR-00NN`). The audit's section 4.6 says "each ADR the spec replaces is marked superseded by the spec page", and no ADR names the spec.
  - **Settled.** One new ADR, `0156-the-language-is-the-spec-in-docs-spec-and-the-old-one-is-gone-with-no-legacy-road.md`, records the clean cut (the owner's decision of 2026-12-24 and the audit's question 6). It names the spec pages. Each replaced ADR's status becomes `superseded by ADR-0156`, with its page named in one line under it.
  - **The list** comes from a review of each ADR against its page, one agent, M:
    - **Clearly replaced:** 0123 (bank, now groups), 0125 (attributes), 0128 (board defaults by kind), 0130 (`?~`), 0135 (the physical file's silk defaults), 0054 (enums: variants carry data), 0118 (checked names: enums), and 0024 and 0042 if `#[assembly]` was their form.
    - **To check, each against its page:** 0068, 0148 (04); 0071, 0101, 0129, 0064 (07b); 0124, 0126, 0016 (07); 0078, 0022 (08); 0074 (04 `optional`); 0099 (14); 0098 (11, 12); 0103 (01); 0005, 0010, 0014, 0018, 0086, 0113, 0115, 0116, 0117, 0119, 0120, 0121, 0122, 0127.
    - **Not touched:** the physical ADRs (0029, 0032, 0040, 0045, 0048, 0132) stay until P2 is built, since the physical form does not change.
    - **Already superseded:** 0004, 0052, 0069, 0105.
  - **The review** finds no ADR that the spec reverses without the owner. Every page is accepted, so marking it superseded is bookkeeping, not a decision.
- **`docs/DESIGN-RULES.md`** (39 lines, S). It cites the spec's pages, not ADRs 0004 (superseded by 0116), 0005, 0010, 0040, 0068, 0116 and 0120.
- **The glossary** (`docs/glossary/*.md`, about 1,400 lines, 349 entries, M).
  - **About 20 entries go to _Avoid_** with the word to use: Attribute, Member role, Role, Declared kind, Board default, Default join, Tie, Bridge, Bridge voltage, DC element, Bank, List, Alternate, Variant, Anchor, Direction (of a pin), Synthesized provider. Panel, Enclosure and Enclosure definition stay with the physical file.
  - **About 15 are rewritten:** Default, Generic, Provider, Use of a generic, Catalog, Optional column, Group, Scenario, Sequence, Function, Peripheral, Pick lock, Hand pick, Net, Corner and Named corner.
  - **About 20 new terms come from the spec:** check, severity, question, aggregate, set, built-in member, conditional, function, case, power-up order, order code, order table, DC statement, family, bus end, capability, fragment, proof, held pair and fed rail.
- **`README.md`** (216 lines). Its LED example (lines 25-40) becomes the port's, and its three guide links change (S).
- **`docs/PIPELINE.md`** (183 lines, M). Its stages become `netsmith-syntax`, `-semantics`, `-elaborate`, `-resolve` and `-realize`.
- **Light edits** (S each): `docs/CONCEPTS.md` (58), `docs/PROJECT-LAYOUT.md` (156: the lock, the guide links) and `docs/BOARD3D.md` (881: one link, one construct).
- **`AGENTS.md`** (S).
  - The linter's paragraph names the new tree and the checked program.
  - The guide's paragraph names the spec and the guide.
  - `project lock --update`'s sentence names the new lock.
  - The editor's page rule is unchanged.
- **`crates/netsmith-pipeline/src/reset.rs`'s module comment** ("It goes when the old road goes", "becomes `std/` at the switch") is rewritten.

### 3.7 The skills (`.agents/skills/*/SKILL.md`)

`guide.rs::each_skill_is_a_well_formed_agent_skill` checks only each skill's front matter, so nothing tests a skill's examples. Each edit is read against the spec by a second agent.

| Skill | Lines | Work |
|---|---|---|
| `netsmith-write-nsm` | 96 | **rewritten**. It has `defaults {}`, `pins {`, about 15 old `std::` names (`std::bus::PullUp`, `std::mfg::jlcpcb::*`, `std::mfg::stackup::PadConnection`), `nsm-fragment` and the cheat sheet |
| `netsmith-read-errors` | 123 | **rewritten** against the spec's error tables. It has old messages, `tie`, `std::bus::Sim`, `std::radio::Radio`, `Color::Red` and `panel` |
| `netsmith-dev-extend-language` | 45 | **rewritten**. The stages are syntax, semantics, elaborate, resolve and realize, and the guide is the spec |
| `netsmith-write-a-module` (46), `netsmith-use-constraints` (59), `netsmith-pick-parts` (67), `netsmith-dev-add-part` (76) | | medium: `ties`, old std names, chapter 12's links, the catalog's format (page 08) and the lock's tables |
| `netsmith-design-a-board` (50), `netsmith-use-netsmith` (97), `netsmith-prepare-fab-order` (106), `netsmith-dev-decision` (51), `netsmith-dev-verify` (96), `netsmith-inspect-a-board` (75), `netsmith-port-a-kicad-board` (75), `netsmith-route-a-board` (63), `netsmith-use-layout` (61) | | light: guide links and std names. `use-layout`'s `--reset` is `schematic arrange`'s and stays |
| `netsmith-review-a-board` (62), `netsmith-dev-verify-editor` (54 and `features/*.md`) | | none |

### 3.8 The editor

- `web/src/nsm.ts`, `source/symbols.ts` and `source/complete.ts` take the new words (E-web).
- `cli.mjs` drops its `NETSMITH_RESET` field (E-recipes).
- A recipe still on an old fixture fails the `recipes` job, which is the check that none is left.

### 3.9 Shipped without in 0.13.0

What the new road lacks, whose tests step 3 deleted. Each row names the deleted tests and the issue that brings them back. The old road's own tests stay on `legacy::` (3.2) and are not listed. A browser recipe is named by its file in `scripts/editor-verify-js/recipes`, and a recipe that keeps its other steps lists the steps it lost.

| Feature | Deleted tests | Issue |
|---|---|---|
| A mounting hole's screw head (`.head_diameter`, ADR 0045 C3) | `netsmith-fabricate`: `screw_head.rs` (11); `kicad_drc.rs`: `both_checks_excuse_a_mounting_hole_in_its_own_screw_head_and_flag_another_part` | #1910 |
| A hole's drill as `.diameter`, and `PlatedHole` (#89) | `netsmith-fabricate`: `hole_diameter.rs` (5) | #1910 |
| `soft margin ... round` (#1310) | `netsmith-fabricate`: `soft_margin.rs` (8) | #1910 |
| `keep ... between` (#1277) | `netsmith-fabricate`: `keep_apart.rs` (10) | #1910 |
| A `Logo` drawing (#760) | `netsmith-fabricate`: `logo.rs` (7) | #1910 |
| A part's STEP model in the physical file (`.model.file`, `.model.rz`, ADR 0108) | `netsmith-fabricate`: `step_model.rs` (5); `model_table.rs`: 5 tests | #1910 |
| A part's and a board's routing margin (`.routing_margin`, #1313) | `netsmith-fabricate`: `routing_margin.rs` (4) | #1910 |
| A part's underside keepout (`.underside_keepout`, #1335) | `netsmith-fabricate`: `underside_keepout.rs` (11) | #1906 |
| A part's `layout { }` block (`near ... bridging ... within`, ADR 0030; `route NAME .pin length`, #1194) | `netsmith-fabricate`: `part_layout.rs` (5), `route_length.rs` (2) | #1911 |
| A rail's least track width (`Rail.min_track`) | `netsmith-fabricate`: `kicad_drc.rs`: `a_rail_that_asks_for_a_wide_track_has_its_nets_routed_wide_and_passes_kicads_check` | #1911 |
| A pin's own pour connection (`.pour_connection`, `.spoke_width`, #1276) | `netsmith-fabricate`: `kicad_drc.rs`: `a_pins_own_pour_connection_is_on_its_pads_in_the_board_file_and_the_fill` | #1911 |
| A `Can` bus as a diff pair, its termination by the connector (#1193) | `netsmith-fabricate`: `can_bus.rs` (2) | #1911 |
| Impedance targets (`TrackImpedance`, `PairImpedance`, #1007) | `netsmith-fabricate`: `impedance_target.rs`: 2 tests | #1911 |
| A project's offers files (`offer_dirs`, ADR 0143) | `netsmith-fabricate`: `offer_files.rs` (8) | #1912 |
| A part's own supply channel (`[supply.parts]`, #1475) | `netsmith-fabricate`: `part_channels.rs` (8) | #1912 |
| A row's `assembly` column | `netsmith-fabricate`: `fab_no_part_number.rs`: `a_part_that_is_not_assembled_by_the_board_house_needs_no_number` | #1912 |
| A row's stock and the stock note (#202), and the unresolved generic warning (#208) | `netsmith-fabricate`: `consigned.rs`: 2 tests | #1912 |
| `fab`'s pin optimizer (`--pins`, ADR 0101) | `netsmith-fabricate`: `pin_swaps.rs`: 10 tests | #1913 |
| The firmware pin map (`pins.h`, `pins.json`) | `netsmith-fabricate`: `pin_export.rs`: 7 tests | #1913 |
| A board's pin file (`<stem>.pins.toml`, ADR 0101) and the guide's section _A pin by capability_ | `netsmith-fabricate`: `pins.rs`: `the_pin_file_in_the_guide_is_what_a_run_writes` (the guide's port, #1928, cut the section; the build's pin choice is kept in the lock) | #1913 |
| An HDI process (no part provides `HdiFourLayer`, `HdiSixLayer` or `HdiEightLayer`) | `netsmith-fabricate`: `hdi.rs` (2) | #1914 |
| An `alternate` part and `bom-alternates.csv` (#1415) | `netsmith-fabricate`: `alternates.rs` (3) | #1915 |
| The pours of `examples/power_manifold_charger` (the port states none) | `netsmith-fabricate`: `kicad_load.rs`: `kicad_opens_the_board_of_power_manifold_charger` | #1916 |
| A part's standoff (`.standoff`, #775) | `netsmith-fabricate`: `height.rs`: 5 tests; `height_unknown.rs`: 2 tests | #1910 |
| A part's height growth (`.height_growth`) | `netsmith-fabricate`: `height_growth.rs` (7) | #1910 |
| A polygon outline with rounded corners | `netsmith-fabricate`: `overhang.rs`: `a_plug_hanging_over_the_bottom_edge_of_a_polygon_with_rounded_corners_is_accepted` | #1910 |
| The physical file's refusal of a keepout's empty or inner-layer height limit | `netsmith-fabricate`: `height.rs`: `a_limit_that_is_nothing_or_names_no_face_is_refused` | #1910 |
| The build-time refusal of a relation that two fixed places break | `netsmith-fabricate`: `relations.rs`: `two_values_that_break_a_relation_are_an_error_with_the_numbers_before_any_placing` | #1910 |
| The physical file's refusal of a negative part height (`.height &= -1mm`) | `netsmith-fabricate`: `height.rs`: the negative half of `a_height_that_is_not_one_positive_value_is_refused_with_its_name` (the range half stays, renamed `a_height_that_is_a_range_is_refused_with_its_name`) | #1910 |
| A dependency's own `src::` imports (#68) | `netsmith-fabricate`: `dependencies.rs`: 2 tests | #1917 |
| `fab`'s track drop guideline (#652) | `netsmith-fabricate`: `track_drop.rs`: 2 tests | #1918 |
| `fab`'s environment check of a generic part's row (ADR 0099) | `netsmith-fabricate`: `fab_environment.rs` (3) | #1924 |
| The old `panel` definition's own checks (the panel is the physical file's `.panel`, P2 4.6) | `netsmith-fabricate`: `panel.rs`: `the_panel_definition_is_checked_like_the_rest_of_the_language` | none: replaced (owner question 1) |
| The pin spaces in the editor: the pin map, its lock and the pin budget | recipes `pin-map.mjs`, `pin-lock.mjs`, `pin-budget.mjs` (fixture `pin_map`) | #1913 |
| A cancel the resolve hears | recipe `cancel.mjs` | #1923 |
| The solver's note causes in the problems list | recipe `big-problems.mjs` | #1921 |
| A polygon outline, and a part's STEP model in the physical file, in the editor | recipes `pcb-polygon.mjs`, `pcb-3d-model.mjs` | #1910 |
| An HDI process's blind and buried vias in the editor | recipe `pcb-routes-blind.mjs` (fixture `hdi_vias`) | #1914 |
| A project's offers files read again on a refresh | recipe `refresh.mjs` | #1912 |
| A system's 3D scene in the editor, and a system's ports in a comparison and its PDF | recipe `pcb-3d-system.mjs`; the system steps of `compare-system-pcb.mjs` and `schematic-export.mjs` | #1920 |
| A pin's own pour connection in the PCB summary | the pin step of `pcb-summary-refresh.mjs` | #1911 |
| The schematic's power symbols of the model's rails, a chain's relation note, a part's scopes, the source order of the sheets, the outline's panel kind | `schematic.mjs`: the relation note and its steps; `big-schematic.mjs`: the VIN symbol and the source order; `schematic-rules.mjs`: the ground and supply symbols of the regulator and the connector, a decoupling capacitor within 25 mm, the output capacitor by the inductor, the modem's supply on one wire; `schematic-bus.mjs`: the supply's flag; `source-editor.mjs`: the card of a module instance; `panel.mjs`: the tree's row of the panel | #1922 |
| A value printed as a range of one point (`4.7uH..4.7uH`) | `schematic-rules.mjs`: the spacing of such a value text | #1927 |
| The place in the source of a check's or a guideline's warning (the new road's warning has no `at`) | recipes `warning-marks.mjs` (fixture `warn_bench`), `problems-leftovers.mjs` | #1922 |
| The old swap (the new one is `bom-swap-reset.mjs`) | recipe `bom-swap.mjs` (fixture `swap`) | none |
| Cut by the spec: a board's `defaults { }` block (page 04) | recipe `board-defaults.mjs` | none |
| Cut by the spec: a not-fitted part's value as a range (page 08 4.3.5) | the range step of `bom-not-fitted.mjs` | none |
| `alternate` parts and `bom-alternates.csv` | `netsmith-workspace/tests/alternates.rs` (all) | #1915 |
| Price, stock and a date in a catalog row, the offers files, a line's channel and sku | `supply.rs` `a_provider_answer_wins_over_the_row_cells_and_the_cells_are_the_last_resort`; `editor.rs` `the_bom_reads_price_and_stock_from_the_projects_own_catalog_files_too`, `the_bom_dates_each_price_and_marks_the_old_ones_stale`, `the_check_runs_the_command_over_the_projects_catalogs_and_writes_only_checked_so_the_bom_is_unchanged`; `bom_channels.rs` (all) | #1912 |
| The pin spaces: the pin map, its writes and the pin budget (B2) | `editor_pin_write.rs` (all); `editor_sidecars.rs`'s pin-map tests and `the_board_detail_has_the_pin_budget_of_its_host`; the pin functions half of an `editor_fields.rs` test | #1913 |
| The pick lock's view in the editor (absent, current, stale, its diff) | `editor_sidecars.rs`'s pick-lock tests (the file is deleted) | #1908 |
| Layout guidelines: `Rail.min_track`, a part's `layout` block, a pin's pour connection, a `DiffPair` | `guidelines.rs` `the_editor_shows_the_finding_as_a_warning_at_the_rail_and_an_error_if_the_project_says`, `the_editor_shows_no_warning_for_a_net_the_router_sized`; `editor_guidelines.rs` (all); `editor_compare.rs` `a_new_warning_and_a_resolved_one_are_compared_between_two_refs_each_by_its_severity`, `a_warning_of_the_files_on_disk_against_a_ref_and_the_notes_in_the_sentence`; `editor_fill.rs` `the_fill_names_the_pin_that_states_a_pads_connection`, `the_fill_says_a_relief_another_fill_of_its_net_joins`, `following_each_regulator_ground_warning_clears_it`; `editor_nets.rs` (all) | #1911 |
| A system's own result: its ports, mates and rails in a comparison, its export | `editor_compare.rs` `a_system_whose_port_changed_says_what_it_was_and_what_it_is`, `a_renamed_net_is_not_a_mate_or_a_system_rail_that_changed`, `a_system_that_is_only_on_one_side_is_added_or_removed`; the system half of `editor.rs` `the_schematic_exports_as_the_command_line_writes_it` | #1920 |
| The power model's findings and the old solver's notes and their causes | `power_issues.rs`'s three editor tests and the editor half of a fourth; `note_causes.rs`'s two editor tests; `editor.rs` `what_the_solver_left_alone_is_a_note_and_not_counted_as_a_warning`; `editor_feedback.rs` `a_note_is_the_solvers_or_the_design_stages_and_says_its_board_and_instance`; `unused.rs` `the_editor_lists_the_port_until_the_board_says_it_is_unused`; `environment.rs` `the_editor_lists_the_finding_as_a_warning_at_the_part_and_an_error_if_the_project_says` | #1921 |
| The linter's `redundant` rule (a narrowing or a default that a default, a row or an attribute already gives; its code went in PR 2, step 2b) | `netsmith-lint`: `rules.rs`: the six `redundant` tests (`a_narrowing_a_board_default_already_gives_is_found_and_another_value_is_not`, `a_default_the_kind_s_own_default_gives_is_found`, `an_attribute_the_generic_it_provides_already_gives_is_found_and_another_value_is_not`, `an_assembly_the_language_or_the_manifest_already_gives_is_found_and_another_is_not`, `an_assembly_a_project_generic_gives_is_found_on_its_provider_not_on_the_generic`, `an_assembly_the_row_a_key_names_gives_is_found_and_a_picked_row_is_not`) | #1935 |
| What the editor shows of a board: a problem's stage and board, a part's scopes, the outline's `panel` kind, the place of a mistake in an unsaved physical file, the schematic's power symbols and a chain's relation note, a module's own sheet, the progress of each module | `editor_feedback.rs` `a_parse_error_is_syntax_and_names_no_board_and_a_checker_error_names_the_board_it_is_in`, `a_checker_error_written_inside_a_board_says_the_board`, `a_checker_error_in_a_board_a_system_places_is_named_as_the_systems_member`, `a_solver_error_says_its_board_and_a_system_members_is_named_as_the_summary_does` and `the_modules_are_told_from_the_first_and_in_order_and_not_one_message_each`; `editor_compare.rs` `a_file_that_does_not_build_on_disk_keeps_its_last_boards_marked_stale` and `a_rail_that_lost_headroom_says_from_what_to_what` (the ported example states no load to lose headroom against); `editor_hints.rs` `a_file_is_read_as_it_says_with_the_entries_that_match_nothing_as_findings_and_problems`; assertions in `editor.rs` and `schematic_invariants.rs` (#1922 lists them) | #1922 |
| A cancel the resolve hears, and its count of parts chosen | `editor_cancel.rs` `a_cancel_asked_when_the_analysis_is_announced_reaches_it`, `a_cancel_during_a_long_solve_is_heard_before_the_solver_chooses_another_part`, `the_solver_reports_the_parts_it_has_chosen_with_the_total` | #1923 |
| Cut by the spec: generic resistors and `series` (ADR 0047; page 08 4.3.5) | `generic_parts.rs` (all); `alternatives.rs` (all, the alternatives of an unresolved part); `supply.rs`'s generic tests and `fab_refuses_an_unresolved_part_by_name_and_orders_a_resolved_one` | none: MIGRATING |
| Cut by the spec: names outside ASCII (page 01) | `editor_unicode.rs`'s three tests of such a name; the two that check no span panics stay | none |
| Cut by the spec: a board's `defaults { }` block (page 04) | the board default of an `editor_fields.rs` test of where a package came from | none |
| The old swap (the new one is `reset_swap.rs`) | `swap.rs` (all) | none |
| A keepout a part carries in its own frame (a module's underside) | `crates/netsmith-cli/tests/module_underside.rs` | #1906 |
| The manifest's `catalogs = [...]` list of single catalog files | `netsmith-tools/tests/project.rs`: `a_catalog_file_the_manifest_lists_but_is_missing_is_reported` | #1907 |
| `board explain` and `board build --emit-solved`: the picks, the rows passed over and why, the members' ranges, a host's pin budget | `crates/netsmith-cli/tests/explain.rs`; three tests of `emit_solved.rs` | #1909 |
| `project migrate-offers` and a hand pick by the LCSC number (the old road's files) | `netsmith-cli`: `migrate_offers.rs` (4); `hand_picks.rs`: `a_hand_pick_by_the_lcsc_number_stops_the_build_with_the_mpn_and_migrate_offers_rewrites_it` | #1912 |
| `fab`'s track drop guideline (#652) | `netsmith-cli`: `track_drop.rs` (2) | #1918 |
| `fab`'s pin optimizer and the firmware pin map | `netsmith-cli`: `pin_swaps.rs` (1), `pin_export.rs` (6) | #1913 |
| A routed pair's skew and a length group the source states | `netsmith-cli`: `fab_pair_skew.rs` (2); `nets.rs`: `the_routed_pair_has_both_lengths_and_its_skew_within_the_target`, `a_length_group_the_source_states_is_lengthened_by_the_router_and_listed` | #1911 |
| A rail's least track width (`Rail.min_track`) as a guideline finding | `netsmith-cli`: `guidelines.rs`: `the_command_line_warns_by_default_and_refuses_with_strict_or_the_manifest_key`, `fab_puts_the_finding_in_the_notes_for_the_person_ordering` | #1911 |
| One current per net from its sources (`board nets --currents`, `track_current`, `via_current`, #1584) | `netsmith-cli`: `net_currents.rs` (5) | #1911 |
| A part's STEP model in the physical file | `netsmith-cli`: `step_model.rs`: 5 tests; `portable.rs`: `fab_portable_gives_the_board_file_the_models_of_its_parts_inside_the_folder` | #1910 |
| A polygon outline with rounded corners | `netsmith-cli`: `frame.rs`: `board3d_and_layout_check_say_the_place_of_a_part_in_the_notch_in_the_frame_asked_for` | #1910 |
| A member board's own physical file in a system | `netsmith-cli`: `case_fit.rs`: `a_members_case_model_is_its_own_boards_and_not_the_systems` | #1910 |
| The power model's findings and load switches (#187, #1269) | `netsmith-cli`: `power_issues.rs` (2), `load_switch.rs` (2) | #1921 |
| Storage on a rail: hold-up, a load that bursts, the time a charge takes, back-feed with the input removed | `netsmith-cli`: `hold_up.rs` (3), `burst_load.rs` (4), `charge_time.rs` (3), `scenario.rs` (2) | #1926 |
| A system's areas over a board (#1331) | `netsmith-cli`: `system_areas.rs` (4) | #1920 |
| A hand pick's note naming the manufacturer and the place the source states it | `netsmith-cli`: `hand_picks.rs`: `the_note_of_a_hand_pick_names_the_manufacturer_and_its_own_place` | #1908 |
| A polygon outline in the physical file (P2 question 7), as `import dxf` and `import case model` write it | `netsmith-tools`: `case_import.rs`: `the_imported_outline_and_cutouts_go_through_fab`; `dxf.rs`: `an_imported_l_goes_through_fab_with_its_edge_on_edge_cuts`, `an_outline_with_a_notch_from_a_window_goes_through_fab_with_its_edge_on_edge_cuts` | #1910 |
| `fab`'s pin optimizer on the ports | `netsmith-tools`: `orbit.rs` and `rp2350_minimal.rs`: `board::the_optimizer_cannot_move_a_header_pad` | #1913 |
| A pin's chosen function (`.function &= GPIO`, the `fn GPIO class` marker) | `netsmith-tools`: `rp2350_minimal.rs`: `board::the_four_adc_pins_all_choose_gpio_because_the_part_marks_it_a_class` | #1913 |
| A system's own scene: its members in one 3D scene, mated at their seats, `fab`'s system `.glb` and the mated height check | `netsmith-cli`: `board3d.rs`: `render_draws_the_system_and_lights_a_part_of_a_member`, `the_editor_serves_the_system_scene_that_board3d_writes`, `the_system_is_written_as_glb_and_step_with_a_node_and_a_product_per_member`, `the_two_boards_are_mated_at_the_height_their_seats_give`, `fab_writes_the_system_scene_beside_its_boards_and_the_switches_leave_it_out`, `a_header_taller_than_the_mated_height_stops_fab_of_the_system` | #1920 |
| `board pins`: the pin requests of a board, their moves and locks | `netsmith-cli`: `board_pins.rs` (7) | #1913 |

## 4. PR 2: the deletion

Done (2026-12-26, in the steps of the `delete-old` branch).

A `refactor:` pull request. It deletes unreachable code and the old road's own tests, and `fab-witness <PR 1> <PR 2>` says `same`.

| What | Size today (src + tests) | Note |
|---|---|---|
| `crates/netsmith-check` | 31,508 + 24,409 | the old checker, with `build.rs` and its embedded `std-old/` |
| `crates/netsmith-solve` | 34,853 + 37,040 | the old solver, with `build.rs` and its embedded `data/jlcpcb/catalog`, `data/sample` and `data/offers` |
| `crates/netsmith-design` | 8,103 + 7,516 | first, move what survives (below) |
| `crates/netsmith-quantity` | 1,065 + 456 | deleted once `netsmith-workspace/src/{solved,swap}.rs` and `netsmith-pipeline/src/{lib.rs:1502/1589, power.rs}` read the new values (E) |
| `crates/netsmith-catalog` | 7,001 + 795 | kept, cut loose from the old crates (G). It holds refresh, search, supply and stock. The parts tied to the old solver (`resolve`, `picks`, `Rechecks`) go |
| `crates/netsmith-lang` | 7,740 + 5,443 | **kept** for the physical file (C1) and its formatter. PR 2 deletes what only the old language's circuit files use, if that is separable, and is S otherwise |
| `crates/netsmith-lint` | old internals | deleted in step 2b: the old rules, `suppress.rs` and the old `rules.rs` and `standard_library.rs`; `naming` is the checker's, `redundant` is #1935. The crate reads only `netsmith-syntax` and `netsmith-semantics` |
| `std-old/` | 12,437 lines of `.nsm`, `prelude.nsm`, `pcb.nsm` | deleted |
| `data/jlcpcb/catalog/` (25 files), `data/sample/` (3), `data/offers/lcsc.csv`, `data/jlcpcb/considered.csv` | | deleted, unless G keeps them as evidence. `data/jlcpcb/README.md` and `impedance_calculator.csv` (`netsmith-fabricate/tests/impedance_reference.rs`) stay |
| `netsmith-pipeline`: `alternates.rs` 462, `providers.rs` 1,064, `bus_roles.rs` 125, `part_channels.rs` 142, `solved.rs` 427, `pin_budget.rs` 298, `pick_lock.rs` 2,128, `legacy` (the old body of `outcome_observed`), the old part of `power.rs` 910 (move `api_location` first), and the old types in `Built`/`Outcome` (`footprints: LockedFootprint`, `picks: Pick`, `environment: Tally`, `rechecks`, `Outcome.lock: PickLock`, `pins: PinsOutcome`, `SolvedSystem`, `Trace::Old`) | about 5,600 | `constraints.rs`'s `name_*_sources` functions on old `Sources` go too. `libraries.rs`, `portable.rs`, `heights.rs` and `export` stay |
| `netsmith-pipeline/tests`: the 27 files of 3.2 | about 9,900 | |
| `netsmith-fabricate`: `package_check.rs` 385 (if G did not port it), the old branches of `pins.rs`, `pin_swap.rs`, `pin_export.rs`, `fab_environment.rs`, `track_drop.rs` and `schematic.rs` | M | each was ported or cut before PR 1 |
| `netsmith-workspace`: the old branches of `analysis.rs`, `definition.rs`, `outline.rs`, `system.rs`, `power.rs` and `solved.rs` | M | |
| `netsmith-cli`: the old branches of `build.rs` and `fab.rs`, and the `legacy` calls in `common.rs` | S | |
| The tests that PR 1 marked for deletion and kept (old-language behaviour through the binary) | | |
| `Cargo.toml` members, `Cargo.lock`, each crate's `[dependencies]`, `netsmith-3d`'s dev-dependencies | S | |
| `scripts/ci-changes` and `ci-changes-test` (the rules for the deleted crates), `ci-rdeps` and `ci-rdeps-test`, `ci-kicad-tests`, `ci-test-slices` | S | |
| `std/kicad.toml` | | prune the rows whose kind no std definition has (none today) |

**What must move before the deletes**, so PR 2's first commit only moves:
- **`netsmith_design::Sourced`** (`design/src/lib.rs:1068`) goes to `netsmith-core`. It is in every consumer downstream.
- **`netsmith_design::guidelines::Guideline`**, with `sizing_of`, `plan_tracks` and `net_voltages` (`guidelines.rs`, 1,694 lines), goes to `netsmith-core` or `netsmith-pcb`. Fabricate's `net_resistance`, `net_currents` and `track_drop` use them.
- **`netsmith_solve::Channel`** (`solve/src/channel.rs`, 262 lines) and **`Library`** (`catalog.rs:161`) go to `netsmith-catalog`'s supply module, or to `netsmith-core`. `Channel` gains a "takes by supplier and class" method, so `netsmith_solve::offers::Offer` (634 lines), which `reset::sourced` builds only to call `Channel::takes`, can go.
- **`Designed`** goes. `export` takes `(Design, Vec<Sourced>, notes, guidelines)` from the realized board, and `reset::adapt` becomes the construction of those values.
- **`netsmith_check::Sources`** goes too. It reaches `export` only as `Sources::default()` (`reset.rs:559`), so the parameter goes.

**PR 3 (after, optional): the name.**
- **The rename.** The road is no longer "reset": `netsmith_pipeline::reset` becomes the pipeline's own modules, `Trace::Reset`/`ResetTrace` becomes `Trace`, `NETSMITH_RESET_STD` becomes `NETSMITH_STD`, and the test files lose their `reset` prefix.
- **Why separate.** It changes no output either, but a rename across this many files buries PR 2's deletions in a review, so it follows on its own.

---

## 5. The risks

| Risk | What happens | Mitigation |
|---|---|---|
| **R1. std read from the checkout** | `std_root()` is `CARGO_MANIFEST_DIR/../..`. A released or installed binary finds no std on another machine, and every build fails | A1 before PR 1. A test runs the binary from a temporary folder with no checkout and no `NETSMITH_RESET_STD` |
| **R2. Physical files ignored** | No outline, so the placer works in an infinite box. No holes, keepouts or `.place` requirements, and nothing says so | C0 warns now. C1 is a gate, and `fab-witness` on PR 1 shows outline and parts' places unchanged for the seven examples with a physical file |
| **R3. Two lock formats at one path** | Every command through `with_placed_board` exits 2 on a new lock | Track B before PR 1, and B2's conversion and one-line error |
| **R4. The tests' size** | About 90,000 lines of tests feed old source. Done in PR 1, that diff cannot be reviewed | Track H, with A2: each file moves alone before PR 1 |
| **R5. Fab output less safe than today** | GAPS rows make the new road judge less than the old. The buck's catch diode is closed (2026-12-25, page 07 4.2.10): the DC analysis gives it (1 - D) x IOUT, so the switch node is 0.32 mm wide, as on the old road. GND is 0.42 mm, as on the old road (2026-12-25, page 07 4.2.7): the `buck_converter` port's input header states that its pins carry what the regulator draws (`.power_in.p1.current &= -.reg.vin.current`), which the DC analysis works out, so GND carries the input's 201 mA return too (the old sum's 203 mA, at the rail's stated 3.465 V out). Realize's parity exception `the input's return` is gone. The heights are no longer in this row: every part has P3's `.height`, `.standoff` and `.pin_protrusion` (section 6, items 59 to 64), the catalogs carry today's heights, and a part whose height is not given is named by the height limit and the case check, an error when constraints are strict. The I2C pull-ups' lines carry nothing the analysis evaluates (step 5). The TPS55288's quiescent current is missing (step 6) | each such row is listed, and owner question 3 asks which block the switch. Both blockers it named, copper narrower than its current and a height check that cannot fail, are closed |
| **R6. Net names move** | A derived net name of a port follows the new declaration order (the buck's SHDN net). A routes file or a reproduction that names it no longer matches | the KiCad ports test their routes files' net names (2.1). `reproduce.rs` is not re-blessed in PR 1 |
| **R7. The placer and router tests read the examples' design files** | Their counts (tries, work units, places) move when the design files change at PR 1 | Track H points them at the ports' design files beforehand, so PR 1 moves no expected value |
| **R8. Slow tests** | The charger's resolve takes about 2 minutes on debug. More ports go past nextest's SLOW mark | one test per port (2.1) |
| **R9. Editor features missing in the release** | Swap, power tree, system view and solved values are empty or refuse on the reset road | track E, and owner question 3 for what may wait |
| **R10. Users' projects stop building** | Every old source is an error. That is the decision, but the errors are new-parser errors with no hint | A6's note, MIGRATING's one-step path, 0.12.0 released first, and B2's lock conversion |
| **R11. Several agents in shared files** | The command table (`27-commands.md`, `cli_table.rs`), `ci-changes`, `MIGRATING.md` and `Cargo.lock` collide | section 7's ownership. One agent owns each shared file in PR 1, and the others send it their rows |
| **R12. The guide's re-bless hides a fault** | `GUIDE_BLESS=1` writes whatever the new road prints | each changed `text` block is read against the spec's error table for its rule (the rule's id is in the message) |
| **R13. The road loads more than the file** | In `examples/`, a single-file board would load every physical file and every project folder below it, and fail or slow every build | A7 before PR 1, with a test that builds `examples/led.nsm` beside a project folder and a physical file |

---

## 6. Settled choices, with their reasons

These are taken. Each is logged here so the owner can review it.

1. **The prerequisites land before PR 1, behind the flag** (section 2). The owner's PR 1 is the switch. Preparatory work that leaves the old road the default changes nothing for a user, as with every port so far.
2. **PR 2 changes no behaviour.** `migrate-offers`, `--reset` and the old lock go in PR 1, so `fab-witness` can prove PR 2 (section 1).
3. **Release 0.12.0 ships before PR 1** (section 1).
4. **`netsmith-lang` survives PR 2 for the physical file**, and the bridge owns `std::pcb`'s names (C1, C2). The physical file keeps its old form until P2 is built. The owner named the checker, the solver and `std/`, not the parser.
5. **`std/kicad.toml` and `std/libs/` stay and move into the new `std/`** (3.3). Page 13's cut of `kicad.toml` follows the physical grammar (`physical-model-audit.md` section 5).
6. **The old `std/` becomes `std-old/` for the length of PR 1** (3.3). The old crates' `build.rs` embeds `std/`, and PR 2 deletes them, so between the two pull requests both trees are needed under different names.
7. **A board with no process has no layout** (A4, P9 4.7). If P9 4.7 is changed, the default is one line in `Settings::default`.
8. **The new lock keeps footprint hashes** (A5, ADR 0145), **reads the old lock once to convert it** (B2) and **folds in the pin file** (page 13).
9. **No `moved.rs` entry for `--reset`** (3.1).
10. **The linter: `naming` and `redundant` are cut, and the other rules are ported** (D2, built). `redundant` returns as an issue, subject to owner question 3. A `// lint: off` or `[lint] off` that names a cut rule is refused, with why.
11. **One ADR, 0156, names the spec**, so the replaced ADRs can be `superseded by ADR-0156` under the existing status rule (3.6).
12. **`enclosure_sensor`'s source moves to `src/`** (3.4).
13. **`fab-witness` is PR 1's review artifact and PR 2's gate** (3.4).
14. **The parity tests are deleted in PR 1** (3.4). After the move they would compare the new road with itself.
15. **The road skips physical files and does not descend into subfolders outside a project** (A7). **`enclosure_sensor`'s enclosure file becomes `src/case.physical.nsm`** (C2).
16. **The writers of J take the reset language from their command's hidden `--reset`, or `NETSMITH_RESET=1`** (J1, J2), as `netsmith_tools::Language`. The old output does not change. `project init --reset` writes `crates/netsmith-tools/templates/main.reset.nsm`: the `led` port with the example's `.process: TwoLayer`, held line for line to the port by a test. At PR 1, `examples/led.nsm` becomes that file and the template goes. What they write is in the formatter's layout (`netsmith_syntax::format`, #1850): the skeleton and a draft that parses are formatted as they are written, and the template is held to it by a test. A draft with a `TODO_KIND` does not parse, so it keeps its own columns until each kind is decided.
17. **`import port skeleton --reset` writes a net of n pins as n - 1 joins of two sides, each to the net's first pin** (page 05: a join has two sides). It doubles a brace in a net name (09 4.5: KiCad's `~{RESET}` is `"~{{RESET}}"`). It reads a part file of the project with `netsmith_syntax`. It states no process, since the original names no fabricator, and its header says the board has no layout until it does (06 4.6).
18. **`import part from-symbol --reset` names the part in `UpperCamelCase` with no `_`** (page 02: `LP2985-3.3` is `Lp298533`). It **ends with the order table as a comment to fill in** (06 4.1 rule 0, 07 4.3): the symbol states no order code, and a row needs a source that only the datasheet or the supplier gives. A part left with no order table checks, and the resolve refuses it (`has no .mpn: give it an order table`), so it is never ordered by mistake.

Taken while building track A (2026-12-24):

16. **std is embedded by `netsmith-pipeline/build.rs`**, not by a `netsmith-std` crate (A1). Only the pipeline reads it today. D2 or the editor can split it into a crate when one of them needs std without the pipeline. `reset::std_sources` reads the embedded set, or the checkout `NETSMITH_RESET_STD` names. Nothing reads `CARGO_MANIFEST_DIR` at run time.
17. **The road of a call is `Language { Old, Reset(Settings) }`, given to `outcome_in`** (A2). `outcome_observed` passes `Language::chosen()`, the process's default. It is not a field of `Loader`, because `Loader` belongs to the old checker, which PR 2 deletes.
18. **A project is the nearest `netsmith.toml` at or above the source's folder** (A3, A7). From the manifest the road reads `catalog_dirs` (default `catalogs`), `[dependencies]` by `path` (each `src/` under its name), and the manifest itself, which the checker reads for its cut keys. `Manifest` is now public in `netsmith-semantics`, with each dependency's `path`. Those are the only parse of the file.
19. **What the caller already resolved comes from the caller.** The `Loader` gives the modules a project holds: an editor's unsaved text, and the dependencies by `git`, which `netsmith-fabricate` fetches (ADR 0137). So there is no second fetcher. The old `Catalogs` gives `[supply] channels` and `guidelines = "error"` or `--strict`. Channels equal to `Channel::DEFAULT` are passed as no list, so the solver's own order stands. `top_level` stays the target's: the road builds one file at a time. `preferred.csv` is not read yet, since its type is the old solver's (track G), and a dependency's own `catalog_dirs` is not read either (no example has one).
20. **On the reset road, `Project::catalogs` reads no project catalog, curve or offers file.** They are in page 08's format, which the old reader refuses, and the road reads them itself. So the port projects (`enclosure_sensor`, `two_buck`, `schematic_bench`, `rp2350_minimal`) drop their `catalog_dirs = []` workaround. A new port must not add it, or the road reads no rows.
21. **A source of a project outside its `src/` is an error** (13 4.1.1). The one such example, `enclosure_sensor`, moves at PR 1 (3.4).
22. **A file in no project keeps the `catalogs/` folder beside its folder.** That is the layout of the charger's port, which has no manifest.
23. **The ports state their process as their examples do** (A4): `.process: TwoLayer { .stackup.thickness &= 1.6mm }`, and `led_panel` adds its 0.4 mm edge clearance. So the pipeline's `OWN_PROCESS` exception and its default-process test are gone, and `two_layer()` and `reset/two_layer.json` are gone too. The tests compare against the process of `examples/led.design.json`. Each lock gains the process's provider (`JlcTwoLayer1oz`). The design files change only in their notes' line numbers, and in `led_panel`'s edge clearance.
24. **The new lock's `[<unit>.footprints]`** (A5) is keyed by the part's path in the unit, as the designators are (`led.r1` in a system), with `{ footprint, hash }` on one line. A build that read the footprints records them, and one that read none keeps the lock's. `settle_lock` writes them with a new lock and never rewrites them. A changed hash for the same footprint id is a note in the old lock's words, and with `--locked` an error. Another id, or a lock with no table, says nothing (ADR 0145). The committed locks of the ports keep no table until track B's `--update` records it.
25. **The old-language note** (A6) is appended to the printed text of the file's first problem. Its JSON finding does not carry it, because `Problem` has no note.

Taken while moving the catalog tools, track G (2026-12-25):

26. **The catalog commands take the reset road with a hidden `--reset` of their own** (G): `catalog refresh`, `add`, `age` and `check`. `catalog search` reads no catalog. The switch makes it the default, and it goes with `--reset` (item 9).
27. **Replaced by items 59 to 64: a part's height is a part fact (P3 3.1), in the part or its row.** It read: **a part's height goes in the physical file, as GAPS.md says, and a catalog row has none** (G). Until P2 gives the physical file that member, the reset road reads no catalog height, and a height limit falls back on the footprint's standard height (ADR 0106) or reports the part unchecked. That is owner question 3's row, which blocks the switch. Each row's `source` keeps its `height:` evidence word for word, so the figures can move into the physical file with their sources.
28. **A refresh on the reset road writes nothing** (G). A row has no `checked` cell, and price and stock are in no file of the source (08 4.5.3). LCSC's answers stay in the refresh's cache, and `catalog age` reads the supply provider alone. The plan's other option, writing price and stock to the project's cache, would be a second store of what `[supply]` already caches.
29. **`data/offers/lcsc.csv` is folded into the rows, and `considered.csv` stays as evidence** (G). Every offer's number and class is in its row in `std-next/` (a catalog's, or a part's order table), with the offer's `source` inside the row's, and a test holds this (`netsmith-catalog`'s `reset::every_lcsc_offer_is_folded_into_its_row`). The old road reads the offers file until PR 2, which deletes it with `data/jlcpcb/catalog/`. `considered.csv` is the record of the parts looked at and not offered, and why. No tool reads it, and `data/jlcpcb/README.md` stays the index of sources.
30. **The supply code's split from the four old crates is a follow-up** (G). The reset road's catalog tools (`netsmith_catalog::reset`) check a row with `netsmith-semantics` and read nothing of `netsmith-check`, `netsmith-design` or `netsmith-lang`. What still ties `netsmith-catalog` to them is the old road's own modules (`resolve`, `values`, `picks`, `stock`, which PR 2 deletes) and `supply`'s use of `netsmith_solve`'s `Channel`, `Availability` and `parse_csv`, which move before PR 2 (#1855).

Taken while building track B (2026-12-25):

31. **Each reader follows the process's road inside `pick_lock`**, as `outcome_with` does, so its callers barely change. On the reset road `open` holds nothing and only reads the new lock to refuse an old one. `readable` is the editor's check. `settle_built` settles the outcome's new lock (`reset::settle_lock_file`). `refresh_with` refreshes or converts it (`reset::lock::refresh`). `Refresh::text` and `write` write the format of the road.
32. **An old lock is one with a number `version` at its top.** On the reset road every reader stops at it with one line: `<file> is a lock of netsmith 0.12 and before; convert it with `netsmith project lock --update``. `project lock --check` calls it not current, with the line `<file>: the lock of netsmith 0.12 and before -> the new lock`.
33. **The conversion** (B2) takes each part's `mpn`, manufacturer and `held` reason by path, with every index left out as the new lock keys a pick (`v3v3_100n[2]` is `v3v3_100n`, the first entry standing for the group). The picks are held for that run whatever the parts named, so a plain `--update` converts and does not pick again. Only `--part` takes a new pick. The designators are kept, and a group of one, which the old lock keys by its bare member, takes its index (`reg.input_cap` is `reg.input_cap[0]`). A designator of a part the board no longer has is dropped. The old providers are not taken, since the old std's paths are not the new std's, so the resolve chooses them. The footprints are read again. The board's paths are known only after a build, so a conversion builds twice. Converted, every example's lock is the lock committed beside its port (all 16, `crates/netsmith-pipeline/tests/reset_lock.rs`). two_buck's three bulk capacitors move, as the ports' test says.
34. **`--update` on the new lock** builds with the lock less what takes a new pick, and writes what the build records. With every part refreshed, the picks that are not `held` go, and so do the providers and the pins, as the old road solves with no lock. `--part` and `--except` drop only the named or the other picks. The designators stay unless `--renumber`. `--check` builds the same and compares the locks entry by entry. A line of its diff is `LedExample: pick `led`: A (maker) -> B (maker)`, and the same for a designator, pin, provider or footprint. A footprint whose hash changed is said in `build`'s words. A locked choice the build moved is in `no_longer_pass`, in the resolve's words.
35. **The pin file is folded and removed.** `--update` puts each entry on the line of the request's path (`status`; a bus line is `dbg.tx`), in the part the build put that line in. An entry with no such line is left out, with a line of the diff that says so. Writing the lock removes `<stem>.pins.toml`. An entry's `lock = true` is not kept: the new lock has no promise for one pin, and `--locked` refuses any move.
36. **`board fab` and `project order` settle the new lock as `build` does.** They write it when there is none, note a change, and with `--locked` refuse one that is missing or would change. #1853's `fab` skipped the lock to work at all on a port. That skip is gone.
37. **`project lint` takes the reset linter on the reset road's default** (`NETSMITH_RESET=1`), not only with `--reset`, because the old linter cannot read the new lock.
38. **The commands that place a board map the reset road's parts by the package table** (`reset::add_packages`), in `with_placed_board`, as `build` and `fab` do. Without it they stopped at the first part std maps by no row, after the lock was read.

Taken while building track C (2026-12-25):

39. **The guard (C0) was a note on each board, `warning: <file> is not read on the reset road: ...`. The bridge replaced it in the same pull request.** After C1 the road reads the file or refuses it, so no case is left where a file is silently unread. A note was chosen over a guideline because `--strict` makes a guideline an error and its text says "guideline".
40. **The bridge reads the file the loader pairs with the source** (an editor's unsaved text included), else `<stem>.physical.nsm` beside it on disk, with the name the old road gives it (`src/main.physical.nsm`). `reset::outcome_with` takes it, and `reset::outcome` passes none, so the callers that build a `Road` themselves did not change.
41. **What the bridge does not read is an error that names its line, never a silent loss.** That covers a polygon outline, a screw head, `.diameter`, `within`, `route`, `keep ... between`, `soft margin`, an anchor, a module's own physical file, a name outside the vocabulary table, and a unit for a board of a system or for a board the source does not build. The seven examples use none of these. Each one becomes bridge work when a port needs it.
42. **The case's parts keep the old road's design.** A hole or a fiducial with no `.package` has none, as the old std left it, and the mapping's default row gives the footprint (`M3`, `1mm`). The new std's `?= "M3"` is not copied in, so the parity holds part for part. Holes and fiducials have a height of 0 mm, as the old std's `.height &= 0mm` gives them. Each such part's origin is the board's own instance, since it has none of its own. The trace's "declared at" for it is therefore the board.
43. **The windows follow the old solver.** `&=` narrows a field. `==` gives a field on its left with no value yet the value of its right side (`.coax.place.y == .antenna.place.y` gives `coax` the antenna's window, with no line of its own). `>=` and `<=` against what is not a place bound it. A relation between two parts' places is an offset, as `netsmith_solve::offsets` reads one. `row` is lowered as `netsmith-check`'s `row.rs` lowers it.
44. **An enclosure the file imports** (`import src::case::SensorCase`) is read from `<root>/src/case.physical.nsm`. Failing that, the bridge reads the module the loader holds, then `src/case.nsm`. The last is the file's place until the switch moves it (C2).
45. **The parity test applies the bridge to each port with its example's physical file**, so `netsmith-realize` has a dev-dependency on `netsmith-pipeline`. The crate itself still depends on no crate of the old language. The exceptions `outline`, `physical parts` and `physical requirements` matched nothing more, so they are gone, and so is the test's removal of the case's parts. The heights are compared by path, so the heights the file states are held, and the `heights` exception keeps only the catalog's.
46. **C3 waits** (#1858). The answer to question 1 is (a), but a `.panel` member names no panel, and `PanelSpec.name` is the fab folder and what `--board` selects. Item 47 settles it.

Taken while building track E, the editor (2026-12-25):

47. **The road is the workspace's, not only the process's** (E). `Workspace` takes `Language::chosen()` when it is opened, and `with_language` sets it for a test, which cannot set the road of the whole process. The analysis builds with `outcome_in` on that road. `Project::catalogs` and `pick_lock` still read the process's road (A's and B's files), so a workspace on the reset road in a process on the old road reads a project's catalogs and lock in the old formats. No test project of the editor's has catalogs, and the editor's server takes the process's road anyway.
48. **Go to definition and the outline read one check of the source set** (E): std, the project's `src/`, its dependencies, and the file with the editor's unsaved text. A file that does not check still finds what resolves, since a check with errors has a program. A type name is looked for in the definition's type parameters, then the file's module, then its imports, and a path member by member through the checker's types. The prelude's names (`PartKind`, `Pin`) have no file, so nothing is found for them. The outline lists enums and functions as well as definitions, with a declaration's kind taken from its checked type.
49. **On the reset road the old checker's module check is gone** (E). The road checks the whole `src/` with each top-level file, so a module's mistake is already that file's problem. A project with no top-level file is checked once, through its first module.
50. **The recipes' fixtures move by a `{ file, reset: true }` entry** (E-recipes): the editor starts with `NETSMITH_RESET=1`, and PR 1 drops the field. The first is `two_boards_reset`, the port of `two_boards`, with the recipe `source-reset`. A change to the ports or to `std-next/` now runs the recipes and `netsmith-workspace`'s tests (`scripts/ci-changes`).

Taken while doing track H's R7 and H-proc (2026-12-25):

51. **The placer's, the router's and netsmith-core's tests start from the ports' design files** (R7). `EXAMPLE_DESIGNS` in `netsmith-placer/tests/common` names `crates/netsmith-realize/tests/fixtures/ports/<stem>.design.json`. A design is mapped as the road's export maps it (`reset::add_packages`): a std catalog part (`CatalogCapacitor`) by the generic it provides, and a header by its package. The footprints and pads come out as the examples' were, so no count, place or copper of these tests moved. The fabricate tests that place or route such a design (`router_quality`, `router_weights`, `placement_for_routing`, `route_net`, `route_region`) follow. `scripts/ci-changes` routes those files to the placer, the router and fabricate (and core for `led` and `two_boards`), and `ci-changes-test` fails a crate that names one and is not routed.
52. **The test helpers that make a process take it from the road** (H-proc). One file, `netsmith-placer/tests/common/process.rs`, checks a board `T` of the new language beside the embedded std-next, resolves it, and reads it at `reset::process::process_of`. `tests/common`, the placer's and the router's `testlib` and `netsmith-pcb`'s `rules` include it by `#[path]`. What the seam does not hold is stated where the new language puts it:
    - **Inner planes** are set on the process in Rust (`with_planes`), as the design stage does for an area on the layer (P9 4.8 rule 2). The seam leaves each inner layer a signal layer.
    - **The outer pours** of `router/tests/copper.rs` are the design's `Pour`s.
    - **The HDI build-up** is a test provider, `interface TestHdi provides HdiSixLayer`, since std has none. `HDI_SIX_BUILD_UP` is in the new spelling.
    - **`.buried_vias`** is `&= true`.
    - **`router/tests/designators.rs`** is ported whole. `Chip` has an invented order row, since a part with no order table is not resolved.

    The process is built on a thread of its own. The resolve counts its work in `netsmith_core::job`, and a placer test that limits work to 0 ran out while it built its process. The dev-dependencies on `netsmith-check`, `-design` and `-solve` of pcb, placer, router and 3d become `netsmith-pipeline`, `-semantics`, `-resolve` and `-elaborate`; this is the cleanup 2.8 names for 3d. The unit tests of pcb and 3d link a second copy of their crate, as pcb's did through the design stage, and only `netsmith_core` types cross.
53. **One expected value moved:** netsmith-pcb's fixture `ten_layer.board.json` gains `"fictional": true`. The road's process carries the flag for ACME's processes, where the old road wrote nothing and kept a list (`is_fictional()`). `reset_mfg`'s `differ` and the parity test name the same difference. No count moved.
54. **Left for their own pull requests:** the fabricate tests that fab an example through the old road's driver (`fab.rs`, `kicad_drc.rs`, `order.rs`, `logo.rs`, `impedance_*` and more). They follow the examples at PR 1 with track C's physical files, as 2.8's tactic has it.

Taken while building C3 (2026-12-25, for the owner's final review):

55. **The panel is named by its `.name`, else the board's name followed by `Panel`.** `VCutPanel` gains `.name: Text optional` (std-next and P2 4.6). The `led_panel` port states `.name &= "LedPanel"`, so its fab folder and `--board LedPanel` are the old road's. The other options were the member's name (`panel`, the same folder for every board) and the board's name alone (a fab folder that clashes with the board's own).
56. **std's figures are read from the checked program, not resolved.** The bridge takes each `&=` of a constant that `VCutPanel`'s body states on one of its own members (`.min_rail &= 5mm..`), meets it with what the file states, and reads each member at the end `netsmith_design::design_panel` reads it: the most for a `max_` member, the least for every other. The physical file is parsed by `netsmith-lang`, so there is no instance to resolve, as `reset/process.rs` has for a process. A value std does not allow (`.rail &= 10mm`) is an error that names the line and std's range.
57. **The panel is the unit's, outside `case { }`, one a board.** Its members are checked against `VCutPanel`'s own members and their types, not against the bridge's table, so a member std adds is read with no change to the bridge.
58. **The `led_panel` port's physical file states the outline too**, as the example's does. The port's design file gains the outline, and the pipeline's test of the ports (`reset::the_reset_road_builds_each_port_to_the_design_the_parity_test_holds`) reads each port's own physical file as `board build --reset` does.

Taken while building P3's part facts, the heights (2026-12-25):

59. **`.height`, `.standoff` and `.pin_protrusion` are built-in members of every part** (P3 3.1), in `netsmith-semantics/src/builtins.rs`, beside page 12's. `.height` and `.pin_protrusion` behave as `optional` members, so one not given is unknown, never zero. `.standoff` defaults to `0mm`. Declaring one is page 12's error, in P3's words. `.turn_step` is not built yet: the placer reads the old road's, and nothing on the reset road states one.
60. **A row's height is a column of page 08, `height`, after the order header's other columns.** The 13 std-next catalogs whose old file had a height (capacitor, crystal, diode, ferrite_bead, fuse, inductor, led, n_mosfet, resistor, schottky, tvs, tvs_bidirectional, zener) carry it word for word. `std_next::the_catalogs_keep_todays_rows_and_sources_word_for_word` now holds that column too. The headers' order tables (`connector.nsm`) carry theirs inline, from today's `header.csv`. A project file of those families needs the column too (page 08's header rule), so the ports' files gained it, with their examples' heights.
61. **A row's height is a narrowing, as every cell is** (08 4.1.4), so a board that narrows `.height` takes only the rows inside it: `.a.height &= 2mm..2.5mm` refuses the 8.9 mm header, with page 07's "no order code fits" message. This is page 08's rule, not a choice of P3.
62. **A range is read at its worst case for the checks:** a height and a protrusion at the most, a standoff at the least. A standoff of `0mm` is not listed in the design, as the old road left it out (logged in `checker-open-questions.md`).
63. **"A strict run" is today's strict constraints** (`--constraints error`, `constraints = "error"`), which already make `height_unchecked` and `case_unchecked` errors on both roads. `--strict` (the guidelines) does not, as on the old road (logged).
64. **The bridge (C1) still reads `.height` and `.pin_protrusion` in an old-form physical file** and states them over the circuit's, so `enclosure_sensor` and `rp2350_minimal` keep their examples' figures until P2's file replaces it. A height the file states is no longer the row's. P2's file states neither (P3 3.1.1); moving those figures into the ports' parts waits for the switch.

---

## 7. The order of the work, and who works where

AGENTS.md and the owner cap the work at three agents at once and one heavy build at a time. The order assumes that cap.

### 7.1 Before PR 1 (pull requests against main, merged in batches)

The tracks are independent, so up to three run at once. Within a track the order is the order listed.

| Track | Owns the files | Order inside it | Blocks PR 1 |
|---|---|---|---|
| **F** ports | `crates/netsmith-realize/tests/fixtures/**`, `crates/netsmith-realize/tests/{ports,parity}.rs` | #1847; the charger's lock; `two_buck`; `schematic_bench`; `rp2350_minimal`; `easyduino_esp32s3`; `orbit` | yes |
| **A** road | `crates/netsmith-pipeline/src/{reset.rs, reset/, lib.rs}` | A2 (the other tracks want it), A1, A3, A7, A4, A5, A6 | yes (A1, A3, A4, A7) |
| **B** lock | `pick_lock.rs`'s callers: `commands/{common,lock,schematic,lint}.rs`, `fabricate/src/order.rs`, `tools/src/compare.rs`, `workspace/src/{sidecars,release,swap}.rs` | after A5 | yes |
| **C** physical | `crates/netsmith-pipeline/src/reset/physical.rs` (new), `crates/netsmith-fabricate/src/physical.rs` | C0 now, then C1, then C3 (after question 1) | yes |
| **D** fmt and lint | `crates/netsmith-syntax/src/format.rs` (new), `crates/netsmith-lint/**`, `commands/{fmt,lint}.rs` | D1, then D2 | yes |
| **E** editor | `crates/netsmith-workspace/src/**` other than B's files, `scripts/editor-verify-js/**` | analysis, then definition/outline, then system/power/solved/compare, with each view's recipes | as owner question 3 decides |
| **G** catalogs | `crates/netsmith-catalog/**`, `crates/netsmith-fabricate/src/{refresh,search,package_check}.rs`, `commands/catalog*.rs`, `scripts/release-catalog-rows` | | yes |
| **H** tests | one test file per pull request, in `crates/{netsmith-cli,netsmith-fabricate,netsmith-tools,netsmith-workspace}/tests/`, and the placer's and router's test helpers | after A2. Many small pull requests, in any order | yes, to keep PR 1 reviewable |
| **J** writers | `crates/netsmith-tools/src/{init,port_skeleton,part_draft}.rs` | | J1 is in PR 1, J2 before |

### 7.2 PR 1 (one integration branch, `switch`, squash-merged once)

1. **Serial, one agent: the moves** (3.3, then 3.4). `git mv` the trees, repoint the old crates at `std-old/`, delete the parity tests and the port folders, and point the ports' tests at `examples/`. This fixes every path the other branches build on, so they start after it.
2. **Serial, the same agent: the flip** (3.1, 3.2). Delete `--reset` and `NETSMITH_RESET`, move the old body to `legacy::`, and update `check-example-designs.sh`. Gate: `cargo check -p netsmith-cli`, then `scripts/check-example-designs.sh`, `-locks.sh`, `-lint.sh` and `-fmt.sh` on the binary.
3. **In parallel, three agents on branches from step 2, each owning its files:**
   - **(a) Tests and CI.** Drop the tests' `NETSMITH_RESET` (a `sed`), delete the tests marked for deletion, and update `ci-changes`, `ci-changes-test`, `ci-kicad-tests`, `ci-test-slices` and `ci-recipe-slices` (3.5). It owns `scripts/ci-*`.
   - **(b) The guide's runner and the chapters it runs.** `guide.rs`, `docs/LANGUAGE.md`, `docs/language/*` and `crates/netsmith-tools/{build.rs, tests/project.rs}` (3.6). Chapter 28 is split by std module over this agent's sub-steps. It owns `docs/language/`.
   - **(c) Prose and the editor.** MIGRATING, the ADRs, the glossary, DESIGN-RULES, README, PIPELINE, AGENTS.md, the spec's README and status column, the skills (3.6, 3.7), and the editor's words and `cli.mjs` (3.8). It owns `docs/` other than `docs/language/`, and `.agents/`. The command table's rows (`27-commands.md`) are (b)'s file. (c) sends its rows.

   The drafts of (b) and (c) are written from the start of section 2, on branches that never merge to main, and are rebased onto step 2 when it lands. They are the longest tasks and depend on nothing but the spec and the new std.
4. **Serial: the merge and the proof.**
   - Merge (a), (b) and (c) into `switch`, and run CI's full run on it.
   - Run `scripts/fab-witness <main> <switch>` and paste its list of changed files.
   - Run `reproduce.rs` and `scripts/reproductions` (no change).
   - Squash-merge with the title `feat!: the language is the spec's: the reset road is the default, and the examples, std and the guide move to it`.

### 7.3 PR 2

1. **The moves** (section 4's list), so the deletes leave no survivor without a home.
2. **The deletes, crate by crate,** with `cargo check --workspace` between them.
3. **The proof.** `scripts/fab-witness <PR 1> <PR 2>` says `same`, and CI passes on the full run.

---

## 8. What is out of scope

- **P2's grammar and the end of `kicad.toml`.** The physical file's new form, its vocabulary in std and page 13's cut of `kicad.toml` come after this switch, with `physical-model-audit.md`'s order.
- **The GAPS rows that do not block** (owner question 3). They stay listed in `std/GAPS.md` and are open issues.
- **The showcase ports** (#467 to #470). They are written in the new language when they are taken up.

---

## 9. The owner's questions

1. **Panels at the switch (syntax).** `panel LedPanel { .cell: LedTile ... }` is circuit syntax of the old language. The new parser rejects it, and the `led_panel` port has no panel. P2 4.6 puts the panel in the physical file, `.panel: VCutPanel { .columns &= 3; .rows &= 2; .rail &= 5mm }`, and calls it frozen. std-next already has `VCutPanel` as an interface of today's figures.
   - **(a)** The bridge (C1) reads P2 4.6's `.panel` member in the old-form physical file and hands `netsmith-fab`'s panel code the same geometry. This is S to M work. It adds one member form to the old physical file, the one P2 already chose.
   - **(b)** The release has no panels. `led_panel` fabs one tile, and MIGRATING says panels come back with P2.
   - **Recommendation: (a).** It keeps a working feature for the cost of one member, and it is P2's own form, so P2 changes nothing when it is built.
2. **The guide (product scope).** The guide has 21,800 lines and 656 runnable blocks. The spec documents the same language in 2,743 tested lines.
   - **(a)** The language chapters are replaced by the spec's pages. The guide keeps the tutorial (a rewritten chapter 02), the use of std (19 to 22 folded into 28), the physical file (23), projects (26), commands (27) and the standard library (28, 29). That is about 10,000 lines of rewrite, mostly chapter 28.
   - **(b)** Every chapter is rewritten in the new language, keeping the guide's teaching order beside the spec. That is about 20,000 lines, and two documents of one language.
   - **Recommendation: (a)**, with section 3.6's table. The spec's pages then need a reader's polish (their status lines and "Changes from today" sections leave them in PR 1). A spec page that is too terse to learn from gets a worked example in the tutorial, not a second chapter.
3. **What the release may ship without (product scope).** Before PR 1 the reset road lacks some features. The recommendation for each:

   | Feature | Recommendation |
   |---|---|
   | the physical file (C1) | **block** the switch |
   | the lock everywhere (B) | **block** |
   | std embedded (A1) | **block** |
   | the formatter (D1) | **block**: agents and CI rely on one layout |
   | copper narrower than its current: the buck's catch diode, GAPS step 7 | **block**: a safety regression. Closed on 2026-12-25 by page 07 4.2.10 (R5) |
   | height checks that cannot fail for want of a catalog height (G, R5) | done: P3's part facts (items 59 to 64) |
   | the editor's go to definition, hover and outline (E) | **block**: the editor is the product's face |
   | the power tree and the system view (E) | ship without, as an issue each |
   | solved values in the editor (E) | ship without, as an issue |
   | swap to a nearby row, and the `board swap` command (E) | ship without: it waits for resolve to list the nearby rows |
   | the linter's `redundant` rule (D2) | ship without, as an issue |
   | the environment judging of `fab` (`fab_environment.rs`, which returns early on the reset road) | ship without, if page 14's checks cover the examples' environments. Otherwise block |
   | GAPS rows that only lose a note or a looser bound (the GND of `two_boards` sized 9.5 mA loose, the I2C lines, the TPS55288's quiescent current) | ship without |

   **Recommendation:** the table as written. A release must not fab a board less safely than 0.12.0, and may lack a view.
