# 07b Pin functions: what a part offers on its pins

Status: accepted by the owner on 2026-12-21.

## 1. What a pin function is

A microcontroller's pin can be one of several things: a plain input or output, a line of a UART, an ADC channel. Which one is a choice the board makes, or leaves to the tool. Some hardware can carry only some of these at once: one serial unit is a UART or an I2C master, not both.

In the reset, **a part offers interfaces on its pins.** A UART unit is an offered `Uart`, an SPI unit an offered `Spi`, and a plain GPIO an offered `Pin`. The board uses an offer the way it uses any interface: it joins it. The tool assigns each line of the offer to a pin that may carry it. A board that wants a line on a given pin narrows the line's `.pin`.

This replaces seven words of today's language (`fn`, `class`, `of`, `peripheral ... on ... as`, `shared ... limit`, `F:kind`, and `.function &=`) with two (`offer` and `in`), plus what interfaces and joins already are.

## 2. Syntax

### Pools in the pin table

```nsm
pins "QFN-32" {
    .p00 bidirectional "P0.00" "1"   in App, Net
    .p01 bidirectional "P0.01" "2"   in App, Net
    .p02 bidirectional "P0.02" "3"   in App, Analog "AIN0"
    .p03 bidirectional "P0.03" "4"   in App, Analog "AIN1"
    .pa5 bidirectional "PA5"   "11"
}
```

`in Pool, Pool "NAME"` after a row's pads puts the pin in named pools: the sets of pins an offer may use. The text after a pool is the pin's name in that pool, for the firmware's pin map (the ADC channel `AIN0`). A pool is `UpperCamelCase` and belongs to its part.

### Offers

```nsm
offer .gpio: Pin bidirectional on App             // a plain pin, on any pin of the pool App
offer .adc: Pin input on Analog                   // an analog input, on any pin of Analog
offer .uart0: Uart { .role &= UartRole::Dte } on App           // each line on any pin of App
offer .netuart: Uart { .role &= UartRole::Dte } on Net
offer .spi1: Spi { .role &= SpiRole::Master } {                // each line on its own pins
    .sclk on .pa5, .pb3
    .mosi on .pa7, .pb5
    .miso on .pa6, .pb4
}
offer .serial: 2 x Uart { .role &= UartRole::Dte } on App      // two identical units
```

- **`offer .name: Type ... on Pool`** offers an instance of `Type` whose every pin may go on any pin of `Pool`.
- **A block of `.line on .pin, .pin`** gives each line its own pins, for dedicated functions such as an STM32's alternate-function table.
- **The type is `Pin` with a kind, or an interface** (`Uart`, `Spi`, `I2c`, `Swd`, `Usb2`, ...). It may be a group (`2 x Uart`, page 02).

### Hardware that is shared

```nsm
check count(o in {.uart0, .twim0}: used(o)) <= 1
    else error "the serial unit SERIAL0 runs as a UART or an I2C master, not both"
```

Hardware that only some of the offers can use at once is a `check` (page 09) over `used(...)` (page 10). The pin assignment reads it as a constraint, like any relation.

### Using an offer

```nsm
.u.uart0 ~ .console.uart        // use the UART; the tool picks its pins in App
.u.spi1.sclk.pin &= .u.pa5      // and put its clock on PA5
.status: .u.gpio                // a pin of the board, which takes one GPIO from the pool
.status ~ .led_r.a
.status on .u.p02               // and put it on P0.02
.sense: .u.adc                  // an analog input; the tool picks a pin of Analog
.dbg: .u.serial                 // one of the two identical UARTs
```

- **An offer that is one instance is used by joining it:** `.u.uart0 ~ ...`.
- **A declaration whose type is an offer takes one instance from it:** `.status: .u.gpio`. This is today's pin request, kept. It's the way to use an offer that is a pool (`Pin on App`) or a group (`2 x Uart`). A member that takes a pin is put on one with `on`, as a line of an offer's block is: `.status on .u.p02`, or `.status on .u.p02, .u.p03` for a choice.
- **Every offered line has a member `.pin`,** whose values are the part's pins the line is offered on. A board narrows it to choose: `.u.spi1.sclk.pin &= .u.pa5`, and a line of a group's member by a literal index, `.u.serial[0].tx.pin &= .u.p01` (page 02). It reads like any narrowing, and `~` keeps meaning a wire between parts.

## 3. An example

```nsm
/// Zmcu, an invented microcontroller with two cores' pins, a serial unit that is a UART or an
/// I2C master, and an SPI on dedicated pins.
part Zmcu {
    .vdd: Rail
    pins "QFN-32" {
        .vdd.pos power         "VDD"   "1" "17"
        .vdd.neg power         "VSS"   "8" "33"
        .p00     bidirectional "P0.00" "2"   in App
        .p01     bidirectional "P0.01" "3"   in App
        .p02     bidirectional "P0.02" "4"   in App, Analog "AIN0"
        .p03     bidirectional "P0.03" "5"   in App, Analog "AIN1"
        .p10     bidirectional "P1.00" "6"   in Net
        .pa5     bidirectional "PA5"   "11"
        .pa6     bidirectional "PA6"   "12"
        .pa7     bidirectional "PA7"   "13"
    }

    offer .gpio: Pin bidirectional on App
    offer .adc: Pin input on Analog
    offer .net_gpio: Pin bidirectional on Net
    offer .uart0: Uart { .role &= UartRole::Dte } on App
    offer .twim0: I2c { .role &= I2cRole::Controller } on App
    offer .spi1: Spi { .role &= SpiRole::Master } {
        .sclk on .pa5
        .miso on .pa6
        .mosi on .pa7
    }
    check count(o in {.uart0, .twim0}: used(o)) <= 1
        else error "SERIAL0 runs as a UART or an I2C master, not both"

    order (.mpn, .package) {
        "ZMCU-QFN32" "QFN-32"  source "invented for this page"
    }
}

board Logger {
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .u: Zmcu
    .flash: Zflash
    .sensor: Tmp117
    .supply ~ .u.vdd

    .u.spi1 ~ .flash.spi          // the SPI on its own pins
    .flash_cs: .u.gpio            // a chip select on any pin of App
    .flash_cs ~ .flash.spi.cs
    .u.twim0 ~ .sensor.i2c        // the serial unit as I2C, so .u.uart0 is no longer free
    .battery: .u.adc              // an ADC channel
    .battery ~ .divider.mid
}
```

The tool puts `.twim0`'s two lines, `.flash_cs` and `.battery` on four different pins of the pools they name, and records the result in the source's lock. Using `.u.uart0` as well would fail the part's check.

## 4. Rules

### 4.1 Pools and offers

1. **Only a part offers pins.** A pool is the set of rows of its part that name it. A pool no row names, or no offer uses, is an error.
2. **An offer's lines are the pins of its type,** at every depth, with the kinds the interface's role gives (a `Uart` DTE's `tx` is an output). An `optional` pin, an `own` pin (an SPI's `.cs`, which each end has for itself) and the pins inside an `own` member of an interface type are not lines; the part joins those inside itself (`.twim0.levels.reference ~ .vdd`). A `Pin` offer states its kind. A line's kind is written only in the interface. No row and no offer writes it again.
3. **Every line of an offer has at least one pin it may go on.** An offer with a block gives every line its pins. A line that is a group is given pins for its members: `.data on .pa0, .pa2, .pa5, .pa6`. An offer `on Pool` gives every line the whole pool.
4. **A line of an offer is a pin of the part,** and it is checked as one: its kind, its absolute limits (those of the physical pin it is put on) and its net.
5. **A part's interfaces that are not offered** (`.vdd: Rail` above) are fixed in its pin table, as on page 07.

### 4.2 Using offers

1. **An offer is used when it is joined,** or when a declaration takes an instance of it. An offer nobody uses takes no pin. A join of a `Pin` offer that is a pool (`.reg.control ~ .u.gpio`) takes one instance, as a declaration would.
2. **Each line of a used offer goes on one pin,** and each pin carries at most one line. A line's `.pin` is a value whose values are the pins it is offered on, and it is narrowed like any value (page 04). A narrowing to a set of pins (`.pin &= {.pa2, .pb6}`) leaves the tool a choice among them. The tool assigns every `.pin` that is left with more than one value.
3. **A physical pin that the board joins directly, with no line on it,** is the pin as its row says: its kind, with no function. A line, or a member that takes an offer, is never joined to a pin of its own part: it is put on one with `.pin` or `on`.
4. **The assignment is found once, and kept.** It is recorded in the source's lock, beside it, with the picks (page 13). A later build keeps it unless a pin is no longer allowed, or the board asks the tool to place the pins again.
5. **A module exports an offered line or instance by joining it to a port** (`.dbg ~ .mcu.uart0`). A board using the module cannot choose the pins inside it (page 05), so the tool assigns them.

### 4.3 Shared hardware

1. **`used(o)` is `true` when the offer `o` is used.** It is a question about the circuit (page 10).
2. **A `check` over `used` constrains the assignment** (`count(...) <= 1`, `not (used(.a) and used(.b))`). The pin assignment holds every such check, as the solver holds every relation. Its message is the part's, so it names the datasheet's hardware.

### 4.4 The pin map

The build writes the pin map for firmware from the lock: each instance taken by a declaration (`.status`, `.battery`) with its pin, its pad, the offer it came from, and the pin's name in the pool (`AIN0`).

### Errors

| Error | Example | Message |
|---|---|---|
| A pool that no offer uses, or an offer of a pool no row names | `offer .adc: Pin input on Analgo` | `no row of Zmcu is in a pool Analgo; did you mean Analog?` |
| A line with no pin | `offer .spi1: Spi { .sclk on .pa5 }` with no `.miso` | `` the Spi of `.spi1` has a line `.miso` that no pin is offered for `` |
| A line put on a pin it is not offered on | `.u.spi1.sclk.pin &= .u.p00` | `` `.u.p00` does not offer spi1.sclk; it is offered on `.u.pa5` `` |
| A line joined to its own part's pin | `.u.spi1.sclk ~ .u.pa5` | `` a line is put on a pin by narrowing its `.pin`: `.u.spi1.sclk.pin &= .u.pa5` `` |
| A member that takes an offer, joined to its own part's pin | `.status: .u.gpio` and `.status ~ .u.p02` | `` `.status` takes its pin from `.u.gpio`; put it on one with `on`: `.status on .u.p02` `` |
| An offer outside a part | `offer .gpio: Pin bidirectional on App` in a module | `only a part offers pins` |
| Two lines on one pin | `.u.spi1.sclk.pin &= .u.pa5` and `.u.uart0.tx.pin &= .u.pa5` | `` .pa5 carries `.spi1.sclk` (line 12) and `.uart0.tx` (line 14); a pin carries one line `` |
| More lines than pins | five instances of a pool of four | `` the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ... `` |
| A shared-hardware check that fails | `.u.uart0` and `.u.twim0` both joined | `SERIAL0 runs as a UART or an I2C master, not both` (the part's message), with the two joins |
| A kind written twice | `offer .uart0: Uart ... { .tx output on ... }` | `a line's kind is the interface's; drop 'output'` |
| A declaration that takes a fixed offer | `.dbg: .u.uart0` where `.uart0` is one instance | `` `.uart0` is one Uart: join it (`.u.uart0 ~ ...`) `` |

## 5. What is not here

- **Bus roles and lines** (which lines a `Uart` DTE has, their kinds, which cross). They are in the interface, in std (page 06), as `lines` tables are today.
- **`used`, `count`, sets `{...}`.** These are on page 10.
- **The lock's format.** It is the tool's (page 13).

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `fn GPIO UART1_TX SPI1_SCK` on each row | An offer per peripheral, with its lines' pins | The datasheet's peripheral is one thing, not names spread over rows |
| `fn GPIO class`, `peripheral X on CLASS` | `in App` on rows, `offer ... on App` | One word in each place |
| `AIN1 of ANALOG` | `in Analog "AIN1"` | The channel is the pin's name in the pool |
| `peripheral SPIM0 ... as Spi SpiRole::Master { SPIM0_SCK:output as sclk }` | `offer .spim0: Spi { .role &= SpiRole::Master } on App` | A peripheral is an instance of its interface; kinds come from the interface's role |
| `F:kind` on functions | The kind is written only in the interface | Direction stated once (the audit) |
| `.u.pa2.function &= UART1_TX` | `.u.uart1.tx.pin &= .u.pa2` | Choosing a pin is a narrowing of the line's pin |
| `.mcu.pa2.function == .scl.function` to pass a choice through a module | The module joins the offer to a port; the tool assigns | No function values to pass on |
| `.flash_bus: .u.Spi`, a request for any SPI end | `.flash_bus: .u.spi` for a group of SPIs, or join one | Requests take from an offer, whatever its type |
| `shared NAME limit N { ... }` | A `check` over `used(...)` | A rule of the part is a check |
| `.status: .u.GPIO` | `.status: .u.gpio` | Kept; the offer is a member, so it is `lower_snake_case` |

## 7. The owner's choices

Decided on 2026-12-21:

1. **Peripherals are interfaces a part offers.** A board uses an offer by joining it, or by declaring a member that takes an instance of it.
2. **A board chooses a line's pin by narrowing the line's `.pin`:** `.u.uart1.tx.pin &= .u.pb6`. `~` keeps meaning a wire between parts. A pin of a part is a value that `.pin` can hold; that value type is new, and page 10 defines its operations with the other questions about the circuit.
3. **Shared hardware is a `check` over `used(...)`.**
4. **Pins are grouped into pools on the rows** (`in App, Analog "AIN0"`), which offers name (`on App`), beside per-line pin lists for dedicated pins.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **Only a part offers pins.**
- **A member that takes an offer is not joined to a pin of its own part;** it is put on one with `on` (`.status on .u.p02`).
