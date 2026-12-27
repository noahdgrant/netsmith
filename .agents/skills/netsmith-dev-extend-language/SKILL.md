---
name: netsmith-dev-extend-language
description: Add or change a language construct in netsmith, from the parser through the checker, solver, design stage and exporters, with tests at each stage and the spec updated. Use when a change adds syntax, a check, a solver rule, or a std definition.
---

# Extend the language

Entry point: `AGENTS.md`. First settle the design with the user (`netsmith-dev-decision`). Do not start code for a language-design choice that is unanswered.

## Start from the spec

The spec (`docs/spec/`, one page for each construct) is the language. Write the change there first: the construct's meaning, its syntax, an example, its rules, and a row in the page's _Errors_ table for every refusal, with the message the user will see. Code that does something the spec does not say is a bug in one of them. Ask first whether the change is the language at all: a rule about parts or circuits belongs in std, written in the language (`DESIGN-RULES.md`, "Rust knows electricity and graphs, std knows parts and circuits"), and only what std cannot say is a construct.

## Order of work

Work from the front of the pipeline (`docs/PIPELINE.md`). Finish and test each stage before the next.

1. `crates/netsmith-syntax`: lexer, parser, syntax tree, the formatter (`format.rs`) and the printer. A construct prints back to the source it came from, and `netsmith project fmt` formats it.
2. `crates/netsmith-semantics`: the checker, from the syntax trees of a project to a typed `Program` with every error found without building a board. Names and imports (`scope.rs`, `imports.rs`), members and types, relations, joins and chains, pin and order tables, offers, checks and questions each have their file. Each error has a code `NN-rule`, the page and the rule, a constant of its area file, and its message is the third column of the page's _Errors_ row word for word (`diag.rs`).
3. `crates/netsmith-elaborate`: one board of the program, with type arguments and providers put in, to the tables the solver reads.
4. `crates/netsmith-resolve`: the solver and the judge. It picks providers, group counts, offer pins and rows so that every relation holds over every value of its ranges, runs the DC analysis, and judges the checks (ADR 0150). Catalog rows are std's `catalogs/` and the project's, in page 08's format.
5. `crates/netsmith-realize`: the design stage, from a resolved board to the `netsmith_core::Design` that the placer, the router and the exporters read.
6. `crates/netsmith-pipeline` (`stages.rs`, `outcome_with`) drives the stages, reads std (`std_lib.rs`) and the project's files (`sources.rs`) and the physical file (`physical.rs`), and keeps the lock (`pick_lock.rs`, with `pick_lock/refresh.rs` for `project lock`). After it, the exporters (`netsmith-kicad`, `netsmith-pcb`, `netsmith-fab`, `netsmith-view`), the editor (`netsmith-editor`, `crates/netsmith-workspace/src/`) if it shows the construct, `netsmith-fabricate`, `netsmith-tools` and `netsmith-cli`. The linter (`netsmith-lint`) reads the syntax tree and the checked program.

Tests live in each crate's `tests/`, one file for each spec page in the checker's (`p04_relations.rs`). Add a test for the behaviour and one for each message, asserting that it names the numbers and the members. `crates/netsmith-semantics/tests/rules_tables.rs` fails until every row of every _Errors_ table has an owning test, and `spec_examples.rs` checks every `nsm` block of the spec.

## Rules the language keeps

- One correct way to say a thing. Remove the redundant construct or add a better one, never a second spelling.
- Statement order never matters.
- std states only what is always true and names no CAD tool. Rust never names a std type or member: std passes the type to a question (`board(Environment)`), and the answer has that type.
- A module is set through its ports and its declared values. A join reaches the ports a module declares; a relation reaches any member at any depth.
- Only a board names nets.
- Do not change behaviour that contradicts the spec or an ADR. Report the contradiction.

## Adding a std definition

Put it in `std/**.nsm` with `///` docs that state the source of every number (a datasheet, its section and page). A new `part` states its designator letters (`.designator &= "R"`, IEEE 315 and ASME Y14.44 usage) and its pin and order tables, every row with its `source`. A family too large for an order table is a catalog file in `std/catalogs/` (page 08). List the definition in the guide's chapter on the standard library (`docs/language/08-the-standard-library.md`); the guide test fails until you do. Add a board that uses it to the tests of `netsmith-realize`, and run `netsmith project lint` on std: it lints clean.

A member added to a std generic or interface, or to every part, breaks a project that declared the same name itself: a provider of the generic, or a use's block (`.load: Rail { .burst: Time }`), is refused as declaring it twice. Such a pull request has `!` in its title and an entry under _Unreleased_ in `docs/MIGRATING.md` that names the definition, the member and the line to delete, even when the member is `optional` (AGENTS.md, ADR 0134). A new definition breaks nothing.

## Update the documents

- The spec page of the construct, its example and its _Errors_ row, in the same pull request as the code.
- `docs/language/` only for what is not the language: the standard parts, the physical file, projects, the commands. Examples marked `nsm` are run by `crates/netsmith-tools/tests/guide.rs`. Run `GUIDE_BLESS=1 cargo test -p netsmith-tools --test main guide::` to refresh message blocks, then read the diff.
- `docs/glossary/<first letter>.md` for new terms (`GLOSSARY.md` is its index), `docs/DESIGN-RULES.md` for a design rule, a GitHub issue for what stays open, an ADR when the choice is hard to reverse.
- A change that makes source that worked on the last release an error: `!` in the title and a `docs/MIGRATING.md` entry with the error, the old and the new spelling.

## Finish

Run the gates in `netsmith-dev-verify`. Report what you decided, what you left open, and anything unverified.
