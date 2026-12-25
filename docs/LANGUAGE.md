# The netsmith language

netsmith reads `.nsm` files. A file describes boards: the parts on them, the nets that join the pins, and the requirements the parts must meet. netsmith checks the file, picks real parts that meet the requirements in the worst case, and writes files for KiCad and for a board house.

The language is documented once, in the spec: one page for each construct, with what it means, its syntax, an example and its rules, each with the message you get when you break it. The guide after it keeps what is not the language: a tutorial, how to use the standard library's parts, the physical file, projects, the commands and the list of the standard library.

`netsmith project init` copies both into a project: this page as `docs/netsmith/LANGUAGE.md`, the spec's pages into `docs/netsmith/spec/` and the guide's chapters into `docs/netsmith/language/`. Vocabulary is in `GLOSSARY.md` and the reasons for the design are in `docs/adr/`, in netsmith's source repository.

## The spec

The spec is one file for each construct in `docs/spec/`, in the order below. A test runs its examples.

- [01 Values: numbers, units, ranges, tolerances](spec/01-values.md)
- [02 Members, paths and groups](spec/02-members.md)
- [03 Enums, with data on a variant](spec/03-enums.md)
- [04 Relations: `&=`, `==`, `<=`, `>=`, `?=`, `optional`](spec/04-relations.md)
- [05 Connections: `~` and `~>`, and what a net is](spec/05-connections.md)
- [06 Definitions: `part`, `interface`, `generic`, `module`, `board`, `system`](spec/06-definitions.md)
- [07 Pin tables, the DC statement, and a part's order codes](spec/07-pin-tables.md)
- [07b Pin functions: what a part offers on its pins](spec/07b-pin-functions.md)
- [08 Catalogs: families the solver picks from](spec/08-catalogs.md)
- [09 `check`: a rule with its own message](spec/09-check.md)
- [10 Questions about the circuit, sets and aggregates](spec/10-circuit-questions.md)
- [11 Functions and conditionals](spec/11-functions.md)
- [12 What the tools read: built-in members](spec/12-built-ins.md)
- [13 Imports and files](spec/13-imports-and-files.md)
- [14 Cases and time: scenarios, power-up order, corners](spec/14-cases-and-time.md)

## The guide

The guide is one file for each chapter in `docs/language/`, in the order below. A test reads every one of them and runs their examples.

- [How to read the examples](language/01-how-to-read-the-examples.md)
- [Tutorial: the LED board, from `project init` to `board fab`](language/02-tutorial.md)
- [Standard parts](language/03-standard-parts.md)
- [The shape of a board](language/04-the-shape-of-a-board.md)
- [Panels](language/05-panels.md)
- [Projects and netsmith.toml](language/06-projects-and-netsmith-toml.md)
- [Commands](language/07-commands.md)
- [The standard library](language/08-the-standard-library.md)
