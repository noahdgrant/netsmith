# 02 Members, paths and groups

Status: draft for the owner's review. Section 7 lists the choices that are still open.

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
- **A statement ends at a newline or a `;`.** Inside `( )`, a newline is a space.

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

- **A path that starts with a dot** begins at the block it is written in.
- **A bare name** is looked up in the enclosing blocks of the same definition, innermost first. It never leaves the definition, so a module cannot see the board that uses it.
- **At the top level of a definition, nothing encloses a bare name,** so it is an error that says to write the dot.
- **A path reaches any depth:** `.reg.ic.max_voltage`. Page 04 says what a statement may do with a member deep inside a module, and page 06 says what a system may reach.

A bare name means only a member. A function is called with parentheses (`min(.x)`, page 11), an enum variant is written with its enum (`Color::Red`, page 03), and a type is named in a declaration. So a bare name has one meaning in every place.

### Groups

```nsm
.decoupling: 4 x Capacitor { .capacitance &= 100nF +/- 10% }
.bulk: 1..8 x Capacitor { .max_voltage >= .supply.voltage * 2 }
.lines: .width x Pin
```

A group is several members that are the same, declared in one statement: a count, `x`, then a type. Its members are `.decoupling[0]` to `.decoupling[3]`, counted from 0.

**The count is a value like any other.** It is a `Number` that must be a whole number of at least 1 when the design is solved:

| Count | Who decides it | Was |
|---|---|---|
| A number, `4 x Capacitor` | The design that declares the group | A group (ADR 0119) |
| A range, `1..8 x Capacitor` | The solver: the fewest for which every check holds | A bank (`CapacitorBank`, `#[bank]`, `#[role(count)]`) |
| A member, `.width x Pin` | Whoever sets the member, often the user of an interface (`.lane: LengthGroup { .width &= 8 }`) | A list (`[Pin]`) |

The count is read as `count(.decoupling)` (page 10).

A group is one thing for every purpose that needs one:

- **A chain:** `.supply.pos ~> .decoupling ~> .supply.neg` puts every member in parallel between the two ends (page 05).
- **A total:** `sum(c.effective_capacitance for c in .bulk)` is what a bank's `.total_effective_capacitance` was (page 10).
- **An index:** `.decoupling[0].a ~ .u.vdd` joins one member.

## 3. An example

```nsm
module Decoupled {
    .supply: Rail
    .load_capacitance: Capacitance

    /// One 100 nF capacitor by each of the four supply pins.
    .local: 4 x Capacitor { .capacitance &= 100nF +/- 10% }

    /// Bulk capacitance: as few capacitors as meet the total.
    .bulk: 1..6 x Capacitor { .max_voltage >= .supply.voltage * 2 }
    sum(c.effective_capacitance for c in .bulk) >= .load_capacitance

    .supply.pos ~> .local ~> .supply.neg
    .supply.pos ~> .bulk ~> .supply.neg
}
```

## 4. Rules

1. **A declaration has one name and one type.** A name is declared once in its block.
2. **A declaration's block only states things about members of the type.** It cannot declare new ones.
3. **A bare name finds only members of enclosing blocks** in the same definition. At the top level of a definition, it finds nothing.
4. **A group's block holds for every member.**
5. **A group's members are identical: one part, from one catalog row** (question 1). A member's own index is for joining and placing it, not for giving it different values. Two members that must differ are two declarations.
6. **An index must be a whole number below the count.** When the solver chooses the count, an index must be below the lowest count it may choose: in `1..8 x Capacitor`, only `[0]` can be named.
7. **A group whose count is a member waits for that member,** as a range whose end is a member does (page 01). Until the member has a value, the group has no members and the statements about them are not evaluated.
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

## 5. What is not here

- **The members every part has** (`.designator`, `.mpn`, `.assembly`, ...). They are declared in std on a base definition, not built into the checker (page 06). Placement and silk go with the physical file.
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

## 7. Open choices for the owner

1. **Are the members of a group always identical (one part, one row)?** Recommended: yes, always. That's what a group is for, and it lets the solver choose a count without a search over every member. The other way is today's: a fixed count's members are picked one by one and may differ, while a count the solver chooses gives identical members. That makes two kinds of group behind one syntax.
2. **Is the naming style a language rule or a lint?** Recommended: a rule (`lower_snake_case` members, `UpperCamelCase` types), so no source anywhere looks different. The other way keeps it a lint that a line may turn off.
3. **The group syntax: `4 x Capacitor`, or something else?** Recommended: keep `4 x Capacitor`; it reads as the bill of materials does. Alternatives are `[Capacitor; 4]` (Rust's array) or `Capacitor * 4`.
