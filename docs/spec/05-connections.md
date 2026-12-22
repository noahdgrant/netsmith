# 05 Connections: `~` and `~>`, and what a net is

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What a connection is

`~` is a join. It says two things are connected:

- two pins are one node of the circuit;
- two interfaces of one kind meet, pin to pin by name, and their shared values are equal.

A **net** is what joins make on one board: every pin that a chain of joins connects, on that board. Joins between boards (page 06) make values equal and balance currents, but no net crosses a board.

`~>` is a chain. It joins parts in series and says one current passes through them.

There are only these two connection operators.

## 2. Syntax

```nsm
.r1.b ~ .led.anode                              // two pins: one net
.supply ~ .reg.vin                              // two interfaces of one kind
.header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }   // two ports of different kinds, by name
.supply.pos ~> .r1 ~> .led ~> .supply.neg       // a chain in series
.supply.pos ~> .decoupling ~> .supply.neg       // a group in parallel
.supply.pos.net &= "VCC"                        // a net's name
```

## 3. An example

```nsm
board Indicator {
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

The chain makes three nets: `3V3`, the node between `.r1` and `.led`, and the rail's ground, `GND`. It also says one current passes through `.r1` and `.led`. Each part's DC model (page 07) relates that current to the rail's voltage, so the LED's current window picks the resistor and the board writes no equation.

## 4. Rules

### 4.1 Pins

1. **`.a ~ .b` between two pins puts them on one net.** Joins are transitive: pins joined to pins joined to each other are all one net.
2. **A pin and an interface do not join.** Name the pin of the interface: `.supply.pos ~ .r1.a`.

### 4.2 Interfaces of one kind

1. **`.a ~ .b` between two interfaces of one definition joins each pin to the pin of the same name,** and each interface member to the member of the same name, at every depth.
2. **It makes every shared value equal.** A value member of an interface is shared unless it is declared `own` (question 1). An `own` value belongs to each end: a rail's `.current` is what each end draws, and a logic pin's `.vih` is what each receiver needs.
3. **At every net, the currents of the ends sum to zero** (Kirchhoff's current law). Which `own` member of an interface is the current through which of its pins is said by an attribute (page 12). The language and the solver, not std, hold this law.

### 4.3 Ports of different kinds, by name

1. **`.a ~ .b` between two parts, modules, or interfaces of different definitions** joins each pin and interface of `.a` to the member of `.b` with the same name, as one `~` each would.
2. **A map `{ .x ~ .y }` pairs members whose names differ,** `.a`'s member first, one pair per line or separated by `;`. `except { .p .q }` leaves members out on both sides. Both name members one level deep.
3. **The join is strict.** A member with no partner on the other side is an error, unless the map pairs it or `except` leaves it out. Nothing is left unjoined by accident.
4. **Values do not join by name.** Only pins and interfaces do. Values are related with `==` (page 04).

### 4.4 Chains

1. **`.p ~> .x ~> .y ~> .q` joins `.p` to the first terminal of `.x`,** `.x`'s second terminal to `.y`'s first, and so on, ending at `.q`. A part's two terminals, and which comes first, are given by its DC statement (page 07). A part with none cannot be in a chain.
2. **A chain may start and end at a pin,** and may pass through a pin: `.a ~> .node ~> .b` puts `.node` on the net between them.
3. **A group alone between two pins of a chain puts each member in parallel between them** (page 02). A group may be written in the chain itself, with no name: `.v.pos ~> 2 x Capacitor { ... } ~> .v.neg`. Its members are then named from its type and the chain's ends.
4. **A chain says one current passes through its parts.** A chain whose inner nets have nothing else joined to them passes the same current through every part. When the chain runs from a rail's `pos` to its `neg`, from one rail to another, or from a driven logic pin, the solver writes Kirchhoff's voltage law over its parts' DC models, before anything is picked. That is how an LED's current picks its resistor.
5. **A chain also carries what its start sees to every part in it:** the rail's peak, its reverse peak, the fault current the parts upstream allow. In the reset these are read with `chain_start()` (page 10), not given by the checker.

### 4.5 Net names

1. **A net is named by narrowing the `.net` of a pin on it:** `.supply.pos.net &= "VCC"`. Every pin joined to that pin is on `VCC`.
2. **Only a board names a net with `&=`.** A part, a module or an interface that did so would give every instance the same net. An interface may offer a name with `?=`; that's how a rail's ground is `GND` (`.neg.net ?= "GND"` in `Rail`). By page 04, that default gives way to any name a board gives a pin joined to it.
3. **Joined pins that name their net differently are an error.**
4. **A net nobody names is called after its first pin's path:** `net-led.anode`.
5. **Two boards may each have a `GND`.** They are two nets.

### 4.6 Reach

1. **A join may name the members a module declares,** at any depth through the module's own interfaces (`.reg.vin.pos`), and the pins of a part the user passed to the module as a type argument (`.reg.ic.pg` of `Buck<Lt8641>`) (question 3).
2. **A join may not name a pin of a part that a module declares inside itself.** A join can change what a module does, unlike a relation, which can only remove possibilities (page 04).
3. **A pin of a part must be joined to something unless its pin table says it may float** (page 07). A port of a module that nothing joins connects nothing. `unused .x` says, at any depth, that a function or port is meant to stay unused, so no finding is made for it.

### 4.7 Order

The order of joins never matters.

### Errors

| Error | Example | Message |
|---|---|---|
| A pin against an interface | `.supply ~ .r1.a` | `` `.supply` is a Rail and `.r1.a` is a pin: name the Rail's pin, `.supply.pos` `` |
| A member with no partner | `.header ~ .chip` with `.gpio5` unmatched | `` these have no partner: `.header.gpio5` (did you mean `{ .gpio5 ~ .io5 }`?), `.chip.io5`; pair them in `{ }`, or leave them out with `except` `` |
| A map or `except` on two interfaces of one kind | `.a ~ .b { .x ~ .y }` with `.a` and `.b` both Rails | `two Rails join whole, pin by pin; a map is for ports of different kinds` |
| A part in a chain with no DC statement | `.v.pos ~> .u1 ~> .v.neg` | `` `.u1` (Mcu) has no DC statement, so a chain cannot pass through it; join its pins with `~` `` |
| A group that is not alone between two pins | `.v.pos ~> .r ~> .decoupling ~> .v.neg` | `` `.decoupling` is a group; in a chain it stands alone between two pins, each member in parallel `` |
| A net named outside a board | `.supply.pos.net &= "VCC"` in a module | `only a board names a net: name it where the board uses this module` |
| Two names on one net | `"A"` and `"B"` on joined pins | ``these pins are one net but name it differently: `A` on `.supply.pos`, `B` on `.r.a` `` |
| A join inside a module | `.reg.ic.fb ~ .x` where `.ic` is the module's own part | `` `.reg.ic` is a part inside the module `Buck`; a join reaches only its ports `` |
| A pin left unjoined | `.u.en` joined to nothing | `` `.u.en` is joined to nothing; join it, mark it unused, or its pin table says whether it may float `` |

## 5. What is not here

- **Systems and the mates of connectors.** A system joins boards' ports with `~`, and two connectors mate by joining their `.mating` ports. Page 06 covers both.
- **A part's DC statement and its pin table.** These are on page 07.
- **A requirement that two pins share a net,** which today is `tie`. In the reset it is a `check` (page 09) over `net(...)` (page 10).
- **The routing intent of a net** (its width, impedance, length). This is in the physical file, rebuilt later.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `~` has six meanings; a system's `~` "makes no net" | `~` means "join"; a net is what joins make on one board | One meaning (the audit's question 2) |
| A rename map `{ gpio4 = io4 }` | `{ .gpio4 ~ .io4 }` | No `=` anywhere; the map says what it does |
| `except { gnd vdd }` with bare names | `except { .gnd .vdd }` | A member is written with its dot |
| `?~`, a default join a board replaces | Cut (question 2) | A choice of joins is a member with a default and a conditional join |
| `tie .a ~ .b`, a join that is a requirement | A `check` | A requirement is not a join |
| `bridge .a ~> .b`, plus `dc resistor .a .b .resistance`, plus the equations | One DC statement gives the terminals (page 07) | A part states its physics once |
| Which interface values `~` does not share is a list of names in the checker (`is_level`, `is_pin_figure`) | `own` on the member (question 1) | std says it, not Rust |
| The checker gives a chain's parts the rail's peak, reverse peak and fault current, by role | std reads `chain_start()` | The knowledge moves to std |

## 7. Open choices for the owner

1. **How an interface says a value belongs to each end and is not shared by a join** (a rail's `.current`, a logic pin's `.vih`). Recommended: the word `own` after the type, `.current: Current own`, beside `optional`. That's language, since it changes what `~` means, so it is not an attribute. The other way is the opposite default: values are each end's own unless declared `shared`. But most values of an interface are the connection's (a rail's voltage, a bus's frequency).
2. **`?~`, a join a part offers and a board replaces** (the `Lt8641`'s `BIAS` on ground unless the board joins it to the output). Recommended: cut it. A part offers the choice as a member with a default, and joins by it: `.bias_from: BiasFrom ?= BiasFrom::Ground` with a conditional join (page 11). The choice then has a name the board states, and a join is never silently undone. The other way keeps `?~`.
3. **How deep a join may reach into a module.** Recommended: only to the module's own members and the pins of the parts the user passed as type arguments, as ADR 0120 has it. The other way lets a join reach any pin at any depth, which is easy for a quick fix but lets a board rewire a module's insides.
4. **The map syntax.** Recommended: `.header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }`. The other way is `.header ~ .chip with { .gpio4 ~ .io4 } except { ... }`, with a word before the map.
