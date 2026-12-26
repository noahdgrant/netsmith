# The netsmith language

This folder is the language netsmith reads, one page per construct. It is the language's one document: the guide (`docs/LANGUAGE.md`, `docs/language/`) teaches how to use netsmith and its standard library, and points here for what the language says. The language of netsmith 0.12 and before is gone, with no road that reads it; `docs/MIGRATING.md` ("The language is the spec's") says how to move a project, and ADR 0156 why the cut was clean. `docs/research/language-reset-audit.md` says why the language was rebuilt, what it kept and what it cut.

## A page

Each page covers one construct and has four parts:

- what the construct means;
- its syntax;
- one complete example;
- its rules, each with the message you get when you break it.

A page is short: the whole spec is under 3,000 lines. A page changes only with the owner's acceptance, and language-design choices are the owner's. A page's examples are tested (`crates/netsmith-syntax/tests/spec_examples.rs`, `crates/netsmith-semantics/tests/spec_examples.rs`).

The standard library (`std/`) is written in it. A rule of std that the spec cannot say is a gap of the spec, listed in `std/GAPS.md`.

## The pages, in order

| Page | Construct | Status |
|---|---|---|
| [01](01-values.md) | Values: numbers, units, ranges, tolerances | accepted 2026-12-21; implemented in 0.13.0 |
| [02](02-members.md) | Members and paths, groups | accepted 2026-12-21; implemented in 0.13.0 |
| [03](03-enums.md) | Enums, with data on a variant | accepted 2026-12-21; implemented in 0.13.0 |
| [04](04-relations.md) | Relations: `&=`, `==`, `<=`, `>=`, `?=`, `optional` | accepted 2026-12-21; implemented in 0.13.0 |
| [05](05-connections.md) | Connections: `~` and `~>`, and what a net is | accepted 2026-12-21; implemented in 0.13.0 |
| [06](06-definitions.md) | Definitions: `part`, `interface`, `generic`, `module`, `board`, `system` | accepted 2026-12-21; implemented in 0.13.0 |
| [07](07-pin-tables.md) | Pin tables, the DC statement and a part's order codes | accepted 2026-12-21; implemented in 0.13.0 |
| [07b](07b-pin-functions.md) | Pin functions: peripherals, shared hardware, pins by capability, bus ends | accepted 2026-12-21; implemented in 0.13.0 |
| [08](08-catalogs.md) | Catalogs: families the solver picks from | accepted 2026-12-21; implemented in 0.13.0 |
| [09](09-check.md) | `check` | accepted 2026-12-21; implemented in 0.13.0 |
| [10](10-circuit-questions.md) | Questions about the circuit, sets and aggregates | accepted 2026-12-21; implemented in 0.13.0 |
| [11](11-functions.md) | Functions and conditionals | accepted 2026-12-21; implemented in 0.13.0 |
| [12](12-built-ins.md) | What the tools read: built-in members | accepted 2026-12-21; implemented in 0.13.0 |
| [13](13-imports-and-files.md) | Imports and files | accepted 2026-12-21; implemented in 0.13.0 |
| [14](14-cases-and-time.md) | Cases and time: scenarios, power-up order, corners | accepted 2026-12-21; implemented in 0.13.0 |
| [proof](proof/README.md) | The std proof: `Rail`, `Capacitor`, `Buck`, `I2cPullups` and the environment in the spec's language, and the gaps it found | gaps decided 2026-12-21; the proof became `std/` in 0.13.0 |

## The physical side

What lies between a solved design and a fab package: the physical file, the facts the circuit states for placing and routing, the layout and routes files, a module's layout, the stages' contracts and the KiCad edge. It starts at [physical/01-overview.md](physical/01-overview.md). These pages are drafts. In 0.13.0 the physical file, the layout file and the routes file keep the form of 0.12, which the guide's chapter on the shape of a board describes, and the build reads the physical file into the new circuit; P3's part facts (`.height`, `.standoff`, `.pin_protrusion`) and P9's process are built.

| Page | What | Status |
|---|---|---|
| [P1](physical/01-overview.md) | Who writes which file, the board's frame, the staged board | draft 2026-12-22 |
| [P2](physical/02-the-physical-file.md) | The physical file | draft 2026-12-22 |
| [P3](physical/03-part-and-net-facts.md) | Part facts and net intent | draft 2026-12-22; its part facts implemented in 0.13.0 |
| [P4](physical/04-the-layout-file.md) | The layout file | draft 2026-12-22 |
| [P5](physical/05-the-routes-file.md) | The routes file and the caches | draft 2026-12-22 |
| [P6](physical/06-module-layout.md) | A module's layout (specified now, built later) | draft 2026-12-22 |
| [P7](physical/07-stage-contracts.md) | The stages: place, route, fab | draft 2026-12-22 |
| [P8](physical/08-kicad.md) | KiCad import and export | draft 2026-12-22 |
| [P9](physical/09-the-process.md) | The process: the design rules and the stackup | draft 2026-12-24; implemented in 0.13.0 |
| [questions](physical/questions.md) | The open points, with options and a recommendation each | for the owner |
