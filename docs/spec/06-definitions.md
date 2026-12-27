# 06 Definitions: `part`, `interface`, `generic`, `module`, `board`, `system`

## 1. What a definition is

A definition is a named type made of members (page 02) and statements (pages 04 and 05). There are seven kinds:

| Kind | What it is |
|---|---|
| `part` | One real thing on the board: its pins, its values, what it is at DC, and the order codes or catalog rows it is bought by. A kind of thing (a resistor, an LED) is not a part but a generic. |
| `interface` | A set of pins, values and relations that is joined as one: a `Rail`, an `I2c`. Nothing is bought. |
| `generic` | What a part, a module or a set of values must be to stand in its place: a `CoaxReceptacle`, a `BuckConverter`, a `TwoLayer` process. A member of a generic type is picked by the solver. |
| `module` | A reusable circuit made of parts, modules and joins. |
| `board` | One circuit board: a module that names its nets and is made by a process. |
| `system` | Boards, and which of their ports meet. |
| `enum` | A value from a fixed list (page 03). |

The kind of a type says what a member of it is. A member of a part type is that part. A member of an interface type is a bundle. A member of a generic type is a part, a module or a set of values that the solver picks. `panel` and `enclosure` go with the physical file, which is rebuilt later.

## 2. Syntax

```text
kind Name {
    // members and statements
}

part Name provides Generic, Other { ... }
module Name<Param: Generic> provides Generic { ... }
```

A file holds any number of definitions, in any order. A definition's name is `UpperCamelCase` and is unique in its module path (page 13).

## 3. An example

```nsm
/// A power rail: what is joined, not bought.
interface Rail {
    .pos: Pin
    .neg: Pin
    .voltage: Voltage
    .current: Current own
}

/// What every buck converter IC offers a buck stage.
generic BuckIc {
    .vin: Rail
    .sw: Pin output
    .fb: Pin input
    .fsw: Frequency
    .min_on_time: Time
}

/// A buck stage, whatever its IC.
generic BuckConverter {
    .vin: Rail
    .vout: Rail
}

part Lt8641 provides BuckIc {
    // its pin table, page 07
    .fsw &= 2MHz +/- 10%
    .min_on_time &= 35ns
    // its order codes, page 07
}

module Buck<Ic: BuckIc> provides BuckConverter {
    .ic: Ic
    .inductor: Inductor
    .output_cap: 1..6 x Capacitor
    .vin ~ .ic.vin
    // ...
    .vout.voltage / .vin.voltage / .ic.fsw >= .ic.min_on_time
}

board Supply {
    .process: TwoLayer                     // a generic: the solver picks a fabricator's process
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }   // an interface: a bundle
    .reg: BuckConverter { .vout.voltage &= 3.3V +/- 3% }          // a generic: the solver picks a provider
    .header: Header1x2                     // a part: that part
    .input ~ .reg.vin
}
```

## 4. Rules

### 4.1 `part`

0. **A part is a real thing that can be ordered** (the owner's rule, 2026-12-24): a specific component, with the order codes it is sold by (page 07), or a catalog provider whose every row is one (`part CatalogResistor provides Resistor`, page 08). A kind of thing, such as a resistor or an LED, cannot be ordered and is a generic (4.3) that parts provide. A thing the board makes itself and nobody buys (a mounting hole, a fiducial, a test pad) is a part too, with no order codes: it is one specific thing with one footprint.
1. **A part holds pins, values, interfaces and relations.** A pin table (page 07) gives its pins. A DC statement (page 07) says what it is at DC. Its order codes, or the family catalog it is picked from (page 08), say what can be bought.
2. **A part holds no parts and no modules,** with one exception: its `support` section, the application circuit that its datasheet asks for and that comes with the part wherever it is placed (a bootstrap capacitor, a resistor on `RT`). The section is written at the top level of the part's body, outside every `if` and `match`. Its parts are members of the part, so a relation or a message from outside reaches them (page 04), and they are joined only inside it.
3. **Every part has the built-in members the tools read** (`.designator`, `.mpn`, `.manufacturer`, `.package`, `.assembly`, `.fitted`, `.kind`, `.label`; page 12), **and provides the std generic `Part`** without saying so. `Part` declares what std's own checks read: `.qualification`, `.temp_min`, `.temp_max`. A part narrows both like its own members (`.designator &= "U"`). The members about placement and silk go with the physical file.

### 4.2 `interface`

1. **An interface holds pins, values, interfaces and relations.** It holds no parts, no modules and no joins between parts; it may join its own members' pins, as a generic may (4.3).
2. **A member of an interface type is a bundle:** a set of pins and values that is joined as one (`.supply ~ .reg.vin`, page 05). Its pins are backed by the pins of the parts it is joined to.
3. **An interface may provide a generic** when the generic is a set of values only, with no pins. A fabricator's process is one: `interface JlcTwoLayer1oz provides TwoLayer`.

### 4.3 `generic`

1. **A generic holds what is always true of everything that stands in its place:** pins with their kinds and absolute limits (`.signal: Pin passive`), values, interfaces and relations. It has no pin table, no pads and no order codes.
   It may join its own members' pins (`.sw.neg ~ .vin.neg`), which says they are one net in every provider, and a provider's pin table then gives that pin once. A pin a provider may lack is `optional` (page 04).
   It has the built-in members of a part (page 12) and `Part`'s, and may narrow or default them (`.kind ?= PartKind::Capacitor`) only when every provider is a part.
   It may hold a member of a generic of values only (`.process: TwoLayer`).
   It may hold a **part member**, a member whose type is a generic that parts provide (`.catch: Diode optional`), when its own providers are parts. Each provider fills it in its `support` section (4.4). A path through the generic reaches that member's generic members, as for any picked member (rule 2), so `BuckIc` states once what every catch diode must meet. A part member that is not `optional` is one every provider carries; an `optional` one is a part some providers have and others lack (page 04). A generic holds no part, no module and no member of a generic that modules provide.
2. **A member of a generic type is picked.** The solver chooses a provider for which the whole design holds, and the build names it. A use narrows the generic's members like any member: `.rf: CoaxReceptacle { .max_frequency >= 1.61GHz }`. A path through the member reaches the generic's members only, since the provider is not known where the path is written; a board that needs a provider's own members names the provider's type (page 13). A pick, from the lock or by hand, that is not a provider of the generic is refused. When no provider works, the build gives each one's first failure, nearest first: a provider whose own elaboration fails (a pin it leaves unjoined) comes after every one that fails a relation, and a failure at a choice below a provider counts as that provider's. A failure that no provider changes is the design's own, and the build gives it as it is, not as a failure of the providers: a relation that the design breaks before a provider is chosen and that reads nothing of the member, or the same errors from every provider once its parts are picked (a part's rows that fit under none of them).
3. **All providers of one generic are of one kind:** all parts, all modules, or all interfaces (for a generic of values only).
4. **A generic bounds a type parameter** (4.5).

### 4.4 `provides`

1. **`part X provides G`, `module X provides G`, `interface X provides G` or `generic X provides G`** says `X` has every member of `G` and meets every relation of `G`. `X` does not declare `G`'s members again; it narrows and joins them.
   **A part fills a generic's part member** (4.3) by declaring it in its `support` section, with the generic's type or a type that provides it: `.catch: Schottky` for `BuckIc`'s `.catch: Diode optional`. That declaration is the one place a provider declares a generic's member, and the generic's relations on the member hold for the part it declares. A part member that is not `optional` must be filled by every provider. An `optional` one that a provider does not fill is not given in it.
2. **A provider may provide several generics:** `provides CoaxReceptacle, RfConnector`. A generic that provides a generic stands for it with all its own providers (`generic TwoLayer provides Process`). A board and a system write no `provides`; a board provides std's `Board` without saying so (4.6).
   Two checks with one name, from two generics a part provides, are an error on the part: each name is unique among a part's checks and those of every generic it provides (page 09).
3. **A provider whose own names differ from the generic's** joins its pin to the generic's (`.signal ~ .rf`) and equates its value (`.max_frequency == .fmax`).
4. **A provider's pin must be of the kind the generic's pin states,** and its absolute limits at least as strict.
5. **A provider is checked where it is written,** whether or not anything uses it.
6. **No definition contains itself,** directly or through another, and no provider contains a use of the generic it provides. A generic counts as containing each of its providers: `M contains itself (M > G > M)`.

### 4.5 `module`

1. **A module holds members of every kind:** parts, generics, modules, interfaces, pins, values and groups. It holds relations and joins between them.
2. **A module's ports are the pins and interfaces it declares itself.** A join from outside reaches only these, and the pins of the parts passed to it as type arguments (page 05). A relation or a default from outside reaches any depth (page 04).
3. **A module names no nets** (page 05). Two instances of one module are separate, and their inner nets are named from their paths.
4. **Type parameters.** `module Buck<Ic: BuckIc>` takes a type that provides the generic `BuckIc`. A use names it: `.reg: Buck<Lt8641>`. Where such a module provides a generic, each type argument it leaves open is one more choice, among the providers of its bound. Inside the module, the member `.ic: Ic` has the members of `BuckIc` and no others, so the module works with every provider. A board that names `Lt8641` may join any pin of `.reg.ic`.

### 4.6 `board`

1. **A board is a module that is one circuit board.** It holds everything a module holds, and also:
   - **it names its nets** (page 05);
   - **it has a process,** a member whose type is or provides the built-in generic `Process` (the design rules and the stackup, [P9](physical/09-the-process.md)). A board without one has a schematic and no layout;
   - **it may have an environment,** a member whose type provides `Environment` (its temperature range and qualification), that every part on it is checked against. A board has at most one process and one environment (page 10).
2. **Which member is the process and which the environment is found by its type,** not by the member's name: the process provides the built-in generic `Process` (page 12), and the environment the std generic `Environment`, which only std's checks read (page 10).
3. **A board is used only in a system,** never in a board or a module.
4. **A board's ports, for a system,** are the interfaces it declares itself. A pin the board declares on its own is not a port.
5. **Every board provides the std generic `Board`** without saying so, as every part provides `Part` (4.1). `Board` holds std's checks of a whole board, such as the note on a board that states no environment (page 10). Its members and checks apply to each board: a check of `Board` is judged once per board, and `{self}` in its message is the board. Each board of a system provides it, so each is judged on its own.

### 4.7 `system`

1. **A system holds boards** and the joins between them. The same board may be placed twice, as two members.
2. **`.a.out ~ .b.in` joins two ports of the same kind on two boards.** It makes their shared values equal and balances their currents, as any join does (page 05). Each board keeps its own nets, so no net crosses.
   **A system may join two whole boards,** `.a ~ .b`, when every pair the join makes by name (page 05) is a pair of ports. A port with no partner is an error, as in any join by name.
   **A system's body holds no chain:** a chain makes nets, and a system makes none.
3. **Two connectors mate** when a system joins their `Mating` interfaces: `.carrier.slot.mating ~ .card.j1.mating`. That's the one thing inside a board, besides its ports, that a system reaches. The mate joins contact N to contact N. The ports the connectors carry are joined as if the system had joined them. Each pair of contacts carries the current through it: the DC analysis joins their two nets through the mate, and the current goes into one connector's pin and out of the other's, so a contact's pin's `.current` is the current through the contact, and a default on it (what a header's wires carry) gives way. A connector carries an interface only when the mate pairs every one of its pins.
4. **A system names no nets** and narrows a board through its ports and its declared values, as page 04 allows any block to.

### Errors

| Error | Example | Message |
|---|---|---|
| A board in a board or a module | `.inner: Inner` where `Inner` is a board | `` `Inner` is a board: a board is used only in a system `` |
| A part with a part outside `support` | `.r: Resistor` in a part | `a part holds no parts; put the datasheet's application circuit in its support section, or make this a module` |
| A provider that declares the generic's member | `.max_frequency: Frequency` in a provider of `CoaxReceptacle` | `` `.max_frequency` is declared by CoaxReceptacle, which this part provides; do not declare it again `` |
| A provider that leaves a required part member empty | `.catch: Diode` in `BuckIc`, and a provider with no `.catch` | `` BuckIc's `.catch` is a part every provider carries; declare it in the support section `` |
| A provider that fills a part member outside `support` | `.catch: Schottky` beside the pin table | `a part holds no parts; put the datasheet's application circuit in its support section, or make this a module` |
| A filling type that does not provide the member's | `.catch: Zener` for `.catch: Diode` | `` BuckIc's `.catch` is a Diode, and Zener does not provide it `` |
| A generic holding a part or a module | `.r: Resistor` in a generic, where `Resistor` is a part | `` a generic holds pins, values, interfaces and relations, and `.r` is a Resistor (part); each provider holds its own circuit `` |
| A provider whose pin is of the wrong kind | `.signal output` where the generic says `passive` | `` CoaxReceptacle's `.signal` is passive, but this part's is output `` |
| Providers of more than one kind | a part and a module both provide `G` | `G is provided by parts (AcmeMicroCoax) and by modules (CoaxStage); a generic's providers are of one kind` |
| A generic that nothing provides | `.rf: CoaxReceptacle` | `no part in scope provides CoaxReceptacle` |
| No provider works | every provider fails | `no provider of BuckConverter works for .reg: ...`, with each provider's first failure, nearest first |
| `provides` naming an interface or a part | `part X provides Rail` | `` `Rail` is an interface: a part joins one, and provides only a generic `` |
| A type argument that does not provide the bound | `Buck<Resistor>` | `Buck's Ic must provide BuckIc, and Resistor does not` |
| A module reaching past its parameter's bound | `.ic.en` in `Buck` | `` `en` is not in BuckIc, the bound of Ic; a module reaches only its bound's members `` |
| A system joining inside a board | `.a.stage.vout ~ .b.input` | `` a system joins a board's ports and its connectors' mating; `.a.stage` is inside the board `` |
| A definition that contains itself | `module A { .inner: A }` | `A contains itself (A > A)` |

### Lint

The linter (`netsmith project lint`) reports what is declared and never used as `lint.unused_definition`. A finding is a warning, not an error, and `// lint: off unused_definition` (page 13) turns it off for one line.

- **A definition, an enum or a function that no board or system of the project reaches.** A definition reaches the types of its members, the bounds of its type parameters, what it provides and every name its text writes. A generic that is reached reaches every provider of it, which no file imports (page 13). It is judged only when the whole project is linted, and only in a project with a board. A project of modules alone is a library.
- **A member of a module, a board or a system that has pins and that nothing joins:** no join, chain, `unused` or offer names it. A member whose type is a module that joins its own pins is used. A member with no pin, such as `.env: Environment`, is not judged.
- **A value member that nothing states or reads,** such as `.gain: Ratio` that no statement narrows and no expression reads.

A member a generic declares for its providers, and one of a part's `support` section, is never judged.

## 5. What is not here

- **The pin table, the DC statement and the order codes** of a part. These are on page 07.
- **Family catalogs.** These are on page 08. Every family (`Resistor`, `Capacitor`, `Led` and the rest) is a generic, and std's catalog is one provider of it (`part CatalogResistor provides Resistor`). So `.r1: Resistor` picks a provider and then, for a catalog provider, its row. A project's own part that provides the family is a candidate too (the owner's decision of 2026-12-24, `docs/research/std-interface-proposal.md` choice 2).
- **Which providers are candidates** (every provider the project can see) and how std is loaded. These are on page 13.
- **The members the tools read,** built into every part and pin. These are on page 12.
- **`panel` and `enclosure`.** These are in the physical file, rebuilt later.

## 6. The owner's choices

Decided on 2026-12-21:

1. **A contract that parts and modules provide is a `generic`,** a definition kind of its own, and `interface` means only a bundle. A use needs no marker: a member of a generic type is picked. This reverses the audit's merge of `generic` into `interface` (question 1 there).
2. **The members every part has are the std generic `Part`,** which every part provides without saying so. (Page 12 later made the 8 that the tools read built in, and left `Part` the 3 that std's checks read.)
3. **A part keeps its `support` section.**

Decided on 2026-12-22:

4. **Every board provides the std generic `Board`,** as every part provides `Part`. std's checks of a whole board are `Board`'s, judged once per board; no rule of the judge decides that a check belongs to the board by what it reads.

Decided on 2026-12-27 (`docs/research/checker-open-questions.md`, "how a provider names its catch diode", option A1):

5. **A generic may hold a part member,** a member of a generic that parts provide, which each of its part providers fills in its `support` section with the member's type or one that provides it. It may be `optional`, where a provider has no such part, or required, which every provider fills. std's `Schottky` provides `Diode`, so a part that asks for a `Diode` (`BuckIc`'s `.catch`) may be a Schottky.
