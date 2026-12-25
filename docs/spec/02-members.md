# 02 Members, paths and groups

Status: accepted by the owner on 2026-12-21.

## 1. What a member is

A member is a named thing inside a definition. It can be:

- a value (page 01);
- a pin;
- a value from an enum (page 03);
- an instance of another definition: a part, an interface or a module.

Members are what a definition is made of. Every statement of the language is about members: a relation bounds their values, and a join connects their pins.

## 2. Syntax

### Declarations

```nsm
.supply: Rail
.vin: Voltage
.slew: V/s
.enable: Pin
.color: Color
.bypass: Capacitor { .capacitance &= 100nF +/- 10% }
```

- **A declaration is `.name: Type`,** with an optional block `{ }` of statements about the new member.
- **The type** is a value type, `Pin`, an enum, or a definition in scope (page 13).
- **The block can only speak about members the type already has.** It narrows them, relates them and joins them, but it cannot declare new ones. A use never changes what a type is.
- **A statement ends at a newline or a `;`.** Inside `( )`, a newline is a space. A line that begins with `else`, `then`, `from` or a binary operator other than `-` continues the statement above it, as rustfmt lays out a long Rust expression; a line that begins with `-` starts a new statement (`-.sw.current <= .max_output_current`).

### Names

- **A member name is `lower_snake_case`:** `.supply`, `.max_voltage`, `.r1`.
- **A type name is `UpperCamelCase`:** `Rail`, `Capacitor`, `Lt8641`.
- **A name that is not an identifier is written in single quotes.** This is for pins that a datasheet numbers: `.'1'`, `.'2'`.
- **A name is declared once in its block.**

### Paths

```nsm
.supply.pos.net         // a member of a member of a member of this block
supply.voltage          // `supply` looked up in the enclosing blocks
.decoupling[2].a        // the third member of a group, then its pin a
```

- **A path that starts with a dot** begins at the block it is written in. In a declaration's block that is the new member: in `.bulk: 1..6 x Capacitor { .max_voltage >= supply.voltage * 2 }`, `.max_voltage` is the capacitor's and `supply` the enclosing block's.
- **A bare name** is looked up in the enclosing blocks of the same definition, innermost first. It never leaves the definition, so a module cannot see the board that uses it.
- **At the top level of a definition, nothing encloses a bare name,** so it is an error that says to write the dot.
- **A path reaches any depth:** `.reg.ic.max_voltage`. Page 04 says what a statement may do with a member deep inside a module, and page 06 says what a system may reach.

A bare name means only a member. A function is called with parentheses (`min(.x)`, page 11), an enum variant is written with its enum (`Color::Red`, page 03), and a type is named in a declaration. So a bare name has one meaning in every place.

### Groups

```nsm
.decoupling: 4 x Capacitor { .capacitance &= 100nF +/- 10% }
.bulk: 1..8 x Capacitor { .max_voltage >= supply.voltage * 2 }
.lines: .width x Pin
```

A group is several members that are the same, declared in one statement: a count, `x`, then a type. Its members are `.decoupling[0]` to `.decoupling[3]`, counted from 0.

**The count is a value like any other.** It is a `Number` that must be a whole number of at least 1 when the design is solved:

| Count | Who decides it | Was |
|---|---|---|
| A number, `4 x Capacitor` | The design that declares the group | A group (ADR 0119) |
| A range, `1..8 x Capacitor` | The solver: the fewest for which every check holds. An open range, `1.. x`, is tried up to 64, and the build notes where it stopped | A bank (`CapacitorBank`, `#[bank]`, `#[role(count)]`) |
| A member, `.width x Pin` | Whoever sets the member, often the user of an interface (`.lane: LengthGroup { .width &= 8 }`) | A list (`[Pin]`) |

The count is read as `count(.decoupling)` (page 10).

A group is one thing for every purpose that needs one:

- **A chain:** `.supply.pos ~> .decoupling ~> .supply.neg` puts every member in parallel between the two ends (page 05).
- **A total:** `sum(c in .bulk: c.effective_capacitance)` is what a bank's `.total_effective_capacitance` was (page 10).
- **An index:** `.decoupling[0].a ~ .u.vdd` joins one member.

## 3. An example

```nsm
module Decoupled {
    .supply: Rail
    .load_capacitance: Capacitance

    /// One 100 nF capacitor by each of the four supply pins.
    .local: 4 x Capacitor { .capacitance &= 100nF +/- 10% }

    /// Bulk capacitance: as few capacitors as meet the total.
    .bulk: 1..6 x Capacitor { .max_voltage >= supply.voltage * 2 }
    sum(c in .bulk: c.effective_capacitance) >= .load_capacitance

    .supply.pos ~> .local ~> .supply.neg
    .supply.pos ~> .bulk ~> .supply.neg
}
```

## 4. Rules

1. **A declaration has one name and one type.** A name is declared once in its block.
2. **A declaration's block only states things about members of the type.** It cannot declare new ones.
3. **A bare name finds only members of enclosing blocks** in the same definition. At the top level of a definition, it finds nothing.
   A message names a member by its path from the board, with a leading dot (`.reg.ic.en`). `{self}` in a check's message is the board's name and the path (`Alarm.bz`, page 09).
4. **A group's block holds for every member.**
5. **A group's members are identical: one part, from one catalog row** (decided, section 7). A member's own index is for joining and placing it, not for giving it different values. Two members that must differ are two declarations.
6. **An index must be a whole number below the count.** When the solver chooses the count, an index must be below the lowest count it may choose: in `1..8 x Capacitor`, only `[0]` can be named.
   - **On the left of a relation, an index is a number written out,** never one worked out from a value. It is allowed into a group of values, pins or interfaces (`.rails[1].voltage &= 3.3V`) and into the lines of an offered group (`.u.serial[0].tx.pin &= .u.pa9` puts the first UART's TX on PA9, page 07b). On the right, an index is a read (`.output_cap[0].esr_here`).
   - **An index on the left into a group of parts is refused** (rule 5): its members are one part. What differs between them is where each goes, its joins.
7. **A group whose count is a member waits for that member,** as a range whose end is a member does (page 01). Until the member has a value, the group has no members and the statements about them are not evaluated.
   - **Reading taken (2026-12-24, kept by the owner): an equation of known values gives the count.** When no narrowing or default gives the member one number, the equations on it do (page 04 4.2.1), if each reads only what the design states before the solve (constants, narrowings, defaults; not a member another equation works out) and together they give one whole number: `.dielectric_count == .layers - 1` with `.layers &= 4` makes a group of 3. Otherwise the group still waits. A condition still may not read the left side of an `==` (page 11 4.3 rule 6).
8. **A path to the whole group where one member is wanted is an error,** for example `.decoupling.package`. The message names the members, and says the group's block or an aggregate is the way to speak of all of them.

### Errors

| Error | Example | Message |
|---|---|---|
| A name that is not a member | `.resitance &= 1kohm` | `` `resitance` is not a member of this Resistor; did you mean `.resistance`? `` |
| A bare name at the top of a definition | `r1.resistance &= 1kohm` | `` `r1` is not defined in any enclosing block; write `.r1` for a member of this block `` |
| A name declared twice | `.r: Resistor` twice | `` `r` is already declared in this block `` |
| A new member in a use's block | `.r: Resistor { .extra: Voltage }` | `` a use cannot add members to `Resistor`; declare `.extra` in this block, beside `.r` `` |
| A name in the wrong case | `.MaxVoltage: Voltage` | `` a member name is lower_snake_case: `.max_voltage` `` |
| An index past the end | `.decoupling[4]` | `` `.decoupling` is a group of 4, `[0]` to `[3]` `` |
| An index the solver may not make | `.bulk[2]` of `1..8 x` | `` `.bulk` may have only 1 member; name `[0]`, or narrow its count to 3.. `` |
| The whole group where a member is wanted | `.decoupling.package &= "0603"` | `` `.decoupling` is a group of 4, not one member: state it in the group's block, or name one of `[0]` to `[3]` `` |
| A count that is not a whole number of at least 1 | `0 x Capacitor`, `2.5 x Capacitor` | `a group's count is a whole number of at least 1` |
| Different values for one member of a group | `.decoupling[3].package &= "0603"` | `` the members of `.decoupling` are one part; declare a member of its own for one that differs `` |
| A computed index on the left of a relation | `.rails[.n].voltage &= 3.3V` | `` an index on the left of a relation is a number written out, as in `.rails[0]`; this one is worked out `` |

## 5. What is not here

- **The members every part has** (`.designator`, `.mpn`, `.assembly`, ...). The ones the tools read are built in (page 12), and the rest are in std's `Part` (page 06). Placement and silk go with the physical file.
- **A pin a board asks a part for by its capability** (`.status: .u.GPIO`). This is on page 07, with pin tables.
- **`optional`, and what a statement may do deep inside a module.** These are on page 04.
- **Doc comments.** These are on page 13.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| A group `4 x Kind`, a bank `CapacitorBank` with `#[bank]` and `#[role(count)]`, and a list `[Pin]` | One group, whose count is a value: a number, a range, or a member | One way to say "many of one thing" |
| `CapacitorBank` repeats `Capacitor`'s 13 members, plus `.total_*` | `1..8 x Capacitor` and `sum(...)` | No type is copied to make a plural |
| A group's members may differ (`.decoupling[3].package &= "0603"`) | The members are identical | "A group of identical members" means what it says |
| A group needs at least 2 members | At least 1, so a count the solver chooses may be 1 | The bank allowed 1, and the group now covers it |
| An index must touch its name, `.c[2]` | Spacing never matters | Page 01 |
| A bare name may be a member, an enum variant, a pin function, an order code feature, `true` or a kind | Only a member | One meaning |
| Naming style is a lint | A language rule | One correct way |

## 7. The owner's choices

Decided on 2026-12-21:

1. **The members of a group are always identical:** one part, from one catalog row.
2. **The naming style is a language rule,** not a lint: `lower_snake_case` members and `UpperCamelCase` types.
3. **A group is written `4 x Capacitor`,** with a number, a range or a member as the count.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **A literal index may stand on the left of a relation** (`.u.serial[0].tx.pin &= .u.pa9`); a computed one may not.
