# How the pieces combine

A netsmith design is built from a few kinds of thing, each inside the next. This page says what they are, what may contain what, and who may reach into what. The words are defined in `GLOSSARY.md`; the language is in `docs/spec/` ([page 06](spec/06-definitions.md) for the definitions).

## The picture

```text
system        several boards and the joins between their ports       (one order's worth of boards)
 └─ board       one physical PCB: a process, parts, modules, nets
     └─ module    a reusable sub-circuit (a regulator stage, a sensor block)
         └─ part    one component: pins, values, its DC statement, its order codes or catalog
             └─ pin   a terminal with a kind (power, input, output, ...) and pads
```

`interface` is not a level. It is the type of the things that cross the levels: a `Rail` (a supply), a `Uart`, an `Spi`. Boards, modules, parts and systems all expose interfaces, and `~` joins two interfaces of the same type.

`generic` is not a level either. It is what a part or a module must be to stand in a place: `Resistor`, `Led`, `BuckConverter`, `TwoLayer`. A member of a generic type is picked by the solver among its providers, so a board can ask for "a resistor" or "a buck converter" and get a real one.

A panel, one board repeated in a grid on one fabrication panel, is the board's `.panel` member in its physical file. It joins nothing and names no nets; it is a manufacturing unit, not a circuit. Only identical boards on a V-cut grid are built so far.

## What each one is

| Kind | What it is | It contains | In the standard library |
|---|---|---|---|
| `part` | One real thing that can be ordered. States only what is always true of it: its pins and pads per package, its DC statement, its ratings, its order codes or the family catalog its rows are in. | pins, values, interfaces, relations, checks; parts only in its `support` section | `Header1x2`, `Lt8641`, `Attiny13a`, `CatalogResistor` |
| `generic` | What every provider of a place has: pins with kinds, values, relations and checks. | the same, with no pin table and no order codes | `Resistor`, `Capacitor`, `Led`, `LdoIc`, `BuckConverter`, `TwoLayer` |
| `interface` | A typed bundle of pins and values that is joined as one. | pins, values, other interfaces | `Rail`, `Uart`, `Spi`, `I2c`, `Swd`, `Usb2`, `Logic`, `JlcTwoLayer1oz` (a process) |
| `module` | A reusable sub-circuit. Placed on a board or inside another module. | parts, generics, modules, interfaces, relations, joins | `I2cPullups`, `Buck<Ic: BuckIc>`, `FeedbackDivider` |
| `board` | One physical PCB. The only level that names nets and has a process. | what a module has, a process and an environment | none (a board is yours) |
| `system` | Boards and the joins between their ports. Names no nets. | boards | none |

A catalog is not a level; it is how a family becomes real parts. std's `CatalogResistor` provides `Resistor`, and its order table's rows are in a CSV file (`std/catalogs/` in the tool, `catalogs/` in a project). The solver picks a row that satisfies every requirement in the worst case ([page 08](spec/08-catalogs.md)).

## Who may reach what

- **A join reaches a module's ports; a relation reaches any depth.** From outside, a join may name the pins and interfaces a module declares, and the pins of a part its user passed as a type argument (`.reg.ic.pg` of `Buck<Lt8641>`). A narrowing, a relation or a default may name any member inside it (`.reg.output_cap.package &= "0805"`), since it can only remove possibilities ([page 04](spec/04-relations.md) 4.6, [page 05](spec/05-connections.md) 4.6).
- **Only a board names nets.** A net name is board-wide; a module or part that named a net would give every instance the same name. Unnamed nets get a name from the path of a pin on them ([page 05](spec/05-connections.md) 4.5).
- **A process belongs to a board.** `.process: TwoLayer`, `FourLayer` or `SixLayer` (or the fictional ACME's `EightLayer` or `TenLayer`, not for ordering, ADR 0112) is a member of the board, found by its type, so its rules and stackup travel with it ([P9](spec/physical/09-the-process.md)).
- **A system joins ports only.** A port is an interface a board declares itself. A system says which ports meet and makes their values equal and their currents balance, or mates two connectors, contact N to contact N, which joins the ports they carry ([page 06](spec/06-definitions.md) 4.7). Each board keeps its own ground net, and is still made and ordered on its own.
- **A part states what is always true; the design narrows the rest.** A library part never fixes a value a design might need to change (ADR 0002).

## From source to files

```text
.nsm source ──parse, check──▶ program ──elaborate──▶ board ──resolve──▶ picks ──realize──▶ design ──┬─▶ KiCad schematic (.kicad_sch)
 (std + project)  names, types,        instances,         real parts,        one per          ├─▶ PCB: place, route (.kicad_pcb, SVG)
                  units, rules         nets, values       DC analysis,       board            ├─▶ fab package: Gerber, drill, BOM, CPL
                                                          checks judged                       └─▶ the editor's views
```

A `board` is the unit that the design stage and the exporters work on: one board gives one schematic, one PCB and one fabrication package. A `system` is designed one board at a time. The _design stage_ (`netsmith-realize`) is the step that makes the `Design`, the parts and nets that the exporters read; the stage and what it makes share a word. `docs/PIPELINE.md` has the stages in full.

## Library and project

- **The standard library** (`std/`, embedded in the binary): the families and their catalogs, interfaces, buses, processes and the environment.
- **A project** (a directory with `netsmith.toml`, see `docs/PROJECT-LAYOUT.md`): its own parts, modules and boards under `src/`, its own catalog rows under `catalogs/`, and its own KiCad mapping and libraries. A project imports the standard library with `import std::...` and its own files with `import src::...`.

## Not built yet

- **Panels of different boards, routed tabs and mouse bites.** A panel of identical boards on a V-cut grid is built (ADR 0040); the rest is not. See issue #62.
- **Hierarchical sheets.** A module is flattened into its board today; drawing it as its own schematic sheet is open.
