# 13 Imports and files

Status: draft for the owner's review. Section 7 lists the choices that are still open.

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
import std::parts::passive::{Resistor, Led}        // several names from one module
import src::power::Bypassed                        // a file of the project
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
  kicad.toml             the project's own symbols and footprints
  src/
    main.nsm             module src::main: the board
    main.lock.toml       written by the tool: the picks and the pin assignment
    power.nsm            module src::power
  catalogs/
    resistor.csv         rows added to std's resistor catalog (page 08)
  offers/
    lcsc.csv             what a supplier sells the parts as (page 08)
```

```nsm
// src/main.nsm
import std::sources::Rail
import std::parts::passive::Led
import std::regulators::BuckConverter
import src::power::Bypassed

board Blink {
    .env: Lab { .temperature &= -20degC..60degC }
    .vin: Rail { .voltage &= 12V +/- 10% }
    .reg: BuckConverter { .vout.voltage &= 3.3V +/- 3% }   // the solver picks a provider
    .filter: Bypassed
    .vin ~ .reg.vin
    .reg.vout ~ .filter.rail
}
```

`.reg` is a generic member. The solver picks any provider of `BuckConverter` in std, in the project or in a dependency, ranked by the project's preference (page 08). The file imports none of them.

## 4. Rules

### 4.1 Files and modules

1. **A file is a module,** named by its path: `src/power.nsm` is `src::power`, std's `parts/passive.nsm` is `std::parts::passive`, and a dependency's files start with the dependency's name. A file name is lower case with underscores.
2. **A file holds definitions, enums and functions** (pages 03, 06 and 11), in any order. Their names are unique in the module.
3. **The text of a file is UTF-8.** Outside text values and comments it is ASCII (page 01).
4. **Every definition is public.** Any file may import it (question 4).

### 4.2 Imports

1. **An import names a module and one or more of its names:** `import std::parts::passive::{Resistor, Led}`. There is no import of a whole module and no `*`.
2. **A name is imported once,** and may not be a name the file defines.
3. **A type is written as its bare name** where it is used. `std::parts::passive::Resistor` in a declaration is an error that says to import it.
4. **Imports may form a cycle:** two files may import from each other. Order does not matter, in a file or between files. A definition that contains itself through its members is still an error (page 06).
5. **An import is used when the file writes the name.** The linter reports one that is not used.

### 4.3 What every file knows

1. **The built-ins are known everywhere, without an import:**
   - the value types and `Bool` (page 01);
   - `Pin` and the pin kinds (page 07);
   - the built-in members, `AssemblyMode`, `PartKind` and `Process` (page 12);
   - the built-in functions and questions (pages 10 and 11).
2. **Nothing of std is known without an import** (question 2). `Rail`, `Resistor` and `Environment` are imported like any definition.

### 4.4 Which providers a generic member is picked from

1. **A member of a generic type may be picked from every provider the project can see:** its own files, its dependencies and std (question 1). The file does not import them.
2. **A board limits the choice by narrowing:** to one provider by its type (`.reg: Tps62130`), or to rows by their columns (`.reg.ic.manufacturer &= "TI"`), as for any pick.
3. **Among the providers that work, the project's preference ranks them** (page 08), then the order std and the project list them.

### 4.5 Comments

1. **`//` starts a comment** to the end of the line. There are no block comments.
2. **`///` is the doc comment** of the definition, member, variant or function on the next line. Several lines make one comment. On a variant with data it is the variant's source (page 03).
3. **`//!` is the doc comment of the file,** before anything else in it.
4. **`// lint: off rule` turns a linter rule off for its line.** It is a comment for the linter, not part of the language.

### 4.6 The files of a project

| File | Written by | Read by the language | What it is |
|---|---|---|---|
| `netsmith.toml` | people | yes | The manifest: the top-level files, the dependencies, the folders of catalogs and offers, the project's preference (page 08), `warnings` (page 09) |
| `src/**/*.nsm` | people | yes | The source |
| `catalogs/*.csv` | people and `netsmith catalog add` | yes | Rows added to a catalog of that name (page 08) |
| `offers/*.csv` | people and the tool | yes | What a supplier sells each part as (page 08) |
| `<stem>.lock.toml` | the tool, committed | yes | Beside each source: the picks (page 08) and the pin assignment (page 07b), kept from build to build (question 3) |
| `kicad.toml` | people | no | Which symbol and footprint draw the project's own parts |
| `<stem>.physical.nsm` and the layout files | people and the tool | no | Placement, outline, copper: the layout spec |
| `<stem>.design.json` | the tool, committed | no | What the design stage hands the placer, kept to review changes |

1. **The manifest gives no defaults to the design.** Today's `environment` and `assembly` keys are cut: a board declares its environment, and a part's assembly is `?=` (page 12). A design reads the same with any manifest.
2. **The lock records; it does not decide.** A build keeps a pick or a pin while it still works. A pick that no longer works is picked again, and the build says so; `--locked` makes that an error.

### Errors

| Error | Example | Message |
|---|---|---|
| An unknown module | `import src::powr::Bypassed` | `` there is no module `src::powr`; did you mean `src::power`? `` |
| An unknown name | `import std::parts::passive::Resistors` | `` `std::parts::passive` has no `Resistors`; did you mean `Resistor`? `` |
| A name imported twice | `import a::X` and `import b::X` | `` `X` is already imported from `a` (line 2) `` |
| A path where a type goes | `.r: std::parts::passive::Resistor` | `` import Resistor, then write `.r: Resistor` `` |
| A name not in scope | `.r: Resistor` with no import | `` `Resistor` is not imported; it is in `std::parts::passive` `` |
| A doc comment that documents nothing | `///` before a blank line | `a doc comment goes on the line before what it documents` |
| A cut manifest key | `environment = "std::env::Environment"` | `` netsmith.toml: `environment` is gone; declare the environment in the board (.env: Environment) `` |

## 5. What is not here

- **The formats of the lock, the physical file, the layout files and `kicad.toml`.** The lock's format is the tool's; the others come with the layout spec.
- **The manifest's keys for the placer, the router and the fab package.** These are settings of the tools, not of the language.
- **Power-up sequences, reverse-current scenarios and named corners.** They need a page of their own (page 11, section 5).

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| A generic is picked from the providers "in scope through imports", and an import used by no name brings an IC into scope | Every provider the project can see; a board narrows | An import says which names a file writes, and nothing else |
| The pin file, beside the lock | One lock per source, with picks and pins | One file the tool keeps |
| `environment` and `assembly` in the manifest | Cut | `?=` is the only default (page 04), and a design does not change with its manifest |
| `guidelines` and `--strict` | `warnings` (page 09) | |
| `import` of one name or a list | The same | |
| Modules `src::...` and `std::...`, and dependencies by name | The same | |

## 7. Open choices for the owner

1. **Which providers a generic member is picked from.** Recommended: every provider in the project, its dependencies and std, ranked by the project's preference, and limited by narrowing. A design then picks a buck converter it never named, which is what a generic is for. The other way keeps today's rule, the providers imported into the file, which gives the file control but makes an import that no name uses.
2. **A prelude.** Recommended: none; only the built-ins are known without an import, so a reader sees in the imports every std name a file uses. The other way gives every file a small std prelude (`Rail`, `Resistor`, `Capacitor`, `Led`, `Environment`), which saves the commonest imports.
3. **The files the tool keeps.** Recommended: one lock per source, `<stem>.lock.toml`, with the picks and the pin assignment. The other way keeps the pin assignment in a pin file of its own, as page 07b first said.
4. **Private definitions.** Recommended: none; every definition is public, as today. A helper that std does not mean for projects says so in its doc comment. The other way adds a word, such as `private`, so a module can hide a helper generic or function.
