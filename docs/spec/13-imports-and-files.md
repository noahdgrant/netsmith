# 13 Imports and files

Status: accepted by the owner on 2026-12-21.

## 1. What this page is

How source is split into files and found:

- the module a file is;
- `import`;
- what every file knows without an import;
- which providers a generic member may be picked from;
- comments;
- the files a project keeps beside its source, and which of them the language reads.

The formats of the physical and layout files come with the layout spec, after the language.

## 2. Syntax

```nsm
//! Power stages.                                  // the file's doc comment, first in the file

import std::parts::passive::Capacitor              // one name
import std::sources::Rail
import std::parts::passive::{Resistor, Led}        // several names from one module
import src::sensors::Thermistor                    // a file of the project
import shared::env::Lab                            // a dependency, by its name in netsmith.toml

/// A rail with a bypass capacitor across it.      // the doc comment of what follows
module Bypassed {
    .rail: Rail                                    // a plain comment
    .cap: Capacitor { .capacitance &= 100nF +/- 20% }
    .rail.pos ~> .cap ~> .rail.neg
}
```

## 3. An example

A project:

```text
blink/
  netsmith.toml          the manifest
  src/
    main.nsm             module src::main: the board
    main.lock.toml       written by the tool: the picks and the pin assignment
    power.nsm            module src::power
  catalogs/
    resistor.csv         only if std lacks a row: rows added to std's resistor catalog,
                         with their supplier codes (page 08)
  footprints/
    ODD-PKG.kicad_mod    only for a package netsmith cannot generate
```

```nsm
// src/main.nsm
import std::sources::Rail
import std::parts::passive::Led
import std::regulators::BuckConverter
import src::power::Bypassed
import shared::env::Lab

board Blink {
    .env: Lab { .temperature &= -20degC..60degC }
    .vin: Rail { .voltage &= 12V +/- 10% }
    .reg: BuckConverter { .vout.voltage &= 3.3V +/- 3% }   // the solver picks a provider
    .filter: Bypassed
    .vin ~ .reg.vin
    .reg.vout ~ .filter.rail
}
```

`.reg` is a generic member. The solver picks any provider of `BuckConverter` in std, in the project or in a dependency, ranked by the lock and then the project's preferred list (4.4). The file imports none of them.

## 4. Rules

### 4.1 Files and modules

1. **A file is a module,** named by its path: `src/power.nsm` is `src::power`, std's `parts/passive.nsm` is `std::parts::passive`, and a dependency's files start with the dependency's name. A file name is lower case with underscores.
2. **A file holds definitions, enums and functions** (pages 03, 06 and 11), in any order. Their names are unique in the module.
3. **The text of a file is UTF-8.** Outside text values and comments it is ASCII (page 01).
4. **Every definition is public.** Any file may import it.
5. **A message names a line of the file it is about as `(line 9)`,** and a line of another file with the file: `(src/power.nsm line 9)`.

### 4.2 Imports

1. **An import names a module and one or more of its names:** `import std::parts::passive::{Resistor, Led}`. There is no import of a whole module and no `*`.
2. **A name is imported once,** and may not be a name the file defines.
3. **A type is written as its bare name** where it is used. `std::parts::passive::Resistor` in a declaration is an error that says to import it.
4. **Imports may form a cycle:** two files may import from each other. Order does not matter, in a file or between files. A definition that contains itself through its members is still an error (page 06).
5. **An import is used when the file writes the name.** The linter reports one that is not used as `lint.unused_import`, a warning. A provider of a generic needs no import (4.4), so an import is never used for its providers alone.

### 4.3 What every file knows

1. **The built-ins are known everywhere, without an import:**
   - the value types, `Text` and `Bool` (page 01);
   - `Pin` and the pin kinds (page 07);
   - the built-in members, `AssemblyMode`, `PartKind` and `Process` (page 12);
   - the built-in functions and questions (pages 10 and 11).
2. **Nothing of std is known without an import**. `Rail`, `Resistor` and `Environment` are imported like any definition.

### 4.4 Which providers a generic member is picked from

1. **A member of a generic type may be picked from every provider the project can see:** its own files, its dependencies and std. The file does not import them.
2. **A board limits the choice by narrowing:** to one provider by its type (`.reg: Buck<Tps62130>`), and then to rows by that provider's columns (`.reg.ic.manufacturer &= "TI"`), as for any pick. Through a member of the generic type, a path reaches only the generic's members (page 06).
3. **Providers are ranked by the lock first,** which keeps the provider it holds while it still works, **then by the project's preferred list, then by the order std and the project list them.** The solver takes the first that works.

### 4.5 Comments

1. **`//` starts a comment** to the end of the line. There are no block comments.
2. **`///` is the doc comment** of the definition, member, variant or function on the next line. Several lines make one comment. On a variant with data it is the variant's source (page 03).
3. **`//!` is the doc comment of the file,** before anything else in it.
4. **`// lint: off rule` turns a linter rule off for its line.** It is a comment for the linter, not part of the language. At the end of a line it turns the rule off on that line, and alone on a line it turns it off on the line below. Several rules are separated by commas or spaces. The rules are `unused_import` (4.2.5) and `unused_definition` (page 06). A word that names no rule is refused, so a misspelt rule is never ignored in silence.

### 4.6 The files of a project

| File | Written by | Read by the language | What it is |
|---|---|---|---|
| `netsmith.toml` | people | yes | The manifest: the top-level files, the dependencies, the folder of catalogs, the project's preference (page 08), `warnings` (page 09) |
| `src/**/*.nsm` | people | yes | The source |
| `catalogs/<family>.csv` | people and `netsmith catalog add` | yes | Rows added to the family of that name, with their supplier codes (page 08). At most one file per family |
| `footprints/<package>.kicad_mod` | people | no | The footprint of a package netsmith cannot generate |
| `<stem>.lock.toml` | the tool, committed | yes | Beside each source: the picks (page 08) and the pin assignment (page 07b), kept from build to build |
| `<stem>.physical.nsm` and the layout files | people and the tool | no | Placement, outline, copper: the layout spec |
| `<stem>.design.json` | the tool, committed | no | What the design stage hands the placer, kept to review changes |

1. **A part is drawn and placed from its own members,** with no mapping file:
   - **its symbol from `.kind` and its pin table** (page 12): the glyph of a resistor or a diode, or a box with an IC's pins;
   - **its footprint from `.package`:** a standard package name (`0603`, `SOT-23-5`, `QFN-32-EP-5x5`) is generated, and any other name is the file `footprints/<package>.kicad_mod`, whose pads are named as the pin table's pads. A package that is neither is an error.
   KiCad's names appear only in the exporter.
2. **The manifest gives no defaults to the design.** Today's `environment` and `assembly` keys are cut: a board declares its environment, and a part's assembly is `?=` (page 12). A design reads the same with any manifest.
3. **The lock records; it does not decide.** A build keeps a pick or a pin while it still works. A pick that no longer works is picked again, and the build says so; `--locked` makes that an error.

### 4.7 The layout of a file

The formatter (`netsmith project fmt`) writes one layout, the house style. It changes nothing a file says: the formatted file parses to the same tree, with the same comments, and formatting it again changes nothing. A file that does not parse is not formatted.

1. **The line breaks are the author's.** A newline ends a statement (page 01), so the formatter joins no lines and breaks none.
2. **Four spaces of indent for each `{`.** A line that continues a statement (inside `( )` or `[ ]`, or one that begins with an operator, `else`, `then`, `from`, `in`, `and` or `or`) keeps its indent relative to the statement's first line, and is indented at least four more. A header aligned under its `(` stays aligned:
   ```text
   order (.mpn, .manufacturer, .resistance, .max_power, .package,
          .temp_min, .temp_max)
   ```
3. **One space between tokens, or none, as written,** but always one around `~`, `~>`, `&=`, `?=`, `==`, `!=`, `<=`, `>=`, `=>` and `+/-`, after `,`, `;` and `:`, and before `{`; and none after `(` or `[`, before `)`, `]`, `,`, `;` or `:`, or around `::`. Inside braces on one line the spaces are as written: a block is `{ .voltage &= 5V }`, a set `{.p1, .p2}`. A space before a `.` that follows a name, and the spaces around `..`, mean something (`except { .gnd .vdd }`, a row's `..250mV`), and are kept as written.
4. **The rows of a pin table and of an order table are aligned in columns,** one space apart, over the rows not parted by a blank line (a comment's line between rows does not part them). A pin row's columns are the pin, the kind, the name, the pads and the facts; an order row's are each value, its `source` and each supplier code. A column is as wide as its widest cell among the rows that have a cell after it, so a row with many pads and no facts does not widen the pads.
5. **Comments at the ends of consecutive lines are aligned:** at the column of the first, or two spaces after the longest code if that is further. A comment's text is kept, with its trailing spaces dropped.
6. **At most one blank line in a row,** none at the start or the end of a block or of the file, and one after the file's `//!` lines, after the imports and after a definition.
7. **The imports stay in the order written.**

### Errors

| Error | Example | Message |
|---|---|---|
| An unknown module | `import src::powr::Bypassed` | `` there is no module `src::powr`; did you mean `src::power`? `` |
| An unknown name | `import std::parts::passive::Resistors` | `` `std::parts::passive` has no `Resistors`; did you mean `Resistor`? `` |
| A name imported twice | `import a::X` and `import b::X` | `` `X` is already imported from `a` (line 2) `` |
| A path where a type goes | `.r: std::parts::passive::Resistor` | `` import Resistor, then write `.r: Resistor` `` |
| A name not in scope | `.r: Resistor` with no import | `` `Resistor` is not imported; it is in `std::parts::passive` `` |
| A doc comment that documents nothing | `///` before a blank line | `a doc comment goes on the line before what it documents` |
| A package with no footprint | `.package &= "ODD-PKG"` and no file | `` netsmith cannot generate "ODD-PKG"; add footprints/ODD-PKG.kicad_mod `` |
| Two files for one family | `catalogs/resistor.csv` and `more/resistor.csv` | `` the resistor family has two project files; keep one `` |
| A cut manifest key | `environment = "std::env::Environment"` | `` netsmith.toml: `environment` is gone; declare the environment in the board (.env: Environment) `` |

## 5. What is not here

- **The formats of the lock, the physical file and the layout files,** and the package names netsmith generates. The lock's format is the tool's; the others come with the layout spec.
- **The manifest's keys for the placer, the router and the fab package.** These are settings of the tools, not of the language.
- **Power-up sequences, reverse-current scenarios and named corners.** These are on page 14.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| A generic is picked from the providers "in scope through imports", and an import used by no name brings an IC into scope | Every provider the project can see; a board narrows | An import says which names a file writes, and nothing else |
| The pin file, beside the lock | One lock per source, with picks and pins | One file the tool keeps |
| `environment` and `assembly` in the manifest | Cut | `?=` is the only default (page 04), and a design does not change with its manifest |
| `guidelines` and `--strict` | `warnings` (page 09) | |
| `offers/<supplier>.csv`, keyed by `.mpn` | Supplier columns in the part's row (page 08) | One place per part |
| `kicad.toml`: a (kind, package) pair to a symbol, a footprint and pin names; std's is 881 lines | Cut: the symbol from `.kind` and the pin table, the footprint from `.package` | netsmith draws every symbol and generates every footprint already (ADR 0097) |
| `import` of one name or a list | The same | |
| Modules `src::...` and `std::...`, and dependencies by name | The same | |

## 7. The owner's choices

Decided on 2026-12-21.

1. **A generic member is picked from every provider the project can see:** its files, its dependencies and std, ranked by the project's preference and limited by narrowing.
2. **There is no prelude.** Only the built-ins are known without an import.
3. **The tool keeps one lock per source,** with the picks and the pin assignment. Page 07b takes this.
4. **Every definition is public.**
5. **One CSV per family, with the supplier codes in each row.** The offers files are cut (page 08).
6. **`kicad.toml` is cut.** A part's symbol comes from `.kind` and its pin table, and its footprint from `.package`, generated or from `footprints/<package>.kicad_mod`.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **Providers are ranked by the lock, then the project's preferred list, then the program's order.**
