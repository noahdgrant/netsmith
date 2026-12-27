# Messages the spec gives no words for, for review

The owner decided on 2026-12-22 (`checker-open-questions.md`) that the messages the spec gives no text for are collected on one page, each with its rule and an example input, for the owner to mark. The rest then go into the spec's rules tables. This is that page. It replaces `messages-to-review.md`, the earlier list made from the tests' assertions: each message of that list whose words no rules table gives yet is here, with what the build prints.

## The review (2026-12-27)

An agent marked the page in the owner's place, as the owner allowed. It judged each message against the spec's rules tables, `docs/DESIGN-RULES.md`, the `netsmith-read-errors` skill, the glossary and the owner's decisions on messages.

Of the 304 messages, 237 are **keep**, 38 are **reword** and 29 are **change**. Seven entries that had no `Mark:` line now have one, all **change**: three bugs (#1951, #1955, #1956) and four rules that source never reaches. Of the 36 changes, 20 point to the bugs filed as #1951 to #1958. #1959 (a part with no KiCad mapping hides the board's findings) has no entry of its own.

What the marks found:

- **"Have one type: A and B" reads as if A and B were the type** (5 messages: range ends, the two sides of `else`, a curve's values and points, a match's arms). They are reworded as `... are of one type, and these are A and B`.
- **Units where the owner wants quantities** (2): `cannot compare V and A` (#1958) and `a tolerance on a Voltage is in V`. `cannot compare a Dielectric and a Bool` gets the same form as `01-add-dimensions`. `.x holds V, but this value is A` is kept, because pages 01 and 04 give it (and the catalog's `holds ohm, but 10mA is A` with it). The owner may want it changed with the rest.
- **No fix where one is obvious** (8): the pick lock's three `--locked` errors (name `netsmith project lock --update`), a package with no pin table, a part with no DC statement, `where` with no condition, and the track-width notes (state the current).
- **Internal words** (4): `its elaboration fails`, `the range was widened`, a group-tail path the source cannot write (`.stages[1..]`), and `a member it reads has no value` with no name.
- **A missing "did you mean"** (4): a DC operand's member, a std type that is not imported, a pin kind, a DC element. The parser's two need the suggestion that the owner's note moves out of the checker.
- **One fault, many errors** (2): a catalog row refused by a cell error also prints `there is no row to pick from`, and a second reader of a std catalog also prints four errors in std's own files.
- **Code without backticks** (5) and **grammar** (3: `1 values`, `a lcsc`, `a F`).
- **Bound words:** `has no upper bound` becomes `its range has no high end`, as `01-open-end` says, so that "bound" means only the relation.
- **Not reviewed as words:** the 13 reasons why a check is not evaluated, or a time is not given. The command line never prints them (#1952). Their words are good, except `it reads a value that is not given`, which names no value.

Open for the owner: the catalog messages repeat the file and line that the location before them already gives (`catalogs/widget.csv:2:1: error: catalogs/widget.csv line 2: ...`). Page 08's row does the same, so they are kept.

## How to mark

Each message under review has a line

- Mark (`the message's first words…`): keep / reword: ... / change: ...

Replace the choices with one of them: `keep` (the words go into the page's rules table as they are), `reword: <the new words>`, or `change: <what the rule should do instead>`. A line that quotes only a part of a message, such as `(the words after ...)`, marks that part.

## What is here

Every rule code that `netsmith-syntax`, `-semantics`, `-elaborate`, `-resolve`, `-realize` and `-pipeline` (its stages and the pick lock) emit was compared with the `### Errors` table of each language page (`docs/spec/01-values.md` to `14-cases-and-time.md`). A message is here when no row of the tables gives its words. Where a row gives one form of a code and the code has other forms, only the other forms are here. A message that only puts other names, numbers or types into a row's words is not here (`.v holds V, but this value is A/ohm` follows page 01's row). The messages that `checker-open-questions.md` marks as awaiting review are here too, under the page of their rule.

Not here:

- the physical file's, the process's and the areas' messages (`crates/netsmith-pipeline/src/physical.rs`, `process.rs`, `netsmith-realize`'s areas), whose words are in the tables of `docs/spec/physical/`;
- the words of std's own checks (`std/*.nsm`, such as `B states no environment ...`), which are std's;
- the command line's own errors (a file that cannot be read, a board that cannot be exported).

| Page | Messages to mark |
|---|---|
| 01 Values | 11 |
| 02 Members | 12 |
| 03 Enums | 11 |
| 04 Relations | 19 |
| 05 Connections | 10 |
| 06 Definitions | 27 |
| 07 Pin tables | 35 |
| 07b Pin functions | 9 |
| 08 Catalogs | 24 |
| 09 check | 16 |
| 10 Questions | 15 |
| 11 Functions | 32 |
| 12 Built-ins | 5 |
| 13 Imports and files | 18 |
| 14 Cases and time | 15 |
| The parser | 45 |
| **All** | **304** |

## How the outputs were made

Each output is what `netsmith board check <file>` prints, from a `netsmith` built from main at `5b2f7d73`, unless the entry gives another command. An input is either:

- **a lone file**: `example.nsm` alone in an empty folder (the folder is no project); or
- **a project**: a folder with `src/example.nsm`, this `netsmith.toml`

  ```toml
  [project]
  name = "example"
  netsmith = "0.13.0"
  ```

  and a `kicad.toml` that gives each invented part of the source a footprint, so that `board check` gets past the export: a row for each part and each package its pin tables name, with a pin header of as many pins as the part's pin table has rows, as in

  ```toml
  [[part]]
  kind = "Zpad"
  package = "P"
  default = true
  footprint = "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical"
  ```

  Other files of a project (a catalog, a lock) are shown with the entry.

Every part named in an input is invented for this page or for a test. `<the project folder>` stands for the folder's path, where the command line prints it. An entry that could not be made to print its message through the command line says so, and gives the test that asserts it, or the source's words if no test does.

## Problems found on the way

These look like bugs rather than wording; each is noted at its entry too.

- **`board check` drops the resolve's warnings that are not failed checks.** `09-nothing-to-accept` is never printed (`crates/netsmith-pipeline/src/stages.rs`, `guidelines` and `solver_notes` take failed checks and notes only).
- **The reasons a check is not evaluated, and a time is not given, are never printed** by `board check`. A check that is not evaluated says nothing.
- **`09-accept-not-settled` prints as a guideline named by its rule code:** `warning: T: 09-accept-not-settled guideline: the accept of ...`.
- **`07-abs-limit`'s related line prints a point as a range:** `voltage(.c.vdd.pos, .c.vdd.neg) is 6.6V..6.6V`.
- **`07b-pool-short` names the offer, not the lines:** `the pool App has 3 pins, and the board takes 4: `.u.gpio`, `.u.gpio`, `.u.gpio`, `.u.gpio``.
- **An open count that never holds says there is no row:** `.caps: 1.. x Zcap` whose sum cannot reach its bound gives `no order code of Zcap fits: there is no row to pick from`, though the table has a row; `02-open-count` is not printed.
- **`03-wrong-enum` writes "a" before a vowel sound:** `` `F::C` is a F `` (the article follows the letter, not the sound).
- **`01-compare-dimensions` names units, not quantities:** `cannot compare V and A`, where the owner's decision of 2026-12-22 names quantities everywhere (`a Capacitance and a Voltage cannot be added`).
- **Some checker messages cannot be reached from source:** `07-dc-element` (the parser speaks first), `13-manifest` and `13-cut-manifest-key` (the command line's own reader of `netsmith.toml` speaks first), `realize-duplicate-net` (the elaborator's `05-one-name-two-nets` speaks first).
- **`board check` with a part that has no KiCad mapping prints only the export's error** (`error: Margin: U1: there is no KiCad symbol for a `Zchk` yet`), and none of the checker's or the judge's findings for that board or the boards after it.

## 01 Values: numbers, units, ranges, tolerances

Spec page: `docs/spec/01-values.md`.

### `01-add-dimensions`

Rule: `3V + 2mA`: a sum or difference of two dimensions. (`netsmith-semantics/src/units.rs`)

Input (`example.nsm`):

```nsm
module M {
    .v: Voltage
    .v &= 3V - 2mA
}
```

Output:

```text
example.nsm:3:11: error: a Current cannot be subtracted from a Voltage [01-add-dimensions]
```

- Mark (`a Current cannot be subtracted from a Voltage`): keep

### `01-add-temperatures`

Rule: `10degC + 20degC`: a sum of two temperatures, and the other sums the kinds refuse. (`netsmith-semantics/src/units.rs`)

Input (`example.nsm`):

```nsm
module M {
    .t: TemperatureDifference
    .t &= 5K - 20degC
}
```

Output:

```text
example.nsm:3:11: error: cannot subtract a temperature from a difference; a temperature minus a temperature is a difference [01-add-temperatures]
```

- Mark (`cannot subtract a temperature from a difference; a temperature minus a…`): reword: a Temperature cannot be subtracted from a TemperatureDifference; a Temperature minus a Temperature is a TemperatureDifference

### `01-compare-dimensions`

Rule: `3V < 2mA`: a comparison of two dimensions. (`netsmith-semantics/src/units.rs`)

Input (`example.nsm`):

```nsm
module M {
    .v: Voltage
    .v <= 2A
}
```

Output:

```text
example.nsm:3:5: error: cannot compare V and A [01-compare-dimensions]
```

Note: The owner decided on 2026-12-22 that units that cannot be added are named by their quantities everywhere; this names the units.

- Mark (`cannot compare V and A`): change: see #1958; the words: `a Voltage cannot be compared with a Current`

### `01-negate-temperature`

Rule: `-(25degC)`: a temperature negated. (`netsmith-semantics/src/units.rs`)

Input (`example.nsm`):

```nsm
module M {
    .t: Temperature
    .t &= -(25degC)
}
```

Output:

```text
example.nsm:3:11: error: a temperature has no negative: write the sign on the number (-40degC), or negate a difference [01-negate-temperature]
```

- Mark (`a temperature has no negative: write the sign on the number (-40degC),…`): keep

### `01-open-end`

Rule: `steps { (70degC..): 5.5V }`: an open end where a number is required (01 4.2). (`netsmith-semantics/src/consts.rs`)

Input (`example.nsm`):

```nsm
module M {
    .m: Voltage over Temperature
    .m &= steps { (70degC..): 5.5V }
}
```

Output:

```text
example.nsm:3:19: error: a curve's point is a number, and `(70degC..)` has no high end [01-open-end]
```

- Mark (`a curve's point is a number, and `(70degC..)` has no high end`): keep

### `01-range-ends`

Rule: `1V..2A`: the ends of a range of two types. (`netsmith-semantics/src/consts.rs`)

Input (`example.nsm`):

```nsm
module M {
    .current: Current
    .max_voltage: Voltage
    .current &= 0A .. .max_voltage
}
```

Output:

```text
example.nsm:4:17: error: the ends of a range have one type: a Current and a Voltage [01-range-ends]
```

- Mark (`the ends of a range have one type: a Current and a Voltage`): reword: the ends of a range are of one type, and these are a Current and a Voltage

### `01-tolerance-dimension`

Rule: `3V +/- 5mA` (`netsmith-semantics/src/consts.rs`)

Input (`example.nsm`):

```nsm
module M {
    .v: Voltage
    .v &= 3V +/- 5mA
}
```

Output:

```text
example.nsm:3:11: error: a tolerance on a Voltage is in V or a Number, and this is A [01-tolerance-dimension]
```

- Mark (`a tolerance on a Voltage is in V or a Number, and this is A`): reword: a tolerance on a Voltage is a Voltage or a Number, and this is a Current

### `01-tolerance-number-temperature`

Rule: `85degC +/- 5%` (open question 5). (`netsmith-semantics/src/consts.rs`)

Input (`example.nsm`):

```nsm
module M {
    .t: Temperature
    .t &= 85degC +/- 5%
}
```

Output:

```text
example.nsm:3:11: error: a tolerance on a temperature is a difference, not a Number: write it in kelvin, as in 85degC +/- 5K [01-tolerance-number-temperature]
```

- Mark (`a tolerance on a temperature is a difference, not a Number: write it i…`): keep

### `01-unit-expr`

Rule: A unit expression that is not one: an unknown unit, a prefix, `degC`, a power too large. (`netsmith-semantics/src/units.rs`)

**a.**

Input (`example.nsm`):

```nsm
module M {
    .x: mV/A
}
```

Output:

```text
example.nsm:2:9: error: a unit in a type takes no prefix: write V, not mV [01-unit-expr]
```

- Mark (`a unit in a type takes no prefix: write V, not mV`): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .x: V/degC
}
```

Output:

```text
example.nsm:2:9: error: in a unit expression the temperature is a difference: write K, not degC [01-unit-expr]
```

- Mark (`in a unit expression the temperature is a difference: write K, not deg…`): keep

**c.**

Words (from the source; nothing printed them here):

```text
the power of V is too large
```

Note: Not triggered: `.x: V^9` checks clean. The words are from `crates/netsmith-semantics/src/units.rs`.

- Mark (`the power of V is too large`): keep

## 02 Members, paths and groups

Spec page: `docs/spec/02-members.md`.

### `02-bare-name`

Rule: A bare name that no enclosing block has. (`netsmith-semantics/src/paths.rs`)

Input (`example.nsm`):

```nsm
fn f(a: Number): Number = b
```

Output:

```text
example.nsm:1:27: error: `b` is not a parameter of this function [02-bare-name]
```

- Mark (``b` is not a parameter of this function`): keep

### `02-index-whole`

Rule: An index that is not a whole number of at least 0 (no table row: awaiting the owner's wording). (`netsmith-semantics/src/paths.rs`)

Input (`example.nsm`):

```nsm

part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
}
module M {
    .c: 4 x Capacitor
    .p: Pin abs_max 6V from .c[1.5].a
}
```

Output:

```text
example.nsm:13:32: error: an index is a whole number from 0, and this is 1.5 [02-index-whole]
```

- Mark (`an index is a whole number from 0, and this is 1.5`): keep

### `02-name-case`

Rule: A name in the wrong case (02 7.2). (`netsmith-semantics/src/naming.rs`)

**a.**

Input (`example.nsm`):

```nsm
board B {
    .c: 2 x Bool
    check NoDcr: all(capX in .c: capX) else warning "x"
    for eachOne in .c {
        check ok: eachOne else note "y"
    }
    case Backup {
    }
}
```

Output:

```text
example.nsm:3:11: error: a check name is lower_snake_case: `no_dcr` [02-name-case]
example.nsm:3:22: error: a bound name is lower_snake_case: `cap_x` [02-name-case]
example.nsm:4:9: error: a bound name is lower_snake_case: `each_one` [02-name-case]
example.nsm:7:10: error: a case name is lower_snake_case: `backup` [02-name-case]
example.nsm:7:10: error: the case `Backup` narrows nothing [14-case-narrows-nothing]
```

- Mark (`a bound name is lower_snake_case: `cap_x``): keep
- Mark (`a case name is lower_snake_case: `backup``): keep
- Mark (`a check name is lower_snake_case: `no_dcr``): keep

**b.**

Input (`example.nsm`):

```nsm
fn ParallelR(A: Number, bValue: Number): Number = A
```

Output:

```text
example.nsm:1:4: error: a function name is lower_snake_case: `parallel_r` [02-name-case]
example.nsm:1:14: error: a parameter name is lower_snake_case: `a` [02-name-case]
example.nsm:1:25: error: a parameter name is lower_snake_case: `b_value` [02-name-case]
example.nsm:1:51: error: `A` is not a member here; a variant of SimClasses is written `SimClasses::A` [03-bare-variant]
```

- Mark (`a function name is lower_snake_case: `parallel_r``): keep
- Mark (`a parameter name is lower_snake_case: `a``): keep

**c.**

Input (`example.nsm`):

```nsm
part Q {
    pins {
        .PinA bidirectional "A" "1" in my_pool
        .pin_b bidirectional "B" "2" in my_pool
    }
    offer .g: Pin input on my_pool
}
```

Output:

```text
example.nsm:3:10: error: a member name is lower_snake_case: `.pin_a` [02-name-case]
example.nsm:3:40: error: a pool name is UpperCamelCase: `MyPool` [02-name-case]
```

- Mark (`a pool name is UpperCamelCase: `MyPool``): keep

**d.**

Input (`example.nsm`):

```nsm
module Buck<ic: Bool> {}
```

Output:

```text
example.nsm:1:13: error: a type name is UpperCamelCase: `Ic` [02-name-case]
example.nsm:1:17: error: there is no type `Bool` [13-unknown-type]
```

- Mark (`a type name is UpperCamelCase: `Ic``): keep

**e.**

Input (`example.nsm`):

```nsm
enum color {
    red
    Green
}
```

Output:

```text
example.nsm:1:6: error: a type name is UpperCamelCase: `Color` [02-name-case]
example.nsm:2:5: error: a variant name is UpperCamelCase: `Red` [02-name-case]
```

- Mark (`a variant name is UpperCamelCase: `Red``): keep

### `02-not-a-group`

Rule: An index on what is not a group (no table row: awaiting the owner's wording). (`netsmith-semantics/src/paths.rs`)

Input (`example.nsm`):

```nsm

part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
}
module M {
    .r: Resistor
    .p: Pin abs_max 6V from .r[0].a
}
```

Output:

```text
example.nsm:13:32: error: `.r` is not a group; only a group's members are named with `[ ]` [02-not-a-group]
```

- Mark (``.r` is not a group; only a group's members are named with `[ ]``): keep

### `02-open-count`

Rule: An open count that held at no value up to [`OPEN_COUNT_CAP`] (open question 13): a note. (`netsmith-resolve/src/search/dfs.rs`)

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail
/// An invented capacitor.
part Zcap {
    .capacitance: Capacitance
    pins {
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }
    order (.mpn, .capacitance) {
        "ZCAP-1"  100nF  source "invented for this page"
    }
    dc open(a: .a, b: .b)
}
board B {
    .s: Rail { .voltage &= 3.3V }
    .caps: 1.. x Zcap
    .s.pos ~> .caps ~> .s.neg
    sum(c in .caps: c.capacitance) >= 100uF
}
```

Output:

```text
src/example.nsm:16:6: error: no order code of Zcap fits: there is no row to pick from [07-no-order-code]
```

Note: Not triggered: the open count `1.. x` whose sum never reaches 100uF gives `07-no-order-code` with "there is no row to pick from", though the catalog has a row. The note this rule should give is ``.caps` was tried up to 64 members, and none held`` (`crates/netsmith-resolve/src/search/dfs.rs`, line 49), which no test asserts. The output looks like a bug.

- Mark: change: see #1956


### `02-whole-group`

Rule: A member step from a whole group. (`netsmith-semantics/src/paths.rs`)

Input (`example.nsm`):

```nsm

part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
}
module M {
    .bulk: 1..8 x Capacitor
    .p: Pin abs_max 6V from .bulk.a
}
```

Output:

```text
example.nsm:13:29: error: `.bulk` is a group of 1..8, not one member: state it in the group's block, or name `[0]` [02-whole-group]
```

- Mark (``.bulk` is a group of 1..8, not one member: state it in the group's bl…`): keep

## 03 Enums, with data on a variant

Spec page: `docs/spec/03-enums.md`.

### `03-contradiction`

Rule: Two narrowings of a variant that leave none (03 rule 1). (`netsmith-elaborate/src/flow.rs`)

Input (a project, `src/example.nsm`):

```nsm
enum Color {
    Red
    Green
    Blue
}

board C {
    .color: Color
    .color &= Color::{Red, Green}
    .color &= Color::Red
    .color &= Color::Green
}
```

Output:

```text
src/example.nsm:11:5: error: contradiction on `.color`: it is already Color::Red, which is not Color::Green [03-contradiction]
    src/example.nsm:9:5: the first narrowing
```

- Mark (`contradiction on `.color`: it is already Color::Red, which is not Colo…`): reword: contradiction on `.color`: Color::Red (line 9) and Color::Green (line 11) are different variants

### `03-field-twice`

Rule: A field given twice in one variant (awaiting the owner's wording). (`netsmith-semantics/src/enums.rs`)

Input (`example.nsm`):

```nsm
enum SimClass {
    .supply: Voltage
    A { .supply &= 4.5V..5.5V; .supply &= 5V }
}
```

Output:

```text
example.nsm:3:32: error: `SimClass::A` gives `.supply` twice; a variant gives each field once [03-field-twice]
```

- Mark (``SimClass::A` gives `.supply` twice; a variant gives each field once`): keep

### `03-not-a-field`

Rule: A variant's block that states something other than one of its fields with `&=` (open question 22: awaiting the owner's wording). (`netsmith-semantics/src/enums.rs`)

**a.**

Input (`example.nsm`):

```nsm
enum SimClass {
    .supply: Voltage
    A { .supply ?= 5V }
}
```

Output:

```text
example.nsm:3:17: error: `SimClass::A` states `.supply` with ?=; a variant gives only its enum's fields, with &= [03-not-a-field]
```

- Mark (``SimClass::A` states `.supply` with ?=; a variant gives only its enum'…`): keep

**b.**

Input (`example.nsm`):

```nsm
enum SimClass {
    .supply: Voltage
    A { .supply &= 4.5V..5.5V; .other &= 1V }
}
```

Output:

```text
example.nsm:3:32: error: `SimClass::A` states `.other`, which is not a field; a variant gives only its enum's fields, with &= [03-not-a-field]
```

- Mark (``SimClass::A` states `.other`, which is not a field; a variant gives o…`): keep

**c.**

Input (`example.nsm`):

```nsm
enum E {
    .n: Number
    A {
        .n &= 1
        check .n > 0 else error "no"
    }
}
```

Output:

```text
example.nsm:5:9: error: `E::A` states something other than a field; a variant gives only its enum's fields, with &= [03-not-a-field]
```

- Mark (``E::A` states something other than a field; a variant gives only its e…`): reword: `E::A` states a check, which is not a field; a variant gives only its enum's fields, with &=

### `03-not-an-enum`

Rule: `Rail::Pos`: the name before `::` is not an enum (awaiting the owner's wording). (`netsmith-semantics/src/enums.rs`)

Input (`example.nsm`):

```nsm
interface Rail {}
module M {
    .on: Bool
    .on == (Rail::Pos == .on)
}
```

Output:

```text
example.nsm:4:13: error: `Rail` is not an enum; a variant is written `Enum::Variant` [03-not-an-enum]
```

- Mark (``Rail` is not an enum; a variant is written `Enum::Variant``): keep

### `03-set-not-enum`

Rule: `{X}` where `X` is not an enum (no table row: awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm

fn half(x: Number): Number = x / 2
interface Rail {}
module M {
    .a: half
    .b: {Rail}
    .c: Voltage over Rail
}
```

Output:

```text
example.nsm:5:9: error: `half` is a function, not a type [13-not-a-type]
example.nsm:6:9: error: `{Rail}` is a set of variants, and `Rail` is not an enum [03-set-not-enum]
example.nsm:7:22: error: a curve is over a quantity, as in `Voltage over Temperature`; `Rail` is not one [11-curve-axis]
```

- Mark (``{Rail}` is a set of variants, and `Rail` is not an enum`): keep

### `03-set-value`

Rule: A single variant where a set member is stated (awaiting the owner's wording). (`netsmith-semantics/src/enums.rs`)

Input (`example.nsm`):

```nsm
enum SimClass {
    .supply: Voltage
    A { .supply &= 4.5V..5.5V }
    B { .supply &= 2.7V..3.3V }
    C { .supply &= 1.62V..1.98V }
}
module M {
    .classes: {SimClass}
    .classes &= SimClass::B
}
```

Output:

```text
example.nsm:9:17: error: `.classes` holds a set of SimClass variants, and `SimClass::B` is one variant; write the set, `SimClass::{B}` [03-set-value]
```

- Mark (``.classes` holds a set of SimClass variants, and `SimClass::B` is one …`): keep

### `03-variant-twice`

Rule: A variant written twice in one enum (awaiting the owner's wording). (`netsmith-semantics/src/enums.rs`)

Input (`example.nsm`):

```nsm
enum E {
    A
    A
}
```

Output:

```text
example.nsm:3:5: error: `A` is already a variant of E [03-variant-twice]
```

- Mark (``A` is already a variant of E`): keep

### `03-wrong-enum`

Rule: `.color &= Dielectric::X7R` (`netsmith-semantics/src/enums.rs`)

**a.**

Input (`example.nsm`):

```nsm
enum E {
    A
    B
}
enum Fruit {
    C
}
module M {
    .e: E
    .x: Voltage
    .x &= match .e {
        Fruit::C => 1V
        E::A => 2V
        E::B => 3V
    }
}
```

Output:

```text
example.nsm:12:9: error: the match is on an E, but `Fruit::C` is a Fruit [03-wrong-enum]
```

- Mark (`the match is on an E, but `Fruit::C` is a Fruit`): keep

**b.**

Input (`example.nsm`):

```nsm
enum E {
    A
    B
}
enum F {
    C
}
module M {
    .e: E
    .x: Voltage
    .x &= match .e {
        F::C => 1V
        E::A => 2V
        E::B => 3V
    }
}
```

Output:

```text
example.nsm:12:9: error: the match is on an E, but `F::C` is a F [03-wrong-enum]
```

Note: `a F` where `an F` is meant: the article follows the first letter, not its sound.

- Mark (`the match is on an E, but `F::C` is a F`): change: see #1957

## 04 Relations: `&=`, `==`, `<=`, `>=`, `?=`, `optional`

Spec page: `docs/spec/04-relations.md`.

### `04-agree`

Rule: The rule of two definitions of one quantity that share no value (04 4.2.2). (`netsmith-resolve/src/graph/nodes.rs`)

Input (`example.nsm`):

```nsm
board B {
    .x: Voltage
    .x == 1V
    .x == 2V
}
```

Output:

```text
example.nsm:4:5: error: the equations of `.x` share no value: 1V (line 3) and 2V (line 4) [04-agree]
    example.nsm:3:5: the first equation
```

- Mark (`the equations of `.x` share no value: 1V (line 3) and 2V (line 4)`): keep

### `04-bound`

Rule: S2 (04): `.r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW` (P3). (`netsmith-resolve/src/messages.rs`)

**a.**

Input (`example.nsm`):

```nsm
board T {
    .x: Voltage
    .x &= 1V..
    .x <= 5V
}
```

Output:

```text
example.nsm:4:5: error: .x must be at most 5V, but it has no upper bound [04-bound]
```

- Mark (`.x must be at most 5V, but it has no upper bound`): reword: .x must be at most 5V, but its range has no high end

**b.**

Input (`example.nsm`):

```nsm
board T {
    .x: Voltage
    .x &= ..5V
    .x >= 1V
}
```

Output:

```text
example.nsm:4:5: error: .x must be at least 1V, but it has no lower bound [04-bound]
```

- Mark (`.x must be at least 1V, but it has no lower bound`): reword: .x must be at least 1V, but its range has no low end

**c.**

Input (`example.nsm`):

```nsm
board T {
    .x: Voltage
    .x &= 6V
    .y: Voltage
    .y &= 5V..
    .x >= .y
}
```

Output:

```text
example.nsm:6:5: error: .x must be at least .y, but .y has no upper bound [04-bound]
```

- Mark (`.x must be at least .y, but .y has no upper bound`): reword: .x must be at least .y, but .y's range has no high end

**d.**

Source: the test `crates/netsmith-resolve/tests/s04_relations.rs`, `a_bound_with_no_budget_fails_widened_and_says_by_how_much`. Not run through the command line.

Input (the test's board):

```nsm
board W {
    .r1: Resistance
    .r1 &= 500ohm..1500ohm
    .p: Power
    .p == 10V * 10V * .r1 / ((.r1 + 1kohm) * (.r1 + 1kohm))
    .p <= 30mW
}
```

Output (as the test asserts it):

```text
.p must be at most 30mW, but 66.6667mW can be above 30mW; the range was widened by 41.6667mW (it reaches at least 25mW)
```

Note: The widening clause, after S2's words. The test judges with no budget to split; the command line splits, and this bound holds, so it prints nothing. A low end says `(it reaches at most ...)` (`crates/netsmith-resolve/src/eval/judge_rel.rs`).

- Mark (`.p must be at most 30mW, but 66.6667mW can be above 30mW; the range wa…`): change: `the range was widened by ...` speaks of the judge's own work, which the source does not show: say which member's range was widened and from what, or drop the clause; and print the digits the source would write (66.7mW, not 66.6667mW)

### `04-bound-value`

Rule: `.on <= true`: a bound on what is not a quantity. (`netsmith-semantics/src/relations.rs`)

Input (`example.nsm`):

```nsm
module M {
    .on: Bool
    .on <= true
}
```

Output:

```text
example.nsm:3:5: error: a bound compares quantities, and `.on` is a Bool [04-bound-value]
```

- Mark (`a bound compares quantities, and `.on` is a Bool`): keep

### `04-circle`

Rule: The rule of a circle of equations with no narrowing (04 4.5.3). (`netsmith-resolve/src/graph/causal.rs`)

**a.**

Input (`example.nsm`):

```nsm
board B {
    .a: Voltage
    .b: Voltage
    .a == .b + 1V
    .b == .a - 1V
}
```

Output:

```text
example.nsm:4:5: error: these equations wait on each other: `.a` (line 4) and `.b` (line 5); state one of them with &= [04-circle]
```

- Mark (`these equations wait on each other: `.a` (line 4) and `.b` (line 5); s…`): keep

**b.**

Input (`example.nsm`):

```nsm
board B {
    .a: Voltage
    .b: Voltage
    .a &= 0V..1V
    .b &= 0V..1V
    .a == .b + 2V
    .b == .a + 2V
}
```

Output:

```text
example.nsm:6:5: error: these equations share no value inside their narrowings: `.a` (line 6) and `.b` (line 7) [04-circle]
```

- Mark (`these equations share no value inside their narrowings: `.a` (line 6) …`): keep

### `04-else-types`

Rule: `a else b` of two types. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .a: Current optional
    .b: Current
    .b ?= .a else 1V
}
```

Output:

```text
example.nsm:10:11: error: the two sides of `else` have one type: a Current and a Voltage [04-else-types]
```

- Mark (`the two sides of `else` have one type: a Current and a Voltage`): reword: the two sides of `else` are of one type, and these are a Current and a Voltage

### `04-equal`

Rule: The rule of an `==` between numbers that share no value (awaiting the owner's review). (`netsmith-resolve/src/eval/judge_rel.rs`)

Words (from the source; nothing printed them here):

```text
{a} must equal {b}, but {x} and {y} share no value
```

Note: Not triggered, and no test asserts it. Every `==` tried here was taken as an equation (`04-agree` or `04-works-out`). The words are from `crates/netsmith-resolve/src/eval/judge_rel.rs`; its header gives the example `.a + .b must equal .c, but 1V..2V and 3V..4V share no value`.

- Mark (`{a} must equal {b}, but {x} and {y} share no value`): keep

### `04-given-member`

Rule: `given(x)` of what is not a member. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage optional
    .y: Voltage
    .y &= if given(1V) then 1V else 2V
}
```

Output:

```text
example.nsm:4:14: error: `given` takes one member: given(.x) [04-given-member]
```

- Mark (``given` takes one member: given(.x)`): keep

### `04-left-member`

Rule: `.a * .b &= 5V`: a narrowing, default or equation whose left side is not one member. (`netsmith-semantics/src/relations.rs`)

**a.**

Input (`example.nsm`):

```nsm
module M {
    .a: Voltage
    .a + 1V == 5V
}
```

Output:

```text
example.nsm:3:5: error: the left of `==` is one member, the one the equation works out; to bound an expression, write <= or >= [04-left-member]
```

- Mark (`the left of `==` is one member, the one the equation works out; to bou…`): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .a: Voltage
    .b: Number
    .a * .b &= 5V
}
```

Output:

```text
example.nsm:4:5: error: the left of a narrowing or a default is one member; to bound an expression, write <= or >= [04-left-member]
```

- Mark (`the left of a narrowing or a default is one member; to bound an expres…`): keep

### `04-not-a-value`

Rule: `.r == .s` of two parts: a relation on what is not a value. (`netsmith-semantics/src/relations.rs`)

**a.**

Input (`example.nsm`):

```nsm

part Capacitor {
    .a: Pin passive
    .b: Pin passive
    .esr: Resistance
}
module M {
    .c: Capacitor
    .d: Capacitor
    .c == .d
}
```

Output:

```text
example.nsm:10:11: error: .c is a Capacitor, not a value; a relation states values [04-not-a-value]
```

- Mark (`.c is a Capacitor, not a value; a relation states values`): reword: `.c` is a Capacitor, not a value; a relation states values

**b.**

Input (`example.nsm`):

```nsm

part Capacitor {
    .a: Pin passive
    .b: Pin passive
    .esr: Resistance
}
module M {
    .p: Pin
    .q: Pin
    .c: Capacitor
    .d: Capacitor
    check .p == .q and .c == .d else error "x"
}
```

Output:

```text
example.nsm:12:11: error: `.p` is a pin, not a value; `==` compares values [04-not-a-value]
example.nsm:12:24: error: `.c` is a Capacitor, not a value; `==` compares values [04-not-a-value]
```

- Mark (``.c` is a Capacitor, not a value; `==` compares values`): keep
- Mark (``.p` is a pin, not a value; `==` compares values`): keep

### `04-optional-read-bare`

Rule: `.dcr <= .max_dcr` with `.max_dcr` optional. (`netsmith-semantics/src/optional.rs`)

Input (`example.nsm`):

```nsm
part R {
    .a: Pin
    .max_voltage: Voltage
}
module M {
    .x: Voltage optional
    .y: Voltage optional
    if given(.y) {
        .r: R {
            .max_voltage &= x
        }
    }
}
```

Output:

```text
example.nsm:10:29: error: this reads x, which is optional: say what happens when it is not given (`if given(x) { ... }`, `x else ...`, or a check) [04-optional-read-bare]
```

- Mark (`this reads x, which is optional: say what happens when it is not given…`): keep

### `04-picked-unevaluated`

Rule: A part picked while a constraint that reads it is not evaluated (04 4.5.1): a note. (`netsmith-resolve/src/search/dfs.rs`)

Source: the test `crates/netsmith-resolve/tests/s_search.rs`, `a_bank_with_no_environment_is_picked_without_the_sum_its_life_leaves_unevaluated`. Not run through the command line.

Output (as the test asserts it):

```text
`.c[0]` was picked while `sum({.c[0].effective_capacitance, .c[1..].effective_capacitance...}) >= 22uF` is not evaluated: a member it reads has no value
```

Note: A note. A small board here (a capacitor bounded by an optional member) did not give it.

- Mark (``.c[0]` was picked while `sum({.c[0].effective_capacitance, .c[1..].ef…`): change: name the member that has no value (here the board's environment) instead of `a member it reads has no value`, and print the sum as the source writes it, not `.c[1..].effective_capacitance...`

### `04-unlimited`

Rule: A pick with a value column that nothing reads (04 4.5.4): a note. (`netsmith-resolve/src/search/dfs.rs`)

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail

/// An invented capacitor.
part Zcap {
    .capacitance: Capacitance
    pins {
        .a  passive  "1"  "1"
        .b  passive  "2"  "2"
    }
    order (.mpn, .capacitance) {
        "ZCAP-1"  100nF  source "invented for this page"
    }
    dc open(a: .a, b: .b)
}

board T {
    .s: Rail { .voltage &= 3.3V }
    .c: Zcap
    .s.pos ~> .c ~> .s.neg
}
```

Output:

```text
note: src/example.nsm:18: nothing limits the pick of `.c`: it took ZCAP-1; any row would do
note: std/env.nsm:103: T states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged
```

- Mark (`nothing limits the pick of `.c`: it took ZCAP-1; any row would do`): keep

## 05 Connections: `~` and `~>`, and what a net is

Spec page: `docs/spec/05-connections.md`.

### `05-chain-value`

Rule: A value in a chain (awaiting the owner's wording). (`netsmith-semantics/src/chains.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
interface Rail {
    .voltage: Voltage
    .pos: Pin
    .neg: Pin
}
module M {
    .v: Rail
    .r: Resistor
    .v.pos ~> .v.voltage ~> .v.neg
}
```

Output:

```text
example.nsm:15:15: error: `.v.voltage` is a value; a chain passes through parts and pins [05-chain-value]
```

- Mark (``.v.voltage` is a value; a chain passes through parts and pins`): keep

### `05-inline-name-taken`

Rule: An inline group whose name the block already has (open question 19; awaiting the owner's wording). (`netsmith-semantics/src/chains.rs`)

Input (`example.nsm`):

```nsm

interface Rail {
    .voltage: Voltage
    .current: Current own
    .pos: Pin
    .neg: Pin
}
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
    dc open(a: .a, b: .b)
}
part Mcu {
    .vdd: Pin power
    .gnd: Pin power
    .en: Pin input
}
module M {
    .v: Rail
    .capacitor_v_pos_v_neg: Pin
    .v.pos ~> 2 x Capacitor ~> .v.neg
}
```

Output:

```text
example.nsm:27:15: error: this chain's group is named `.capacitor_v_pos_v_neg`, and this block already has a `.capacitor_v_pos_v_neg`; declare the group by name and put the name in the chain [05-inline-name-taken]
```

- Mark (`this chain's group is named `.capacitor_v_pos_v_neg`, and this block a…`): keep

### `05-join-group`

Rule: A group joined to what is not a group of its type (awaiting the owner's wording). (`netsmith-semantics/src/joins.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
module M {
    .rs: 2 x Resistor
    .r: Resistor
    .rs ~ .r.a
}
```

Output:

```text
example.nsm:10:5: error: `.rs` is a group and `.r.a` is not a group of its type: join one of its members, `.rs[0]` [05-join-group]
```

- Mark (``.rs` is a group and `.r.a` is not a group of its type: join one of it…`): keep

### `05-join-value`

Rule: A value joined (05 4.3.4; awaiting the owner's wording). (`netsmith-semantics/src/joins.rs`)

Input (`example.nsm`):

```nsm

interface Rail {
    .voltage: Voltage
    .current: Current own
    .pos: Pin
    .neg: Pin
}
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
part Capacitor {
    .a: Pin passive
    .b: Pin passive
    dc open(a: .a, b: .b)
}
part Mcu {
    .vdd: Pin power
    .gnd: Pin power
    .en: Pin input
}
module M {
    .a: Rail
    .b: Rail
    .a.voltage ~ .b.voltage
}
```

Output:

```text
example.nsm:27:5: error: `.a.voltage` is a value: only pins and interfaces join; relate values with `==` [05-join-value]
```

- Mark (``.a.voltage` is a value: only pins and interfaces join; relate values …`): keep

### `05-map-depth`

Rule: A map or `except` naming a member deeper than one level (05 4.3.2; awaiting the owner's wording). (`netsmith-semantics/src/joins.rs`)

**a.**

Input (`example.nsm`):

```nsm
part Header {
    .gpio4: Pin
    .gnd: Pin
}
part Chip {
    .io4: Pin
    .gnd: Pin
}
module M {
    .header: Header
    .chip: Chip
    .header ~ .chip { .gpio4.x ~ .io4 }
}
```

Output:

```text
example.nsm:12:5: error: these have no partner: `.header.gpio4` (did you mean `{ .gpio4 ~ .io4 }`?), `.chip.io4`; pair them in `{ }`, or leave them out with `except` [05-no-partner]
example.nsm:12:23: error: a map names a member one level deep, `.gpio4` [05-map-depth]
```

- Mark (`a map names a member one level deep, `.gpio4``): reword: a map names a member one level deep: `.gpio4`, not `.gpio4.x`

**b.**

Input (`example.nsm`):

```nsm
part Header {
    .gpio4: Pin
    .gnd: Pin
}
part Chip {
    .io4: Pin
    .gnd: Pin
}
module M {
    .header: Header
    .chip: Chip
    .header ~ .chip { .gpio4 ~ .io4 } except { .gnd.x }
}
```

Output:

```text
example.nsm:12:48: error: a map names a member one level deep, `.gnd` [05-map-depth]
```

- Mark (`a map names a member one level deep, `.gnd``): reword: `except` names a member one level deep: `.gnd`, not `.gnd.x`

### `05-no-partner`

Rule: Two groups whose counts differ joined member by member (05 4.3.3): the checker's rule, for a count only elaboration knows. (`netsmith-elaborate/src/nets.rs`)

**a.**

Input (`example.nsm`):

```nsm
module M {
    .a: 4 x Pin
    .b: 3 x Pin
    .a ~ .b
}
```

Output:

```text
example.nsm:4:5: error: `.a` is a group of 4 and `.b` a group of 3; a join pairs `[i]` with `[i]`, so these have no partner: `.a[3]` [05-no-partner]
```

- Mark (``.a` is a group of 4 and `.b` a group of 3; a join pairs `[i]` with `[…`): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .p: 1..3 x Pin
}
module N {
    .q: 2..3 x Pin
}
board B {
    .m: M
    .n: N
    .m.p ~ .n.q
}
```

Output:

```text
example.nsm:10:5: error: `.m.p` is a group of 1..3 and `.n.q` a group of 2..3; a join pairs `[i]` with `[i]`, so their counts must be one: give both the same count, or ranges from the same lowest count [05-no-partner]
```

- Mark (``.m.p` is a group of 1..3 and `.n.q` a group of 2..3; a join pairs `[i…`): keep

### `05-own-outside-interface`

Rule: `own` outside an interface (05 4.2.2; open question 22: awaiting the owner's wording). (`netsmith-semantics/src/members.rs`)

Input (`example.nsm`):

```nsm
module M {
    .current: Current own
}
interface Rail {
    .current: Current own
}
```

Output:

```text
example.nsm:2:23: error: only a member of an interface is `own`: a join shares an interface's values, and `.current` is in a module [05-own-outside-interface]
```

- Mark (`only a member of an interface is `own`: a join shares an interface's v…`): keep

### `realize-duplicate-net`

Rule: Two nets of the design with one name (05 4.5; the design stage).

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}
board B {
    .z1: Zpad
    .z2: Zpad
    .z1.a.net &= "X"
    .z2.a.net &= "X"
    unused .z1.b
    unused .z2.b
}
```

Output:

```text
src/example.nsm:15:5: error: two nets are named X: .z1.a's and .z2.a's; join them or rename one [05-one-name-two-nets]
    src/example.nsm:14:5: the other net's name
```

Note: Not triggered: the elaborator's `05-one-name-two-nets` (page 05's row) reports two nets of one name first, so the design stage's words, ``two nets are named "X", the net of `.r1.a` and the net of `.r2.b`; a name is one net: name one of them otherwise`` (`crates/netsmith-realize/tests/messages.rs`, `two_nets_of_one_name`), are not reached by a board built from source.

- Mark: change: not reached from source (`05-one-name-two-nets` speaks first); keep it as the design stage's guard, with no words to review, or drop it


### `realize-net-tail-name`

Rule: A net name on a group tail that stands for several nets (05 4.5; the design stage).

Source: the test `crates/netsmith-realize/tests/nets.rs`, `a_default_name_on_a_net_a_tail_makes_several_is_an_error`. Not run through the command line.

Output (as the test asserts it):

```text
`.stages[1..].r.neg.net` names 2 nets "GND"; name it outside the group, or name each member
```

Note: The design stage's. A narrowing written with `[1..]` in source is refused by the checker first (`02-index-whole`, "an index is a whole number from 0, and this is 1.."), so only a default from a chain's group tail reaches it.

- Mark (``.stages[1..].r.neg.net` names 2 nets "GND"; name it outside the group…`): change: only a chain's group tail reaches this, and `.stages[1..]` is a path the source cannot write; name the chain (its line) and the group as written, then say to name the net outside the group or on each member

## 06 Definitions: `part`, `interface`, `generic`, `module`, `board`, `system`

Spec page: `docs/spec/06-definitions.md`.

### `06-bound-not-generic`

Rule: A type parameter whose bound is not a generic (awaiting the owner's wording). (`netsmith-semantics/src/provides.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .a: Pin passive
}
module Buck<Ic: Resistor> {
    .x: Ic
}
```

Output:

```text
example.nsm:4:17: error: a bound is a generic, and `Resistor` is a part: bound Ic by a generic that Resistor provides [06-bound-not-generic]
```

- Mark (`a bound is a generic, and `Resistor` is a part: bound Ic by a generic …`): keep

### `06-cannot-provide`

Rule: A board or a system that provides a generic (awaiting the owner's wording). (`netsmith-semantics/src/provides.rs`)

**a.**

Input (`example.nsm`):

```nsm
generic G {
    .f: Frequency
}
board Bp provides G { }
```

Output:

```text
example.nsm:4:19: error: a board provides no generic: only a part, a module, an interface or a generic provides one [06-cannot-provide]
```

- Mark (`a board provides no generic: only a part, a module, an interface or a …`): keep

**b.**

Input (`example.nsm`):

```nsm
generic G {
    .f: Frequency
}
system S provides G { }
```

Output:

```text
example.nsm:4:19: error: a system provides no generic: only a part, a module, an interface or a generic provides one [06-cannot-provide]
```

- Mark (`a system provides no generic: only a part, a module, an interface or a…`): keep

### `06-generic-holds-part`

Rule: A generic with a part, a module or a generic with pins (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .a: Pin passive
}
module Q { }
generic G {
    .r: Resistor
    .q: Q
}
```

Output:

```text
example.nsm:6:6: error: a generic holds pins, values, interfaces and relations, and `.r` is a Resistor (part); each provider holds its own circuit [06-generic-holds-part]
example.nsm:7:6: error: a generic holds pins, values, interfaces and relations, and `.q` is a Q (module); each provider holds its own circuit [06-generic-holds-part]
```

- Mark (`a generic holds pins, values, interfaces and relations, and `.q` is a …`): keep
- Mark (`a generic holds pins, values, interfaces and relations, and `.r` is a …`): keep

### `06-generic-part-member`

Rule: A generic narrowing a part's member while a provider is not a part (open question 13; awaiting the owner's wording). (`netsmith-semantics/src/provides.rs`)

Input (`example.nsm`):

```nsm
generic Cap {
    .kind ?= PartKind::Capacitor
}
module CapStage provides Cap { }
```

Output:

```text
example.nsm:2:6: error: `.kind` is a part's member, and CapStage provides Cap as a module; a generic narrows a part's member only when every provider is a part [06-generic-part-member]
```

- Mark (``.kind` is a part's member, and CapStage provides Cap as a module; a g…`): keep

### `06-generic-table`

Rule: A generic with a pin table or order codes (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

Input (`example.nsm`):

```nsm
generic G {
    .a: Pin passive
    pins {
        .a passive "A" "1"
    }
    order (.mpn) from "g"
}
```

Output:

```text
example.nsm:3:5: error: a generic has no pin table: G declares its pins as members (`.sw: Pin output`), and each provider's table gives them [06-generic-table]
example.nsm:6:5: error: a generic has no order codes: G is not bought, and each provider is sold by its own [06-generic-table]
```

- Mark (`a generic has no order codes: G is not bought, and each provider is so…`): keep
- Mark (`a generic has no pin table: G declares its pins as members (`.sw: Pin …`): keep

### `06-interface-holds-part`

Rule: An interface with a part or a module (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

Input (`example.nsm`):

```nsm
part Resistor { }
interface I {
    .r: Resistor
}
```

Output:

```text
example.nsm:3:6: error: an interface holds no parts or modules, and `.r` is a Resistor (part); make this a module [06-interface-holds-part]
```

- Mark (`an interface holds no parts or modules, and `.r` is a Resistor (part);…`): keep

### `06-interface-provides-pins`

Rule: An interface providing a generic with pins (awaiting the owner's wording). (`netsmith-semantics/src/provides.rs`)

Input (`example.nsm`):

```nsm

generic CoaxReceptacle {
    .signal: Pin passive
    .max_frequency: Frequency
}
interface Plug provides CoaxReceptacle { }
```

Output:

```text
example.nsm:6:25: error: CoaxReceptacle has pins, and an interface provides only a generic of values (such as a process); make Plug a part or a module [06-interface-provides-pins]
```

- Mark (`CoaxReceptacle has pins, and an interface provides only a generic of v…`): keep

### `06-no-provider`

Rule: S3 (06): `no provider of BuckConverter works for .reg: ...` (P10). (`netsmith-resolve/src/messages.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
generic G {
    .v: Voltage
    .p: Pin
}
part P1 provides G {
    .v &= 1V
    pins {
        .p passive "P" "1"
    }
    order (.mpn) {
        "P1-1" source "invented for this page"
    }
}
part P2 provides G {
    .v &= 2V
    pins {
        .p passive "P" "1"
    }
    order (.mpn) {
        "P2-1" source "invented for this page"
    }
}
board B {
    .g: G { .v &= 3V }
    unused .g.p
}
```

Output:

```text
src/example.nsm:24:6: error: no provider of G works for .g: the nearest, P1, fails because its elaboration fails: contradiction on `.g.v`: 1V (line 6) and 3V (line 24) do not overlap; P2 fails because its elaboration fails: contradiction on `.g.v`: 2V (line 15) and 3V (line 24) do not overlap [06-no-provider]
```

- Mark (`(the words after `no provider of G works for .g: `)`): reword: the nearest, P1, fails: contradiction on `.g.v`: 1V (line 6) and 3V (line 24) do not overlap; P2 fails: contradiction on `.g.v`: 2V (line 15) and 3V (line 24) do not overlap

**b.**

Source: the test `crates/netsmith-resolve/tests/s06_providers.rs`, `the_contract_view_that_fails_tries_no_provider`. Not run through the command line.

Output (as the test asserts it):

```text
no provider of Gauge works for .g: every provider fails because .g.v must be at least 2V, but 1V can be below 2V
```

Note: The words after the prefix when the generic's own relations already fail. A provider with type arguments is named with them, ` with .reg.x: Foo` (`crates/netsmith-resolve/src/search/providers.rs`), which no test here asserts in a message.

- Mark (`no provider of Gauge works for .g: every provider fails because .g.v m…`): keep

### `06-not-a-provider`

Rule: The rule of a pick that is not among its key's candidates (awaiting the owner's review). (`netsmith-elaborate/src/choices.rs`)

Source: the test `crates/netsmith-elaborate/tests/e06_choices.rs`, `a_pick_that_is_not_a_provider_is_refused`. Not run through the command line.

Output (as the test asserts it):

```text
`.reg` is a BuckConverter, and Resistor does not provide it
```

Note: A pick the caller hands in (a lock's provider) that does not provide the key's generic. The other form, ``.x` takes a type argument that provides G, and P does not``, has no test.

- Mark (``.reg` is a BuckConverter, and Resistor does not provide it`): change: the pick comes from the pick lock, which the words do not say; name the lock file and its entry, and say that `netsmith project lock --update` picks again

### `06-provider-limits`

Rule: A provider's absolute limit less strict than the generic's (awaiting the owner's wording). (`netsmith-semantics/src/provides.rs`)

**a.**

Input (`example.nsm`):

```nsm
generic G {
    .s: Pin passive abs_max 5V from .g
    .g: Pin passive
}
part P provides G {
    pins {
        .s passive "S" "1" abs_max 6V from .g
        .g passive "G" "2"
    }
}
```

Output:

```text
example.nsm:7:36: error: G's `.s` has abs_max 5V, and this part's 6V is less strict; a provider's limits are at least as strict as its generic's [06-provider-limits]
```

- Mark (`G's `.s` has abs_max 5V, and this part's 6V is less strict; a provider…`): keep

**b.**

Input (`example.nsm`):

```nsm
generic Ldo {
    .vin: Pin power abs_max 40V from .gnd
    .gnd: Pin power
    .en: Pin input
}
part Chip provides Ldo {
    pins {
        .vin power "VIN" "1" abs_max 42V from .en
        .gnd power "GND" "2"
        .en input "EN" "3"
    }
}
```

Output:

```text
example.nsm:8:38: error: Ldo's `.vin` has abs_max 40V from `.gnd`, and this part's is from `.en`; a provider's limits are against the pin its generic's are [06-provider-limits]
```

- Mark (`Ldo's `.vin` has abs_max 40V from `.gnd`, and this part's is from `.en…`): keep

### `06-provides-not-generic`

Rule: `provides` naming what is not a generic. (`netsmith-semantics/src/provides.rs`)

Input (`example.nsm`):

```nsm
part Resistor { }
module X provides Resistor { }
```

Output:

```text
example.nsm:2:19: error: `Resistor` is a part: a module holds one, and provides only a generic [06-provides-not-generic]
```

- Mark (``Resistor` is a part: a module holds one, and provides only a generic`): reword: `Resistor` is a part, not a generic; a module provides only a generic, and holds a part as a member

### `06-support-join`

Rule: A join that names a part of a support section from outside it (06 4.1.2; awaiting the owner's wording). (`netsmith-semantics/src/reach.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
part Chip {
    support {
        .rt: Resistor
    }
    .rt_pin: Pin passive
    .rt.a ~ .rt_pin
}
module M {
    .c: Chip
    .r: Resistor
    .c.rt.b ~ .r.a
}
```

Output:

```text
example.nsm:12:5: error: `.rt` is in this part's support section; its parts are joined only inside it [06-support-join]
example.nsm:17:5: error: `.c.rt` is in the support section of Chip; its parts are joined only inside it [06-support-join]
```

- Mark (``.rt` is in this part's support section; its parts are joined only ins…`): keep
- Mark (``.c.rt` is in the support section of Chip; its parts are joined only i…`): keep

### `06-support-not-at-top`

Rule: A `support` section inside a block, an `if` or a `match` (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .a: Pin passive
}
part Chip {
    .x: Bool
    if .x {
        support {
            .rt: Resistor
        }
    }
}
```

Output:

```text
example.nsm:7:9: error: a support section is written at the top of its part's body, outside every block, `if` and `match`: move it there [06-support-not-at-top]
```

- Mark (`a support section is written at the top of its part's body, outside ev…`): keep

### `06-support-outside-part`

Rule: A `support` section outside a part (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

**a.**

Input (`example.nsm`):

```nsm
part Resistor { }
module M {
    support {
        .r: Resistor
    }
}
```

Output:

```text
example.nsm:3:5: error: only a part has a support section, and this is a module: declare its parts beside its other members [06-support-outside-part]
```

- Mark (`only a part has a support section, and this is a module: declare its p…`): keep

**b.**

Input (`example.nsm`):

```nsm
interface I {
    support {
    }
}
```

Output:

```text
example.nsm:2:5: error: only a part has a support section, and this is an interface: declare its parts beside its other members [06-support-outside-part]
```

- Mark (`only a part has a support section, and this is an interface: declare i…`): keep

### `06-system-chain`

Rule: A chain in a system's body (awaiting the owner's review: no table row gives it). (`netsmith-semantics/src/system.rs`)

Input (`example.nsm`):

```nsm

interface Rail {
    .pos: Pin power
    .neg: Pin power
}
part Fuse {
    .a: Pin passive
    .b: Pin passive
    .resistance: Resistance
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
module Stage {
    .vout: Rail
    .f: Fuse
}
board A {
    .stage: Stage
    .out: Rail
}
board B {
    .input: Rail
}
system S {
    .a: A
    .b: B
    .a.stage.f ~> .b.input.pos
    .a.out.pos ~> .b.input.pos
}
```

Output:

```text
example.nsm:26:5: error: a system holds no parts to chain; join its boards' ports with `~` [06-system-chain]
example.nsm:27:5: error: a system holds no parts to chain; join its boards' ports with `~` [06-system-chain]
```

- Mark (`a system holds no parts to chain; join its boards' ports with `~``): keep

### `06-system-holds`

Rule: A system with a member that is not a board (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

Input (`example.nsm`):

```nsm
part Resistor { }
system S {
    .r: Resistor
}
```

Output:

```text
example.nsm:3:6: error: a system holds boards, and `.r` is a Resistor (part); put it on a board [06-system-holds]
```

- Mark (`a system holds boards, and `.r` is a Resistor (part); put it on a boar…`): keep

### `06-system-reach`

Rule: A system joining inside a board. (`netsmith-semantics/src/system.rs`)

Input (`example.nsm`):

```nsm

interface Rail {
    .pos: Pin power
    .neg: Pin power
}
board A {
    .out: Rail
    .o2: Rail
}
system S {
    .a: A
    .a.out ~ .a.o2
}
```

Output:

```text
example.nsm:12:5: error: a system joins ports on two boards; `.a.out` and `.a.o2` are both on `.a` [06-system-reach]
```

- Mark (`a system joins ports on two boards; `.a.out` and `.a.o2` are both on `…`): keep

### `06-two-processes`

Rule: Two processes on one board (awaiting the owner's wording). (`netsmith-semantics/src/kinds.rs`)

Input (`example.nsm`):

```nsm
interface JlcTwoLayer provides Process { }
board B {
    .process: JlcTwoLayer
    .other: JlcTwoLayer
}
```

Output:

```text
example.nsm:4:6: error: a board has one process, and `.process` (line 3) is one already; `.other` is another [06-two-processes]
    example.nsm:3:6: the first process
```

- Mark (`a board has one process, and `.process` (line 3) is one already; `.oth…`): keep

### `06-type-arguments`

Rule: Type arguments that do not match the parameters (no table row: awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm

generic G {}
module Buck<Ic: G> {}
module M {
    .a: Buck
    .b: Voltage<G>
}
```

Output:

```text
example.nsm:5:9: error: `Buck` takes 1 type argument (Ic), and this gives 0 [06-type-arguments]
example.nsm:6:9: error: `Voltage` takes no type arguments [06-type-arguments]
```

- Mark (``Buck` takes 1 type argument (Ic), and this gives 0`): keep
- Mark (``Voltage` takes no type arguments`): keep

## 07 Pin tables, the DC statement, and a part's order codes

Spec page: `docs/spec/07-pin-tables.md`.

### `07-abs-limit`

Rule: The rule of a pin whose voltage can pass its absolute limit (awaiting the owner's review). (`netsmith-resolve/src/judge/limits.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail

/// An invented part with a named warning on its supply.
part Zwarn {
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"  abs_max 6V from .vdd.neg
        .vdd.neg  power  "GND"  "2"
    }
    check margin: .vdd.voltage <= 3V
        else warning "{self} runs above 3V"
    order (.mpn) {
        "ZWARN-1" source "invented for this page"
    }
}

board T {
    .s: Rail { .voltage &= 6.6V }
    .c: Zwarn
    .s ~ .c.vdd
    accept .c.margin "a test of the limit"
}
```

Output:

```text
src/example.nsm:7:46: error: .c.vdd.pos can reach 6.6V from .c.vdd.neg, above its absolute maximum of 6V [07-abs-limit]
    src/example.nsm:7:46: voltage(.c.vdd.pos, .c.vdd.neg) is 6.6V..6.6V
```

Note: The related line prints a point as `6.6V..6.6V`; elsewhere a point prints as `6.6V`. That looks like a bug.

- Mark (`.c.vdd.pos can reach 6.6V from .c.vdd.neg, above its absolute maximum …`): change: see #1954

**b.**

Source: the test `crates/netsmith-resolve/tests/j09_checks.rs`, `a_ranged_absolute_limit_is_judged_at_its_strict_end`. Not run through the command line.

Output (as the test asserts it):

```text
.c.vdd.pos can fall to -400mV from .c.vdd.neg, below its absolute minimum of -300mV
```

Note: The low end's form.

- Mark (`.c.vdd.pos can fall to -400mV from .c.vdd.neg, below its absolute mini…`): keep

### `07-collapse`

Rule: The rule of a source that cannot give what a regulator asks (an error, design 3.7). (`netsmith-resolve/src/dc/range.rs`)

Source: the test `crates/netsmith-resolve/tests/d07_ranges.rs`, `a_source_that_cannot_give_what_a_regulator_asks_is_a_collapse`. Not run through the command line.

Output (as the test asserts it):

```text
the supply of `.reg` cannot give what it asks: at 12V in and 5A out its input falls to nothing
```

Note: An error. The test's board is built on the fixtures' invented regulator, which has no KiCad mapping, so it was not run through the command line.

- Mark (`the supply of `.reg` cannot give what it asks: at 12V in and 5A out it…`): keep

### `07-dc-budget`

Rule: The rule of an island past its vertex budget (a note). (`netsmith-resolve/src/dc/range.rs`)

Source: the test `crates/netsmith-resolve/tests/d07_ranges.rs`, `an_island_past_the_vertex_budget_is_not_evaluated_and_says_so`. Not run through the command line.

Output (as the test asserts it):

```text
the DC network of `.r1` has 2 values with ranges, more than 1; state some of them, or the checks that read it are not evaluated
```

Note: A note. The test sets the budget to 1 so that a small network passes it; the command line's budget is larger, and no small board here reached it.

- Mark (`the DC network of `.r1` has 2 values with ranges, more than 1; state s…`): change: name the values with ranges (as in `.r1.resistance`), so the reader knows which to state; the counts alone (`2 values with ranges, more than 1`) give nothing to act on

### `07-dc-element`

Rule: `dc capacitor(...)`. (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
part P {
    .a: Pin passive
    .b: Pin passive
    dc capacitor(a: .a, b: .b)
}
```

Output:

```text
example.nsm:4:8: error: `capacitor` is not a DC element; the elements are resistor, diode, nmos, pmos, linear_regulator, switching_regulator, source, load_switch and open [syntax]
```

Note: Not triggered: the parser reports an unknown element first (the `syntax` line above, listed under the parser), so the checker's own words, ``there is no DC element `capacitor`; the elements are ...; did you mean ...?``, are never printed.

- Mark: change: not reached from source (the parser speaks first); drop the checker's rule, and move its `did you mean` into the parser (see the parser's last entry)


### `07-dc-generic-states`

Rule: A provider's DC statement where its generic states one (07 4.2.1). (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
generic G {
    .a: Pin passive
    .b: Pin passive
    dc open(a: .a, b: .b)
}
part C provides G {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    dc open(a: .a, b: .b)
}
```

Output:

```text
example.nsm:11:5: error: C provides G, whose DC statement holds for it; drop this one [07-dc-generic-states]
```

- Mark (`C provides G, whose DC statement holds for it; drop this one`): keep

### `07-dc-missing`

Rule: An operand the element needs, left out. (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
part R {
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    pins {
        .a passive "1" "1"
        .b passive "2" "2"
    }
    dc resistor(from: .a, to: .b)
}
```

Output:

```text
example.nsm:9:5: error: dc resistor needs resistance: [07-dc-missing]
```

- Mark (`dc resistor needs resistance:`): reword: dc resistor needs `resistance:`

### `07-dc-not-a-member`

Rule: `dc resistor(from: .a, to: .c, ...)` with no `.c` (07 4.2.3). (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
part R {
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    pins {
        .a passive "1" "1"
        .b passive "2" "2"
    }
    dc resistor(from: .a, to: .b, resistance: .ohms)
}
```

Output:

```text
example.nsm:9:47: error: `.ohms` is not a member of this part [07-dc-not-a-member]
```

- Mark (``.ohms` is not a member of this part`): change: name the part and suggest a close member, as `02-not-a-member` does: `` `.ohms` is not a member of this R `` with `did you mean ...?` when one is close

### `07-dc-not-a-path`

Rule: `resistance: 10ohm`: an operand that is not a member's path. (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
part R {
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    pins {
        .a passive "1" "1"
        .b passive "2" "2"
    }
    dc resistor(from: .a, to: .b, resistance: 10ohm)
}
```

Output:

```text
example.nsm:9:47: error: an operand of a DC statement is a member of the part: give `resistance:` a path, such as `.resistance` [07-dc-not-a-path]
```

- Mark (`an operand of a DC statement is a member of the part: give `resistance…`): keep

### `07-dc-operand`

Rule: An operand the element does not have (the parser reports one given twice). (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
part R {
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    pins {
        .a passive "1" "1"
        .b passive "2" "2"
    }
    dc resistor(from: .a, to: .b, resistence: .resistance)
}
```

Output:

```text
example.nsm:9:35: error: resistor has no operand `resistence`; its operands are from, to, resistance, current, drop; did you mean resistance? [07-dc-operand]
```

- Mark (`resistor has no operand `resistence`; its operands are from, to, resis…`): keep

### `07-dc-outside-part`

Rule: A DC statement in a module, an interface, a board or a system. (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
module M {
    .a: Pin
    .b: Pin
    dc open(a: .a, b: .b)
}
```

Output:

```text
example.nsm:4:5: error: a module has no DC statement: only a part or a generic states its DC physics [07-dc-outside-part]
```

- Mark (`a module has no DC statement: only a part or a generic states its DC p…`): keep

### `07-dc-twice`

Rule: Two DC statements for one rail (07 4.2.1). (`netsmith-semantics/src/dc.rs`)

Input (`example.nsm`):

```nsm
part R {
    .resistance: Resistance
    .current: Current
    .drop: Voltage
    pins {
        .a passive "1" "1"
        .b passive "2" "2"
    }
    dc resistor(from: .a, to: .b, resistance: .resistance)
    dc open(a: .a, b: .b)
}
```

Output:

```text
example.nsm:10:5: error: a part has one DC statement, or one for each rail it gives; another is at line 9 [07-dc-twice]
```

- Mark (`a part has one DC statement, or one for each rail it gives; another is…`): keep

### `07-from-not-pin`

Rule: A `from` that names what is not a pin (07 2; awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm
part Q {
    .x: Voltage
    pins {
        .a power "A" "1" abs_max 6V
        .b power "B" "2" abs_max 6mA from .a
        .c power "C" "3" abs_max 6V from .x
        .d power "D" "4" abs_max "6" from .a
    }
}
```

Output:

```text
example.nsm:4:34: error: an absolute limit is against a pin: write `from .pin` after `abs_max 6V` [07-limit-from]
example.nsm:5:34: error: an absolute limit is a voltage, and `6mA` is a Current [07-limit-voltage]
example.nsm:6:42: error: `from` names the pin a limit is against, and `.x` is a Voltage [07-from-not-pin]
example.nsm:7:34: error: an absolute limit is a voltage, and `"6"` is a Text [07-limit-voltage]
```

- Mark (``from` names the pin a limit is against, and `.x` is a Voltage`): keep

### `07-limit-from`

Rule: An absolute limit with no `from` (07 2: every limit names one; awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm
generic G {
    .s: Pin passive abs_min -1V
}
```

Output:

```text
example.nsm:2:29: error: an absolute limit is against a pin: write `from .pin` after `abs_min -1V` [07-limit-from]
```

- Mark (`an absolute limit is against a pin: write `from .pin` after `abs_min -…`): keep

### `07-limit-voltage`

Rule: An absolute limit that is not a voltage (07 2; no table row: awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm
part Q {
    .x: Voltage
    pins {
        .a power "A" "1" abs_max 6V
        .b power "B" "2" abs_max 6mA from .a
        .c power "C" "3" abs_max 6V from .x
        .d power "D" "4" abs_max "6" from .a
    }
}
```

Output:

```text
example.nsm:4:34: error: an absolute limit is against a pin: write `from .pin` after `abs_max 6V` [07-limit-from]
example.nsm:5:34: error: an absolute limit is a voltage, and `6mA` is a Current [07-limit-voltage]
example.nsm:6:42: error: `from` names the pin a limit is against, and `.x` is a Voltage [07-from-not-pin]
example.nsm:7:34: error: an absolute limit is a voltage, and `"6"` is a Text [07-limit-voltage]
```

- Mark (`an absolute limit is a voltage, and `"6"` is a Text`): keep

### `07-no-order-code`

Rule: S4 (07): `no order code of Ldo9 fits: ...` (P8). (`netsmith-resolve/src/messages.rs`)

Input (a project, `src/example.nsm`):

```nsm
part P {
    .v: Voltage
    pins {
        .p passive "P" "1"
    }
    order (.mpn, .v) {
        "P-1" 1V source "invented for this page"
        "P-2" 2V source "invented for this page"
    }
}
board B {
    .x: P { .v &= 3V }
    unused .x.p
}
```

Output:

```text
src/example.nsm:12:6: error: no order code of P fits: the nearest, P-2, fails because .x.v is 2V in this row, and the board states 3V; P-1 fails because .x.v is 1V in this row, and the board states 3V [07-no-order-code]
```

- Mark (`(the words after `no order code of P fits: `)`): keep

### `07-not-alias`

Rule: A pin with no row and no alias that is joined (07 4.1.4). (`netsmith-semantics/src/pins.rs`)

**a.**

Input (`example.nsm`):

```nsm
interface Link {
    .tx: Pin
    .rts: Pin optional
}

part A {
    .link: Link
    pins {
        .link.tx passive "TX" "1"
        .link.rts passive "RTS" "2"
    }
}

part B {
    .link: Link
    pins {
        .x passive "X" "1"
    }
}

board T {
    .a: A
    .b: B
    .a.link ~ .b.link
}
```

Output:

```text
example.nsm:24:5: error: `.b.link.tx` (`.link.tx` of B) has no row in a pin table, and is joined inside B to no pin that has one; give it a row, or make it an alias [07-not-alias]
```

- Mark (``.b.link.tx` (`.link.tx` of B) has no row in a pin table, and is joine…`): keep

**b.**

Input (`example.nsm`):

```nsm
part P {
    .x: Pin
    .y: Pin
    .x ~ .y
    pins {
        .a passive "A" "1"
    }
}
```

Output:

```text
example.nsm:4:5: error: `.x` has no row in a pin table, and is joined inside P to no pin that has one; give it a row, or make it an alias [07-not-alias]
example.nsm:4:5: error: `.y` has no row in a pin table, and is joined inside P to no pin that has one; give it a row, or make it an alias [07-not-alias]
```

- Mark (``.x` has no row in a pin table, and is joined inside P to no pin that …`): keep

### `07-order-cells`

Rule: A row with more or fewer cells than the header has columns. (`netsmith-semantics/src/order.rs`)

Input (`example.nsm`):

```nsm
part P {
    order (.mpn, .package) { "P-1" source "the datasheet" }
}
```

Output:

```text
example.nsm:2:30: error: this row has 1 values, and the header 2 columns [07-order-cells]
```

- Mark (`this row has 1 values, and the header 2 columns`): reword: this row has 1 cell, and the header has 2 columns

### `07-order-column`

Rule: A column that is not a value, or one named twice. (`netsmith-semantics/src/order.rs`)

**a.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn, .mpn) { "P-1" "P-1" source "the datasheet" }
}
```

Output:

```text
example.nsm:2:18: error: `.mpn` is a column twice [07-order-column]
```

- Mark (``.mpn` is a column twice`): keep

**b.**

Input (`example.nsm`):

```nsm

interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
    .current: Current own
}
part P {
    .vin: Rail
    order (.mpn, .vin) { "P-1" "x" source "the datasheet" }
}
```

Output:

```text
example.nsm:10:18: error: a column of an order table is a value, and `.vin` is a Rail [07-order-column]
```

- Mark (`a column of an order table is a value, and `.vin` is a Rail`): keep

### `07-order-no-mpn`

Rule: No `.mpn` column (07 4.3.3). (`netsmith-semantics/src/order.rs`)

Input (`example.nsm`):

```nsm
part P {
    order (.package) { "SOT-23" source "the datasheet" }
}
```

Output:

```text
example.nsm:2:5: error: an order table has `.mpn` as a column: each row is one order code [07-order-no-mpn]
```

- Mark (`an order table has `.mpn` as a column: each row is one order code`): keep

### `07-order-not-constant`

Rule: A cell that is not a constant. (`netsmith-semantics/src/order.rs`)

Input (`example.nsm`):

```nsm
part P {
    .v: Voltage
    .w: Voltage
    order (.mpn, .v) { "P-1" .w source "the datasheet" }
}
```

Output:

```text
example.nsm:4:30: error: a cell of an order table is a constant, and `.w` is not [07-order-not-constant]
```

- Mark (`a cell of an order table is a constant, and `.w` is not`): keep

### `07-order-outside-part`

Rule: An order table in a module, an interface, a board or a system. (`netsmith-semantics/src/order.rs`)

Input (`example.nsm`):

```nsm
module M {
    order (.mpn) { "P-1" source "the datasheet" }
}
```

Output:

```text
example.nsm:2:5: error: a module has no order codes: only a part is bought, and each of its rows is one code [07-order-outside-part]
```

- Mark (`a module has no order codes: only a part is bought, and each of its ro…`): keep

### `07-order-twice`

Rule: A second order table: rows and `from` both, or two of one (07 4.3.7). (`netsmith-semantics/src/order.rs`)

**a.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn) { "P-1" source "the datasheet" }
    order (.mpn) { "P-2" source "the datasheet" }
}
```

Output:

```text
example.nsm:3:5: error: a part has one order table; the other is at line 2 [07-order-twice]
```

- Mark (`a part has one order table; the other is at line 2`): keep

**b.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn) { "P-1" source "the datasheet" }
    order (.mpn) from "resistor"
}
```

Output:

```text
example.nsm:3:5: error: a part's order codes are its rows or a family catalog, never both; the other is at line 2 [07-order-twice]
```

- Mark (`a part's order codes are its rows or a family catalog, never both; the…`): keep

### `07-package-unset`

Rule: Tables that name packages, and order codes that do not give `.package` (07 4.1.2). (`netsmith-semantics/src/pins.rs`)

**a.**

Input (`example.nsm`):

```nsm
part P {
    pins "SOT-23" {
        .a passive "A" "1"
    }
}
```

Output:

```text
example.nsm:2:5: error: the pin tables of P name packages, and it has no order codes: state its package (`.package &= "SOT-23"`) [07-package-unset]
```

- Mark (`the pin tables of P name packages, and it has no order codes: state it…`): keep

**b.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn) { "P-1" source "the datasheet" }
    pins "SOT-23" {
        .a passive "A" "1"
    }
}
```

Output:

```text
example.nsm:3:5: error: the pin tables of P name packages, so its order codes give `.package`: add it as a column [07-package-unset]
```

- Mark (`the pin tables of P name packages, so its order codes give `.package`:…`): keep

### `07-pin-differs`

Rule: A pin whose kind, name, `may_float`/`must_join` or limits differ between packages (07 4.1.3; only the kind has a table row). (`netsmith-semantics/src/pins.rs`)

**a.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn, .package) {
        "P-1" "DFN-8-EP" source "the datasheet"
        "P-2" "SOT-23-5" source "the datasheet"
    }
    pins "DFN-8-EP" {
        .en input "EN" "6"
    }
    pins "SOT-23-5" {
        .en input "EN" "3" abs_max 6V from .en
    }
}
```

Output:

```text
example.nsm:10:9: error: `.en` has other absolute limits in "SOT-23-5" than in "DFN-8-EP"; a pin has one set of absolute limits [07-pin-differs]
```

- Mark (``.en` has other absolute limits in "SOT-23-5" than in "DFN-8-EP"; a pi…`): keep

**b.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn, .package) {
        "P-1" "DFN-8-EP" source "the datasheet"
        "P-2" "SOT-23-5" source "the datasheet"
    }
    pins "DFN-8-EP" {
        .en input "EN" "6"
    }
    pins "SOT-23-5" {
        .en input "ENABLE" "3"
    }
}
```

Output:

```text
example.nsm:10:9: error: `.en` is "EN" in "DFN-8-EP" and "ENABLE" in "SOT-23-5"; a pin has one datasheet name [07-pin-differs]
```

- Mark (``.en` is "EN" in "DFN-8-EP" and "ENABLE" in "SOT-23-5"; a pin has one …`): keep

**c.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn, .package) {
        "P-1" "DFN-8-EP" source "the datasheet"
        "P-2" "SOT-23-5" source "the datasheet"
    }
    pins "DFN-8-EP" {
        .en input "EN" "6"
    }
    pins "SOT-23-5" {
        .en input "EN" "3" may_float
    }
}
```

Output:

```text
example.nsm:10:9: error: `.en` is neither may_float nor must_join in "DFN-8-EP" and may_float in "SOT-23-5"; a pin is the same in every package [07-pin-differs]
```

- Mark (``.en` is neither may_float nor must_join in "DFN-8-EP" and may_float i…`): keep

### `07-pins-outside-part`

Rule: A pin table in a module, an interface, a board or a system. (`netsmith-semantics/src/pins.rs`)

**a.**

Input (`example.nsm`):

```nsm
module M {
    pins {
        .a passive "A" "1"
    }
}
```

Output:

```text
example.nsm:2:5: error: a module has no pin table: only a part has pads, and its rows give them [07-pins-outside-part]
```

- Mark (`a module has no pin table: only a part has pads, and its rows give the…`): keep

**b.**

Input (`example.nsm`):

```nsm
interface I {
    pins {
        .a passive "A" "1"
    }
}
```

Output:

```text
example.nsm:2:5: error: an interface has no pin table: only a part has pads, and its rows give them [07-pins-outside-part]
```

- Mark (`an interface has no pin table: only a part has pads, and its rows give…`): keep

### `07-row-not-pin`

Rule: A row naming an interface or a value (07 4.1.1). (`netsmith-semantics/src/pins.rs`)

Input (`example.nsm`):

```nsm
part P {
    .r: Resistance
    pins {
        .r passive "R" "1"
    }
}
```

Output:

```text
example.nsm:4:9: error: a row names a pin, and `.r` is a Resistance [07-row-not-pin]
```

- Mark (`a row names a pin, and `.r` is a Resistance`): keep

### `07-row-twice`

Rule: A pin with two rows in one table (a member of a group of pins is a pin of its own). (`netsmith-semantics/src/pins.rs`)

Input (`example.nsm`):

```nsm
part P {
    pins {
        .a passive "A" "1"
        .a passive "A" "2"
    }
}
```

Output:

```text
example.nsm:4:9: error: `.a` has two rows in this table (line 3); a pin has one row in each package [07-row-twice]
```

- Mark (``.a` has two rows in this table (line 3); a pin has one row in each pa…`): keep

### `07-tables-mixed`

Rule: A table with no package beside another table (07 4.1.2). (`netsmith-semantics/src/pins.rs`)

Input (`example.nsm`):

```nsm
part P {
    order (.mpn, .package) { "P-1" "SOT-23" source "the datasheet" }
    pins "SOT-23" {
        .a passive "A" "1"
    }
    pins {
        .a passive "A" "1"
    }
}
```

Output:

```text
example.nsm:6:5: error: a part has one pin table with no package, or one table for each package; another is at line 3 [07-tables-mixed]
```

- Mark (`a part has one pin table with no package, or one table for each packag…`): keep

## 07b Pin functions: what a part offers on its pins

Spec page: `docs/spec/07b-pin-functions.md`.

### `07b-line-place`

Rule: A line of an offer's block that is not a pin of its type, or a pin there that is not a plain pin of the part (no table row: awaiting the owner's wording). (`netsmith-semantics/src/offers.rs`)

**a.**

Input (`example.nsm`):

```nsm

enum SpiRole { Master; Slave }
enum UartRole { Dte; Dce }
interface Spi {
    .sclk: Pin passive
    .mosi: Pin passive
    .miso: Pin passive
    .role: SpiRole own optional
}
interface Uart {
    .tx: Pin passive
    .rx: Pin passive
    .role: UartRole own optional
}

part Zmcu {
    pins "QFN-32" {
        .p00 bidirectional "P0.00" "2"  in App
        .p01 bidirectional "P0.01" "3"  in App
        .p02 bidirectional "P0.02" "4"  in App, Analog "AIN0"
        .p03 bidirectional "P0.03" "5"  in App, Analog "AIN1"
        .pa0 bidirectional "PA0"   "10"
        .pa2 bidirectional "PA2"   "14"
        .pa5 bidirectional "PA5"   "11"
        .pa6 bidirectional "PA6"   "12"
        .pa7 bidirectional "PA7"   "13"
        .pb6 bidirectional "PB6"   "15"
        .pb7 bidirectional "PB7"   "16"
    }
    
    offer .gpio: Pin bidirectional on App
    offer .adc: Pin input on Analog
    offer .uart0: Uart { .role &= UartRole::Dte } on App
    offer .serial: 2 x Uart { .role &= UartRole::Dte } on App
    offer .uart1: Uart { .role &= UartRole::Dte } {
        .tx on .pa2, .pb6
        .rx on .pb7
    }
    offer .spi1: Spi { .role &= SpiRole::Master } {
        .sclk on .pa5
        .role on .pa0
        .miso on .pa6
        .mosi on .pa7
    }

}
```

Output:

```text
example.nsm:17:5: error: the pin tables of Zmcu name packages, and it has no order codes: state its package (`.package &= "QFN-32"`) [07-package-unset]
example.nsm:41:9: error: `.role` is not a line of the Spi of `.spi1`; a line is a pin [07b-line-place]
```

- Mark (``.role` is not a line of the Spi of `.spi1`; a line is a pin`): keep

**b.**

Input (`example.nsm`):

```nsm

enum SpiRole { Master; Slave }
enum UartRole { Dte; Dce }
interface Spi {
    .sclk: Pin passive
    .mosi: Pin passive
    .miso: Pin passive
    .role: SpiRole own optional
}
interface Uart {
    .tx: Pin passive
    .rx: Pin passive
    .role: UartRole own optional
}

part Zmcu {
    pins "QFN-32" {
        .p00 bidirectional "P0.00" "2"  in App
        .p01 bidirectional "P0.01" "3"  in App
        .p02 bidirectional "P0.02" "4"  in App, Analog "AIN0"
        .p03 bidirectional "P0.03" "5"  in App, Analog "AIN1"
        .pa0 bidirectional "PA0"   "10"
        .pa2 bidirectional "PA2"   "14"
        .pa5 bidirectional "PA5"   "11"
        .pa6 bidirectional "PA6"   "12"
        .pa7 bidirectional "PA7"   "13"
        .pb6 bidirectional "PB6"   "15"
        .pb7 bidirectional "PB7"   "16"
    }
    
    offer .gpio: Pin bidirectional on App
    offer .adc: Pin input on Analog
    offer .uart0: Uart { .role &= UartRole::Dte } on App
    offer .serial: 2 x Uart { .role &= UartRole::Dte } on App
    offer .uart1: Uart { .role &= UartRole::Dte } {
        .tx on .pa2, .pb6
        .rx on .pb7
    }
    offer .spi1: Spi { .role &= SpiRole::Master } {
        .sclk on .pa5, .gpio
        .miso on .pa6
        .mosi on .pa7
    }

}
```

Output:

```text
example.nsm:17:5: error: the pin tables of Zmcu name packages, and it has no order codes: state its package (`.package &= "QFN-32"`) [07-package-unset]
example.nsm:40:24: error: a line goes on a pin of Zmcu's pin table, and `.gpio` is not one [07b-line-place]
```

- Mark (`a line goes on a pin of Zmcu's pin table, and `.gpio` is not one`): keep

### `07b-no-connect-line`

Rule: A line of an offer that may go on a `no_connect` pin (07b 4.1.4; no table row: awaiting the owner's wording). (`netsmith-semantics/src/offers.rs`)

Input (`example.nsm`):

```nsm

enum SpiRole { Master; Slave }
enum UartRole { Dte; Dce }
interface Spi {
    .sclk: Pin passive
    .mosi: Pin passive
    .miso: Pin passive
    .role: SpiRole own optional
}
interface Uart {
    .tx: Pin passive
    .rx: Pin passive
    .role: UartRole own optional
}

part Q {
    pins {
        .a no_connect "A" "1" in App
        .b bidirectional "B" "2" in App
        .c no_connect "C" "3"
        .d bidirectional "D" "4"
    }
    offer .g: Pin output on App
    offer .u: Uart {
        .tx on .c
        .rx on .d
    }
}
```

Output:

```text
example.nsm:18:9: error: `.a` is a no-connect pin and must stay open, and `.g` is offered on its pool App; take it out of the pool [07b-no-connect-line]
example.nsm:25:9: error: `.c` is a no-connect pin and must stay open; `.u.tx` may not go on it [07b-no-connect-line]
```

- Mark (``.a` is a no-connect pin and must stay open, and `.g` is offered on it…`): keep
- Mark (``.c` is a no-connect pin and must stay open; `.u.tx` may not go on it`): keep

### `07b-offer-type`

Rule: An offer whose type is not `Pin` with a kind or an interface (07b 2, 4.1.2; no table row: awaiting the owner's wording). (`netsmith-semantics/src/offers.rs`)

Input (`example.nsm`):

```nsm

enum SpiRole { Master; Slave }
enum UartRole { Dte; Dce }
interface Spi {
    .sclk: Pin passive
    .mosi: Pin passive
    .miso: Pin passive
    .role: SpiRole own optional
}
interface Uart {
    .tx: Pin passive
    .rx: Pin passive
    .role: UartRole own optional
}

part Zmcu {
    pins "QFN-32" {
        .p00 bidirectional "P0.00" "2"  in App
        .p01 bidirectional "P0.01" "3"  in App
        .p02 bidirectional "P0.02" "4"  in App, Analog "AIN0"
        .p03 bidirectional "P0.03" "5"  in App, Analog "AIN1"
        .pa0 bidirectional "PA0"   "10"
        .pa2 bidirectional "PA2"   "14"
        .pa5 bidirectional "PA5"   "11"
        .pa6 bidirectional "PA6"   "12"
        .pa7 bidirectional "PA7"   "13"
        .pb6 bidirectional "PB6"   "15"
        .pb7 bidirectional "PB7"   "16"
    }
    offer .gpio: Pin on App
    offer .h: Voltage on App
    offer .n: 2 x Pin on Analog
}
```

Output:

```text
example.nsm:17:5: error: the pin tables of Zmcu name packages, and it has no order codes: state its package (`.package &= "QFN-32"`) [07-package-unset]
example.nsm:30:18: error: a `Pin` offer states its kind: `offer .gpio: Pin bidirectional on ...` [07b-offer-type]
example.nsm:31:15: error: an offer is of `Pin` with a kind, or of an interface, and `Voltage` is neither [07b-offer-type]
example.nsm:32:19: error: a `Pin` offer states its kind: `offer .n: Pin bidirectional on ...` [07b-offer-type]
```

- Mark (`a `Pin` offer states its kind: `offer .gpio: Pin bidirectional on ...``): keep
- Mark (`an offer is of `Pin` with a kind, or of an interface, and `Voltage` is…`): keep

### `07b-pool`

Rule: A pool no row names, or one no offer uses (07b 4.1.1). (`netsmith-semantics/src/offers.rs`)

Input (`example.nsm`):

```nsm
part M {
    pins {
        .pa0 bidirectional "PA0" "1" in App, Analog "AIN0"
        .pa1 bidirectional "PA1" "2" in App
    }
}
```

Output:

```text
example.nsm:3:41: error: no offer of M is on the pool App; offer one `on App`, or take the pool off its rows [07b-pool]
example.nsm:3:46: error: no offer of M is on the pool Analog; offer one `on Analog`, or take the pool off its rows [07b-pool]
```

- Mark (`no offer of M is on the pool Analog; offer one `on Analog`, or take th…`): keep

### `07b-pool-short`

Rule: S5 (07b): ``the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ...`` (P5). (`netsmith-resolve/src/messages.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
interface Uart {
    .tx: Pin output
    .rx: Pin input
}
part Zmcu {
    pins {
        .p0 bidirectional "P0" "1" in App
        .p1 bidirectional "P1" "2" in App
        .p2 bidirectional "P2" "3" in App
    }
    offer .gpio: Pin bidirectional on App
    order (.mpn) {
        "ZMCU-1" source "invented for this page"
    }
}
part Zled {
    pins {
        .a passive "A" "1"
    }
    order (.mpn) {
        "ZLED-1" source "invented for this page"
    }
}
board B {
    .u: Zmcu
    .l: 4 x Zled
    .l[0].a ~ .u.gpio
    .l[1].a ~ .u.gpio
    .l[2].a ~ .u.gpio
    .l[3].a ~ .u.gpio
}
```

Output:

```text
src/example.nsm:25:6: error: the pool App has 3 pins, and the board takes 4: `.u.gpio`, `.u.gpio`, `.u.gpio`, `.u.gpio` [07b-pool-short]
```

Note: The spec's form (page 07b's row), shown because its list looks wrong: it names the offer four times (`.u.gpio`) where page 07b's example lists the lines (`.a`, `.b`, ...). A bug to fix rather than words to mark.

- Mark: change: see #1955


**b.**

Source: the test `crates/netsmith-resolve/tests/s07b_lines.rs`, `a_pin_the_board_joins_directly_leaves_the_pool_short_of_it`. Not run through the command line.

Output (as the test asserts it):

```text
the pool App has 3 pins left, and the board takes 4: `.a`, `.b`, `.c`, `.d`
```

Note: The form for a pool less the pins the board joins directly.

- Mark (`the pool App has 3 pins left, and the board takes 4: `.a`, `.b`, `.c`,…`): keep

**c.**

Source: the test `crates/netsmith-resolve/tests/s07b_lines.rs`, `two_lines_narrowed_to_one_pin_are_no_pools_set`. Not run through the command line.

Output (as the test asserts it):

```text
the lines `.a`, `.b` may go on 1 pin: .p0; a pin carries one line
```

Note: The form for lines whose pins are no pool's.

- Mark (`the lines `.a`, `.b` may go on 1 pin: .p0; a pin carries one line`): reword: the lines `.a` and `.b` may go only on `.p0`, and a pin carries one line

## 08 Catalogs: families the solver picks from

Spec page: `docs/spec/08-catalogs.md`.

### `08-catalog-csv`

Rule: A file that is not CSV: a quote left open. (`netsmith-semantics/src/catalog.rs`)

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,1kohm,62.5mW,0402,"the datasheet,C1,basic
```

Output:

```text
catalogs/widget.csv:2:1: error: catalogs/widget.csv line 2: a quote opens here and does not close [08-catalog-csv]
```

- Mark (`catalogs/widget.csv line 2: a quote opens here and does not close`): keep

### `08-catalog-header`

Rule: A header that is not the order header, `source` and the supplier columns. (`netsmith-semantics/src/catalog.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,package,source,lcsc,lcsc_class
W-1,ACME,1kohm,0402,the datasheet,C1,basic
```

Output:

```text
catalogs/widget.csv:1:1: error: catalogs/widget.csv: Widget's order header has `.max_power`, and the file has no `max_power` column [08-catalog-header]
```

- Mark (`catalogs/widget.csv: Widget's order header has `.max_power`, and the f…`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,source,package,lcsc,lcsc_class
```

Output:

```text
catalogs/widget.csv:1:46: error: catalogs/widget.csv: `package` comes after `source`; the order header's columns come first, then `source`, then the supplier columns [08-catalog-header]
```

- Mark (`catalogs/widget.csv: `package` comes after `source`; the order header'…`): keep

**c.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
```

Output:

```text
catalogs/widget.csv:1:5: error: catalogs/widget.csv: `mpn` is a column twice [08-catalog-header]
```

- Mark (`catalogs/widget.csv: `mpn` is a column twice`): keep

**d.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
lcsc,mpn,manufacturer,resistance,max_power,package,source,lcsc_class
```

Output:

```text
catalogs/widget.csv:1:1: error: catalogs/widget.csv: `lcsc` is a supplier column, and the supplier columns come after `source` [08-catalog-header]
```

- Mark (`catalogs/widget.csv: `lcsc` is a supplier column, and the supplier col…`): keep

**e.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc_class
```

Output:

```text
catalogs/widget.csv:1:54: error: catalogs/widget.csv: `lcsc_class` is the class of `lcsc`, and the file has no `lcsc` column [08-catalog-header]
```

- Mark (`catalogs/widget.csv: `lcsc_class` is the class of `lcsc`, and the file…`): keep

**f.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,lcsc,lcsc_class
```

Output:

```text
catalogs/widget.csv:1:1: error: catalogs/widget.csv: the file has no `source` column; every row states its source [08-catalog-header]
```

- Mark (`catalogs/widget.csv: the file has no `source` column; every row states…`): keep

**g.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .ok: Bool
    order (.mpn, .resistance, .ok)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text

```

Output:

```text
catalogs/widget.csv:1:1: error: catalogs/widget.csv: the file is empty; its first line names the columns [08-catalog-header]
```

- Mark (`catalogs/widget.csv: the file is empty; its first line names the colum…`): keep

### `08-catalog-no-file`

Rule: `order ... from "capacitor"` with no file in std or the project (open question 16). (`netsmith-semantics/src/catalog.rs`)

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

Output:

```text
src/example.nsm:9:5: error: no catalog file `widget.csv` in std or the project [08-catalog-no-file]
```

- Mark (`no catalog file `widget.csv` in std or the project`): keep

### `08-catalog-two-parts`

Rule: Two parts read one catalog (08 4.2.2). (`netsmith-semantics/src/catalog.rs`)

**a.**

Input (`example.nsm`):

```nsm

part Resistor {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .temperature_coefficient: Number optional
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package, .temperature_coefficient)
        from "resistor"
}

part Other {
    order (.mpn) from "resistor"
}
```

Output:

```text
example.nsm:16:5: error: the resistor catalog belongs to one part, and Resistor reads it at line 11; Other reads its own family [08-catalog-two-parts]
std/parts/passive.nsm:61:5: error: the resistor catalog belongs to one part, and Resistor reads it at line 11; CatalogResistor reads its own family [08-catalog-two-parts]
std/catalogs/resistor.csv:1:71: error: std/catalogs/resistor.csv: `temp_min` is not a column of Resistor's order header [08-catalog-not-a-column]
std/catalogs/resistor.csv:1:80: error: std/catalogs/resistor.csv: `temp_max` is not a column of Resistor's order header [08-catalog-not-a-column]
std/catalogs/resistor.csv:1:89: error: std/catalogs/resistor.csv: `height` is not a column of Resistor's order header [08-catalog-not-a-column]
```

- Mark (`the resistor catalog belongs to one part, and Resistor reads it at lin…`): change: `line 11` is in example.nsm, and the second error, in std/parts/passive.nsm, says the same `line 11`: name the file when the other reader is in another file (`example.nsm:11`); and one wrong `from` gives five errors, four of them in std's files: report the user's reader only

**b.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
part Gadget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,1kohm,62.5mW,0402,the datasheet,C1,basic
```

Output:

```text
src/example.nsm:20:5: error: the widget catalog belongs to one part, and Widget reads it at line 9; Gadget reads its own family [08-catalog-two-parts]
```

- Mark (`the widget catalog belongs to one part, and Widget reads it at line 9;…`): keep

### `08-no-row`

Rule: S6 (08): `no row of led fits .led: the nearest, KT-0603R, fails because .led.current ...` (P8). (`netsmith-resolve/src/messages.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    order (.mpn, .resistance)
        from "widget"
}
board B {
    .w: Widget { .resistance &= 5kohm }
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,resistance,source
W-1,1kohm,the datasheet
W-2,2kohm,the datasheet
```

Output:

```text
src/example.nsm:11:6: error: no row of widget fits .w: the nearest, W-2, fails because .w.resistance is 2kohm in this row, and the board states 5kohm; W-1 fails because .w.resistance is 1kohm in this row, and the board states 5kohm [08-no-row]
```

- Mark (`(the words after `no row of widget fits .w: `)`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,10mA,62.5mW,0402,the datasheet,C1,basic
```

Output:

```text
src/example.nsm:13:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:10: error: catalogs/widget.csv line 2, resistance: `.resistance` holds ohm, but `10mA` is A [08-row-cell-type]
```

- Mark (`there is no row to pick from  (after `no row of widget fits .w: `)`): change: the catalog's only row is refused by a cell error (`08-row-cell-type`, printed after it), and `there is no row to pick from` hides that; say the rows were refused and where (`the rows of catalogs/widget.csv are refused: see line 2`), or print only the cell error. The same holds under 08-row-cell-type, 08-row-cells and 08-row-class

### `08-row-cell-type`

Rule: `` resistor.csv line 2, resistance: `10k` has no unit; write `10kohm` `` (08 4.1.3). (`netsmith-semantics/src/rows.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,10mA,62.5mW,0402,the datasheet,C1,basic
```

Output:

```text
src/example.nsm:13:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:10: error: catalogs/widget.csv line 2, resistance: `.resistance` holds ohm, but `10mA` is A [08-row-cell-type]
```

- Mark (`catalogs/widget.csv line 2, resistance: `.resistance` holds ohm, but `…`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .ok: Bool
    order (.mpn, .resistance, .ok)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,resistance,ok,source
W-1,1kohm,yes,the datasheet
```

Output:

```text
src/example.nsm:12:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:11: error: catalogs/widget.csv line 2, ok: `yes` is not true or false [08-row-cell-type]
```

- Mark (`catalogs/widget.csv line 2, ok: `yes` is not true or false`): keep

**c.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .ok: Bool
    order (.mpn, .resistance, .ok)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,resistance,ok,source
W-1,abc,true,the datasheet
```

Output:

```text
src/example.nsm:12:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:5: error: catalogs/widget.csv line 2, resistance: `abc` is not a value of ohm [08-row-cell-type]
```

- Mark (`catalogs/widget.csv line 2, resistance: `abc` is not a value of ohm`): reword: catalogs/widget.csv line 2, resistance: `abc` is not a Resistance, as in `1kohm`

### `08-row-cells`

Rule: A row with more cells than the header has columns. (`netsmith-semantics/src/rows.rs`)

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,1kohm,62.5mW,0402,the datasheet,C1,basic,extra
```

Output:

```text
src/example.nsm:13:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:1: error: catalogs/widget.csv line 2: this row has 9 cells, and the header 8 columns [08-row-cells]
```

- Mark (`catalogs/widget.csv line 2: this row has 9 cells, and the header 8 col…`): keep

### `08-row-class`

Rule: A supplier's class that is not one of its classes, or a class with no number (08 4.5.1). (`netsmith-semantics/src/rows.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,1kohm,62.5mW,0402,the datasheet,C1,cheap
```

Output:

```text
src/example.nsm:13:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:45: error: catalogs/widget.csv line 2: lcsc has no class `cheap`; its classes are basic, preferred and extended [08-row-class]
```

- Mark (`catalogs/widget.csv line 2: lcsc has no class `cheap`; its classes are…`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
part Widget {
    pins {
        .a passive "A" "1"
        .b passive "B" "2"
    }
    .resistance: Resistance
    .max_power: Power
    .max_power >= 0W
    order (.mpn, .manufacturer, .resistance, .max_power, .package)
        from "widget"
}
board B {
    .w: Widget
    unused .w.a
    unused .w.b
}
```

With `catalogs/widget.csv`:

```text
mpn,manufacturer,resistance,max_power,package,source,lcsc,lcsc_class
W-1,ACME,1kohm,62.5mW,0402,the datasheet,,basic
```

Output:

```text
src/example.nsm:13:6: error: no row of widget fits .w: there is no row to pick from [08-no-row]
catalogs/widget.csv:2:43: error: catalogs/widget.csv line 2: the row gives a lcsc class and no lcsc number [08-row-class]
```

- Mark (`catalogs/widget.csv line 2: the row gives a lcsc class and no lcsc num…`): reword: catalogs/widget.csv line 2: the row gives an lcsc class and no lcsc number

### `08-row-package`

Rule: A package with no pin table (07 4.1.2). (`netsmith-semantics/src/rows.rs`)

Input (a project, `src/example.nsm`):

```nsm
part Gizmo {
    pins "SOD-123" {
        .a passive "A" "1"
        .k passive "K" "2"
    }
    order (.mpn, .package) from "gizmo"
}
board B {
    .d: Gizmo
    unused .d.a
    unused .d.k
}
```

With `catalogs/gizmo.csv`:

```text
mpn,package,source
D1,SOD-123,the datasheet
D2,SOD-323,the datasheet
```

Output:

```text
catalogs/gizmo.csv:3:4: error: catalogs/gizmo.csv line 3: "SOD-323" has no pin table in Gizmo [08-row-package]
```

- Mark (`catalogs/gizmo.csv line 3: "SOD-323" has no pin table in Gizmo`): reword: catalogs/gizmo.csv line 3: "SOD-323" has no pin table in Gizmo; give Gizmo a table for "SOD-323", or take the row out

### `08-search-stopped`

Rule: The search stopped at its limit of tries, its parts left with no row: an error. (`netsmith-resolve/src/search/dfs.rs`)

Source: the test `crates/netsmith-resolve/tests/s_search.rs`, `a_search_with_no_end_in_sight_stops_at_its_budget`. Not run through the command line.

Output (as the test asserts it):

```text
the search stopped after N tries, and left `.b…`, … and 9 more with no row
```

Note: An error. The test asserts the start, `the search stopped after N tries, and left `.b`, and the end, `` ` and 9 more with no row``; the middle names four parts.

- Mark (`the search stopped after N tries, and left `.b…`, … and 9 more with no…`): change: say what would end the search: narrow the values of the parts it left, or keep their picks in the pick lock

### `08-supplier`

Rule: An order row's supplier or class that does not exist (08 4.5). (`netsmith-semantics/src/catalog.rs`)

Input (`example.nsm`):

```nsm

part P {
    order (.mpn) {
        "P-1" source "the datasheet" lcsc "C1" basic
        "P-2" source "the datasheet" digikee "D1"
        "P-3" source "the datasheet" mouser "M1" basic
        "P-4" source "the datasheet" lcsc "C4" cheap
    }
}
```

Output:

```text
example.nsm:5:38: error: `digikee` is not a supplier; the suppliers are lcsc, digikey and mouser [08-supplier]
example.nsm:6:50: error: mouser does not sort its parts, so its code takes no class [08-supplier]
example.nsm:7:48: error: lcsc has no class `cheap`; its classes are basic, preferred and extended [08-supplier]
```

- Mark (``digikee` is not a supplier; the suppliers are lcsc, digikey and mouse…`): keep
- Mark (`lcsc has no class `cheap`; its classes are basic, preferred and extend…`): keep
- Mark (`mouser does not sort its parts, so its code takes no class`): keep

## 09 `check`: a rule with its own message

Spec page: `docs/spec/09-check.md`.

### `09-accept-not-settled`

Rule: The rule of an accept whose guard may be true or false (a warning, awaiting the owner's review). (`netsmith-resolve/src/judge/accept.rs`)

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail

/// An invented part with a named warning on its supply.
part Zwarn {
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"  abs_max 6V from .vdd.neg
        .vdd.neg  power  "GND"  "2"
    }
    check margin: .vdd.voltage <= 3V
        else warning "{self} runs above 3V"
    order (.mpn) {
        "ZWARN-1" source "invented for this page"
    }
}

board T {
    .s: Rail { .voltage &= 3.1V..3.6V }
    .c: Zwarn
    .s ~ .c.vdd
    if .s.voltage > 3.3V {
        accept .c.margin "only on the bench"
    }
}
```

Output:

```text
note: std/env.nsm:103: T states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged
warning: T: margin guideline: T.c runs above 3V
warning: T: 09-accept-not-settled guideline: the accept of `.c.margin` is not settled: its guard may be true or false, so it accepts nothing
```

Note: The warning prints as `09-accept-not-settled guideline: ...`, a rule code where a guideline's name goes, and the check's own warning beside it as `margin guideline:`. The words to mark are the message; the print looks wrong.

- Mark (`the accept of `.c.margin` is not settled: its guard may be true or fal…`): change: see #1953

### `09-accept-place`

Rule: `accept` outside a board or a module (no table row: awaiting the owner's wording). (`netsmith-semantics/src/checks.rs`)

Input (`example.nsm`):

```nsm
part Buck {
    .max_dcr: Resistance optional
    .margin: Voltage
    check no_dcr_limit: given(.max_dcr)
        else note "{self}: the datasheet gives no DC resistance limit for the inductor; check it by hand"
    check solder_temp: .margin >= 1V
        else error "{self} needs a margin"
}
part Other {
    .reg: Buck
    accept .reg.no_dcr_limit "x"
}
```

Output:

```text
example.nsm:10:6: error: a part holds no parts; put the datasheet's application circuit in its support section, or make this a module [06-part-holds-part]
example.nsm:11:5: error: accept is a statement of a board or a module, and this is a part; accept the finding where the part is used [09-accept-place]
```

- Mark (`accept is a statement of a board or a module, and this is a part; acce…`): keep

### `09-accept-target`

Rule: `accept` of what is not a check of an instance (no table row: awaiting the owner's wording). (`netsmith-semantics/src/checks.rs`)

**a.**

Input (`example.nsm`):

```nsm
module M {
    .p: Pin
    accept .p.x "r"
}
```

Output:

```text
example.nsm:3:12: error: `.p` is a Pin, which has no checks to accept [09-accept-target]
```

- Mark (``.p` is a Pin, which has no checks to accept`): keep

**b.**

Input (`example.nsm`):

```nsm
board B {
    accept .margin "x"
}
```

Output:

```text
example.nsm:2:12: error: accept names an instance, then one of its checks: `accept .reg.no_dcr_limit "reason"` [09-accept-target]
```

- Mark (`accept names an instance, then one of its checks: `accept .reg.no_dcr_…`): keep

### `09-accepted`

Rule: The rule of an accepted finding's note (awaiting the owner's review). (`netsmith-resolve/src/judge/accept.rs`)

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail

/// An invented part with a named warning on its supply.
part Zwarn {
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"  abs_max 6V from .vdd.neg
        .vdd.neg  power  "GND"  "2"
    }
    check margin: .vdd.voltage <= 3V
        else warning "{self} runs above 3V"
    order (.mpn) {
        "ZWARN-1" source "invented for this page"
    }
}

board T {
    .s: Rail { .voltage &= 3.3V }
    .c: Zwarn
    .s ~ .c.vdd
    accept .c.margin "the rail never leaves 3.3V"
}
```

Output:

```text
note: src/example.nsm:10: T.c runs above 3V; accepted (line 21): the rail never leaves 3.3V
note: std/env.nsm:103: T states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged
```

- Mark (`T.c runs above 3V; accepted (line 21): the rail never leaves 3.3V`): keep

### `09-check`

Rule: J1 (07b), and every check that fails: its own message, at its own severity (P9). (`netsmith-resolve/src/messages.rs`)

**a.**

Input (`example.nsm`):

```nsm
board B {
    .x: Voltage
    .x &= 3.3V
    check .x <= 3V else error "too high"
}
```

Output:

```text
example.nsm:4:5: error: too high [09-check]
    example.nsm:4:5: .x is 3.3V
```

- Mark (`.x is 3.3V  (the related line under a failed check)`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail

/// An invented part whose message reads a member with no value.
part Zmsg {
    .vdd: Rail
    .nothing: Voltage
    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
    }
    check .vdd.voltage <= 3V
        else error "{self} runs at {.vdd.voltage} with {.nothing}"
    order (.mpn) {
        "ZMSG-1" source "invented for this page"
    }
}

board T {
    .s: Rail { .voltage &= 3.3V }
    .m: Zmsg
    .s ~ .m.vdd
}
```

Output:

```text
src/example.nsm:11:5: error: T.m runs at 3.3V with (not known) [09-check]
    src/example.nsm:11:5: .m.vdd.voltage is 3.3V
```

- Mark (`(not known)  (what `{.nothing}` prints when the member has no value)`): reword: (no value)

**c.**

Source: the test `crates/netsmith-resolve/tests/j07b_shared.rs`, `j1_a_serial_unit_used_twice_prints_the_parts_message_and_both_joins`. Not run through the command line.

Output (as the test asserts it):

```text
.u.uart0 is joined to .console.uart
.u.twim0 is joined to .t.i2c
```

Note: The related lines under a part's message about a shared unit (07b, row J1): each used offer, with what it is joined to.

- Mark (`.u.uart0 is joined to .console.uart`): keep
- Mark (`.u.twim0 is joined to .t.i2c`): keep

### `09-duplicate-name`

Rule: Two checks with one name in a definition. (`netsmith-semantics/src/checks.rs`)

Input (`example.nsm`):

```nsm
generic G {
    .f: Frequency
    check margin: .f <= 1Hz else warning "x"
}
part P provides G {
    .a: Pin passive
    check margin: .f <= 2Hz else warning "y"
}
```

Output:

```text
example.nsm:7:11: error: the part already has a check named `margin`, from G (line 3) [09-duplicate-name]
```

- Mark (`the part already has a check named `margin`, from G (line 3)`): keep

### `09-no-such-check`

Rule: Accepting a check the instance does not have. (`netsmith-semantics/src/checks.rs`)

Input (`example.nsm`):

```nsm
part P {
    .a: Pin passive
}
module M {
    .p: P
    unused .p
    accept .p.foo "x"
}
```

Output:

```text
example.nsm:7:15: error: `.p` (P) has no check named `foo`; it has `no_temperature_range` [09-no-such-check]
```

- Mark (``.p` (P) has no check named `foo`; it has `no_temperature_range``): keep

### `09-not-evaluated`

Rule: Why a check is not evaluated (09 4.4; ADR 0150).

Source: the test `crates/netsmith-resolve/tests/j09_checks.rs, r03_variants.rs, t14_time.rs`, `(several)`. Not run through the command line.

Output (as the test asserts it):

```text
`.c.spare` is not given
it reads a value that is not given
`.c.qualification` is not given
`.lim(.t)` may be read past the end of its curve
`.g` may be Grade::Low or Grade::High
```

Note: Why a check is not evaluated, with no rule of their own. Not printed by the command line: a check that is not evaluated says nothing in `board check` (the same board with an optional member not given printed no line about it). Asserted by `a_check_of_an_optional_member_not_given_is_not_evaluated_and_listed`, `std_s_temperature_checks_are_not_evaluated_on_a_board_with_no_environment`, `a_check_that_reads_a_curve_past_its_end_is_not_evaluated` (j09) and `a_check_that_asks_for_one_variant_of_several_is_not_evaluated` (r03).

- Mark (``.c.spare` is not given`): change: see #1952; the words are good
- Mark (`it reads a value that is not given`): change: see #1952; and name the value, as the other reasons do (`` `.c.spare` is not given ``)
- Mark (``.c.qualification` is not given`): change: see #1952; the words are good
- Mark (``.lim(.t)` may be read past the end of its curve`): change: see #1952; the words are good
- Mark (``.g` may be Grade::Low or Grade::High`): change: see #1952; the words are good

### `09-nothing-to-accept`

Rule: The rule of an accept whose checks all hold (awaiting the owner's review). (`netsmith-resolve/src/judge/accept.rs`)

Input (a project, `src/example.nsm`):

```nsm
import std::sources::Rail

/// An invented part with a named warning on its supply.
part Zwarn {
    .vdd: Rail
    pins {
        .vdd.pos  power  "VDD"  "1"  abs_max 6V from .vdd.neg
        .vdd.neg  power  "GND"  "2"
    }
    check margin: .vdd.voltage <= 3V
        else warning "{self} runs above 3V"
    order (.mpn) {
        "ZWARN-1" source "invented for this page"
    }
}

board T {
    .s: Rail { .voltage &= 2.5V }
    .c: Zwarn
    .s ~ .c.vdd
    accept .c.margin "the rail never leaves 2.5V"
}
```

Output:

```text
note: std/env.nsm:103: T states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged
```

Note: Not printed by the command line: the judge gives the warning ``nothing to accept: `.c.margin` holds`` (asserted by `crates/netsmith-resolve/tests/j09_checks.rs`, `an_accept_whose_check_holds_is_nothing_to_accept`, for `.c.no_dcr_limit`), and `board check` drops every warning of the resolve that is not a failed check (`crates/netsmith-pipeline/src/stages.rs`, `guidelines` and `solver_notes`). A bug: the output above has no word of it.

- Mark: change: see #1951; the words, ``nothing to accept: `.c.margin` holds``, are good


## 10 Questions about the circuit, sets and aggregates

Spec page: `docs/spec/10-circuit-questions.md`.

### `10-aggregate-form`

Rule: `sum(.caps)`: an aggregate other than `count` written with no bound name. (`netsmith-semantics/src/aggregates.rs`)

**a.**

Input (`example.nsm`):

```nsm
part Capacitor {
    .capacitance: Capacitance
    .a: Pin passive
    .b: Pin passive
}
module M {
    .caps: 2 x Capacitor
    check sum(.caps) >= 1uF else error "x"
}
```

Output:

```text
example.nsm:8:11: error: sum is written sum(x in S: EXPR) [10-aggregate-form]
```

- Mark (`sum is written sum(x in S: EXPR)`): keep

**b.**

Input (`example.nsm`):

```nsm
part C {
    .a: Pin passive
}
module M {
    .caps: 2 x C
    check count(.caps, .caps) >= 1 else error "x"
    check any(.caps) else error "y"
}
```

Output:

```text
example.nsm:6:11: error: count is written count(S), or count(x in S: COND) [10-aggregate-form]
example.nsm:7:11: error: any is written any(x in S: COND) [10-aggregate-form]
```

- Mark (`count is written count(S), or count(x in S: COND)`): keep
- Mark (`any is written any(x in S: COND)`): keep

### `10-arguments`

Rule: A question given the wrong number of arguments. (`netsmith-semantics/src/questions.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
module M {
    .r1: Resistor
    check connected(.r1.a) else error "x"
}
```

Output:

```text
example.nsm:9:11: error: connected takes 2 arguments, and this gives 1: connected(.a, .b) [10-arguments]
```

- Mark (`connected takes 2 arguments, and this gives 1: connected(.a, .b)`): keep

### `10-board-two`

Rule: Two members of a board found by `board(T)` (open question 13; wording awaiting the owner's review). (`netsmith-elaborate/src/questions.rs`)

Input (a project, `src/example.nsm`):

```nsm
import std::env::{Industrial, Commercial}

board Twice {
    .inside: Industrial
    .outside: Commercial
}
```

Output:

```text
src/example.nsm:5:6: error: `.inside` and `.outside` are both an Environment; a board has one [10-board-two]
    src/example.nsm:4:6: the first
```

- Mark (``.inside` and `.outside` are both an Environment; a board has one`): keep

### `10-chain-start`

Rule: `chain_start(Rail)` in a part with no DC statement. (`netsmith-semantics/src/questions.rs`)

**a.**

Input (`example.nsm`):

```nsm

generic Passive {
    .a: Pin passive
    .b: Pin passive
}
part Resistor provides Passive {
    .resistance: Resistance
}
part Capacitor provides Passive {
    .capacitance: Capacitance
    .max_voltage: Voltage
}
interface Rail {
    .pos: Pin
    .neg: Pin
    .peak: Voltage
}
interface I2c {
    .scl: Pin
    .sda: Pin
    .capacitance: Capacitance own
}
generic Tvs {
    .max_clamp_voltage: Voltage
    .max_clamp_voltage >= chain_start(Rail).peak
}
part Smbj provides Tvs {
    .a: Pin passive
}
```

Output:

```text
example.nsm:27:6: error: `Smbj` has no DC statement, so it is in no chain; the rules of Tvs, which it provides, ask chain_start [10-chain-start]
```

- Mark (``Smbj` has no DC statement, so it is in no chain; the rules of Tvs, wh…`): reword: `Smbj` has no DC statement, so it is in no chain, and the rules of Tvs, which it provides, ask chain_start; give Smbj a DC statement

**b.**

Input (`example.nsm`):

```nsm

generic Passive {
    .a: Pin passive
    .b: Pin passive
}
part Resistor provides Passive {
    .resistance: Resistance
}
part Capacitor provides Passive {
    .capacitance: Capacitance
    .max_voltage: Voltage
}
interface Rail {
    .pos: Pin
    .neg: Pin
    .peak: Voltage
}
interface I2c {
    .scl: Pin
    .sda: Pin
    .capacitance: Capacitance own
}
module M {
    .v: Voltage
    .v == chain_start(Rail).peak
}
```

Output:

```text
example.nsm:25:11: error: `M` is a module, and only a part is in a chain; chain_start asks about the chain this part is in [10-chain-start]
```

- Mark (``M` is a module, and only a part is in a chain; chain_start asks about…`): keep

**c.**

Input (`example.nsm`):

```nsm

generic Passive {
    .a: Pin passive
    .b: Pin passive
}
part Resistor provides Passive {
    .resistance: Resistance
}
part Capacitor provides Passive {
    .capacitance: Capacitance
    .max_voltage: Voltage
}
interface Rail {
    .pos: Pin
    .neg: Pin
    .peak: Voltage
}
interface I2c {
    .scl: Pin
    .sda: Pin
    .capacitance: Capacitance own
}
interface Bus {
    .v: Voltage
    .v <= upstream(Rail).peak
}
```

Output:

```text
example.nsm:25:11: error: `Bus` is an interface, and only a part is in a chain; upstream asks about the chain this part is in [10-chain-start]
example.nsm:25:26: error: `peak` is not a member of this set of Rail [02-not-a-member]
```

- Mark (``Bus` is an interface, and only a part is in a chain; upstream asks ab…`): keep

### `10-filter`

Rule: `where c.capacitance`: a filter that is not a `Bool`. (`netsmith-semantics/src/aggregates.rs`)

Input (`example.nsm`):

```nsm
part C {
    .capacitance: Capacitance
    .a: Pin passive
    .b: Pin passive
}
module M {
    .caps: 2 x C
    check count(c in .caps where c.capacitance: true) >= 1 else error "x"
}
```

Output:

```text
example.nsm:8:34: error: where keeps the members a condition holds for; c.capacitance is a Capacitance [10-filter]
```

- Mark (`where keeps the members a condition holds for; c.capacitance is a Capa…`): reword: `where` keeps the members a condition holds for, and `c.capacitance` is a Capacitance; compare it, as in `c.capacitance > 1uF`

### `10-for-body`

Rule: `for c in .caps { c.a ~ .gnd }`: a declaration, a join or a chain in a `for`. (`netsmith-semantics/src/aggregates.rs`)

Input (`example.nsm`):

```nsm
part Capacitor {
    .a: Pin passive
    .b: Pin passive
}
board B {
    .caps: 2 x Capacitor
    .on: Bool
    for c in .caps {
        case low {
            .on &= false
        }
    }
}
```

Output:

```text
example.nsm:9:9: error: a for holds relations and checks only; write this outside it [10-for-body]
```

- Mark (`a for holds relations and checks only; write this outside it`): keep

### `10-not-a-quantity`

Rule: `sum(c in .caps: c.fitted)`: `sum`, `min` or `max` of what is not a quantity. (`netsmith-semantics/src/aggregates.rs`)

Input (`example.nsm`):

```nsm
part Capacitor {
    .capacitance: Capacitance
    .a: Pin passive
    .b: Pin passive
}
module M {
    .caps: 2 x Capacitor
    .x: Capacitance
    .x == sum(c in .caps: c.capacitance > 1uF)
}
```

Output:

```text
example.nsm:9:27: error: sum takes a quantity of each member; c.capacitance > 1uF is a Bool [10-not-a-quantity]
```

- Mark (`sum takes a quantity of each member; c.capacitance > 1uF is a Bool`): reword: `sum` takes a quantity of each member, and `c.capacitance > 1uF` is a Bool

### `10-pin`

Rule: `connected`, `voltage` or `parts_on` of what is not a pin. (`netsmith-semantics/src/questions.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
}
module M {
    .a: Pin passive
    .r1: Resistor
    check connected(.a, .r1) else error "x"
}
```

Output:

```text
example.nsm:9:25: error: connected asks about a pin's net; `.r1` is a part: write `.r1.a` [10-pin]
```

- Mark (`connected asks about a pin's net; `.r1` is a part: write `.r1.a``): keep

### `10-question-type`

Rule: `parts_on(.a, .r1)`: a question's type that is not a type. (`netsmith-semantics/src/questions.rs`)

Input (`example.nsm`):

```nsm
module M {
    .a: Pin passive
    check count(p in parts_on(.a, Voltage): true) >= 1 else error "x"
}
```

Output:

```text
example.nsm:3:35: error: parts_on looks for the type of a part, a module or an interface; `Voltage` is a value type [10-question-type]
```

- Mark (`parts_on looks for the type of a part, a module or an interface; `Volt…`): keep

### `10-unknown-aggregate`

Rule: `avg(c in .caps: ...)`: a name that is not an aggregate (open question 22). (`netsmith-semantics/src/aggregates.rs`)

Input (`example.nsm`):

```nsm
part Capacitor {
    .capacitance: Capacitance
    .a: Pin passive
    .b: Pin passive
}
module M {
    .caps: 2 x Capacitor
    check avg(c in .caps: c.capacitance) >= 1uF else error "x"
}
```

Output:

```text
example.nsm:8:11: error: `avg` is not an aggregate; an aggregate is count, sum, min, max, any or all [10-unknown-aggregate]
```

- Mark (``avg` is not an aggregate; an aggregate is count, sum, min, max, any o…`): keep

### `10-used`

Rule: `used(.x)` of what is not an offer. (`netsmith-semantics/src/questions.rs`)

Input (`example.nsm`):

```nsm
part Resistor {
    .resistance: Resistance
    .a: Pin passive
    .b: Pin passive
    dc resistor(from: .a, to: .b, resistance: .resistance)
}
module M {
    .r1: Resistor
    check used(.r1) else error "x"
}
```

Output:

```text
example.nsm:9:16: error: used asks whether an offer is used; `.r1` is not an offer [10-used]
```

- Mark (`used asks whether an offer is used; `.r1` is not an offer`): keep

## 11 Functions and conditionals

Spec page: `docs/spec/11-functions.md`.

### `11-arguments`

Rule: A built-in function given the wrong number or type of arguments. (`netsmith-semantics/src/expr.rs`)

**a.**

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .on: Bool
    .w: Voltage
    .w == min(.on)
}
```

Output:

```text
example.nsm:10:15: error: `min` takes a quantity, and this is a Bool [11-arguments]
```

- Mark (``min` takes a quantity, and this is a Bool`): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .c: Voltage over Temperature
    .t1: Temperature
    .t2: Temperature
    .v: Voltage
    .v == .c(.t1, .t2)
}
```

Output:

```text
example.nsm:6:11: error: a curve is read at one value, and this has 2 [11-arguments]
```

- Mark (`a curve is read at one value, and this has 2`): keep

### `11-branch-not-taken`

Rule: A read of a member whose branch is not taken (11 4.3.7; row 8). (`netsmith-elaborate/src/branches.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
module W {
    .on: Bool
    .on ?= false
    if .on {
        .p: Pin
    }
}

board B {
    .w: W
    .q: Pin
    .w.p ~ .q
}
```

Output:

```text
src/example.nsm:12:5: error: `.w.p` exists only when `.on`, and it is false [11-branch-not-taken]
```

- Mark (``.w.p` exists only when `.on`, and it is false`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
module W {
    .on: Bool
    .on ?= true
    if not .on {
        .p: Pin
    }
}

board B {
    .w: W
    .q: Pin
    .w.p ~ .q
}
```

Output:

```text
src/example.nsm:12:5: error: `.w.p` exists only when `not .on`, and it is false [11-branch-not-taken]
```

- Mark (``.w.p` exists only when `not .on`, and it is false`): keep

### `11-compare`

Rule: `==`, `in` or an order of two types that are not quantities. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .d: Dielectric
    .on: Bool
    .c: Bool
    .c == (.d == .on)
}
```

Output:

```text
example.nsm:11:12: error: cannot compare a Dielectric and a Bool [11-compare]
```

- Mark (`cannot compare a Dielectric and a Bool`): reword: a Dielectric cannot be compared with a Bool

### `11-condition-changed`

Rule: A condition decided in a round that the final flow gives otherwise (design 3.4). (`netsmith-elaborate/src/branches.rs`)

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}
interface Link {
    .p: Pin
    .fast: Bool
}

module Src {
    .out: Link
    .out.fast &= false
}

board N {
    .sel: Bool
    .sel &= true
    .link: Link
    .link.fast ?= true
    if .sel {
        .src: Src
        .src.out ~ .link
    }
    if .link.fast {
        .z: Zpad
        unused .z
    }
}
```

Output:

```text
src/example.nsm:30:8: error: the condition at line 30 changes once `.link.fast` is stated at line 18; state it where the condition can see it [11-condition-changed]
```

- Mark (`the condition at line 30 changes once `.link.fast` is stated at line 1…`): keep

### `11-condition-unknown`

Rule: A branch with a join or a declaration that the flow leaves to the solver (11 4.3.6). (`netsmith-elaborate/src/branches.rs`)

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}
board E {
    .z: Zpad
    .q: Pin
    .on: Bool
    unused .z.b
    if .on {
        .z.a ~ .q
    }
}
```

Output:

```text
src/example.nsm:16:8: error: a join's condition must be known before the solve; `.on` has no value on this board [11-condition-unknown]
```

- Mark (`a join's condition must be known before the solve; `.on` has no value …`): keep

### `11-curve-axis`

Rule: A curve over what is not a quantity (no table row: awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm

fn half(x: Number): Number = x / 2
interface Rail {}
module M {
    .a: half
    .b: {Rail}
    .c: Voltage over Rail
}
```

Output:

```text
example.nsm:5:9: error: `half` is a function, not a type [13-not-a-type]
example.nsm:6:9: error: `{Rail}` is a set of variants, and `Rail` is not an enum [03-set-not-enum]
example.nsm:7:22: error: a curve is over a quantity, as in `Voltage over Temperature`; `Rail` is not one [11-curve-axis]
```

- Mark (`a curve is over a quantity, as in `Voltage over Temperature`; `Rail` i…`): keep

### `11-curve-points`

Rule: A curve literal with points or values of two types, or none. (`netsmith-semantics/src/expr.rs`)

**a.**

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .vdd: Voltage
    .voh: Voltage over Current
    .voh == steps { 8mA: .vdd - 0.4V, 16mA: 1A }
}
```

Output:

```text
example.nsm:10:45: error: the values of a curve have one type: a Voltage and a Current [11-curve-points]
```

- Mark (`the values of a curve have one type: a Voltage and a Current`): reword: the values of a curve are of one type, and these are a Voltage and a Current

**b.**

Input (`example.nsm`):

```nsm
module M {
    .c: Voltage over Temperature
    .c &= steps { 25degC: 1V, 3V: 2V }
}
```

Output:

```text
example.nsm:3:31: error: the points of a curve are at one type: a Temperature and a Voltage [11-curve-points]
```

- Mark (`the points of a curve are at one type: a Temperature and a Voltage`): reword: the points of a curve are of one type, and these are a Temperature and a Voltage

**c.**

Input (`example.nsm`):

```nsm
module M {
    .c: Voltage over Temperature
    .c &= steps { true: 1V }
}
```

Output:

```text
example.nsm:3:19: error: a curve's points are at quantities, and this is a Bool [11-curve-points]
```

- Mark (`a curve's points are at quantities, and this is a Bool`): keep

**d.**

Input (`example.nsm`):

```nsm
module M {
    .c: Voltage over Temperature
    .c &= steps { }
}
```

Output:

```text
example.nsm:3:11: error: a curve has at least one point [11-curve-points]
```

- Mark (`a curve has at least one point`): keep

### `11-function-arguments`

Rule: A call of a user function with the wrong number or types of values. (`netsmith-semantics/src/functions.rs`)

**a.**

Input (`example.nsm`):

```nsm
fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)
module M {
    .r1: Resistance
    .r: Resistance
    .r == parallel(.r1)
}
```

Output:

```text
example.nsm:5:11: error: `parallel` takes 2 values, and this has 1 [11-function-arguments]
```

- Mark (``parallel` takes 2 values, and this has 1`): keep

**b.**

Input (`example.nsm`):

```nsm
fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)
module M {
    .r1: Resistance
    .v: Voltage
    .r: Resistance
    .r == parallel(.r1, .v)
}
```

Output:

```text
example.nsm:6:25: error: `parallel` takes a Resistance for `b`, and this is a Voltage [11-function-arguments]
```

- Mark (``parallel` takes a Resistance for `b`, and this is a Voltage`): keep

### `11-function-question`

Rule: A function's body asks a question about the circuit. (`netsmith-semantics/src/functions.rs`)

Input (`example.nsm`):

```nsm
fn f(a: Pin, b: Pin): Voltage = voltage(a, b)
```

Output:

```text
example.nsm:1:33: error: a function asks no question about the circuit; pass voltage(a, b) as one [11-function-question]
```

- Mark (`a function asks no question about the circuit; pass voltage(a, b) as o…`): reword: a function asks no question about the circuit; pass `voltage(a, b)` to it as a parameter

### `11-function-result`

Rule: A function's formula is not of its result's type. (`netsmith-semantics/src/functions.rs`)

Input (`example.nsm`):

```nsm
fn tau(r: Resistance, c: Capacitance): Time = r
```

Output:

```text
example.nsm:1:47: error: `tau` gives a Time, and its formula is a Resistance [11-function-result]
```

- Mark (``tau` gives a Time, and its formula is a Resistance`): keep

### `11-if-condition`

Rule: The condition of an `if` that is not a `Bool`. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm
part P {
    .x: Voltage
    if .x {
        .x <= 1V
    }
}
```

Output:

```text
example.nsm:3:8: error: the condition of an if is a Bool, and this is a Voltage [11-if-condition]
```

- Mark (`the condition of an if is a Bool, and this is a Voltage`): keep

### `11-ln-exp-number`

Rule: `ln(.v)`: `ln` or `exp` of a quantity that is not a `Number` (11 4.2.3). (`netsmith-semantics/src/units.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .v: Voltage
    .x: Number
    .x == ln(.v)
}
```

Output:

```text
example.nsm:10:11: error: `ln` takes a Number, and this is a Voltage [11-ln-exp-number]
```

- Mark (``ln` takes a Number, and this is a Voltage`): keep

### `11-match-arms`

Rule: The arms of a `match` of two types. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .d: Dielectric
    .x: Number
    .x == match .d {
        Dielectric::C0G => 0%
        Dielectric::{X5R, X7R} => 1V
    }
}
```

Output:

```text
example.nsm:12:35: error: the arms of a match have one type: a Number and a Voltage [11-match-arms]
```

- Mark (`the arms of a match have one type: a Number and a Voltage`): reword: the arms of a match are of one type, and these are a Number and a Voltage

### `11-match-pattern`

Rule: An arm that names no variant, or a variant of another enum. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm
enum E {
    A
    B
}
module M {
    .e: E
    .x: Voltage
    .x &= match .e {
        1V => 1V
        E::A => 2V
        E::B => 3V
    }
}
```

Output:

```text
example.nsm:9:9: error: an arm names a variant of E, as `E::V` or `E::{A, B}` [11-match-pattern]
```

- Mark (`an arm names a variant of E, as `E::V` or `E::{A, B}``): keep

### `11-match-scrutinee`

Rule: A `match` on what is not a variant. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm
part P {
    .x: Voltage
    match .x {
    }
}
```

Output:

```text
example.nsm:3:11: error: a match chooses by a variant, and this is a Voltage [11-match-scrutinee]
```

- Mark (`a match chooses by a variant, and this is a Voltage`): keep

### `11-match-twice`

Rule: A variant covered by two arms. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm
enum Enable {
    Tied
    External
    Pulled
}
part P {
    .enable: Enable
    match .enable {
        Enable::{Tied, External} => {}
        Enable::{External, Pulled} => {}
    }
}
```

Output:

```text
example.nsm:10:9: error: `Enable::External` is covered twice; a match covers each variant once [11-match-twice]
```

- Mark (``Enable::External` is covered twice; a match covers each variant once`): keep

### `11-not-a-curve`

Rule: A value called with `( )` that is not a curve. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .v: Voltage
    .x: Voltage
    .x == .v(1A)
}
```

Output:

```text
example.nsm:10:11: error: `.v` is a Voltage, not a curve; only a curve is read with ( ) [11-not-a-curve]
```

- Mark (``.v` is a Voltage, not a curve; only a curve is read with ( )`): keep

### `11-operand`

Rule: An operator given what it does not take: `-` of a `Bool`, `and` of a quantity. (`netsmith-semantics/src/expr.rs`)

**a.**

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .a: Bool
    .v: Voltage
    .c: Bool
    .c == (.a and .v)
}
```

Output:

```text
example.nsm:11:19: error: `and` takes a Bool on each side, and this is a Voltage [11-operand]
```

- Mark (``and` takes a Bool on each side, and this is a Voltage`): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .on: Bool
    .v: Voltage
    .v == -.on
}
```

Output:

```text
example.nsm:4:11: error: `-` takes a quantity, and this is a Bool [11-operand]
```

- Mark (``-` takes a quantity, and this is a Bool`): keep

**c.**

Input (`example.nsm`):

```nsm
module M {
    .on: Bool
    .v: Voltage
    check not .v else error "x"
}
```

Output:

```text
example.nsm:4:11: error: `not` takes a Bool, and this is a Voltage [11-operand]
```

- Mark (``not` takes a Bool, and this is a Voltage`): keep

**d.**

Input (`example.nsm`):

```nsm
module M {
    .on: Bool
    .v: Voltage
    .v == .on + 1V
}
```

Output:

```text
example.nsm:4:11: error: `+` takes quantities, and this is a Bool [11-operand]
```

- Mark (``+` takes quantities, and this is a Bool`): keep

### `11-parameter-twice`

Rule: Two parameters of one function with one name. (`netsmith-semantics/src/functions.rs`)

Input (`example.nsm`):

```nsm
fn f(a: Number, a: Number): Number = a
```

Output:

```text
example.nsm:1:17: error: `a` is already a parameter of `f` [11-parameter-twice]
```

- Mark (``a` is already a parameter of `f``): keep

### `11-solver-condition`

Rule: `if .led.current > 1mA { .r ~ .gnd }`: a condition the solver decides. (`netsmith-semantics/src/conditions.rs`)

Input (`example.nsm`):

```nsm
part Led {
    .a: Pin passive
    .k: Pin passive
    .current: Current
    .current == .a.current
}
module M {
    .led: Led
    if .led.current > 1mA {
        .extra: Pin
    }
}
```

Output:

```text
example.nsm:9:8: error: a declaration's condition must be known before the solve; `.led.current` is the solver's [11-solver-condition]
```

- Mark (`a declaration's condition must be known before the solve; `.led.curren…`): keep

### `11-statement-match-cover`

Rule: `match .enable { Enable::Tied => { ... } }` that misses a variant. (`netsmith-semantics/src/conditions.rs`)

Input (`example.nsm`):

```nsm
enum Enable {
    Tied
    External
    Pulled
}
part P {
    .en: Pin
    .vin: Pin
    .enable: Enable
    match .enable {
        Enable::Tied => { .en ~ .vin }
    }
}
```

Output:

```text
example.nsm:10:5: error: the match does not cover Enable::External, Enable::Pulled; write `Enable::{External, Pulled} => {}` if they state nothing [11-statement-match-cover]
```

- Mark (`the match does not cover Enable::External, Enable::Pulled; write `Enab…`): keep

### `11-type-as-value`

Rule: A type name where a value belongs. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
.n: Number
.n == count(Dielectric)
}
```

Output:

```text
example.nsm:9:13: error: `Dielectric` is a type, not a value [11-type-as-value]
```

- Mark (``Dielectric` is a type, not a value`): keep

### `11-unknown-function`

Rule: A call of a name that no module defines as a function. (`netsmith-semantics/src/expr.rs`)

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
    .x: Number
    .x == frobnicate(1)
}
```

Output:

```text
example.nsm:9:11: error: there is no function `frobnicate` [11-unknown-function]
```

- Mark (`there is no function `frobnicate``): keep

## 12 What the tools read: built-in members

Spec page: `docs/spec/12-built-ins.md`.

### `12-builtin-declared`

Rule: The rule of a built-in member declared (12 4.1.1). (`netsmith-semantics/src/builtins.rs`)

Input (`example.nsm`):

```nsm
part Sensor {
    .height: Length
}
```

Output:

```text
example.nsm:2:6: error: every part has `.height`; narrow it, do not declare it [12-builtin-declared]
```

- Mark (`every part has `.height`; narrow it, do not declare it`): keep

### `realize-designator-letters`

Rule: A `.designator` that is not one or more capital letters (12, `.designator`; the design stage).

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}
board B {
    .z: Zpad { .designator &= "c" }
    unused .z
}
```

Output:

```text
src/example.nsm:12:6: error: `.z` has `.designator` "c", which is not one or more capital letters such as "R" or "IC" [realize-designator-letters]
```

- Mark (``.z` has `.designator` "c", which is not one or more capital letters s…`): keep

### `realize-designator-twice`

Rule: Two parts that the lock gives one designator (12, `.designator`; the design stage).

Source: the test `crates/netsmith-realize/tests/parts.rs`, `two_lock_entries_with_one_designator_are_an_error`. Not run through the command line.

Output (as the test asserts it):

```text
the pick lock gives `.p0` and `.p1` the same designator C1, and a designator names one part: give one of them another in the lock's `designators` table, or renumber with `netsmith project lock --update --renumber`
```

- Mark (`the pick lock gives `.p0` and `.p1` the same designator C1, and a desi…`): keep

### `realize-track-note`

Rule: A net whose tracks are sized for the part of its current that is known (the design stage; no rule code, cause `track`).

Source: the test `crates/netsmith-realize/tests/messages.rs`, `tracks_sized_for_part_of_the_current`. Not run through the command line.

Output (as the test asserts it):

```text
the current of `.u.vdd.pos`, `.v.vdd.pos` is not evaluated, so the tracks of net `VCC` are 0.3 mm, a lower bound: sized for the 50 mA that is known, not for the whole current
the current of `.u.vdd.pos` is not evaluated, so the tracks of net `VCC` are the process's least, 0.2 mm, a lower bound: no current on the net is known
```

Note: A note of the design stage (cause `track`). The test calls the message's function; no small board here gave it.

- Mark (`the current of `.u.vdd.pos`, `.v.vdd.pos` is not evaluated, so the tra…`): reword: the current of `.u.vdd.pos` and `.v.vdd.pos` is not evaluated, so the tracks of net `VCC` are sized for the 50mA that is known: 0.3mm, which may be too narrow; state those currents
- Mark (`the current of `.u.vdd.pos` is not evaluated, so the tracks of net `VC…`): reword: the current of `.u.vdd.pos` is not evaluated, so the tracks of net `VCC` are the process's least, 0.2mm, which may be too narrow; state that current

## 13 Imports and files

Spec page: `docs/spec/13-imports-and-files.md`.

### `13-cut-manifest-key`

Rule: A key of the manifest that was cut (13 4.6.2). (`netsmith-semantics/src/manifest.rs`)

Input (a project, `src/example.nsm`):

```nsm
module M {
    .x: Voltage
}
```

Output:

```text
<the project folder>: netsmith.toml: TOML parse error at line 1, column 1
  |
1 | environment = "y"
  | ^^^^^^^^^^^
unknown field `environment`, expected one of `project`, `order`, `supply`, `models`, `model`, `dependencies`, `lint`
```

Note: Not triggered by the command line: its own reader of `netsmith.toml` refuses the unknown key first, with the output above. Page 13's row gives the checker's words for `environment` under `[project]`; the reader of the command line answers that case with other words too (`environment = "y" is not a module and a definition: ...`).

- Mark: change: not reached (the command line's reader of `netsmith.toml` speaks first, with the TOML library's words); one reader should give page 13's words


### `13-defined-twice`

Rule: A name defined twice in one module (13 4.1.2, 06 2). (`netsmith-semantics/src/items.rs`)

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
}
module M {
    .y: Voltage
}
```

Output:

```text
example.nsm:4:8: error: `M` is already defined in this file (line 1) [13-defined-twice]
    example.nsm:1:8: the first
```

- Mark (``M` is already defined in this file (line 1)`): keep

### `13-file-name`

Rule: A file or folder name that is not lower case with underscores (13 4.1.1; no table row: awaiting the owner's wording). (`netsmith-semantics/src/project.rs`)

Input (`MyBoard.nsm`):

```nsm
module M {
    .x: Voltage
}
```

Output:

```text
MyBoard.nsm:1:1: error: a file name is lower case with underscores: `MyBoard` should be `my_board` [13-file-name]
```

- Mark (`a file name is lower case with underscores: `MyBoard` should be `my_bo…`): keep

### `13-imported-defined`

Rule: A name imported that the file defines (open question 22: awaiting the owner's wording). (`netsmith-semantics/src/imports.rs`)

Input (`example.nsm`):

```nsm
import std::sources::{Rail}
interface Rail {
    .pos: Pin
}
```

Output:

```text
example.nsm:1:23: error: `Rail` is defined in this file (line 2); it needs no import [13-imported-defined]
    example.nsm:2:11: defined here
```

- Mark (``Rail` is defined in this file (line 2); it needs no import`): keep

### `13-lock-file`

Rule: The pick lock beside a source (13 4.6), read and checked by the build (`crates/netsmith-pipeline/src/pick_lock.rs`). These lines have no rule code.

**a.**

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}

board B {
    .z: Zpad
    unused .z
}
```

Run: `netsmith board build src/example.nsm --out out --locked`

Output:

```text
error: src/example.lock.toml is not there, and --locked needs it
```

- Mark (`src/example.lock.toml is not there, and --locked needs it`): reword: src/example.lock.toml is not there, and --locked needs it; write it with `netsmith project lock --update`

**b.**

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}

board B {
    .z: Zpad
    unused .z
}
```

With `src/example.lock.toml`:

```text
[B.designators]
z = "U1"

[B.footprints]
z = { footprint = "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", hash = "4f0b767adeef1876" }

[B.picks]
z = { mpn = "ZPAD-1" }
old = { mpn = "X-1" }
```

Run: `netsmith board build src/example.nsm --out out --locked`

Output:

```text
error: the build would change src/example.lock.toml, and --locked keeps it
  B: `old` is in the lock as `X-1`, and is no longer a part of the board
```

- Mark (`the build would change src/example.lock.toml, and --locked keeps it`): reword: the build would change src/example.lock.toml, and --locked keeps it; `netsmith project lock --update` records the change
- Mark (`B: `old` is in the lock as `X-1`, and is no longer a part of the board`): keep

**c.**

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}

board B {
    .z: Zpad
    unused .z
}
```

With `src/example.lock.toml`:

```text
[B.designators]
z = "U1"

[B.footprints]
z = { footprint = "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", hash = "4f0b767adeef1876" }

[B.picks]
z = { mpn = "ZPAD-1" }
old = { mpn = "X-1" }
```

Run: `netsmith board build src/example.nsm --out out`

Output:

```text
board B
  U1   Zpad            ZPAD-1          Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical hand-soldered
wrote out/B
note: the choices made differ from src/example.lock.toml; `netsmith project lock --update` records them
note: B: `old` is in the lock as `X-1`, and is no longer a part of the board
note: std/env.nsm:103: B states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged
```

- Mark (`the choices made differ from src/example.lock.toml; `netsmith project …`): keep

**d.**

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}

board B {
    .z: Zpad
    unused .z
}
```

With `src/example.lock.toml`:

```text
[B.designators]
z = "U1"

[B.footprints]
z = { footprint = "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", hash = "0000000000000000" }

[B.picks]
z = { mpn = "ZPAD-1" }
```

Run: `netsmith board build src/example.nsm --out out --locked`

Output:

```text
error: B: `z`: footprint changed: `Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical` is not the one the lock records (hash 0000000000000000 in the lock, 4f0b767adeef1876 now), and --locked keeps src/example.lock.toml
```

- Mark (`B: `z`: footprint changed: `...` is not the one the lock records (hash…`): reword: B: the footprint of `.z`, `Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical`, is not the one src/example.lock.toml records, and --locked keeps the lock; `netsmith project lock --update` records the new one

### `13-lock-moved`

Rule: A locked provider, row or pin that the build no longer keeps (13 4.6.3): a note, an error with `locked: true` (P10; awaiting the owner's review). (`netsmith-resolve/src/messages.rs`)

**a.**

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}

board B {
    .z: Zpad
    unused .z
}
```

With `src/example.lock.toml`:

```text
[B.designators]
z = "U1"

[B.footprints]
z = { footprint = "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", hash = "4f0b767adeef1876" }

[B.picks]
z = { mpn = "GONE-1" }
```

Output:

```text
note: src/example.nsm:13: the lock's GONE-1 for `.z` no longer fits; picked ZPAD-1
note: std/env.nsm:103: B states no environment (std::env: Commercial, Industrial, Automotive and the AEC-Q100 grades), so the checks that read it are not judged
```

- Mark (`the lock's GONE-1 for `.z` no longer fits; picked ZPAD-1`): keep

**b.**

Input (a project, `src/example.nsm`):

```nsm
/// An invented two-pin part.
part Zpad {
    pins {
        .a  passive  "A"  "1"
        .b  passive  "B"  "2"
    }
    order (.mpn) {
        "ZPAD-1"  source "invented for this page"
    }
}

board B {
    .z: Zpad
    unused .z
}
```

With `src/example.lock.toml`:

```text
[B.designators]
z = "U1"

[B.footprints]
z = { footprint = "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical", hash = "4f0b767adeef1876" }

[B.picks]
z = { mpn = "GONE-1" }
```

Run: `netsmith board build src/example.nsm --out out --locked`

Output:

```text
src/example.nsm:13:6: error: the lock's GONE-1 for `.z` no longer fits; picked ZPAD-1 [13-lock-moved]
```


**c.**

Source: the test `crates/netsmith-resolve/tests/s06_providers.rs`, `a_locked_provider_that_no_longer_works_is_searched_again_with_a_note`. Not run through the command line.

Output (as the test asserts it):

```text
the lock's GaugeA for `.g` no longer works; picked GaugeB
```

Note: The provider's form.

- Mark (`the lock's GaugeA for `.g` no longer works; picked GaugeB`): keep

**d.**

Source: the test `crates/netsmith-resolve/tests/s13_lock.rs`, `a_locked_pin_that_is_gone_is_placed_again_with_a_note`. Not run through the command line.

Output (as the test asserts it):

```text
the lock's pin `.u.p9` for `.a` is no longer allowed; put it on `.u.p0`
```

Note: The pin's form.

- Mark (`the lock's pin `.u.p9` for `.a` is no longer allowed; put it on `.u.p0…`): reword: the lock's pin `.u.p9` for `.a` is no longer allowed; `.a` is on `.u.p0` now

### `13-manifest`

Rule: A manifest that is not TOML. (`netsmith-semantics/src/manifest.rs`)

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
}
```

With `netsmith.toml`:

```toml
[project
name = "x"
```

Output:

```text
<the project folder>: netsmith.toml: TOML parse error at line 1, column 9
  |
1 | [project
  |         ^
unclosed table, expected `]`
```

Note: Not triggered by the command line: its own reader of `netsmith.toml` stops first, with the output above. The checker's words are `netsmith.toml: <the TOML error>` (`crates/netsmith-semantics/src/manifest.rs`), and no test asserts them.

- Mark: change: not reached, as 13-cut-manifest-key; the command line's TOML error is enough, so drop the checker's copy


### `13-not-a-definition`

Rule: A name in `provides` or a bound that is an enum or a function (no table row: awaiting the owner's wording). (`netsmith-semantics/src/imports.rs`)

**a.**

Input (`example.nsm`):

```nsm
enum E {
    A
}
module M provides E {
    .x: Voltage
}
```

Output:

```text
example.nsm:4:19: error: `E` is an enum; what a definition provides is a generic [13-not-a-definition]
```

- Mark (``E` is an enum; what a definition provides is a generic`): keep

**b.**

Input (`example.nsm`):

```nsm
fn f(a: Voltage): Voltage = a
module M provides f {
    .x: Voltage
}
```

Output:

```text
example.nsm:2:19: error: `f` is a function; what a definition provides is a generic [13-not-a-definition]
```

- Mark (``f` is a function; what a definition provides is a generic`): keep

### `13-not-a-type`

Rule: A function's name where a type goes (no table row: awaiting the owner's wording). (`netsmith-semantics/src/types.rs`)

Input (`example.nsm`):

```nsm

fn half(x: Number): Number = x / 2
interface Rail {}
module M {
    .a: half
    .b: {Rail}
    .c: Voltage over Rail
}
```

Output:

```text
example.nsm:5:9: error: `half` is a function, not a type [13-not-a-type]
example.nsm:6:9: error: `{Rail}` is a set of variants, and `Rail` is not an enum [03-set-not-enum]
example.nsm:7:22: error: a curve is over a quantity, as in `Voltage over Temperature`; `Rail` is not one [11-curve-axis]
```

- Mark (``half` is a function, not a type`): keep

### `13-unknown-type`

Rule: A type name no module defines (no table row: awaiting the owner's wording). (`netsmith-semantics/src/imports.rs`)

**a.**

Input (`example.nsm`):

```nsm

enum Dielectric {
    C0G
    X5R
    X7R
}
module M {
.n: Number
.n == count(Unknown)
}
```

Output:

```text
example.nsm:9:13: error: there is no type `Unknown` [13-unknown-type]
```

- Mark (`there is no type `Unknown``): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .v: Voltge
}
```

Output:

```text
example.nsm:2:9: error: there is no type `Voltge`; did you mean `Voltage`? [13-unknown-type]
```

- Mark (`there is no type `Voltge`; did you mean `Voltage`?`): keep

**c.**

Input (`example.nsm`):

```nsm
module M {
    .r: Resistr
}
```

Output:

```text
example.nsm:2:9: error: there is no type `Resistr` [13-unknown-type]
```

- Mark (`there is no type `Resistr``): change: suggest std's definition and its import when one is close, as `Voltge` gets `Voltage`: `` there is no type `Resistr`; did you mean `Resistor` (`import std::parts::passive::Resistor`)? ``

### `13-whole-module`

Rule: An import of a whole module (4.2.1; no table row: awaiting the owner's wording). (`netsmith-semantics/src/imports.rs`)

Input (`example.nsm`):

```nsm
import std::sources
module M {
    .x: Voltage
}
```

Output:

```text
example.nsm:1:8: error: there is no import of a whole module; name what `std::sources` gives: `import std::sources::{Name}` [13-whole-module]
```

- Mark (`there is no import of a whole module; name what `std::sources` gives: …`): keep

## 14 Cases and time: scenarios, power-up order, corners

Spec page: `docs/spec/14-cases-and-time.md`.

### `14-case-in-branch`

Rule: `if .x { case y { ... } }`: a case under a condition. (`netsmith-semantics/src/cases.rs`)

Input (`example.nsm`):

```nsm

interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
}
module Usb {
    .vbus: Rail
    .on: Bool
}

board Logger {
    .usb: Usb
    .r: Rail
    .gnd: Rail
    if .usb.on {
        case backup {
            .usb.on &= false
        }
    }
}
```

Output:

```text
example.nsm:17:14: error: a case is a state of the whole board, solved once: write it outside the `if` or `match` [14-case-in-branch]
```

- Mark (`a case is a state of the whole board, solved once: write it outside th…`): keep

### `14-case-narrows-pin`

Rule: `case y { .u.gpio.pin &= .u.p0 }`: a case that narrows a line's `.pin` (14 4.1.2). (`netsmith-semantics/src/cases.rs`)

Input (`example.nsm`):

```nsm
part Chip {
    pins {
        .p0 bidirectional "P0" "1" in App
        .p1 bidirectional "P1" "2" in App
    }
    offer .gpio: Pin bidirectional on App
}
board B {
    .u: Chip
    .u.gpio.pin &= {.u.p0, .u.p1}
    case low {
        .u.gpio.pin &= .u.p0
    }
}
```

Output:

```text
example.nsm:12:9: error: a case cannot narrow a line's `.pin`: the pin assignment is the same in every case [14-case-narrows-pin]
```

- Mark (`a case cannot narrow a line's `.pin`: the pin assignment is the same i…`): keep

### `14-case-not-a-narrowing`

Rule: `case x { .r ~ .gnd }`: a statement other than a narrowing. (`netsmith-semantics/src/cases.rs`)

Input (`example.nsm`):

```nsm

interface Rail {
    .pos: Pin power
    .neg: Pin power
    .voltage: Voltage
}
module Usb {
    .vbus: Rail
    .on: Bool
}

board Logger {
    .usb: Usb
    .r: Rail
    .gnd: Rail
    case x {
        .usb.vbus.voltage == 0V
        .usb.on ?= false
        .extra: Bool
        check .usb.on else error "off"
    }
}
```

Output:

```text
example.nsm:17:9: error: a case holds narrowings only; relations are judged in the base state only [14-case-not-a-narrowing]
example.nsm:18:9: error: a case holds narrowings only; a case states its value: write `&=` [14-case-not-a-narrowing]
example.nsm:19:9: error: a case holds narrowings only; a member is the same in every case: declare it in the board [14-case-not-a-narrowing]
example.nsm:20:9: error: a case holds narrowings only; every check of the board is judged again in every case [14-case-not-a-narrowing]
```

- Mark (`a case holds narrowings only; a case states its value: write `&=``): keep
- Mark (`a case holds narrowings only; a member is the same in every case: decl…`): keep
- Mark (`a case holds narrowings only; every check of the board is judged again…`): keep
- Mark (`a case holds narrowings only; relations are judged in the base state o…`): keep

### `14-level`

Rule: `time_at(.p, 1A)`: a level that is not a `Voltage`. (`netsmith-semantics/src/questions.rs`)

Input (`example.nsm`):

```nsm
interface Rail {
    .pos: Pin
    .neg: Pin
}
module M {
    .vout: Rail
    check time_at(.vout.pos, 1mA) <= 1ms else error "x"
}
```

Output:

```text
example.nsm:7:30: error: time_at reads when a pin reaches a voltage; 1mA is a Current [14-level]
```

- Mark (`time_at reads when a pin reaches a voltage; 1mA is a Current`): reword: `time_at` takes a level that is a Voltage, and `1mA` is a Current

### `14-time-not-given`

Rule: Why a time is not given (14 4.2).

Source: the test `crates/netsmith-resolve/tests/t14_time.rs`, `(several)`. Not run through the command line.

Output (as the test asserts it):

```text
`.core` gives no soft_start, so when its output comes up is not known
the enable of `.io` is driven by `.mcu.gpio`: its time is the firmware's
`.x` is pulled up through `.pull`, and its RC time needs the capacitance on it, which no DC statement gives
`.x` is pulled up from two nets, `.a` and `.b`
`.x` is the low side of its supply: it does not rise
no DC statement brings `.x` up
the voltage of `.x` is not stated, so when it rises past a voltage is not known
`.x` comes up only after itself
```

Note: Why a time (`up_at`, `time_at`) is not given; the judge prints them as why a check is not evaluated, which the command line does not print (above). The first five are asserted, in part, by `a_regulator_with_no_soft_start_is_not_given_and_the_check_says_why`, `an_enable_an_output_pin_drives_is_not_given`, `a_pull_up_is_not_given_until_open_has_a_capacitance`, `a_pin_pulled_up_from_two_nets_is_not_given` and `a_supplys_low_side_does_not_rise`; `.x` stands for the path the test gives. The last three are only in `crates/netsmith-resolve/src/time/mod.rs`.

- Mark (``.core` gives no soft_start, so when its output comes up is not known`): change: see #1952; the words are good
- Mark (`the enable of `.io` is driven by `.mcu.gpio`: its time is the firmware…`): change: see #1952; the words are good
- Mark (``.x` is pulled up through `.pull`, and its RC time needs the capacitan…`): change: see #1952; the words are good
- Mark (``.x` is pulled up from two nets, `.a` and `.b``): change: see #1952; the words are good
- Mark (``.x` is the low side of its supply: it does not rise`): change: see #1952; the words are good
- Mark (`no DC statement brings `.x` up`): change: see #1952; the words are good
- Mark (`the voltage of `.x` is not stated, so when it rises past a voltage is …`): change: see #1952; the words are good
- Mark (``.x` comes up only after itself`): change: see #1952; the words are good

## The parser (rule `syntax`)

### `syntax`

**a.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
    .x &= 3V — 1V
}
```

Output:

```text
example.nsm:3:14: error: `—` is not ASCII: outside text and comments, write ASCII only [syntax]
```

- Mark (``—` is not ASCII: outside text and comments, write ASCII only`): keep

**b.**

Input (`example.nsm`):

```nsm
module M {
    .r: Resistance
    .r &= 10k
}
```

Output:

```text
example.nsm:3:11: error: `10k` has no unit: write the unit after the prefix, as in 10kohm [syntax]
example.nsm:3:11: error: .r holds ohm, but this value is a Number [01-member-type]
```

- Mark (``10k` has no unit: write the unit after the prefix, as in 10kohm`): keep

**c.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn) from capacitor
}
```

Output:

```text
example.nsm:2:23: error: expected the name of a catalog file (`from "resistor"`), found `capacitor` [syntax]
```

- Mark (`expected the name of a catalog file (`from "resistor"`), found `capaci…`): reword: a catalog's name is text: write `from "capacitor"`

**d.**

Input (`example.nsm`):

```nsm
part P {
    pins {
        .a power "A" "1" abs_max 6V from
    }
}
```

Output:

```text
example.nsm:3:37: error: `from` names the pin the limits are against: `from .vin.neg` [syntax]
```

- Mark (``from` names the pin the limits are against: `from .vin.neg``): keep

**e.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage optional optional
}
```

Output:

```text
example.nsm:2:26: error: `optional` is written once [syntax]
```

- Mark (``optional` is written once`): keep

**f.**

Input (`example.nsm`):

```nsm
interface I {
    .x: Voltage own own
}
```

Output:

```text
example.nsm:2:21: error: `own` is written once [syntax]
```

- Mark (``own` is written once`): keep

**g.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn) {
        "P-1" source datasheet
    }
}
```

Output:

```text
example.nsm:3:22: error: expected the row's source as text (`source "... p.3"`), found `datasheet` [syntax]
```

- Mark (`expected the row's source as text (`source "... p.3"`), found `datashe…`): reword: a row's source is text, as in `source "datasheet p.3"`; found `datasheet`

**h.**

Input (`example.nsm`):

```nsm
part P {
    pins {
        .a passiv "A" "1"
    }
}
```

Output:

```text
example.nsm:3:12: error: `passiv` is not a pin kind; a pin is power, input, output, bidirectional, tri_state, open_drain, passive or no_connect [syntax]
```

- Mark (``passiv` is not a pin kind; a pin is power, input, output, bidirection…`): change: add `did you mean `passive`?` when a kind is close, as the checker's unknown names do

**i.**

Input (`example.nsm`):

```nsm
module M {
    check 1V <= 2V else error "a } b"
}
```

Output:

```text
example.nsm:2:34: error: a `}` in text is written `}}` [syntax]
```

- Mark (`a `}` in text is written `}}``): keep

**j.**

Input (`example.nsm`):

```nsm
part R {
    .a: Pin
    .b: Pin
}
module M {
    .p: Pin
    .q: Pin
    .r: R
    .p ~> .r ~ .q
}
```

Output:

```text
example.nsm:9:14: error: a chain (`~>`) and a join (`~`) are two statements; write each on its own line [syntax]
```

- Mark (`a chain (`~>`) and a join (`~`) are two statements; write each on its …`): keep

**k.**

Input (`example.nsm`):

```nsm
part R {
    .a: Pin
    .b: Pin
}
module M {
    .p: Pin
    .q: Pin
    .r: R
    .p ~ .q ~> .r
}
```

Output:

```text
example.nsm:9:13: error: a join (`~`) and a chain (`~>`) are two statements; write each on its own line [syntax]
```

- Mark (`a join (`~`) and a chain (`~>`) are two statements; write each on its …`): keep

**l.**

Input (`example.nsm`):

```nsm
part P {
    .a: Pin passive
    .b: Pin passive
    .resistance: Resistance
    dc resistor(.a, .b, .resistance)
}
```

Output:

```text
example.nsm:5:5: error: dc resistor needs from:, to: and resistance: [07-dc-missing]
example.nsm:5:17: error: a DC operand is given by name: `input: .vin` (page 07 lists each element's) [syntax]
```

- Mark (`a DC operand is given by name: `input: .vin` (page 07 lists each eleme…`): keep

**m.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
}
//! late
```

Output:

```text
example.nsm:4:1: error: a file's doc comment (`//!`) comes first in the file, before anything else [syntax]
```

- Mark (`a file's doc comment (`//!`) comes first in the file, before anything …`): keep

**n.**

Input (`example.nsm`):

```nsm
module M {
    .a: Pin
    .b: Pin
    .c: Pin
    .a ~ .b ~ .c
}
```

Output:

```text
example.nsm:5:13: error: a join has two sides; join a third member in a join of its own [syntax]
```

- Mark (`a join has two sides; join a third member in a join of its own`): keep

**o.**

Input (`example.nsm`):

```nsm
part C {
    .capacitance: Capacitance
}
module M {
    .bulk: 2 x C
    .x: Capacitance
    .x == sum(.bulk: c.capacitance)
}
```

Output:

```text
example.nsm:7:15: error: an aggregate binds a name to each member of a set: `sum(c in .bulk: c.capacitance)` [syntax]
```

- Mark (`an aggregate binds a name to each member of a set: `sum(c in .bulk: c.…`): keep

**p.**

Input (`example.nsm`):

```nsm
enum E {
    A
    B
}
module M {
    .e: E
    .x: Voltage
    match .e {
        E::A => .x &= 1V
        E::B => {}
    }
}
```

Output:

```text
example.nsm:9:20: error: expected a new line, `;` or `}` after the arm, found `&=` [syntax]
```

- Mark (`expected a new line, `;` or `}` after the arm, found `&=``): keep

**q.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
    .on: Bool
    .x &= if .on { 1V } else { 2V }
}
```

Output:

```text
example.nsm:4:18: error: an if with braces holds statements; an if that gives a value is written `if c then a else b` [syntax]
```

- Mark (`an if with braces holds statements; an if that gives a value is writte…`): keep

**r.**

Input (`example.nsm`):

```nsm
import std
module M {
    .x: Voltage
}
```

Output:

```text
example.nsm:1:1: error: an import names a module and one or more of its names: `import std::parts::passive::Capacitor` [syntax]
example.nsm:1:8: error: there is no module `std` [13-unknown-module]
```

- Mark (`an import names a module and one or more of its names: `import std::pa…`): keep

**s.**

Input (`example.nsm`):

```nsm
interface Uart {
    .tx: Pin output
}
part P {
    offer .uart0: Uart
}
```

Output:

```text
example.nsm:5:23: error: an offer says where its lines go: `on App`, or a block of `.line on .pin, ...`; found the end of the line [syntax]
```

- Mark (`an offer says where its lines go: `on App`, or a block of `.line on .p…`): keep

**t.**

Input (`example.nsm`):

```nsm
part P {
    order {
        "P-1" source "x"
    }
}
```

Output:

```text
example.nsm:2:11: error: expected `(` and the members the rows give (`order (.mpn, .package)`), found `{` [syntax]
```

- Mark (`expected `(` and the members the rows give (`order (.mpn, .package)`),…`): keep

**u.**

Input (`example.nsm`):

```nsm
part P {
    pins {
        .a bidirectional "A" "1" in App in Analog
    }
}
```

Output:

```text
example.nsm:3:41: error: a pin's pools follow one `in`: `in App, Analog "AIN0"` [syntax]
```

- Mark (`a pin's pools follow one `in`: `in App, Analog "AIN0"``): keep

**v.**

Input (`example.nsm`):

```nsm
module M {
    .'é': Voltage
}
```

Output:

```text
example.nsm:2:6: error: a quoted name is ASCII: outside text and comments, write ASCII only [syntax]
```

- Mark (`a quoted name is ASCII: outside text and comments, write ASCII only`): keep

**w.**

Input (`example.nsm`):

```nsm
module M {
    .'': Voltage
}
```

Output:

```text
example.nsm:2:6: error: a quoted name is not empty [syntax]
```

- Mark (`a quoted name is not empty`): keep

**x.**

Input (`example.nsm`):

```nsm
part P {
    order (.mpn) {
        "P-1" source "a" source "b"
    }
}
```

Output:

```text
example.nsm:3:26: error: a row states one source; put every reference in its text [syntax]
```

- Mark (`a row states one source; put every reference in its text`): keep

**y.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
} x
```

Output:

```text
example.nsm:3:3: error: expected a new line after the definition, found `x` [syntax]
```

- Mark (`expected a new line after the definition, found `x``): keep

**z.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage Voltage
}
```

Output:

```text
example.nsm:2:17: error: expected the end of the statement (a new line or `;`), found `Voltage` [syntax]
```

- Mark (`expected the end of the statement (a new line or `;`), found `Voltage``): keep

**{.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
    if {
        .x &= 1V
    }
}
```

Output:

```text
example.nsm:3:8: error: expected the if's condition before its `{` [syntax]
```

- Mark (`expected the if's condition before its `{``): keep

**|.**

Input (`example.nsm`):

```nsm
module M {
    .x:
}
```

Output:

```text
example.nsm:2:8: error: expected a type, found the end of the line [syntax]
```

- Mark (`expected a type, found the end of the line`): keep

**}.**

Input (`example.nsm`):

```nsm
module M {
    check 1V <= 2V else error "{\"a\"}"
}
```

Output:

```text
example.nsm:2:33: error: inside `{ }` a text is written with plain quotes: `"not stated"`, not `\"not stated\"` [syntax]
```

- Mark (`inside `{ }` a text is written with plain quotes: `"not stated"`, not …`): keep

**~.**

Input (`example.nsm`):

```nsm
part R {
    .a: Pin
    .b: Pin
}
module M {
    .p: Pin
    .q: Pin
    .r: R
    .p ~> .r { .a.net &= "X" } ~> .q
}
```

Output:

```text
example.nsm:9:14: error: only a group written in the chain takes a block here: `.v.pos ~> 2 x Capacitor { ... } ~> .v.neg` [syntax]
```

- Mark (`only a group written in the chain takes a block here: `.v.pos ~> 2 x C…`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
    .x < 1V
}
```

Output:

```text
example.nsm:3:8: error: `<` compares inside an expression; a statement is a relation (`&=`, `==`, `<=`, `>=`, `?=`) or a join (`~`, `~>`) [syntax]
```

- Mark (``<` compares inside an expression; a statement is a relation (`&=`, `=…`): keep

**.**

Input (`example.nsm`):

```nsm
part H {
    .a: Pin
    .gnd: Pin
    .vdd: Pin
}
part C {
    .b: Pin
    .gnd: Pin
    .vdd: Pin
}
module M {
    .h: H
    .c: C
    .h ~ .c { .a ~ .b } except { .gnd, .vdd }
}
```

Output:

```text
example.nsm:14:38: error: the members of `except` are separated by spaces: `except { .gnd .vdd }` [syntax]
```

- Mark (`the members of `except` are separated by spaces: `except { .gnd .vdd }…`): keep

**.**

Input (`example.nsm`):

```nsm
part P {
    .a: Pin passive
    .b: Pin passive
    .resistance: Resistance
    dc resistor(from: .a, from: .a, to: .b, resistance: .resistance)
}
```

Output:

```text
example.nsm:5:27: error: the operand `from` is given twice (first on line 5); give each operand once [syntax]
```

- Mark (`the operand `from` is given twice (first on line 5); give each operand…`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .on: Bool
    .off: Bool
    check .on & .off else error "x"
}
```

Output:

```text
example.nsm:4:15: error: there is no `&`: write `and`, or `&=` for a narrowing [syntax]
```

- Mark (`there is no `&`: write `and`, or `&=` for a narrowing`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .on: Bool
    check !.on else error "x"
}
```

Output:

```text
example.nsm:3:11: error: there is no `!`: write `not` [syntax]
```

- Mark (`there is no `!`: write `not``): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .r: Resistance
    .r &= 5e3ohm
}
```

Output:

```text
example.nsm:3:11: error: there is no exponent form: write a prefix with the unit (5e3 is 5k) [syntax]
example.nsm:3:11: error: .r holds ohm, but this value is a Number [01-member-type]
```

- Mark (`there is no exponent form: write a prefix with the unit (5e3 is 5k)`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .n: Number
    .n &= 0x10
}
```

Output:

```text
example.nsm:3:11: error: there is no hex form: write the number in decimal [syntax]
```

- Mark (`there is no hex form: write the number in decimal`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
```

Output:

```text
example.nsm:1:10: error: this `{` is not closed [syntax]
```

- Mark (`this `{` is not closed`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .'abc: Voltage
}
```

Output:

```text
example.nsm:2:6: error: this quoted name is not closed: it ends with `'` on its line [syntax]
example.nsm:2:19: error: expected a relation (`&=`, `==`, `<=`, `>=`, `?=`) or a join (`~`, `~>`) after this expression, found the end of the line [syntax]
```

- Mark (`this quoted name is not closed: it ends with `'` on its line`): keep
- Mark (`expected a relation (`&=`, `==`, `<=`, `>=`, `?=`) or a join (`~`, `~>…`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    check 1V <= 2V else error "abc
}
```

Output:

```text
example.nsm:2:31: error: this text is not closed: a text value ends with `"` on its line [syntax]
```

- Mark (`this text is not closed: a text value ends with `"` on its line`): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    check 1V <= 2V else error "a\qb"
}
```

Output:

```text
example.nsm:2:33: error: unknown escape `\q`: the escapes are \", \\, \n and \t [syntax]
```

- Mark (`unknown escape `\q`: the escapes are \", \\, \n and \t`): keep

**.**

Input (`example.nsm`):

```nsm
enum E {
    A, B
}
```

Output:

```text
example.nsm:2:6: error: variants are separated by a new line or `;`, not `,` [syntax]
```

- Mark (`variants are separated by a new line or `;`, not `,``): keep

**.**

Input (`example.nsm`):

```nsm
module M {
    .x: Voltage
    .x &= 1V $
}
```

Output:

```text
example.nsm:3:14: error: `$` has no meaning here [syntax]
```

- Mark (``$` has no meaning here`): keep

**.**

Input (`example.nsm`):

```nsm
part P {
    .a: Pin passive
    .b: Pin passive
    dc resistr(from: .a, to: .b)
}
```

Output:

```text
example.nsm:4:8: error: `resistr` is not a DC element; the elements are resistor, diode, nmos, pmos, linear_regulator, switching_regulator, source, load_switch and open [syntax]
```

- Mark (``resistr` is not a DC element; the elements are resistor, diode, nmos,…`): change: add `did you mean `resistor`?`: the owner's note moves 07-dc-element's suggestion into the parser
