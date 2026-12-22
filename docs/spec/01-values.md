# 01 Values: numbers, units, ranges, tolerances

Status: accepted by the owner on 2026-12-21.

## 1. What a value is

A value is a quantity with a dimension, and it is always a range: every number it may be, from a low end to a high end. A single number is a range whose ends are equal. netsmith judges a design in the worst case, so a value is never one guess inside its range. It is the whole range.

Each value has one dimension, such as voltage, current or time. Values of different dimensions are never compared or added. A value with no dimension is a `Number`.

## 2. Syntax

### Numbers and units

```text
3.3V    10kohm    100nF    4.7uH    5mA    2.5ns    1.6mm    20MHz
```

A number is digits with an optional decimal point: `3`, `3.3`, `0.15`. A unit comes right after the number, with no space between them. An SI prefix may come before the unit:

| Prefix | f | p | n | u | m | k | M | G | T |
|---|---|---|---|---|---|---|---|---|---|
| Factor | 10⁻¹⁵ | 10⁻¹² | 10⁻⁹ | 10⁻⁶ | 10⁻³ | 10³ | 10⁶ | 10⁹ | 10¹² |

Lowercase `m` is milli and uppercase `M` is mega, so `1mohm` is a milliohm and `1Mohm` is a megohm.

The units, and the type of a member that holds each:

| Unit | Type | Unit | Type |
|---|---|---|---|
| `V` | `Voltage` | `F` | `Capacitance` |
| `A` | `Current` | `H` | `Inductance` |
| `ohm` | `Resistance` | `C` | `Charge` (the coulomb) |
| `S` | `Conductance` | `J` | `Energy` |
| `W` | `Power` | `Hz` | `Frequency` |
| `s` | `Time` | `m` | `Length` |
| `degC` | `Temperature` | `K` | `TemperatureDifference` |
| none, `%`, `ppm` | `Number` | | |

- **A type may also be a unit expression,** for a dimension with no name: `.slew: V/s`, `.theta: K/W`. It is built from units with `*`, `/` and whole powers (`m^2`), with no prefix (`mV/s` is refused), and it is the same type as any other spelling of that dimension, so `V/s` is the type of `.voltage / .time`. A unit expression that names a dimension with a name is refused, with the name to write (`ohm*F` is `Time`).
- **`%` and `ppm` are numbers.** `5%` is 0.05 and `20ppm` is 0.00002. They take no prefix.
- **Every unit has one spelling, in ASCII.** It is `ohm`, never `Ω`, and `u`, never `µ`.
- **There is no exponent form and no hex form.** There is no `5e3` and no `0x1A`. Write `5k` with its unit.
- **A text value is written in double quotes:** `"3V3"`, `"SOT-23-5"`. Its escapes are `\"`, `\\`, `\n` and `\t`. Text has no dimension and no range, and it is only ever equal or not equal. Text is only for what is really free text: a net name, a package name, an order code. A fixed set of words is an enum (page 03).

### Ranges

```nsm
1.8V..2.2V        // from 1.8 V to 2.2 V
0.15mm..          // 0.15 mm or more, with no upper limit
..5mm             // 5 mm or less, with no lower limit
0A .. .max_current  // from 0 A to whatever the member .max_current is
```

- A range is written low end first, with `..` between the ends.
- Either end may be left out, which makes that end open: no limit on that side. An open end is not a very large number, and nothing is printed for it.
- An end may be a member or an expression over members, which is then a value like any other (section 4).

### Tolerances

```nsm
3.3V +/- 5%       // 3.135 V to 3.465 V
100ohm +/- 5ohm   // 95 ohm to 105 ohm
```

`x +/- t` is the range `x - t .. x + t` when `t` has the dimension of `x`, and `x * (1 - t) .. x * (1 + t)` when `t` is a `Number`. There is one spelling, `+/-`.

### Arithmetic

`+`, `-`, `*`, `/`, unary `-` and parentheses. `+` and `-` need the same dimension on both sides. `*` and `/` make a new dimension: `.current * .resistance` is a voltage, and `.resistance * .capacitance` is a time.

A message names a dimension by its quantity (`a Voltage and a Current cannot be added`, `a Current cannot be subtracted from a Voltage`), and a dimension with no name by its unit expression (`V/s`).

## 3. An example

```nsm
module Divider {
    .vin: Voltage
    .vout: Voltage
    .rtop: Resistance
    .rbottom: Resistance

    .vin &= 12V +/- 5%
    .rtop &= 100kohm +/- 1%
    .rbottom &= 22kohm +/- 1%
    .vout == .vin * .rbottom / (.rtop + .rbottom)    // 2.02 V to 2.31 V
    .vout <= 3.3V
}
```

`.vout` is not one number. It is every voltage the divider can give for every input and every pair of resistors inside their tolerances, and `.vout <= 3.3V` must hold for all of them.

## 4. Rules

### 4.1 The range of an expression

The value of an expression is the exact range it takes as the design's ranges vary: every range a design states (a value, a tolerance, the environment) and every pick is one quantity, the same wherever it is read. A member that appears twice is the same value both times, so `.x - .x` is `0`, not `.x`'s width times two. A member that an equation works out keeps its link to the ranges it comes from: `.ripple`, worked out from `.vin.voltage`, and `.vin.voltage` itself are judged together, at one input voltage. How the tool keeps to this is the engine's, not the language's.

- The tool may give a range a little wider than the exact one when the arithmetic cannot be exact. It never gives a narrower one, so a check that passes always holds.
- When the widening decides a result, the message says the range was widened and by how much, rather than presenting a widened range as exact.
- A decimal literal is held as the nearest number the tool can hold, which may be half a unit in its last place from the literal.

### 4.2 Open ends

- **Arithmetic keeps an end open:** `(1V..) + 2V` is `3V..`, and `6V - (1V..)` is `..5V`.
- **Zero times an open end is zero.**
- **A tolerance on a range with an open end is refused.**
- **Where a value must be a number, a range with an open end is refused.** For example, a board's coldest and hottest temperatures. The message names the member and the end that is missing, or the point of a curve (page 11), which has no member.
- **A statement ends at a newline,** so a line that ends at `..` leaves the range open. To break a range across lines, put it in parentheses, where a newline is a space, or begin the next line with an operator (page 02).

### 4.3 Ends that are values

- An end that is itself a range counts at its widest: the lowest value of the low end to the highest value of the high end.
- While an end has no value yet, a statement that reads it claims nothing: it narrows nothing and refuses nothing. The build lists it as not evaluated, with the range as written.
- A tolerance needs numbers on both sides. `.x +/- 1%` is refused, since a tolerance on a member is a relation (page 04).

### 4.4 Temperatures

- A `Temperature` is a point on the scale and a `TemperatureDifference` is a distance between two points. A `Temperature` is written in degrees Celsius, `degC`, and a `K` literal is always a `TemperatureDifference`.
- `degC` is the one unit whose zero is not the zero of its dimension: `0degC` is 273.15 K, so `-40degC..125degC` is 233.15 K to 398.15 K. A sign on a literal belongs to the number: `-40degC` is minus forty degrees Celsius. `degC` takes no prefix.
- The arithmetic keeps the two apart:
  - a temperature minus a temperature is a difference;
  - a temperature plus or minus a difference is a temperature;
  - a difference plus or minus a difference is a difference;
  - a difference times or divided by a number is a difference.
- Two temperatures cannot be added, and a difference cannot be stored in a `Temperature` member or the other way round. So `85degC +/- 5K` is 80 °C to 90 °C, `.rise: TemperatureDifference` holds `10K`, and `10degC + 20degC` is refused. A tolerance on a temperature is a difference, never a `Number`: `85degC +/- 5%` is refused.
- In a product or a quotient (`K/W`, `ppm/K`) the temperature is a difference.
- A message shows a temperature in both kelvin and Celsius, and a difference in kelvin.

### 4.5 Errors

| Error | Example | Message |
|---|---|---|
| The low end is above the high end | `3V..1V` | `the low end of the range is above the high end: 3V..1V` |
| A sum or difference of two dimensions | `3V + 2mA` | `a Voltage and a Current cannot be added` |
| A value of the wrong dimension for its member | `.resistance &= 5mA` | `.resistance holds ohm, but this value is A` |
| An unknown unit | `3parsec` | `unknown unit 'parsec'` |
| A second spelling of a unit or of `+/-` | `10kΩ`, `4.7µF`, `±` | `write 'ohm'` (or `u`, or `+/-`) |
| A tolerance in `degC` | `85degC +/- 5degC` | `a tolerance is a difference of temperatures: write it in kelvin (85degC +/- 5K)` |
| A sum of two temperatures | `10degC + 20degC` | `cannot add two temperatures; a temperature plus a difference (in K) is a temperature` |
| A difference stored as a temperature, or the other way | `.temp_max &= 10K` where a point is meant | `.temp_max holds a Temperature, but this value is a TemperatureDifference` |
| A unit expression for a dimension with a name | `.tau: ohm*F` | `ohm*F is a Time: write Time` |
| A tolerance on a range with an open end | `(100ohm..) +/- 5%` | `cannot give a tolerance to a range with an open end` |
| A tolerance on a member | `.x +/- 1%` | `a tolerance needs numbers; to bound a member, write a relation` |
| A prefix on `degC`, `%` or `ppm` | `5mdegC` | `degC takes no prefix` |
| A divisor whose range includes zero | `1V / (0A..1A)` | `the divisor 0A..1A includes zero` |
| A space between a number and its unit | `3.3 V` | `write the unit right after the number: 3.3V` |

## 5. What is not here

- **The ends and centre of a range.** `min(.x)`, `max(.x)` and `nominal(.x)` are functions (page 11).
- **A value that depends on another.** For example, a rating in steps over temperature, a logic level as a fraction of its supply, or a capacitance from its bias curve. Today each has its own syntax (`to`, `at ... interpolated`, a catalog cell's derating). In the reset they are one kind of value, a curve, on the functions page (page 11).
- **Enums.** A value from a fixed list is on page 03.
- **Angles and placement.** These belong to the physical file, which is rebuilt later.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `ohm` or `Ω`, `u` or `µ`, `+/-` or `±` | `ohm`, `u` and `+/-` only | One correct way |
| `g` (grams) is a unit, but there is no type for it; `S` is a unit with no type | `g` is cut; `S` has the type `Conductance` | Every unit has a type, and every type has a unit |
| No `Energy`: hold-up and charge-time formulas work in `C` and `V²` | `J` and `Energy` | std needs it once the rules move there |
| `5e3`, `0x1A` | cut | Unused in std and the examples (hex appears in one file) |
| `0A .. .x` needs a space so it isn't read as three dots | The spacing never changes meaning: `0A...x` and `0A .. .x` are the same | Whitespace carries no meaning except the newline that ends a statement |
| The arithmetic may widen a range without saying so | A widening that decides a result is reported | A worst-case tool says when it was not exact |
| `10degC + 20degC` is accepted (576.3 K) | Refused: `Temperature` and `TemperatureDifference` are two types | A rise can no longer be stored as a temperature |
| Only 13 named quantity types; a member of another dimension cannot be declared | A unit expression is a type (`.slew: V/s`) | std never waits for a new type name |
| Text for fixed sets of words (`"top"`, `"hide"`, `"forbid"`) | Enums | Checked names, one correct spelling |

## 7. The owner's choices

Decided on 2026-12-21:

1. **A dimension with no name:** a unit expression is a type (`.slew: V/s`), beside the named types.
2. **Unit spellings:** ASCII only, `ohm`, `u` and `+/-`.
3. **Temperatures:** `Temperature` and `TemperatureDifference` are two types.
4. **Text:** only for what is really free text. Every fixed set of words is an enum.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **Units that cannot be added are named by their quantities:** `a Voltage and a Current cannot be added`.
