# 12 What the tools read: built-in members

Status: accepted by the owner on 2026-12-21.

## 1. What this page is

The line of the reset is: **Rust knows electricity and graphs, std knows parts and circuits, and no Rust code names a std definition or member by its spelling.** Most of what Rust used to read by name has moved on the earlier pages:

- relations and DC statements (pages 04 and 07) now say what the solver and the DC analysis need;
- the questions of page 10 hand std what the circuit is;
- checks (page 09) hold the rules.

What is left is what the tools themselves need about a part or a pin: what to put in the bill of materials, what the placer and the schematic treat a part as, what text the schematic prints, and the current into each pin. Today std declares these members, and attributes (`#[kind]`, `#[role]`, and five others) tell Rust which is which.

In the reset these members are **built in**: they belong to the language, every part or pin has them, and this page lists them all. Rust reads the language's own names and never std's. The language has no attributes.

**The rule: what the tools read is built in and listed here; everything else is std.**

## 2. The built-in members

### On every part

| Member | Type | Default | Read by |
|---|---|---|---|
| `.designator` | `Text` | `"U"` | The schematic, the bill of materials, the board: the prefix, to which the tools add a number (`C3`) |
| `.mpn` | `Text` | none | The bill of materials and the order; a column of every order table and catalog (pages 07, 08) |
| `.manufacturer` | `Text` | none | The same |
| `.package` | `Text` | none | Which pin table and which footprint (page 07) |
| `.assembly` | `AssemblyMode` | `AssemblyMode::Fab` | The fab package: who places the part |
| `.fitted` | `Bool` | `true` | The bill of materials and the placement file: `false` is "do not fit" |
| `.kind` | `PartKind` | `PartKind::Ic` | The placer, the schematic, the design rules check and `unused` |
| `.label` | `Text` | `"{.mpn}"` | The schematic: the text under the designator |

### On every pin

| Member | Type | Read by |
|---|---|---|
| `.net` | `Text` | The net's name (page 05) |
| `.current` | `Current` | The DC analysis and Kirchhoff's current law: the current into the pin |
| `.pin` | a pin of the part | On a line of an offer only: the part's pin that carries it (pages 07b and 10) |
| `.kind` | `PinKind` | Electrical rules checking and the DC analysis (page 07). Its declaration's kind is its default, and an interface narrows it by role: `match .role { I2cRole::Target => { .scl.kind &= PinKind::Input } ... }` |

### Built-in enums

```nsm
enum AssemblyMode {
    Fab           // the board house places it from its stock
    Consigned     // the board house places parts the project sends
    Hand          // someone solders it after the board arrives
    None          // nothing is soldered: a fiducial, a mounting hole
}

enum PinKind {
    Power; Input; Output; Bidirectional; TriState; OpenDrain; Passive; NoConnect
}

enum PartKind {
    Resistor; Capacitor; Inductor; FerriteBead; Fuse; Led; Diode; Transistor; Crystal
    Ic; BuckIc; Connector; MountingHole; PlatedHole; Fiducial; TestPoint; Label; Logo
}
```

### The board's process

A board's process (page 06) is a member whose type provides the built-in generic `Process`, whose members are the design rules and the stackup. Its members are defined on their own page of the physical side, [P9](physical/09-the-process.md).

The areas on nets, `Plane` and `Pour`, with the enums `Layer` and `PadConnection`, are built in with it (P9 §4.8): each has one pin, `.copper`, which carries no current (4.2 rule 6).

## 3. An example

```nsm
/// What std's capacitors have. No member here is read by Rust.
generic Capacitor {
    .kind ?= PartKind::Capacitor
    .designator ?= "C"
    .label ?= "{nominal(.capacitance)} {.max_voltage}"   // the schematic prints C3 / 100nF 16V

    .a: Pin passive
    .b: Pin passive
    .capacitance: Capacitance
    .max_voltage: Voltage
}

/// A pin header: soldered by hand, kept at the board's edge by the placer.
generic Header {
    .kind ?= PartKind::Connector
    .designator ?= "J"
    .assembly ?= AssemblyMode::Hand               // was #[assembly(hand)]
}

/// A supply rail. Its current is plain equations over its pins' currents.
interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
    .current: Current own                          // what this end draws
    .pos.current == .current
    .neg.current == -.current
}
```

## 4. Rules

### 4.1 Built-in members

1. **Every part has the members of 2.1, and every pin those of 2.2,** without declaring them. A definition that declares a member of one of these names is an error.
2. **A built-in member is a member like any other.** It is narrowed, defaulted and read with the relations of page 04, from std, a project or a board: `.designator ?= "C"` in a generic, `.r1.fitted &= false` on a board.
3. **std sets the defaults for its definitions with `?=`.** A part with no `.kind` is an `Ic`, with no `.designator` a `U`.
4. **`.mpn` and `.manufacturer` must be given for every fitted part** when the design is solved. They come from the picked row (pages 07 and 08), or the part states them.
5. **`.label` is text in which `{expr}` is replaced by the value of `expr`,** as in a check's message (page 09). It is read once the design is solved, so it prints the picked row's values.

### 4.2 Pin currents

1. **`.current` is the current into the pin,** from the net into the part. A pin that gives current has a negative `.current`.
2. **At every net, the `.current`s of the part pins on it sum to zero** (Kirchhoff's current law, page 05). The solver holds it.
3. **A part's DC statement writes its terminals' currents** (page 07): `dc resistor(from: .a, to: .b, ..., current: .current)` makes `.a.current == .current` and `.b.current == -.current`.
4. **An interface's pins are the pins of the parts behind them** (page 06), so an interface writes its currents as equations over its pins, as `Rail` does. A value per end is still declared `own` (page 05).
5. **A pin of a module's or a board's bundle has, as its `.current`, the sum of the `.current`s of the part pins on its net inside that owner.** A bundle the board declares is where current enters the board: Kirchhoff's law at its net counts the part pins and one more term, the board's draw from outside.
6. **An area's pin carries no current.** The `.copper` of a built-in `Plane` or `Pour` (P9 §4.8) is the area's copper, joined to its net as any pin is, and no part backs it: its `.current` is 0, Kirchhoff's law at its net does not count it, and it is no pin where current enters a board or a module. An area is stated in a module or a board, as a part is; a part, an interface, a generic or a system that declares one is an error.

### 4.3 What is not built in

1. **The environment.** Only std's checks read it, through `board(Environment)` (page 10), so `Environment` is a std generic.
2. **The mating of two connectors.** A std interface `Mating` holds `.contacts: .n x Pin`, and a system's join pairs `.contacts[i]` with `.contacts[i]`, as every join of two interfaces pairs their members (page 05).
3. **`.temp_min`, `.temp_max`, `.qualification`.** std's own checks read them, so they stay in the std generic `Part` (page 06).
4. **The checks of a whole board.** They are in the std generic `Board`, which every board provides without saying so (page 06), as every part provides `Part`. The language names `Part`, `Board` and `Mating` as items of std; it names no member of them.

### Errors

| Error | Example | Message |
|---|---|---|
| A built-in member declared | `.designator: Text` in a part | `` every part has `.designator`; narrow it or give it a default, do not declare it `` |
| A fitted part with no `.mpn` | a part with no order code and no row | `` `.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn `` |
| A brace in a label that is not a member | `.label ?= "{.capacitence}"` | `` `.capacitence` is not a member; did you mean `.capacitance`? `` |
| An attribute | `#[kind(capacitor)]` | `the language has no attributes: write .kind ?= PartKind::Capacitor` |
| The wrong kind of value | `.kind &= "capacitor"` | `` `.kind` holds a PartKind; write `PartKind::Capacitor` `` |
| An area outside a module or a board | `.ground: Plane` in a part | `` an area is copper of the board, which no part backs: state `.ground` in a module or a board `` |

## 5. What is not here

- **Which symbol and footprint draw a part.** There is no mapping: the symbol comes from `.kind` and the pin table, and the footprint from `.package` (page 13).
- **The members of `Process`** (the design rules and the stackup). These are on [P9](physical/09-the-process.md). **The physical file** (placement and silk) is P2.
- **The linter's `// lint: off rule`.** It is a comment for the linter, not part of the language, and stays as it is.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| Seven attributes, nine roles, eighteen kinds | No attributes; eight built-in members of a part, three of a pin, two built-in enums | One construct fewer, and the list is in one place |
| `#[kind(capacitor)]` | `.kind ?= PartKind::Capacitor` | A value like any other |
| `#[value("LED")]` | `.label ?= "..."`, with `{expr}` | It prints the picked row's values |
| `#[assembly(hand)]` | `.assembly ?= AssemblyMode::Hand` | One default (page 04) |
| `#[bank]`, `#[role(count)]` | A group with a range count (page 02) | |
| `#[series(E12, E24)]` | Cut | Every pick is a real row (page 08) |
| `#[role(bias)]`, `#[role(bridge_voltage)]` | `voltage(.a, .b)` (page 10) | Rust knows voltages, not capacitors |
| `#[role(current)]` | The pin's `.current` and the DC statement | The part states its physics once |
| `#[role(supply_peak)]` and the other chain roles | `chain_start(T)`, `upstream(T)` (page 10) | std reads the chain itself |
| `#[role(clamping_voltage)]` | A relation in std's clamp, over page 10's questions | |
| About 150 std member names read by their spelling | The built-in members, and nothing else | No std name is read by its spelling |
| `is_level`, `is_pin_figure`: which values `~` does not share | `own` (page 05) | |
| The 17 members every part has, built into `checker.rs` and later std's `Part` | The 8 the tools read are built in; std's `Part` keeps the 3 that its checks read | |

## 7. The owner's choices

Decided on 2026-12-21, on the owner's question whether attributes were still needed.

1. **The language has no attributes.** What the tools read is a built-in member of every part or pin, listed on this page, and everything else is std.
2. **Every pin has a built-in `.current`,** so Kirchhoff's law is over pin currents and an interface writes its currents as equations.
3. **This changes two accepted pages.** Page 06's `Part` keeps only the members std's checks read. Page 07's absolute limits always name the pin they are against (`from .pin`), since a part no longer has a ground that an attribute marks.
