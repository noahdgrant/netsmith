# 09 `check`: a rule with its own message

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What a check is

A **check** is a condition that must hold, with a severity and a message written by whoever knows what it means. A relation (page 04) already holds or fails in the worst case, and its failure prints the numbers. A check adds the words: what the rule is, where the datasheet says so, and what to change.

Checks are how std holds circuit knowledge that is not an equation. "A part is rated for the board's temperature." "A SIM's host and card share a voltage class." "One serial unit is a UART or an I2C, not both." "The SENSE pin is joined to OUT." Today each of these is Rust code with its own message text. In the reset, each is a few lines of std.

## 2. Syntax

```nsm
check COND else SEVERITY "MESSAGE"
check COND else SEVERITY "MESSAGE" when GUARD
```

- **`COND` and `GUARD` are `Bool` expressions** (page 11): relations (`.a <= .b`), `given(.x)`, `in`, `and`, `or`, `not`, and questions about the circuit (page 10).
- **`SEVERITY` is `error`, `warning` or `note`.**
- **`MESSAGE` is text in which `{expr}` is replaced by the value of `expr`,** with its unit and its range. `{self}` is the path of the instance the check belongs to.

```nsm
check board.environment.temperature in .temp_min .. .temp_max
    else error "{self} is rated {.temp_min}..{.temp_max}, and the board reaches {board.environment.temperature}"

check net(.sense) == net(.vout.pos)
    else error "{self}: SENSE must be joined to OUT (datasheet section 8.3)"

check given(.max_dcr)
    else note "{self}: the datasheet gives no DC resistance limit for the inductor; check it by hand"

check .dielectric in Dielectric::{C0G, X7R}
    else warning "{self}: X5R loses capacitance above 85 °C" when board.environment.temperature > 85degC
```

## 3. An example

```nsm
/// A part that may only be soldered by hand (its datasheet forbids reflow).
part Buzzer {
    .soldering: Soldering
    .soldering &= Soldering::Hand

    check .assembly == AssemblyMode::Hand or .assembly == AssemblyMode::None
        else error "{self} may only be soldered by hand (datasheet p.6, no reflow): state .assembly &= AssemblyMode::Hand"
}

board Alarm {
    .bz: Buzzer        // error: Alarm.bz may only be soldered by hand (datasheet p.6, no reflow): ...
}
```

## 4. Rules

### 4.1 Outcomes

A check has one of three outcomes, decided in the worst case:

| Outcome | When | What the build does |
|---|---|---|
| **Holds** | `COND` is `true` for every value the members it reads can take | Nothing |
| **Fails** | `COND` is `false` for some value | Reports the message at the check's severity, with the place of the check and of the instance |
| **Not evaluated** | `COND` reads a member with no value, or an `optional` member that is not given | Lists the check as not evaluated, with the member it waits on |

1. **A relation inside `COND` is `true` when it holds for every value,** as on page 04. `min` and `max` (page 11) say "for some value".
2. **A check that reads an `optional` member is allowed,** and that is one of the three ways page 04 allows. When the member is not given, the check is not evaluated and is listed as such. To make the absence itself the finding, check `given(.x)`.
3. **`when GUARD`** makes the check apply only while `GUARD` is `true`. While the guard is `false`, the check holds. While it is not evaluated, so is the check.

### 4.2 Severity

1. **`error`:** the design is wrong. The build fails.
2. **`warning`:** the design may be wrong. The build succeeds and lists it. A project or a command may make warnings fail the build (`--strict`).
3. **`note`:** something a person should look at. It is listed and fails nothing.

### 4.3 What a check does to the pick

1. **An `error` check constrains the solver like a relation** (question 1). A row that would make it fail is not picked, and the solver tries the next. When nothing makes it hold, the build fails with the check's message.
2. **A `warning` or a `note` never changes a pick.** It is judged on the finished design and only reported.

### 4.4 Where checks are

1. **A check may be in any definition:** a part, an interface, a generic, a module, a board or a system. It holds for every instance of the definition.
2. **A check in a generic** holds for every provider, and is judged with the provider's values.
3. **A check's message is the definition's,** so it should name the datasheet or the standard it comes from, as a row names its source.

### 4.5 Messages

1. **`{expr}` prints the value of `expr`:** a range with its unit (`3.135V..3.465V`), a variant (`Dielectric::X5R`), text, `true` or `false`, a path. A value with no value prints as `(not known)`.
2. **`{self}` prints the instance's path from its board:** `Alarm.bz`.
3. **A failed check prints its message, then the values of the members `COND` reads,** so the numbers are there even if the message leaves them out.
4. **`{` and `}` are written `{{` and `}}`** when they are meant as characters.

### Errors

| Error | Example | Message |
|---|---|---|
| A condition that is not a `Bool` | `check .voltage else error "..."` | `a check's condition is true or false; .voltage is a Voltage` |
| No severity, or an unknown one | `check .a <= .b else "..."` | `write error, warning or note before the message` |
| A name in braces that is not a member | `"{.volatge}"` | `` `.volatge` is not a member; did you mean `.voltage`? `` |
| An unclosed brace | `"rated {.temp_max"` | `the message opens { at column 7 and does not close it` |
| A guard that is not a `Bool` | `when .temperature` | `a guard is true or false; .temperature is a Temperature` |

## 5. What is not here

- **`Bool` expressions, `and`, `or`, `not`, `if`, `min`, `max`.** These are on page 11.
- **`net(...)`, `board`, `used(...)`, `count`, and the other questions about the circuit.** These are on page 10.
- **The linter's rules about style.** They are findings of a tool about the source, not checks of a design.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| About half of the 15.5k lines of circuit rules in Rust are message text | The rule and its message are std | The knowledge moves to std (the audit) |
| `tie .sense ~ .vout.pos` | `check net(.sense) == net(.vout.pos) else error "..."` | A requirement is not a join |
| `direction .a to .b when .dir high` | A check of the translator's own | One construct for "a rule of this part" |
| `shared NAME limit 1 { ... }` | `check count(...) <= 1 else error "..."` (page 07b) | |
| Guideline findings with fixed wording (`unconstrained pick guideline`, `open circle guideline`) | Kept as findings of the tool; std's own warnings are checks | The tool's findings about the solve stay the tool's |
| A relation that cannot be evaluated is a note with the tool's wording | The same, and a check says it in its own words | |
| Rules of a board that the user wants to add (a margin of their house) | A `check` in the board | Anyone can write a rule |

## 7. Open choices for the owner

1. **Whether a `warning` changes a pick.** Recommended: no. Only an `error` check constrains the solver, as a relation does, and a warning is judged on the finished design. A warning that steered the pick would be an error in all but name. The other way lets the solver prefer rows that avoid warnings when it can.
2. **The severities.** Recommended: `error`, `warning`, `note`. The other way is `error` and `warning` only, with notes left to the tool's own findings.
3. **Accepting a warning.** Recommended: a check may have a name (`check no_dcr_limit: given(.max_dcr) else warning "..."`), and a board accepts a named warning or note with a reason, `accept .reg.ic.no_dcr_limit "checked by hand: 30 mohm, see notes"`. An accepted finding is listed as accepted with its reason, and an error cannot be accepted. The other way has no acceptance: a board that disagrees changes the design until the warning goes.
4. **The message syntax.** Recommended: `{expr}` inside the text, `{self}` for the instance. The other way is a list of values after the text, `"... rated %, board reaches %" (.temp_max, board.environment.temperature)`, which keeps text and values apart.
