---
name: netsmith-write-a-module
description: Turn a repeated or reusable circuit into a netsmith module or interface in src/, with the right interface. Use when a board repeats a circuit, when a file grows past one screen, or when asked to share a circuit between boards.
---

# Write a module

The spec has the constructs: definitions (`docs/netsmith/spec/06-definitions.md`), connections and what a join reaches (`05-connections.md`), relations and what they reach (`04-relations.md`), and imports and files (`13-imports-and-files.md`).

## When

Make a module when a circuit appears twice or has a name of its own: a regulator stage, a status light, a filter. Keep one-off parts on the board.

## How

1. Create `src/<name>.nsm`. It is the project module `src::<name>`. A file in `src/parts/x.nsm` is `src::parts::x`.
2. Define the module. Declare what a user may set or connect: its ports (rails, `.vin: Rail`, pins, buses) and declared values (`.ripple: Voltage`).
3. Put the parts inside. Join them with `~` and `~>`, using the module's own members.
4. Join the module's ports to the parts' pins and interfaces with `~` (`.vin ~ .ic.vin`).
5. In the board: `import src::<name>::Module`, declare `.stage: Module`, and set it through its ports and declared values (`.stage.vout.voltage &= 3.3V +/- 5%`).
6. Run `netsmith board build src/main.nsm`.

## Rules

- A join from outside reaches only the ports a module declares; a relation (`&=`, `==`, `<=`, `>=`) reaches any member at any depth (`.stage.r1.package &= "0603"`). So do not write a member that only passes one value to one part inside. Declare as a port or a value what a user joins, reads or relates, or a value that ties several parts together, and relate it to the inner parts inside the module. A value a user should state (a balancing resistance with no sensible default) is a declared value the inner part is held to (`.inner.resistance == .balance`): when nothing states it, the relations that read it are not evaluated and the build lists them. Or offer a sensible value with `.balance ?= 10kohm`. A number a datasheet gives only sometimes (an IC's largest inductor DC resistance) is declared `.x: Resistance optional`, and every relation that reads it says what happens when it is not given (`if given(.x) { ... }`, page 04). Never state an optional member in the definition that declares it.
- A board says who assembles a part inside a module by its path, `.block.j.assembly &= AssemblyMode::Hand`. Declare a member for it in the module only when one choice must hold for several parts: `.assembly_mode: AssemblyMode` with `.j.assembly == .assembly_mode` for each.
- A part's peripherals are offers (spec page 07b). To give the board a part's UART, declare a port of that type and join it to the offer: `.uart: Uart` with `.uart ~ .mcu.uart0`. The tool picks the pins the offer uses and writes them in the pick lock; the board joins `.stage.uart` as any interface.
- Placement that is true wherever the module goes (a datasheet's spacing between two of its parts) waits for the layout spec: 0.13.0 refuses a module's physical file. Write it in each board's physical file by the part's path (see `netsmith-use-constraints`).
- A module states only what is always true. Leave voltages, currents and tolerances for the board to narrow.
- A module never names a net. The board names a module's nets through its ports. A module's `Rail` is on the board's `GND` unless the board names or joins another ground.
- Two instances are independent. Give each its own values from the board.
- A bundle of pins and values with no parts is an `interface`. Use one when several modules need the same bundle of pins.
- The module's own rail is a port: a `~` joins it to the supply pins inside, and its current is what the parts on its nets draw, from the DC analysis. Do not write an equation for it (`.vs.current == .sensor.vs.current`). A board states a load where it is, on the part that draws it.

## A part or module that stands for a generic

When several parts or modules can do one job (two connectors, two regulator ICs), declare `generic Name { ... }` with what a board may rely on, and write each as `part X provides Name` or `module X provides Name` (a module for an IC that needs support parts). Do not declare the generic's members again in a provider: narrow them (`.max_frequency &= 6GHz`). The board imports the providers' files, writes `.rf: Name { <requirements> }`, and the solver picks among the providers in scope. A generic holds pins with their kinds and limits (`.signal: Pin passive`), values, interfaces and relations, never parts, pin tables or order codes; a pin a provider may lack is `optional`. It may also hold a part member, a member of a generic that parts provide (`BuckIc`'s `.catch: Diode optional`, a buck's catch diode), with the rules every such part meets; each part provider fills it in its `support` section (`.catch: Schottky`), and one that has no such part leaves an `optional` one empty (spec page 06). A module may take a part as a type parameter bounded by a generic, `module Buck<Ic: BuckIc> provides BuckConverter`, and reach only the generic's members of it. The standard passives are generics with a catalog provider: write `part X provides Resistor`, with its own pin table and order table, to add a part a use of `Resistor` may pick (spec page 06).

## Boards that plug into each other

A module is a circuit on one board; a connector between boards is not a module. Mate a connector in a `system` (`.carrier.slot.mating ~ .card.j1.mating`): a system reaches a connector's `.mating` and nothing else of the board. A connector may sit inside a module (a bay with its socket, used once for each card); the system then names it by its path, `.carrier.bay.sock.mating`, and reaches nothing else of the module, so its ports are not the system's: the board joins the module's rail to a rail of its own, and the mate joins the board's rails behind the contacts. Share the card's circuit between boards as a module.

## Check

`netsmith board build` passes with two instances of the module on a board, each with different values, and no instance reaches another's parts.
- A module that forwards a bus port (`.bus: Spi`) joins it to the part inside with `~` and gives it the part's role with an equation, `.bus.role == .chip.spi.role`. A `Uart` port is drawn as a part draws it (its `tx` is the line the module sends on), joined pin by pin with the same names, because `~` between two `Uart` interfaces crosses.
