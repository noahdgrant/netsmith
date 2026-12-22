# 04 Relations: `&=`, `==`, `<=`, `>=`, `?=`, `optional`

Status: accepted by the owner on 2026-12-21.

## 1. What a relation is

A relation is a statement about values that must hold in the worst case: for every value the members it reads can take. A design is correct when every relation holds. The solver's job is to pick parts that make them all hold. A relation never runs once and is never "done": it is true or false of the finished design.

There are five relations, and no `=`:

| Statement | Says |
|---|---|
| `.x &= v` | **Narrowing.** `.x` is within `v`. |
| `.x == e` | **Equation.** `.x` is `e`: the same quantity. |
| `a <= b`, `a >= b` | **Bound.** At every point of the design's ranges, one side is at most, or at least, the other. |
| `.x ?= v` | **Default.** `.x &= v`, unless some narrowing states `.x`. |

A member may also be declared `optional`: a value that may not be given, which every relation that reads it must handle.

## 2. Syntax

```nsm
.voltage &= 3.3V +/- 5%                  // a narrowing
.vcc.current &= 0A .. .max_current       // a narrowing whose end is a member
.drop == .current * .resistance          // an equation
.drop * .current <= .max_power           // a bound
.current ?= 2mA..3mA                     // a default
.max_dcr: Resistance optional            // a value the datasheet may not give
if given(.max_dcr) { .dcr <= .max_dcr }  // holds only when .max_dcr is given
.dcr <= (.max_dcr else 50mohm)           // .max_dcr, or 50 mohm when it is not given
```

- **A narrowing and a default** have one member on the left. Their right side is a value (page 01), an enum variant or set (page 03), text, or `true`/`false`.
- **An equation** has one member on the left and an expression on the right.
- **A bound** has an expression on each side.
- **`optional`** comes after the type in a declaration.
- **`if c { ... }`** around relations makes them hold only while the `Bool` `c` may be `true`. The condition is any `Bool` expression (page 11).
- **`given(.x)`** is `true` when the `optional` member `.x` has a value, from any statement: a narrowing, a default or an equation. `optional` says only that having none is not a fault.
- **`a else b`** is `a` when `a` is given, and `b` when it is not. Both sides have one type, except that when one side is text the result is text (`{.qualification else "not stated"}`).

## 3. An example

```nsm
/// An LED with the resistor that sets its current.
module Lamp {
    .supply: Rail
    .current: Current
    .current ?= 2mA..3mA                  // a board may ask for another current

    .led: Led
    .r: Resistor
    .supply.pos ~> .r ~> .led ~> .supply.neg
    .led.current == .current              // the chain's current is the lamp's
}

board Panel {
    .input: Rail { .voltage &= 5V +/- 5% }
    .dim: Lamp                            // takes 2 mA to 3 mA
    .bright: Lamp { .current &= 6mA..9mA }  // replaces the default
    .input ~ .dim.supply
    .input ~ .bright.supply
}
```

The solver picks `.r` in each lamp so that the chain's current, worked out from the supply, the resistor and the LED's forward voltage, lies inside the lamp's `.current` for every value of all three.

## 4. Rules

### 4.1 Narrowing

1. **Narrowings intersect.** Two narrowings of one member that do not overlap are a contradiction, wherever and in whatever order they are written. A narrowed range is never widened again, so a library states only what is always true and offers the rest as a default.
2. **When nothing works a member out,** its range is the intersection of its narrowings. That is what a source is: `.voltage &= 5V +/- 5%`.
3. **When an equation works a member out, its narrowings are requirements** (question 1). What the equation gives must lie inside every narrowing, or the design fails with both ranges. A catalog or order row gives its columns the same way: a picked row's cell must lie inside every narrowing of its column, so `.r.resistance &= 1kohm..1.1kohm` never makes a 1 % part tighter (page 08).
4. **A narrowing or a default whose right side reads members** waits for them, and claims nothing until they have values (page 01). A default may so read a picked value: `.temp_min ?= .dielectric.temp_min` falls back to the class's range of the picked row.

### 4.2 Equations

1. **`.x == e` says `.x` is `e`.** `.x`'s range is what `e` gives, intersected with what every other equation on `.x` gives. A real value lies in all of them.
2. **Equations that share no value** are an error that names them.
3. **An equation is worked out in the worst case.** A member that appears twice in `e` is one value both times (page 01).
4. **`==` between enum, text or `Bool` values** holds when both sides are the same single value in every case.

### 4.3 Bounds

1. **`a <= b` holds when `a - b` is at most zero at every point:** for every value of every range and pick the two sides read, taken together (page 01). A quantity read on both sides is one value, so it cancels: `.x <= .x + 1V` holds however wide `.x` is. `>=` is the same with the sides swapped. Where the arithmetic cannot be exact, the tool judges a wider `a - b`, and says so when that decides (page 01).
2. **The solver uses a bound to refuse catalog rows** that cannot meet it. It never guesses a value to meet one.
3. **"For some value" instead of "for every value"** is written with the ends of a range: `min(.a) <= max(.b)` (page 11).

### 4.4 Defaults

1. **`.x ?= v` is `.x &= v`, unless a narrowing states `.x`.** Such a narrowing replaces the default; it is not intersected with it, so it need not overlap it.
2. **A narrowing states `.x` when it is on `.x` itself or on a member that a join holds equal to `.x`** (page 05), from any block, at any depth (question 2). An equation or a bound does not state `.x`: the default stays, and must then agree with it.
3. **A member has at most one default.** Two `?=` on one member, or on two members that a join holds equal, are an error that names both, unless they give the same value.
4. **`?=` is the only default.** There are no defaults per kind of part, and no default joins.

### 4.5 What nothing states

1. **A relation that reads a member with no value claims nothing.** The build lists it as not evaluated, with the member that has no value. A part the solver picks while such a relation is not evaluated is picked without it, and a finding says so.
2. **An `optional` member may be not given.** `optional` says a datasheet may leave the figure out, and that is not a fault of the design.
   - **Every relation that reads an `optional` member must say what happens when it is not given,** inside `if given(.x) { ... }`, with `.x else fallback`, or inside a `check` (page 09). A relation that reads it bare is an error when the source is checked, before any solving.
   - **Inside `if given(.x) { ... }`,** the relation holds only when `.x` is given. When it is not, the relation claims nothing and is not listed.
   - **With `.x else b`,** the value is `.x` when it is given, and `b` when it is not.
   - **An `optional` member may be read bare into an `optional` target:** `.output_esr ?= .output_cap[0].esr_here`, or an optional operand of a DC statement (page 07). When the member is not given, neither is the target, and the operand is absent.
   - **A question whose answer may be not given** (`board(Environment)`, page 10) is not an `optional` member, so reading it bare is no error. A relation or a branch that reads it while it is not given is not evaluated (page 11).
   - **What handles an `optional` member:** the `else` arm of `if not given(.x)`, `if given(.x) then .x else ...`, and an aggregate filtered by `given(...)` (page 10), beside the three forms above.
   - **A pin of a generic or an interface may be `optional` too** (`.en: Pin input optional`): a provider or an end may lack it, and a rule reads or joins it inside `if given(.en) { ... }` (page 06).
   - **A member that is not `optional` is never "not given".** If nothing states it, a relation that reads it is not evaluated (rule 1).
3. **Members whose equations wait on each other in a circle** have no value until a narrowing gives one of them a range to start from. The build names the circle and the member to state. A circle that starts and does not settle leaves its members wide, and a relation that reads one of them fails, with the widening reported (page 01).
4. **A pick that nothing limits** is a finding: a part with a value column chosen while no relation read that value. It names the part and the row taken. A range says "any value will do".

### 4.6 Reach

1. **A relation or a default may name any member at any depth,** including a member deep inside a module the block uses: `.reg.ic.max_voltage <= 40V`, `.reg.output_cap.package &= "0805"` (question 3). A relation can only remove possibilities, never break what a module says.
2. **What a join may reach is on page 05.** What a system may reach is on page 06.

### 4.7 Order

The order of statements never matters. A design means the same thing with its statements in any order.

### Errors

| Error | Example | Message |
|---|---|---|
| `=` | `.x = 5V` | `there is no '='; to say what .x may be write '&=', to say what it is write '=='` |
| A contradiction | `.v &= 3.3V` and `.v &= 5V` | ``contradiction on `.v`: 3.3V (line 4) and 5V (line 9) do not overlap`` |
| An equation outside a requirement | `.out == ...` gives 3 V..3.6 V, `.out &= 3.3V +/- 5%` | ``.out works out to 3V..3.6V, which is not inside 3.135V..3.465V`` |
| A bound that fails | `.drop * .current <= .max_power` | ``.r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW`` |
| Two defaults | `?=` in a module and in a board | ``.supply.voltage has two defaults, at line 5 and line 10; keep one, and state the other with &=`` |
| A default of the wrong type | `.voltage ?= 2mA` | ``.voltage holds V, but this value is A`` |
| `optional` on a pin or a part | `.en: Pin optional` | `only a value may be optional; a pin that may float says so in its pin table` |
| An `optional` member read bare | `.dcr <= .max_dcr` | ``this reads .max_dcr, which is optional: say what happens when it is not given (`if given(.max_dcr) { ... }`, `.max_dcr else ...`, or a check)`` |
| `given` or `else` on a member that is not `optional` | `given(.dcr)` | ``.dcr is not optional, so it is always given once stated; declare it `optional` if a datasheet may leave it out`` |

## 5. What is not here

- **`min`, `max` and `nominal`.** They are functions (page 11).
- **`check`,** a relation with its own message and severity. It is on page 09.
- **A relation made by a join.** `~` makes values equal (page 05).
- **How the solver searches.** The spec says what a correct design is. The solver's order of work is not part of the language.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `?=`, `defaults { Kind.f ?= }`, the physical file's `defaults`, `#[assembly]`, `?~` | `?=` alone | One default (the audit's question 3) |
| An interface's default gives way across a join (ADR 0148); other defaults do not, so a joined 5 V rail and a module's 3.3 V default contradict | Every default gives way to a narrowing through a join | One rule for every default |
| `==` "takes" a range only when it is the only equation, with special cases for windows and picks | A member is what its equations give; its narrowings are requirements on that | The same answer in fewer words |
| The guide says `&=` takes a constant, yet `&=` with members on its right is used | A narrowing may read members, and waits for them | Page 01 |
| `optional` on members, pin rows, catalog columns and `lines` rows, with different meanings | `optional` is for values, and for a pin a provider may lack | One meaning: it may be absent, and that is no fault |
| A relation that reads an unstated `optional` member is skipped silently | Each relation says what happens with `if given(.x)`, `.x else b`, or a `check` | The rule that reads the figure knows what its absence means; the source shows it |
| `min`/`max` allowed only inside `<=` and `>=` | Functions, page 11 | |

## 7. The owner's choices

Decided on 2026-12-21:

1. **A narrowing of a member that an equation works out is a requirement.** What the equation gives must lie inside it.
2. **A default gives way across joins,** to a narrowing of any member that a join holds equal to it.
3. **Narrowings, relations and defaults reach any depth** inside a module.
4. **`optional` stays, for values only, and is handled where it is read.** Every relation that reads an `optional` member says what happens when it is not given (`if given(.x) { ... }`, `.x else b`, or a `check`), or it is an error. (The std proof later allowed it on a pin of a generic or an interface, for a pin a provider may lack.)

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **A bound is judged at each point, on `a - b`,** so a quantity read on both sides cancels and `.x <= .x + 1V` holds.
