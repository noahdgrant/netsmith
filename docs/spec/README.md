# The netsmith language: the spec of the reset

This folder holds the spec of the next netsmith language, written one page per construct. `docs/research/language-reset-audit.md` says why the language is being reset, what it keeps and what it cuts, and lists the owner's decisions. Until the rebuild replaces it, the language that netsmith reads is the one in `docs/LANGUAGE.md` and `docs/language/`. Nothing in this folder is implemented yet.

## A page

Each page covers one construct and has four parts:

- what the construct means;
- its syntax;
- one complete example;
- its rules, each with the message you get when you break it.

A page is short. The whole spec aims for under 3,000 lines. A page is reviewed and accepted by the owner before the next one is written. Language-design choices are the owner's.

A page is tested by writing real std definitions in it (`Rail`, `Capacitor`, `I2cPullups`, the environment). A rule that cannot be written in the spec shows a gap in the spec.

## The pages, in order

| Page | Construct | Status |
|---|---|---|
| [01](01-values.md) | Values: numbers, units, ranges, tolerances | accepted 2026-12-21 |
| [02](02-members.md) | Members and paths, groups | accepted 2026-12-21 |
| [03](03-enums.md) | Enums, with data on a variant | accepted 2026-12-21 |
| [04](04-relations.md) | Relations: `&=`, `==`, `<=`, `>=`, `?=`, `optional` | accepted 2026-12-21 |
| [05](05-connections.md) | Connections: `~` and `~>`, and what a net is | accepted 2026-12-21 |
| [06](06-definitions.md) | Definitions: `part`, `interface`, `generic`, `module`, `board`, `system` | accepted 2026-12-21 |
| [07](07-pin-tables.md) | Pin tables, the DC statement and a part's order codes | accepted 2026-12-21 |
| [07b](07b-pin-functions.md) | Pin functions: peripherals, shared hardware, pins by capability, bus ends | accepted 2026-12-21 |
| [08](08-catalogs.md) | Catalogs: families the solver picks from | accepted 2026-12-21 |
| [09](09-check.md) | `check` | accepted 2026-12-21 |
| [10](10-circuit-questions.md) | Questions about the circuit, sets and aggregates | accepted 2026-12-21 |
| [11](11-functions.md) | Functions and conditionals | accepted 2026-12-21 |
| [12](12-built-ins.md) | What the tools read: built-in members | accepted 2026-12-21 |
| [13](13-imports-and-files.md) | Imports and files | accepted 2026-12-21 |
| [14](14-cases-and-time.md) | Cases and time: scenarios, power-up order, corners | accepted 2026-12-21 |
| [proof](proof/README.md) | The std proof: `Rail`, `Capacitor`, `Buck`, `I2cPullups` and the environment in the spec's language, and the gaps it found | gaps decided 2026-12-21 |
