# 03 Enums, with data on a variant

Status: accepted by the owner on 2026-12-21.

## 1. What an enum is

An enum is a type whose values are a fixed list of named variants: a capacitor's dielectric, an LED's colour, who assembles a part, the role of a part on a bus. A variant may carry values of its own, so that what the world says about it is written once, beside its name: the temperature range of an X7R, or the supply range of a SIM class.

A member of an enum type is, like every value, everything it may still be (page 01). Here that is a set of variants, not a range. A member nobody narrows may be any variant. A narrowing leaves fewer.

## 2. Syntax

### Declaring an enum

```nsm
/// An LED's colour, and a solder mask's.
enum Color {
    Red
    Green
    Blue
    White
}
```

- An enum is declared at the top of a file, like a definition, and is imported like one (page 13).
- Its variants are `UpperCamelCase`, one per line, or separated by `;`. A variant may have a doc comment.

### Variants with data

```nsm
/// The dielectric class of a ceramic capacitor.
enum Dielectric {
    .temp_min: Temperature
    .temp_max: Temperature

    /// Murata C03E (2019-11-22) p.2; Samsung MLCC catalog (2015-11) p.5.
    C0G { .temp_min &= -55degC; .temp_max &= 125degC }
    /// Murata C03E (2019-11-22) p.2; Samsung MLCC catalog (2015-11) p.5.
    X5R { .temp_min &= -55degC; .temp_max &= 85degC }
    /// Murata C03E p.2; Samsung MLCC catalog p.5; Yageo X7R datasheet V.26 (2024-11-19) p.14.
    X7R { .temp_min &= -55degC; .temp_max &= 125degC }
}
```

- **The enum declares its fields at the top,** as members are declared (page 02).
- **Each variant gives every field a value** in its block, with `&=` and constants only.
- **A field is a value, never a pin or a part.**
- **A variant's data is a fact about the world, so it states its source** in its doc comment, as a catalog row does.

### Writing a variant

```nsm
.led: Led { .color &= Color::Red }
.c: Capacitor { .dielectric &= Dielectric::{X5R, X7R} }
```

- **A variant is always written with its enum:** `Color::Red`. A bare name is only ever a member (page 02).
- **`Enum::{A, B}` is the set of those variants.** Narrowing to it says the member is one of them.

### Reading a variant's data

```nsm
.temp_min ?= .dielectric.temp_min
```

`.dielectric.temp_min` is the field of the variant `.dielectric` is. While `.dielectric` may still be several variants, the read is the range that covers all of their values: `-55degC` here, and `85degC..125degC` for `.temp_max` of `Dielectric::{X5R, X7R}`. The read is a value like any other (page 01).

### Sets of variants

```nsm
.classes: {SimClass}
.classes &= SimClass::{B, C}
```

`{SimClass}` is a type whose value is a set of variants of `SimClass`. It is for a fact that is a set: the classes a SIM end supports, or the finishes a fabricator offers. It is not for "one of these, not yet known", which a plain `SimClass` member already says.

- **A set member is stated with `&=` and a set of variants.** A second statement must give the same set, or it is a contradiction. The set is a fact, so the two statements cannot be intersected into one.
- **`SimClass::B in .classes` tests membership.** The aggregates of page 10 run over the set: `any(c in .host.classes: .vcc.voltage in c.supply)`.
- **A set member nobody states is not evaluated** by the checks that read it.

### `Bool` is not an enum

`Bool` is a built-in type whose values are the literals `true` and `false`, as `3.3V` is a literal of `Voltage`. They are not names, so the naming rule does not apply to them. A `Bool` member is narrowed with `&=` and compared with `==`. Before it is stated, it is either value. `and`, `or` and `not` are on page 11.

## 3. An example

```nsm
/// The voltage classes of a SIM interface (ETSI TS 102 221 clause 6.2).
enum SimClass {
    .supply: Voltage
    A { .supply &= 4.5V..5.5V }
    B { .supply &= 2.7V..3.3V }
    C { .supply &= 1.62V..1.98V }
}

interface Sim {
    .vcc: Rail
    .role: SimRole
    .classes: {SimClass}           // the classes this end supports: a set
}

part Bg95 {
    .sim: Sim { .role &= SimRole::Host; .classes &= SimClass::{B, C} }
    // ...
}
```

## 4. Rules

1. **Narrowing intersects sets.** `&=` intersects the variants a member may be with the variants on its right. An empty result is a contradiction that names both statements: ``contradiction on `.color`: it is already Color::Red, which is not Color::Green``.
2. **`?=` offers a variant** that any `&=` replaces (page 04).
3. **Only `==` and `in` compare variants.** `==` compares two values of one enum, and holds when both are the same single variant in every case. `.d in Dielectric::{X5R, X7R}` holds when every variant `.d` may be is in the set. Variants have no order, so `<=` and `>=` are refused.
4. **An enum's values are only its own variants.** Text, a number, or another enum's variant is refused, with the variants listed.
5. **Each variant states every field once,** as a constant. A field with no value in some variant is an error that names the variant. A variant may not narrow anything but its enum's fields.
6. **A field read on a member that may be several variants** is the range that covers their values (page 01). Once the member is one variant, it is that variant's value.
7. **A catalog column of an enum type** holds the variant's name, `X7R`, with no enum before it (page 08).
8. **The solver may choose a variant** only where a catalog column gives it. A member that nothing narrows and no catalog fills, and that is not `optional`, stays every variant, and every one is judged: an `if` or a `match` on it gives the range that covers the arms it may take (page 11). A check that asks `==` of one variant, `check .grade == Grade::High`, is not evaluated while the member may be several, and says which: ``.grade` may be Grade::Low or Grade::High``. An `optional` member nothing states is not given (page 04).

### Errors

| Error | Example | Message |
|---|---|---|
| A variant the enum lacks | `AssemblyMode::Hnad` | ``AssemblyMode has no variant `Hnad`; its variants are Fab, Consigned, Hand and None; did you mean `Hand`?`` |
| A bare variant | `.color &= Red` | `` `Red` is not a member here; a variant of Color is written `Color::Red` `` |
| Text where a variant belongs | `.assembly &= "hand"` | `` `.assembly` holds an AssemblyMode; write `AssemblyMode::Hand` `` |
| A variant of the wrong enum | `.color &= Dielectric::X7R` | `` `.color` holds a Color, but `Dielectric::X7R` is a Dielectric `` |
| An order on variants | `.color <= Color::Red` | `variants have no order; compare them with == or in` |
| A variant that misses a field | `X5R { .temp_min &= -55degC }` | `` `Dielectric::X5R` gives no `.temp_max`; every variant gives every field `` |
| A field that is not a constant | `X5R { .temp_max &= .other }` | `a variant's field is a constant` |
| A field that is not a value | `.pin: Pin` in an enum | `an enum's field is a value, not a pin or a part` |
| Two different sets for one set member | `.classes &= SimClass::{B, C}` and `SimClass::{A}` | ``contradiction on `.classes`: it is already {B, C}; a set member is stated once`` |
| `Bool::true`, or a bare `True` | `.fitted &= Bool::true` | `write true or false` |

## 5. What is not here

- **`match`,** which chooses between expressions by variant and checks that every variant is covered. It is on page 11, with conditionals.
- **The enums every file knows without an import.** Only the built-in ones, `AssemblyMode` and `PartKind` (page 12); std's, such as `Qualification`, are imported (page 13).

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| A variant is written `Color::Red`, or bare after `import ...::Color::Red` | Always `Color::Red` | A bare name is only a member (page 02) |
| A variant carries nothing; data about it is Rust (`CLASS_RANGES` in `check/environment.rs`, the SIM class ranges in `solve/sim.rs`) | A variant carries fields, with their source | The knowledge moves to std |
| One variant or every variant; no way to say "X5R or X7R" | `Dielectric::{X5R, X7R}` | Narrowing a set is what `&=` already means |
| `SimClasses` lists every subset as a variant (`AB`, `AC`, `BC`, `ABC`) | A set type, `{SimClass}` | A set is not a list of its subsets |
| `Bool` is an enum with lowercase variants, written bare in every file (`lint: off naming` in the prelude) | A built-in type with the literals `true` and `false` | Literals are not names, so the naming rule has no exception |
| Text for fixed sets of words (`"top"`, `"hide"`, `"forbid"`, `"signal"`, `Mating.kind`, `Rail.isolated`) | An enum each | Page 01 |

## 7. The owner's choices

Decided on 2026-12-21:

1. **`Bool`** is a built-in type with the literals `true` and `false`, not an enum.
2. **A member whose value is a set of variants** has a set type, `{SimClass}`.
3. **One of several variants** is written `Dielectric::{X5R, X7R}`.

Decided on 2026-12-22 (`docs/research/checker-open-questions.md`):

- **An enum member nobody states is every variant,** unless it is `optional`. An `if` or a `match` on it is judged over every variant it may be, and only a check that asks `==` of one variant is not evaluated (rule 8).
