# 14 Cases and time: scenarios, power-up order, corners

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What this page is

Pages 01 to 13 judge one state of a board: every supply on, every value anywhere in its range, at DC. Three features of today's language look past that state, and each has its own statement and its own engine in Rust:

- **a scenario** (`scenario backup { remove .usb; source .cell; sense ... }`): a supply is taken away, and current flows backwards through body diodes;
- **a power-up order** (`sequence { .core.vout; then 2ms; .io.vout }`): when each rail comes up;
- **a named corner** (`.eol: Corner { .temperature &= 25degC; .life &= Life::End }`): the design judged again at one temperature and point of life.

The reset keeps what they check and cuts their statements:

- **A scenario becomes a `case`:** a named state of the board, where some sources are off. The DC analysis runs again in it, and the checks are judged again.
- **A power-up order becomes a check** over two questions about time, `up_at` and `time_at`, answered by the engine that stays in Rust.
- **A corner is cut.** It narrows values, and in a worst-case language a narrowing can never fail where the full range holds. Ranges and curves (page 11) already judge every temperature and every point of life.

## 2. Syntax

```nsm
case backup {                          // a named state of the board
    .usb.on &= false                   // a source that is off in it
}

// a power-up order, as a check: IO comes up at least 2 ms after CORE
check min(up_at(.io.vout.pos)) >= max(up_at(.core.vout.pos)) + 2ms
    else error "IO must come up 2 ms after CORE: CORE is up by {max(up_at(.core.vout.pos))}, IO from {min(up_at(.io.vout.pos))}"
```

| Question | Answers | Type |
|---|---|---|
| `up_at(.p)` | When `.p`'s net first reaches the low end of its voltage, counted from power-on | `Time` |
| `time_at(.p, v)` | When `.p`'s net first reaches the voltage `v` | `Time` |

The DC statements of page 07 take these optional operands as well:

| Element | Operands for this page |
|---|---|
| `source` | `on:`, a `Bool`, `true` by default; `rise:`, the time the source takes to come up, none by default |
| `linear_regulator`, `switching_regulator`, `load_switch` | `enable:`, a pin; `enable_threshold:`, a voltage; `enable_delay:` and `soft_start:`, times; `reverse_drop:`, the voltage lost by current from output to input, and `reverse_max_current:`. A part that blocks reverse current gives `reverse_drop:` no operand |

## 3. An example

```nsm
board Logger {
    .usb: UsbPower                      // a source: dc source(rail: .vbus, on: .on)
    .cell: CoinCell                     // a source behind a diode on the 3.3 V rail
    .reg: Ldo<Ap2112>                   // its body diode is its DC statement's reverse_drop
    .mon: SupplyMonitor                 // senses the USB input through a divider
    .usb.vbus ~ .reg.vin
    .reg.vout ~ .load
    .cell.rail.pos ~> .backup ~> .reg.vout.pos
    ...

    case backup {
        .usb.on &= false
    }
}
```

In `backup` the DC analysis feeds the 3.3 V rail from the cell, and the regulator's input from behind, through its body diode. Then it judges every check again. The monitor's input check is a check of std's `Logic` interface:

```nsm
interface Logic {
    .line: Pin
    .reference: Rail
    .vil: Voltage own
    .vih: Voltage own

    check voltage(.line, .reference.neg) <= .vil or voltage(.line, .reference.neg) >= .vih
        else error "{self} settles at {voltage(.line, .reference.neg)}, which it reads as neither low (at most {.vil}) nor high (at least {.vih})"
}
```

It fails in `backup` with the case's name, `in the case backup: Logger.mon.det settles at 594mV..1.162V, ...`, which is what today's `scenario` reports.

## 4. Rules

### 4.1 Cases

1. **`case NAME { ... }` is a statement of a board.** It holds narrowings only, of members of the board at any depth. A board may have several cases. A system's case is each of its boards' (question 4).
2. **The design is solved once, in the base state,** where every narrowing of a case is left out. The picks and the pin assignment are the same in every case: one board, one bill of materials.
3. **In each case the DC analysis runs again** with the case's narrowings, through the DC statements' device models: a source that is `on: false` holds nothing, a regulator's output follows its input down, and current runs backwards through a part's `reverse_drop` up to its `reverse_max_current`.
4. **Every check is judged in the base state and again in every case** (question 2). In a case, `voltage(...)` and a pin's `.current` are the case's; every other value is the base state's. Relations are judged in the base state only: they are the design's model of its normal operation.
5. **A check that reads a net that is off in a case is not judged in that case.** A net is off when no source that is on reaches it. A net that a source reaches backwards is on, and is judged.
6. **A finding in a case names it:** `in the case backup: ...`.

### 4.2 Time

1. **Power-on is time zero,** when every source that is on in the base state starts to rise, over its `rise:` if it gives one.
2. **`up_at(.p)` and `time_at(.p, v)` are ranges of time,** from the earliest the net can reach the voltage to the latest. They come from the DC statements:
   - a source's net is up after its `rise`;
   - a regulator or a load switch starts when its input is up and its `enable` pin crosses its `enable_threshold`, then waits its `enable_delay` and rises over its `soft_start`;
   - a pin pulled up by resistors and held by capacitors crosses `v` after the RC time, worked out over the tolerances.
3. **A time the engine cannot know is not given:** a soft-start no operand gives, an enable that an output pin drives (the firmware's time), a pin pulled up from two nets. A check that reads it is not evaluated and says why (page 09).
4. **An enable pin that nothing joins follows the input,** as a part with an internal pull-up does.

### 4.3 What a corner was, and what replaces it

1. **A temperature is read through a curve at the environment's range** (page 11), so every temperature of the range is judged.
2. **The point of life is a value of the environment,** `.life: Life` in std's `Environment`, which is either `Life::New` or `Life::End` unless a board narrows it. A part's end-of-life figures are an `if` on it (page 11): `.capacitance * (if board(Environment).life == Life::End then .capacitance_at_end_of_life else 1)`.
3. **Two reads of one temperature are judged together, not apart.** The solver splits the environment's range where reading it twice decides a result (`.esr(t)` and `.effective_capacitance(t)` at one `t`), so cold ESR is never put together with hot capacitance. When it cannot, the widening is reported (page 01).

### Errors

| Error | Example | Message |
|---|---|---|
| A case outside a board | `case backup { ... }` in a module | `only a board states a case: it names a state of the board's supplies` |
| Something other than a narrowing in a case | `case x { .r ~ .gnd }` | `a case holds narrowings only; a join is the same in every case` |
| A case that changes nothing | `case x { }` | `` the case `x` narrows nothing `` |
| Two cases with one name | `case backup` twice | `` the board already has a case named `backup` (line 30) `` |
| `up_at` of something that is not a pin | `up_at(.io)` | `` up_at asks about a pin's net; `.io` is a module: write `.io.vout.pos` `` |
| A `reverse_max_current` with no `reverse_drop` | in a DC statement | `a part that blocks reverse current passes none; give reverse_drop, or leave both out` |

## 5. What is not here

- **Power-down order, brown-out and the timing of a reset.** They are what `up_at` asks of a source going off, and need an engine that today's does not have.
- **A transient's waveform** (inrush, ringing, a burst's droop). A burst and a hold-up stay std rules over ranges: a peak current, a charge and a capacitance (today's `HoldUp`, and the audit's decision 4).

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `scenario backup { remove .usb; source .cell; sense .mon.det.line }` | `case backup { .usb.on &= false }` | A case is narrowings; what to judge is std's checks, not a `sense` list |
| Two errors of the scenario engine, with their own wording | std's checks, judged again in each case | The rules are std's |
| `.reverse: Reverse` with `ReversePath::BodyDiode` read by Rust by name | `reverse_drop:` and `reverse_max_current:` operands of the DC statement | The part states its physics once (page 07) |
| `sequence { .core.vout; then 2ms; .io.vout; after .radio.en }` | A check over `up_at` and `time_at` | One construct for a rule |
| `.enable_delay`, `.soft_start_time`, `.enable_threshold` and `.en` read by name | DC statement operands | |
| `Corner` and `Life`, and every bound judged again at each corner | Ranges and curves; `.life` in `Environment`; the solver splits a range that is read twice | A narrowing never fails where the range holds |
| `capacitance_at_end_of_life`, `esr_growth`, curve files over `temperature` | Members of std's `Capacitor`, and curves in the row (page 11) | |

## 7. Open choices for the owner

1. **Corners.** Recommended: cut them, as 4.3 says. Ranges and curves already judge the whole environment, and the solver splits a range where two reads of it must agree. The other way keeps a named corner as a case of values: it would tie reads to one temperature without the solver's split, but it can never find a failure the full range misses.
2. **What a case judges again.** Recommended: every check, with the DC analysis's voltages and currents from the case and every other value from the base state; relations in the base state only. std's normal-operation equations (a regulator's output from its divider) then stay true, and std writes the rules that matter off-state (a supply range, a level between `vil` and `vih`) as checks. The other way judges every relation in every case too, which would make std guard each equation of normal operation with an `if` on its supply.
3. **The form of a power-up order.** Recommended: a check over `up_at` and `time_at`, so a datasheet's rule ("VDD_IO at least 2 ms after VDD_CORE") is written by the part that needs it, in std, once. The other way keeps a board statement, `sequence { .core.vout then 2ms .io.vout }`, which is shorter for a board but is a construct of its own.
4. **Where a case is stated.** Recommended: on a board only, since a case is a state of its supplies. The other way lets a module carry a case of its own (a backup module that brings its `backup` case with it), which saves a board the lines but makes cases from many modules multiply.
