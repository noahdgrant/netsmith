# P1 The physical side: an overview

Status: **Draft for the owner's review, 2026-12-22; nothing here is decided beyond section 7.1 of physical-what-is-needed.md and the audit's questions 1–4.** Every point the draft settles on its own is logged in `docs/research/physical-decisions-log.md`. Every point it leaves to the owner is marked **Open:** where it appears, and collected with its options in [questions.md](questions.md).

## 1. What this part of the spec is

The language spec (pages 01 to 14) ends with a solved design: every part picked, every net named, every relation holding. The physical side is everything between that design and a fab package: where the parts go, what copper joins them, and what the board house gets.

It follows `docs/research/physical-what-is-needed.md` (the needs, and the owner's decisions in its section 7.1) and `docs/research/physical-model-audit.md` (the inventory, and the owner's answers to its questions 1 to 4). Its pages use the language spec's grammar and its terms (`docs/glossary/`).

| Page | What |
|---|---|
| [P1](01-overview.md) | This page: who writes which file, the board's frame, the pages |
| [P2](02-the-physical-file.md) | The physical file: the case, holes, keepouts, height limits, placement windows, distances, faces, the panel, waivers |
| [P3](03-part-and-net-facts.md) | What the circuit states for the physical side: a part's height, standoff, pin protrusion and turn step, its datasheet layout guidelines, and a net's routing requirements |
| [P4](04-the-layout-file.md) | The layout file `<stem>.pcb.toml`: poses, locks, one label entry, the seed |
| [P5](05-the-routes-file.md) | The routes file `<stem>.routes.toml` and the caches |
| [P6](06-module-layout.md) | A module's layout: the module frame and group placement. Specified now, built after regeneration works (owner decision 4) |
| [P7](07-stage-contracts.md) | The stages place, route and fab: inputs, outputs, promises; the staged board types; one connectivity model |
| [P8](08-kicad.md) | KiCad import and export: what survives a round trip |
| [questions](questions.md) | Every open point, numbered, with options and a recommendation |

## 2. The rule of the files

**A person states only what the tool cannot know:** the circuit, the product's mechanical facts, and the decisions that override the tool. Everything else is output or cache.

**One kind of writer per file.** A file is either a source, which people write, or a tool's file, which only the tools write (on a person's command, through `netsmith` or the editor). No file has both.

| File | Kind | Written by | Holds |
|---|---|---|---|
| `<stem>.nsm` | **S**tated | people | The circuit; each part's own facts (P3); each net's routing requirements (P3) |
| `<stem>.physical.nsm` | **S**tated | people; the editor only appends a statement the person asked for | What the product requires (P2) |
| `netsmith.toml` | **S**tated | people | The project, orders, models and policy (`guidelines`, `constraints`, `pins`, `lock`), and the stages' budgets (P7) |
| `footprints/<package>.kicad_mod` | **S**tated | people | Only a land pattern netsmith cannot generate (page 13 §4.6) |
| `<stem>.pcb.toml` | **O**verride | tools | Poses, locks, one label entry, the seed (P4). A pose is output until someone locks it |
| `<stem>.routes.toml` | **O**verride | tools | Imported or hand copper, with locks (P5) |
| `<stem>.lock.toml` | **D**erived, frozen | tools | Picks, pins, designators, footprint hashes (page 13) |
| `<stem>.design.json` | **D**erived | tools | A snapshot for review; its first line says it is generated |
| `.netsmith/` | **C**ache | tools | The router's copper and the placed board, never committed (P5) |

1. **A tool never writes a source,** except that the editor may append to the physical file a statement the person asked for ("require here", a drawn keepout), written as a person would write it, at the end of the board's block. It never rewrites or removes a line.
2. **A person changes a tool's file through `netsmith` or the editor,** which read and write it the same way. A hand edit is read, but the next tool write may reorder it.
3. **A stage never writes a committed file as a side effect.** `board build` and `board fab` write the pick lock (page 13) and the caches; they never write the layout or routes file.
4. **`kicad.toml` is cut** (page 13 §4.6), with `layout "MPN" for`, and with every key the layout file held that P4 does not list.

## 3. The board's frame

One frame serves every file and every stage, and this section is the one place it is stated (the audit's question 2, answer (a)).

1. **The origin is the top left corner of the outline** (of the box round a polygon outline). **x grows to the right and y downward,** as the board is seen from above its top face. Lengths are in millimetres in files and `Length` values in `.nsm`.
2. **A turn is counterclockwise as seen from above**, in degrees from 0 up to (not including) 360.
3. **A part on the bottom face is its footprint mirrored left to right, then turned, then moved.** A footprint point `(x, y)` goes to `(-x, y)` on the bottom face, then to `(x cos t + y sin t, -x sin t + y cos t)` for a turn `t`, then is moved by the place.
4. **Two points of a part are measured, for two purposes:**
   - **a requirement measures the part's body** (`.place.x`, `.left`, ...; P2): the outline its footprint draws on the fabrication layer, else its courtyard, after the part is turned. Drawings measure bodies;
   - **the layout file and the routes file measure the footprint's origin** (P4), as KiCad does.

   The distance between the two is a fixed offset for a part on one face and at one turn. `board fab` prints it for every part, and `--format json` gives it.
5. **A copper layer has one id** (P7 §4). Files spell it `top`, `inner1` ... `innerN`, `bottom`. KiCad's names (`F.Cu`, `In1.Cu`) appear only in the KiCad exporter and importer (P8). **Open:** the spelling of a layer in `.nsm` (question 27).

## 4. The staged board

The board passes through three types, each the one before with more filled in (P7):

- **`Designed`:** parts with footprints, nets with their intent, the outline, areas, the process.
- **`Placed`:** `Designed` and a pose for every part.
- **`Routed`:** `Placed` and copper on every net.

The layout file is an edit applied to a `Placed` board, and the routes file one applied to a `Routed` board. KiCad's file is an output and an import, never the way one stage hands a board to the next.

## 5. What is not here

- **The members of `Process`** (the design rules and the stackup; page 12 §2). They come with the board model's rework, on a page of their own.
- **The commands.** They merge to about 30 after the board model's rework (owner decision 6). The pages name a command only where a file needs a writer.
- **The editor's views.** P2 and P4 say what it may write.
- **The 3D scene and the case-fit check** (ADR 0109). They are kept and reworked with the model (owner decision 5); this draft states only the case model's line in the physical file (P2).

## 6. How the pages are tested

The language pages are tested by parsing their `nsm` examples (`crates/netsmith-syntax/tests/spec_examples.rs`, which reads `docs/spec/*.md`). The examples in this folder use statements the reset parser does not have yet, so that test does not read this folder. When the owner accepts a page, its grammar goes into the parser and the test is pointed at the folder.
