# 09 `check`: a rule with its own message

Status: accepted by the owner on 2026-12-21.

## 1. What a check is

A **check** is a condition that must hold, with a severity and a message written by whoever knows what it means. A relation (page 04) already holds or fails in the worst case, and its failure prints the numbers. A check adds the words: what the rule is, where the datasheet says so, and what to change.

Checks are how std holds circuit knowledge that is not an equation. "A part is rated for the board's temperature." "A SIM's host and card share a voltage class." "One serial unit is a UART or an I2C, not both." "The SENSE pin is joined to OUT." Today each of these is Rust code with its own message text. In the reset, each is a few lines of std.

## 2. Syntax

```text
check COND else SEVERITY "MESSAGE"
if GUARD { check COND else SEVERITY "MESSAGE" }
check NAME: COND else SEVERITY "MESSAGE"
accept PATH.NAME "REASON"
```

- **`COND` and `GUARD` are `Bool` expressions** (page 11): relations (`.a <= .b`), `given(.x)`, `in`, `and`, `or`, `not`, and questions about the circuit (page 10).
- **`SEVERITY` is `error`, `warning` or `note`.**
- **`MESSAGE` is text in which `{expr}` is replaced by the value of `expr`,** with its unit and its range. `{self}` is the path of the instance the check belongs to.
- **`NAME` is optional.** It is a lower-case name, unique among the checks of the definition and, in a part, of every generic it provides. It is what `accept` refers to.
- **`accept` is a statement of a board or a module.** It names a check of one of its instances and gives the reason as text.

```nsm
check board(Environment).temperature in .temp_min .. .temp_max
    else error "{self} is rated {.temp_min}..{.temp_max}, and the board reaches {board(Environment).temperature}"

check connected(.sense, .vout.pos)
    else error "{self}: SENSE must be joined to OUT (datasheet section 8.3)"

check given(.max_dcr)
    else note "{self}: the datasheet gives no DC resistance limit for the inductor; check it by hand"

if board(Environment).temperature > 85degC {
    check .dielectric in Dielectric::{C0G, X7R}
        else warning "{self}: X5R loses capacitance above 85 °C"
}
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
3. **A check inside `if GUARD { ... }`** applies only while `GUARD` may be `true` (page 11). While the guard is `false`, the check holds. While it is not evaluated, so is the check: a guard that reads a value with no value, or an `optional` member that is not given, is not evaluated, and neither is anything it holds.
4. **Not evaluated is not a severity.** It fails nothing. A rule that wants the absence reported says so with a check of its own, once: std reports a board with no environment as a note, `check given(board(Environment)) else note "..."`, not once for each check that reads it.

### 4.2 Severity

1. **`error`:** the design is wrong. The build fails.
2. **`warning`:** the design meets its limits but goes against a margin of good practice: a resistor above half its power rating, a capacitor with a rating less than 1.5 times its voltage, an X5R capacitor on a hot board. The build lists it; what it does to the pick and to the build is the project's setting (4.3).
3. **`note`:** something a person should look at. It is listed and fails nothing.

### 4.3 What a check does to the pick

1. **An `error` check constrains the solver like a relation.** A row that would make it fail is not picked, and the solver tries the next. When nothing makes it hold, the build fails with the check's message.
2. **What a `warning` does is the project's setting,** `warnings` in `netsmith.toml`, one of three levels. A command may raise the level for one run (`--warnings error`) but never lower it.

   | Level | While picking | The build |
   |---|---|---|
   | `report` (the default) | Ignores the warning, and judges the finished design | Lists the warnings and succeeds |
   | `prefer` | Picks a combination that avoids every warning if one exists; if none does, picks as `report` does | Lists the warnings that are left and succeeds |
   | `error` | Treats the warning as an error | Fails if a warning is left |

3. **A `note` never changes a pick and fails nothing.**
4. **An accepted warning or note (4.6) counts as holding** at every level: it does not steer the pick and does not fail the build.

### 4.4 Where checks are

1. **A check may be in any definition:** a part, an interface, a generic, a module, a board or a system. It holds for every instance of the definition.
2. **A check in a generic** holds for every provider, and is judged with the provider's values. While no provider is picked, the generic's checks wait for one.
3. **A check's message is the definition's,** so it should name the datasheet or the standard it comes from, as a row names its source.

### 4.5 Messages

1. **`{expr}` prints the value of `expr`:** a range with its unit (`3.135V..3.465V`), a variant (`Dielectric::X5R`), text, `true` or `false`, a path. A value with no value prints as `(not known)`.
2. **`{self}` prints the instance's path from its board:** `Alarm.bz`.
3. **A failed check prints its message, then the values of the members `COND` reads,** so the numbers are there even if the message leaves them out.
4. **`{` and `}` are written `{{` and `}}`** when they are meant as characters.
5. **Inside `{ }` is an expression,** text literals included: `"{.qualification else "not stated"}"`. The message ends only at a quote outside the braces.

### 4.6 Accepting a finding

1. **A board or module accepts a named check of one of its instances** with a reason: `accept .reg.ic.no_dcr_limit "checked by hand: 30 mohm, see notes"`. Through a member of a generic type, it names a check of the generic.
2. **Only a `warning` or a `note` can be accepted.** An error is the design being wrong; to change it, change the design or the rule.
3. **An accepted finding is still listed,** marked accepted, with its reason and the file and line of the `accept`.
4. **An `accept` whose check holds is a warning** (`nothing to accept`), so a stale acceptance does not stay hidden.
5. **An `accept` inside an `if` whose guard may be `true` or `false`** accepts nothing, and is a warning.

```nsm
part Buck {
    .max_dcr: Resistance optional
    check no_dcr_limit: given(.max_dcr)
        else note "{self}: the datasheet gives no DC resistance limit for the inductor; check it by hand"
}

board Sensor {
    .reg: Buck
    accept .reg.no_dcr_limit "checked by hand against the 30 mohm in the app note"
}
```

### Errors

| Error | Example | Message |
|---|---|---|
| A condition that is not a `Bool` | `check .voltage else error "..."` | `a check's condition is true or false; .voltage is a Voltage` |
| No severity, or an unknown one | `check .a <= .b else "..."` | `write error, warning or note before the message` |
| A name in braces that is not a member | `"{.volatge}"` | `` `.volatge` is not a member; did you mean `.voltage`? `` |
| An unclosed brace | `"rated {.temp_max"` | `the message opens { at column 7 and does not close it` |
| Two checks with one name | `check margin: ...` twice in a part | `` the part already has a check named `margin` (line 12) `` |
| Two checks with one name from two generics a part provides | `part P provides G, H`, each with `check margin: ...` | `` the part has two checks named `margin`, from G (line 3) and from H (line 7); an instance has one check of a name `` |
| Accepting a check that does not exist | `accept .reg.no_dcr "..."` | `` `.reg` (Buck) has no check named `no_dcr`; it has `no_dcr_limit` `` |
| Accepting an error | `accept .bz.solder_temp "..."` | `` `solder_temp` is an error, which cannot be accepted; change the design `` |
| An acceptance with no reason | `accept .reg.no_dcr_limit` | `give the reason for accepting it as text` |

## 5. What is not here

- **`Bool` expressions, `and`, `or`, `not`, `if`, `min`, `max`.** These are on page 11.
- **`connected(...)`, `board(...)`, `used(...)`, `count`, and the other questions about the circuit.** These are on page 10.
- **The linter's rules about style.** They are findings of a tool about the source, not checks of a design.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| About half of the 15.5k lines of circuit rules in Rust are message text | The rule and its message are std | The knowledge moves to std (the audit) |
| `tie .sense ~ .vout.pos` | `check connected(.sense, .vout.pos) else error "..."` | A requirement is not a join |
| `direction .a to .b when .dir high` | A check of the translator's own | One construct for "a rule of this part" |
| `shared NAME limit 1 { ... }` | `check count(...) <= 1 else error "..."` (page 07b) | |
| Guideline findings with fixed wording (`unconstrained pick guideline`, `open circle guideline`) | Kept as findings of the tool; std's own warnings are checks | The tool's findings about the solve stay the tool's |
| A relation that cannot be evaluated is a note with the tool's wording | The same, and a check says it in its own words | |
| Rules of a board that the user wants to add (a margin of their house) | A `check` in the board | Anyone can write a rule |
| `--strict` makes warnings fail the build | The `warnings` setting: `report`, `prefer` or `error` | A strict team can also have warnings steer the pick |

## 7. The owner's choices

Decided on 2026-12-21.

1. **What a `warning` does to the pick is a project setting** with three levels, `report` (the default), `prefer` and `error` (4.3).
2. **The severities are `error`, `warning` and `note`.**
3. **Checks may have names, and a board accepts a named warning or note with a reason** (4.6). An error cannot be accepted.
4. **A message holds `{expr}` in its text,** and `{self}` for the instance.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **Two checks with one name in a part,** from two generics it provides, are an error on the part.
