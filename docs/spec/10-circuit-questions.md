# 10 Questions about the circuit, sets and aggregates

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What this page is

std states circuit rules in `.nsm`, and many rules ask about the circuit around a part. "What voltage is across this capacitor?" "What is on this bus?" "Which rail does this chain start on?" "Is SENSE joined to OUT?" Today each of these is Rust code that knows std's names: the bias rule reads `#[role(bias)]`, the I2C figures walk the bus in `connect.rs`, and the environment rules read the member named `.environment`.

In the reset the core answers a few questions about the graph and about electricity, as built-in functions, and std writes the rules with them. Three ideas carry the page:

- **A question that finds things takes the type it looks for:** `parts_on(.a, Capacitor)`, `board(Environment)`. Rust never names a std type or member; std passes the type, and the answer has that type, so its members can be read.
- **What a question finds is a set,** and a group (page 02) is a set too.
- **Aggregates** (`count`, `sum`, `min`, `max`, `any`, `all`) and `for` work over any set, in one form.

## 2. Syntax

### Sets

```nsm
{.uart0, .twim0}            // a set of members of one type
.decoupling                 // a group is a set of its members
parts_on(.a, Capacitor)     // a question's answer is a set
```

### Aggregates

```nsm
count(S)                    // how many members S has
count(x in S: COND)         // how many of them COND holds for
sum(x in S: EXPR)           // the total of EXPR over S
min(x in S: EXPR)           // the least, and max the greatest
any(x in S: COND)           // COND holds for at least one
all(x in S: COND)           // COND holds for every one

sum(c in .bulk where c.fitted: c.capacitance)    // `where` keeps only some members

for e in ends(.bus) {       // relations and checks for each member
    .resistance >= (.supply.voltage - e.levels.vol) / e.sink_current
}
```

### Questions

| Function | Answers | Type |
|---|---|---|
| `connected(.a, .b)` | `true` when `.a` and `.b` are on one net | `Bool` |
| `voltage(.a, .b)` | The voltage of `.a`'s net against `.b`'s, from the DC analysis | `Voltage` |
| `parts_on(.a, T)` | The parts of type `T`, other than this one, with a pin on `.a`'s net | a set of `T` |
| `ends(.x)` | The other instances joined to the interface `.x`, across boards too | a set of `.x`'s type |
| `chain_start(T)` | The instance of type `T` whose pin starts the chain this part is in | `optional T` |
| `upstream(T)` | The parts of type `T` in this part's chain, between its start and this part | a set of `T` |
| `board(T)` | The member of type `T` of the board this instance is on | `optional T` |
| `used(.o)` | `true` when the offer `.o` is used (page 07b) | `Bool` |

`given(.x)` is on page 04. `min(.x)` and `max(.x)` of one range, with no set, are on page 11.

## 3. An example

```nsm
/// The rules std states for every capacitor.
generic Capacitor {
    .a: Pin passive
    .b: Pin passive
    .capacitance: Capacitance
    .max_voltage: Voltage
    .bias: Voltage

    .bias == voltage(.a, .b)          // was #[role(bias)] and a rule in connect.rs
    .bias <= .max_voltage             // a bare capacitor is rated for its rail
}

/// Pull-ups for an I2C bus, sized from every end on it.
module I2cPullups {
    .bus: I2c
    .supply: Rail
    .trace_capacitance: Capacitance
    .bus_capacitance: Capacitance
    .scl: Resistor
    .sda: Resistor

    .supply.pos ~> .scl ~> .bus.scl
    .supply.pos ~> .sda ~> .bus.sda

    // was about 240 lines of bus figures in connect.rs
    .bus_capacitance == sum(e in ends(.bus): e.capacitance) + .trace_capacitance

    for e in ends(.bus) {
        check .sda.resistance >= (.supply.voltage - e.levels.vol) / e.sink_current
            else error "{self}: {.sda.resistance} is too low for {e} to pull the bus below {e.levels.vol}"
    }
}

/// What every part is checked against.
generic Part {
    .temp_min: Temperature
    .temp_max: Temperature

    // was environment.rs; not evaluated on a board with no environment
    check board(Environment).temperature in .temp_min .. .temp_max
        else error "{self} is rated {.temp_min}..{.temp_max}, and the board reaches {board(Environment).temperature}"
}

/// A TVS diode is rated for the peak of the rail its chain starts on.
generic Tvs {
    .max_clamp_voltage: Voltage
    check chain_start(Rail).peak <= .max_clamp_voltage
        else error "{self} clamps at {.max_clamp_voltage}, under the rail's peak {chain_start(Rail).peak}"
}
```

## 4. Rules

### 4.1 Sets

1. **A set holds members of one type,** or of types that all provide one generic, which is then the set's type. A set has no order and holds each member once.
2. **A set is written `{.a, .b}`, or is a group, or is a question's answer.** A set of enum variants is page 03's, `Enum::{A, B}`.
3. **`.x in S` is `true` when `.x` is a member of `S`.**
4. **A group whose count is the solver's (`1..8 x Capacitor`) is a set whose size is the solver's.** A relation over it, such as a `sum`, is one the solver holds when it picks the count.

### 4.2 Aggregates

1. **Every aggregate over a set has the form `NAME(x in S: EXPR)`,** with an optional `where COND` after `S`. `count(S)` alone counts the set.
2. **`x` is a name bound inside the aggregate,** in lower case. A bare name is looked up in the enclosing blocks, innermost first (page 02), and an aggregate is the innermost of them. A name already bound in an enclosing aggregate or `for` is an error.
3. **`sum`, `min` and `max` take a value of one quantity type** and give that type. Each is judged worst case: `sum` adds the ranges, and `min` gives the range from the least low end to the least high end.
4. **`count`, `any` and `all` take a `Bool`.** `count` gives a `Number`.
5. **Over an empty set,** `sum` is zero of its type, `count` is 0, `any` is `false`, `all` is `true`, and `min` and `max` are not given (page 04: they are handled where they are read).
6. **`for x in S { ... }` holds each relation and check of its body for every member.** A body may hold relations and checks only, no declarations or joins: a `for` states rules, and does not build circuit.

### 4.3 Questions

1. **A question reads the circuit and changes nothing.** It is a value like any other, and a relation over it is one the solver holds.
2. **`connected(.a, .b)` asks whether two pins are on one net** of one board (page 05). Pins on two boards are never connected; their boards' join is a mating, not a net.
3. **`voltage(.a, .b)` is the range the DC analysis gives** for the voltage of `.a`'s net against `.b`'s. A net the analysis cannot reach (behind a part with no DC statement, page 07) has no voltage, and a relation over it is not evaluated.
4. **`parts_on(.a, T)` finds the parts with a pin on `.a`'s net** whose type is `T` or provides `T`, and gives them as `T`.
5. **`ends(.x)` finds every other instance of `.x`'s interface joined to `.x`,** on its board and through a system's joins to other boards (page 06). It is how an `own` value (page 05) is read from each end.
6. **`chain_start(T)` and `upstream(T)` ask about the chain this part is in** (page 05). Either is an error in a part with no DC statement. A part in no chain, or a chain that starts on no instance of `T`, gives a `chain_start` that is not given and an empty `upstream`.
7. **`board(T)` reads the board this instance is on.** It finds the board's member whose type is or provides `T` (page 06: the process and the environment are found by type). A board with none gives a value that is not given. It is the one way a definition reads past its own block; it reads, and joins nothing.
8. **`used(.o)` is `true` when the offer is used** (page 07b).

### 4.4 A line's pin

1. **Every line of an offer has a `.pin`,** as every pin has a `.net` (page 05). Its values are the part's pins that the line is offered on (page 07b).
2. **`.pin` is narrowed and compared like a value of an enum:** `.u.uart1.tx.pin &= .u.pb6`, `.pin == .u.pb6`, `.pin in {.u.pa2, .u.pb6}`.
3. **A line and its pin are connected:** `connected(.u.uart1.tx, .u.pb6)` is `true` when the line is on that pin.

### Errors

| Error | Example | Message |
|---|---|---|
| A set of two types | `{.r1, .c1}` | `` a set holds one type: `.r1` is a Resistor and `.c1` a Capacitor `` |
| An aggregate over a value that is not a set | `sum(c in .r1: c.resistance)` | `` `.r1` is one Resistor, not a set; an aggregate runs over a group, a set or a question's answer `` |
| A sum of two quantities | `sum(c in .caps: c.capacitance + c.max_voltage)` | `a Capacitance and a Voltage cannot be added` |
| `any`, `all` or `count` over a value that is not a `Bool` | `any(c in .caps: c.capacitance)` | `any asks a question of each member; c.capacitance is a Capacitance` |
| A name bound twice | `for c in .caps { check all(c in .bulk: ...) ... }` | `` `c` is already bound by the `for` on line 8 `` |
| A declaration or a join in a `for` | `for c in .caps { c.a ~ .gnd }` | `a for states rules for each member; join a group with a chain instead (page 05)` |
| A question's type that is not a type | `parts_on(.a, .r1)` | `` parts_on looks for a type; `.r1` is a member `` |
| `ends` of a member that is not an interface | `ends(.r1)` | `` ends asks what is joined to an interface; `.r1` is a part `` |
| `voltage` with one pin | `voltage(.a)` | `give the pin the voltage is measured against: voltage(.a, .b)` |
| `chain_start` in a part with no DC statement | `chain_start(Rail)` in `Mcu` | `` `Mcu` has no DC statement, so it is in no chain `` |
| A pin a line is not offered on | `.u.uart1.tx.pin &= .u.pa0` | `` `.u.pa0` does not offer uart1.tx; it is offered on `.u.pa2` and `.u.pb6` `` |

## 5. What is not here

- **`min(.x)`, `max(.x)` and `nominal(.x)` of one range, `abs`, `sqrt`, `ln`, `exp`, `and`, `or`, `not`, `if`, `match`.** These are on page 11.
- **Which pin is a part's ground, and which `own` member is the current through which pin.** These are attributes, on page 12.
- **Naming a net.** That is `.net`, on page 05.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `#[role(bias)]` and the bias rule in `connect.rs` | `.bias == voltage(.a, .b)` in std | Rust knows voltages, not capacitors |
| The I2C bus figures in `connect.rs`, about 240 lines | `sum(e in ends(.bus): e.capacitance)` and a `for` in std | The knowledge moves to std |
| `environment.rs`, about 1000 lines over three crates, reading `.environment` by its name | `board(Environment)` in a check of `Part` | Found by type; the rule is std's |
| The checker gives a chain's parts the rail's peak, reverse peak and fault current, by role | `chain_start(Rail)` and `upstream(Fuse)` in std | |
| `tie .sense ~ .vout.pos` | `check connected(.sense, .vout.pos) else error "..."` | Page 09's example takes this page's spelling |
| A bank's `.total_effective_capacitance` | `sum(c in .bulk: c.effective_capacitance)` | A group is a set |
| `shared NAME limit 1 { ... }` | `check count(o in {.uart0, .twim0}: used(o)) <= 1 else error "..."` | Page 07b's example takes this page's spelling |
| No aggregate form; each figure in Rust | One form for every aggregate | |

Pages 02, 03, 07b and 09 wrote aggregates and `net(...)` before this page fixed their spelling. Once section 7 is decided, their examples take it.

## 7. Open choices for the owner

1. **How to ask whether two pins share a net.** Recommended: `connected(.a, .b)`, a `Bool`, with no value type for a net. A net is then only ever named (page 05) and asked about. The other way is a `Net` value type, `net(.a) == net(.b)`, which page 09 wrote; it lets a rule hold a net in a member, which nothing yet needs.
2. **The form of an aggregate.** Recommended: `NAME(x in S: EXPR)` for every one, with `where` to filter: `sum(c in .bulk: c.capacitance)`, `count(o in S: used(o))`, `all(e in ends(.bus): e.sink_current >= 3mA)`. It reads the same in all six. The other way is Python's, `sum(c.capacitance for c in .bulk if c.fitted)`, which is familiar but reads awkwardly for `count` and `all`.
3. **How a rule reads the board's environment.** Recommended: `board(Environment)`, which finds the member by its type, as page 06 decided, and keeps `board` from being a bare name with a meaning of its own (page 02). The other way is `board` as a value whose members are read by name, `board.environment`, which page 09 wrote; every board would then have to name its member `.environment`.
4. **How far `ends(.x)` reaches.** Recommended: through a system's joins to other boards, so a bus over a cable counts the capacitance and the ends of both boards. The other way stops at the board, and a system states its bus's figures itself.
