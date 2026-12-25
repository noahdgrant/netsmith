---
status: accepted
---

# The language is the spec in `docs/spec/`, and the old one is gone with no legacy road

The owner decided on 2026-12-24 (`docs/research/checker-open-questions.md`, "The owner's answers, 2026-12-24") that the move to the rebuilt language is one breaking release, a clean cut. This ADR records that decision and what follows from it. It meets test 1 (every user's source, std and the lock change) and test 3 (it rejects a legacy road, which someone will propose again).

**The decision.** From 0.13.0 netsmith reads one language, the one `docs/spec/` defines, page by page: values (01), members and groups (02), enums (03), relations (04), joins (05), definitions (06), pin tables, the DC statement and order codes (07), pin functions (07b), catalogs (08), `check` (09), questions about the circuit (10), functions (11), the built-in members (12), imports and files (13), and cases and time (14), with the process of P9 and the part facts of P3. The spec is the language's one document. The guide teaches how to use netsmith and its standard library, and points to the spec for what the language says; it does not restate the language. The standard library is written in the spec's language (`std/`), and so are the examples.

The language of 0.12.0 and before is gone in the same release. No flag, setting or environment variable reads it, and there is no `--legacy`. A source in it stops at its first error, which says so and names `docs/MIGRATING.md`. A lock of 0.12 is converted once, by `netsmith project lock --update`, and is read for nothing else. The release that changes the default is one pull request; the old checker, solver and `std/` are deleted in the pull request after it, which changes no output (`scripts/fab-witness` says `same`).

**Why.** Two languages in one binary would be two places for every fact (ADR 0001): two std trees, two catalog formats, two locks, two sets of messages, and every fix made twice or made once and drifting. The old language's rules lived in Rust under std's names (about 15,000 lines of circuit rules), which is what the rebuild removes; keeping it reachable keeps that code alive. A clean cut also gives users one thing to do. 0.12.0 stays installable for a board that cannot move yet, and MIGRATING lists every construct with its replacement.

**Rejected.**
- **A `--legacy` road for a release or two.** Every command, the editor and the MCP server would need both roads, and the tests both std trees. A road nobody uses by default stops being tested in practice, and its removal is then a second breaking release.
- **A converter from the old source to the new.** Most changes are mechanical, but the ones that matter are not (a `tie` becomes a `check` with a message, a CSV catalog of one row becomes an order table in the part, a `scenario` becomes a `case`). A converter would write plausible code that a person must still review line by line, which is the rewrite.
- **Keeping the guide's language chapters beside the spec.** That is two documents of one language, about 20,000 lines, and they would disagree within a month.

**What it replaces.** The ADRs whose subject is a construct the spec now defines are `superseded by ADR-0156`, each with the spec page that replaces it named under its title: 0005, 0007, 0010, 0014, 0018, 0022, 0024, 0028, 0042, 0047, 0051, 0054, 0055, 0058, 0064, 0065, 0068, 0071, 0074, 0078, 0086, 0098, 0099, 0101, 0102, 0103, 0113 (the chain across a rail), 0115 to 0130, 0135 and 0148. Each was checked against its page; the spec reverses none of them without the owner, since every page was accepted by the owner. The physical ADRs (0029, 0032, 0040, 0045, 0048, 0132) stand: the physical file, the layout file and the routes file keep their form until P2 is built, and the build reads the physical file into the new circuit with a bridge that refuses what it does not read.

**The cost.** Every project must be rewritten before it builds on 0.13.0, and a project that needs a feature the new road lacks stays on 0.12.0 until it comes back (the editor's power tree, system view and swap, the linter's `redundant` rule; each is an issue). Picks and net widths may move with no change of source, since std's rules and the DC analysis now decide them; `project lock --check` shows the picks. Messages are new words, so scripts that match message text break.

**Left open.** The physical file's new grammar (P2) and the cut of `std/kicad.toml` (page 13) come in later releases, each with its own MIGRATING entry.
