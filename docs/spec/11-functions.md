# 11 Functions and conditionals

Status: accepted by the owner on 2026-12-21.

## 1. What this page is

The expressions that the other pages use and leave for this one:

- **operators:** arithmetic, comparisons, and `and`, `or`, `not`;
- **built-in functions:** the ends and centre of a range (`min`, `max`, `nominal`) and the math the formulas need (`abs`, `sqrt`, `ln`, `exp`);
- **conditionals:** `if` and `match`, for a value and for a block of statements;
- **curves:** a value that depends on another, such as a rating in steps over temperature or a capacitance over its bias. Today these use three spellings of their own: `to`, `at ... interpolated`, and a catalog cell's `derate ... by bias`;
- **user functions:** a formula with a name, written once in std or a project (the audit's decision 5).

One idea carries the page: **every value is a range, `Bool` too.** A `Bool` is `true`, `false`, or either (page 03: "before it is stated, it is either value"). A relation used as a `Bool` is `true` when it holds for every value, `false` when it holds for none, and either when it holds for some. Each conditional then says what it does with "either", and the worst case stays the rule.

## 2. Syntax

### Operators

| Operators, from the tightest | Meaning |
|---|---|
| `-x` | negation |
| `*` `/` | product, quotient; units multiply and divide (page 01) |
| `+` `-` | sum, difference; the same quantity on both sides |
| `..` `+/-` | a range, a tolerance (page 01) |
| `==` `!=` `<=` `>=` `<` `>` `in` | comparisons, as a `Bool` |
| `not` | |
| `and` | |
| `or` | |
| `else` | the fallback of an `optional` (page 04) |

Parentheses group. Inside an expression `==` is a comparison; as a statement it is the equation of page 04.

### Built-in functions

| Function | Gives |
|---|---|
| `min(x)`, `max(x)` | The low and high end of the range `x`, as a range of one value |
| `nominal(x)` | The centre of `x` |
| `abs(x)` | `x` with its sign dropped, of the same type |
| `sqrt(x)` | The square root; `x`'s unit must be a square (`sqrt(.l * .c)` is a `Time`) |
| `ln(x)`, `exp(x)` | The natural logarithm and its inverse, of a `Number` |

### Conditionals

```nsm
if .vin.voltage > 5V then 2 else 1                         // an expression

match .dielectric {                                        // an expression, by variant
    Dielectric::C0G => 0%
    Dielectric::{X5R, X7R} => 15%
}

if given(.max_dcr) {                                       // statements (page 04)
    .dcr <= .max_dcr
}

if .enable == Enable::External {                           // statements, with else
    .control: Pin
    .ic.en ~ .control
} else {
    .ic.en ~ .vin.pos
}

match .enable {                                            // statements, by variant
    Enable::Tied => { .ic.en ~ .vin.pos }
    Enable::External => {
        .control: Pin
        .ic.en ~ .control
    }
}
```

`if` and `match` are one construct each. With `then` and `else` they give a value; with braces they hold statements.

### Curves

```nsm
.max_voltage: Voltage over Temperature                     // a type: a Voltage for each Temperature
.max_voltage &= steps { 70degC: 5.5V, 85degC: 4.2V }       // 5.5 V up to 70 °C, 4.2 V above, to 85 °C
.bias_ratio &= linear { 0V: 1, 5V: 0.5 }                   // straight lines between the points

.bias <= .max_voltage(board(Environment).temperature)      // a curve read at a value
```

### User functions

```nsm
/// Two resistances in parallel.
fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)

/// The time constant of an RC network.
fn tau(r: Resistance, c: Capacitance): Time = r * c
```

## 3. An example

```nsm
/// How an LDO's enable pin is driven.
enum Enable { Tied; External }

module Ldo<Ic: LdoIc> {
    .vin: Rail
    .vout: Rail
    .ic: Ic
    .enable: Enable
    .enable ?= Enable::Tied                                // was `.ic.en ?~ .vin.pos`

    match .enable {
        Enable::Tied => { .ic.en ~ .vin.pos }
        Enable::External => {
            .control: Pin                                  // a port only when the board drives EN
            .ic.en ~ .control
        }
    }
}

/// A supercapacitor, derated by temperature as its datasheet prints it.
generic Supercap {
    .p: Pin passive
    .n: Pin passive
    .bias: Voltage
    .max_voltage: Voltage over Temperature

    .bias == voltage(.p, .n)
    check .bias <= .max_voltage(board(Environment).temperature else 25degC)
        else error "{self} is rated {.max_voltage(board(Environment).temperature else 25degC)} at the board's temperature, under the {.bias} across it"
}

/// A ceramic capacitor keeps a fraction of its capacitance under bias.
generic Capacitor {
    .capacitance: Capacitance
    .bias: Voltage
    .bias_ratio: Number over Voltage
    .bias_ratio ?= 1                                       // a flat curve, for rows that publish none
    .effective_capacitance: Capacitance

    .effective_capacitance == .capacitance * .bias_ratio(abs(.bias))
}
```

A catalog row gives the curve in its cell as the same literal (page 08):

```csv
mpn,capacitance,bias_ratio,max_voltage,package,source
ACME-C47U,47uF +/- 20%,"linear { 0V: 1, 6.3V: 0.5 }",6.3V,0805,https://example.invalid/acme-c47u.pdf page 4
```

## 4. Rules

### 4.1 `Bool` and the worst case

1. **A `Bool` is `true`, `false`, or either.** A comparison is `true` when it holds at every point of the ranges its sides read (page 04), `false` when it holds at none, and either when it holds at some.
2. **`not` turns `true` and `false` round and leaves either.** `a and b` is `false` when either side is `false`, `true` when both are `true`, and either otherwise. `or` is the same with `true` and `false` swapped.
3. **A check holds only when its condition is `true`** (page 09). Either is a failure, since some value fails it.
4. **A relation inside `if c { ... }` holds wherever `c` is `true`:** at every point of the design's ranges where `c` holds (page 04), so for `true` everywhere and, for either, at the points where it is `true`. One inside its `else { ... }` holds wherever `c` is `false`.
5. **A condition that reads a value with no value has no value itself.** It is not `true`, `false` or either: no branch is taken, and everything that reads a branch is not evaluated (an `if`'s value, and the relations and checks inside `if c { ... }` and its `else`). On a board with no environment, `if board(Environment).life == Life::End then ... else 1` has no value, and nor has what reads it. Not evaluated is not a severity (page 09).

### 4.2 Built-in functions

1. **`min(x)` and `max(x)` are the ends of `x`.** `min(.a) <= max(.b)` says "for some value", where `.a <= .b` says "for every value" (page 04). Over a set, `min` and `max` are page 10's aggregates; the form `x in S:` tells them apart.
2. **`nominal(x)` is the centre of `x`,** halfway between its ends. A tolerance's centre is the value it was written around (`3.3V +/- 5%` gives `3.3V`). It is for reports and for formulas that a datasheet writes at the nominal value; a relation over it does not hold the worst case.
3. **`sqrt` takes a unit whose powers are all even,** and gives half of each. `ln` and `exp` take and give a `Number`.
4. **A function of a range is the range of its results** over every value of the arguments, as an operator is (page 01).

### 4.3 Conditionals

1. **`if c then a else b`** is `a` when `c` is `true`, `b` when it is `false`, and the range that covers both when `c` is either. `a` and `b` have one type. An `if` that gives a value always has `else`. `else` takes the rest of the expression, so an `else` branch that is a comparison is written in parentheses, on one side or the other: `(if c then a else b) <= x` or `else (b <= x)`.
2. **`match x { V => e; ... }`** chooses by the variant of `x`. Its arms are one per line or separated by `;`, as a block's statements are, never by a comma. Every variant of the enum must be covered once. An arm may name several variants with `Enum::{A, B}` (page 03). When `x` may be one of several variants, the result is the range that covers their arms.
3. **`if c { ... } else { ... }` holds statements:** relations, checks, joins and declarations. Each holds as 4.1 says. `else` is optional here, and `else if` chains.
4. **`match x { V => { ... }; ... }` holds statements by variant,** and covers every variant, as the expression form does. A variant with nothing to state is written `V => {}`.
5. **Blocks nest,** and their conditions join with `and`.
6. **A condition on a join or a declaration must be `true` or `false` once the design is checked, before the solve.** It may read what the design states (narrowings, defaults, enums, `given`), not what the solver picks or the DC analysis gives. A circuit that depends on a pick would change the netlist during the solve.
   The checker refuses a condition that reads a DC operand, an order or catalog column, a pin's `.current`, the left side of an `==`, anything through a member of a generic type, or `voltage`, `up_at`, `time_at` or `connected`. `given(.x)` reads `.x`. A pin is no value, so `given` of a pin that is a DC operand is the design's. A member whose type is a type parameter is not a member of a generic type: it is one known part in each instance (`.ic` of `Buck<Ic: BuckIc>`), so `if given(.ic.en) { .ic.en ~ .vin.pos }` is known before the solve. The board decides the rest: a condition whose members the board leaves with no value, or that one statement changes, is an error there.
7. **A member declared inside a branch exists only when that branch is taken.** Reading it, joining it, or narrowing it from outside the branch is an error when the branch is not taken, with the message naming the condition. One name may be declared in two branches with one type: it is one member, present when either is taken.

### 4.4 Curves

1. **`Y over X` is a type:** a `Y` for each value of `X`. A member of a curve type accepts a value of `Y`, which is the same for every `X`, from a statement or a catalog cell (a `.bias_ratio` of `1`).
2. **`steps { x1: y1, x2: y2, ... }`** is `y1` up to and at `x1`, `y2` above `x1` up to and at `x2`, and so on. Above the last point it is not given. The points rise.
3. **`linear { x1: y1, x2: y2, ... }`** is the straight line between each pair of points. Below the first and above the last it is not given.
4. **A curve is read by calling it with a value of `X`:** `.max_voltage(.t)`. With a range, the result is the range of the curve over all of it. A value that is not given, past the end of a curve, is handled where it is read (page 04).
5. **The points may be expressions** in an equation: `.voh == steps { 8mA: .vdd.voltage - 0.4V }` says a logic level that holds up to 8 mA. A narrowing may read members too, and waits for them (page 04).
6. **A catalog cell holds a curve as the same literal,** quoted for its commas.

### 4.5 User functions

1. **`fn name(a: T, ...): R = expr` names a formula.** It is declared at the top level of a file, beside definitions, and is imported as they are (page 13). Its name is lower case, and it may not take the name of a built-in function or a question of page 10.
2. **A function is pure.** Its body reads its arguments and calls other functions; it reads no member of the block that calls it and asks no question about the circuit. The same arguments give the same result everywhere.
3. **An argument may be any type,** a part, an interface or a set too; the body may read the members of an argument (`c.capacitance`) and aggregate over a set argument.
4. **A function may not call itself,** directly or through others.
5. **A call is checked as it is written:** the argument types and the result's type are checked where the function is declared and where it is called.
6. **Interval arithmetic widens a formula that reads one value twice** (`a * b / (a + b)` treats the two `a`s as independent). When a widening decides a result, the message says so (page 01).

### Errors

| Error | Example | Message |
|---|---|---|
| An `if` value without `else` | `if .x > 1V then 2` | `an if gives a value in both cases: add else` |
| An `else` branch that is a comparison | `if .c then 2 else 1 <= .x` | `` this `<=` compares only the else branch: write `(if c then a else b) <= x`, or `else (b <= x)` `` |
| Arms separated by a comma | `match .d { A => 1, B => 2 }` | `` arms are separated by a new line or `;`, not `,` `` |
| Branches of two types | `if .c then 1V else 1A` | `the branches of an if have one type: a Voltage and a Current` |
| A `match` that misses a variant | `match .d { Dielectric::C0G => 0% }` | `` the match does not cover Dielectric::X5R, Dielectric::X7R `` |
| A circuit condition the solver decides | `if .led.current > 1mA { .r ~ .gnd }` | `` a join's condition must be known before the solve; `.led.current` is the solver's `` |
| A member read where its branch is not taken | `.reg.control ~ .u.gpio` with `.reg.enable` `Tied` | `` `.reg.control` exists only when `.reg.enable` is `Enable::External`, and it is `Tied` `` |
| A statement `match` that misses a variant | `match .enable { Enable::Tied => { ... } }` | `` the match does not cover Enable::External; write `Enable::External => {}` if it states nothing `` |
| `sqrt` of an odd power | `sqrt(.r)` | `` the square root of a Resistance has no unit; `sqrt` takes a square, like `.l * .c` `` |
| A curve called with the wrong type | `.max_voltage(.bias)` | `` `.max_voltage` is a Voltage over Temperature; it is read at a Temperature, not a Voltage `` |
| Points that do not rise | `steps { 85degC: 4.2V, 70degC: 5.5V }` | `the points of a curve rise: 70degC comes before 85degC` |
| A function that reads a member | `fn f(): Voltage = .vin.voltage` | `a function reads only its arguments; pass .vin.voltage as one` |
| A function that calls itself | `fn f(x: Number): Number = f(x)` | `` `f` calls itself; a function is a formula, not a loop `` |
| A function named like a built-in | `fn max(...)` | `` `max` is a built-in function `` |

## 5. What is not here

- **The questions about the circuit** (`voltage`, `connected`, `board`, the aggregates). These are on page 10.
- **Power-up sequences, reverse-current scenarios and named corners** (today `sequence`, `scenario` and `corners.rs`). The audit makes them std checks over a query whose engine stays in Rust; they are on page 14.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `min`/`max` only inside `<=` and `>=`; `nominal` undocumented | Functions anywhere | One kind of thing |
| `.max_voltage &= 5.5V to 70degC, 4.2V to 85degC`, on `max_voltage` only | `steps { 70degC: 5.5V, 85degC: 4.2V }` on any member of a curve type | One form for a value over another |
| Supply rows `... at 1.1V..1.95V interpolated` | `linear { ... }` | |
| A logic level `... at 8mA` | `steps { 8mA: ... }`, read at the current | |
| `derate capacitance by bias: 0:1 5:0.5` in a cell | `linear { 0V: 1, 5V: 0.5 }` in the cell | The same literal in source and catalog |
| `?~`, a default join a board replaces | A member with a default, and a `match` or `if` on it | One default form, `?=` |
| `direction .a to .b when .dir high` | A check inside `if` | |
| `when` after a relation or a check (pages 04 and 09 as first written) | `if c { ... }` | One word for "depending on c", for values and statements |
| No user functions | `fn name(...): T = expr` | The audit's decision 5 |

## 7. The owner's choices

Decided on 2026-12-21.

1. **The design decides a condition on a join or a declaration,** before the solve, so the solver works on a fixed netlist.
2. **A curve is read by calling it with a value** of its axis, `.max_voltage(board(Environment).temperature)`.
3. **A user function reads its arguments only.** It is a pure formula.
4. **There is no `when`.** `if` and `match` hold statements as well as give values, so one word means "depending on c". Pages 04 and 09 take this spelling. (Decided after the first four, on the owner's question why both existed.)

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **A condition with no value leaves what reads its branches not evaluated,** and not evaluated is not a severity.
