---
name: netsmith-write-nsm
description: A cheat sheet for writing correct .nsm source files, with pointers to the language guide and the standard library. Use when writing or editing any .nsm file in a netsmith project.
---

# Write `.nsm`

The language is documented once, in the spec: `docs/netsmith/spec/`, one page for each construct (`docs/netsmith/LANGUAGE.md` lists them). Each page has the meaning, the syntax, an example and every rule with the message you get when you break it. Read the page of any construct you are unsure of before you guess. The guide's chapters in `docs/netsmith/language/` hold what is not the language: the standard parts (`03-standard-parts.md`), the shape of a board (`04`), panels (`05`), projects (`06`), the commands (`07`) and the list of the standard library (`08-the-standard-library.md`).

## Shape of a file

```nsm
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board LedExample {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .led: Led { .current &= 5mA..15mA }   // the chain's current picks the resistor
    .r1: Resistor

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

## Values and relations (pages 01, 04)

- A value has a unit: `3.3V`, `100nF`, `4.7kohm`, `25degC`. A range is `1.8V..2.2V` or `3.3V +/- 5%`; a one-sided limit is an open range, `0.15mm..` or `..5mm`, never a large number.
- There is no `=`. `.x &= v` narrows a member to a value or a range; `a == b` must hold in the worst case; `a <= b` and `a >= b` are bounds, checked in the worst case. `min(.x)` and `max(.x)` are the ends of a range.
- `.x ?= v` is the only default: it applies when no `&=` states `.x`. Two defaults on one member are an error.
- `.x: Resistance optional` is a value that may not be given. Every relation that reads it says what happens when it is not: `if given(.x) { ... }`, or `.x else 0A`.
- State what a pick needs. A relation that reads a member nothing states is not evaluated, and the build lists it; a part picked while nothing reads its value is a finding that names the row taken (page 04, _What nothing states_). Write the value, or bound what the part decides.

## Members, groups and enums (pages 02, 03)

- A member is `.name: Type { ... }`. A path that starts with a dot is local to its block; a bare `name` looks outward through the enclosing blocks.
- `N x T` is a group: `.decoupling: 4 x Capacitor { .capacitance &= 100nF +/- 10% }`. A range count, `.bulk: 1..8 x Capacitor`, is chosen by the solver (the fewest that hold); a member count, `.lines: .width x Pin`, is set by whoever sets the member.
- An aggregate reads a group: `sum(c in .bulk: c.effective_capacitance) >= 47uF` (page 10).
- An enum variant is always written with its enum, `Dielectric::X7R`, `UartRole::Dte`. A set of variants is `Dielectric::{X5R, X7R}` and its type is `{Dielectric}`. A variant may carry data (page 03).

## Connections (page 05)

- `a ~ b` joins two pins onto one net, or two interfaces of one kind member by member.
- `a ~> x ~> y ~> b` is a chain through parts with a DC statement: each part's first terminal on the net before it and its second on the net after. A group alone between two pins puts its members in parallel: `.v.pos ~> .decoupling ~> .v.neg`.
- A chain from a rail's `pos` to its `neg` through resistors and an LED sets its own current, so `.led.current &= 5mA..15mA` picks the resistor. Write no Ohm's-law equation for it.
- Two ports of different kinds join by name: `.header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }`. The join is strict: a member with no partner is an error, so pair it or leave it out.
- A value member of an interface is shared by every end unless it is declared `own` (`.current: Current own`).
- Only a board names nets (`.supply.pos.net &= "VCC"`). Ground needs nothing: a `Rail`'s `neg` is on `GND` unless the board names another.
- A join reaches the ports a module declares, at any depth through its interfaces (`.reg.vin.pos`); a relation reaches any member at any depth.

## Definitions (page 06)

- `part`, `interface`, `generic`, `module`, `board`, `system`, `enum` and `fn`.
- A `generic` states what a provider must be; `part X provides G` and `module M provides G` stand for it and narrow its members, never declare them again, but for a generic's part member (`.catch: Diode optional`), which a part provider fills in its `support` section (`.catch: Schottky`). A member of a generic type is picked by the solver among the providers.
- A module takes a part as a type parameter bounded by a generic: `module Buck<Ic: BuckIc> provides BuckConverter { .ic: Ic ... }`. A board names one, `.reg: Buck<Lt8641> { ... }`, or asks for the generic, `.reg: BuckConverter { .vout.voltage &= 3.3V +/- 5% }`, and the solver tries each provider.
- A module is set only through its ports and its declared values. A port it shows and the board leaves open connects nothing.
- `unused .u.usb` says nothing on the board uses an interface or a pin of a part: its checks are not judged and it may not be joined.

## A part of your own (pages 07, 07b, 08)

```nsm
/// The SS8050, a 25 V, 1.5 A NPN transistor in a SOT-23 package.
part Ss8050 {
    .designator &= "Q"

    pins "SOT-23" {
        //  pin       kind     name  pads
        .base      passive "B" "1"
        .emitter   passive "E" "2"
        .collector passive "C" "3"
    }

    order (.mpn, .manufacturer, .package) {
        "SS8050" "JSMSEMI" "SOT-23" source "https://jlcpcb.com/partdetail/C916392 (read 2026-11-10)" lcsc "C916392" extended
    }
}
```

- A pin row is `.pin kind "NAME" "pad"`, then `may_float` or `must_join` where the datasheet says so, then the pin's limits from its absolute maximum ratings (`abs_min -0.5V abs_max 6.5V`), then `in Pool "NAME"` for the pools an offer may use. A pin has one kind, one name and one set of limits in every package.
- `order (.mpn, ...) { rows }` lists the codes that can be ordered, one row each, with the values that code has and its `source` (the document the row was read from). A supplier's offer follows the source (`lcsc "C916392" basic`). A family too large for the part, hundreds of resistors, is `order (...) from "name"` with its rows in `name.csv` of std's or the project's `catalogs/` (page 08; `netsmith-dev-add-part`, `netsmith-pick-parts`). A part number goes in only with a recorded source.
- One DC statement says what the part is to the DC analysis, with named operands: `dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)`, `dc diode(...)`, `dc nmos(...)`, `dc pmos(...)`, `dc linear_regulator(...)`, `dc switching_regulator(...)` (with `catch: .catch`, the part's catch diode, for an asynchronous buck), `dc load_switch(...)`, `dc source(rail: .vbatt)`.
- A part offers interfaces on its pins (page 07b): `offer .gpio: Pin bidirectional on App`, `offer .uart0: Uart { .role &= UartRole::Dte } on App`, or with each line on its own pins, `offer .spi1: Spi { ... } { .sclk on .pa5, .pb3 ... }`. The board joins the offer as any interface (`.u.uart0 ~ .console.uart`), and the tool picks the pins and writes them in the lock.
- Every part has the built-in members the tools read (page 12): `.designator`, `.mpn`, `.manufacturer`, `.package`, `.assembly`, `.fitted`, `.kind`, `.label`, and the heights `.height`, `.standoff`, `.pin_protrusion`. A pin has `.net`, `.current`, `.kind` and `.pin`.
- A hand pick is a narrowing of `.mpn`, `.c1.mpn &= "CL05B104KO5NNNC"`, with `.manufacturer` when two makers share the number. Write one only for a part the user named.

## Checks and questions (pages 09, 10, 11, 14)

- `check COND else error "message {expr}"` (or `warning`, `note`) is a rule with its own message; `check name: ...` names it, so a board can `accept .u.name "the reason"`.
- The questions read the circuit: `connected(.a, .b)`, `voltage(.a, .b)`, `parts_on(.net, Capacitor)`, `ends(...)`, `chain_start(...)`, `upstream(...)`, `board(Environment)`, `used(.x)`.
- `if COND { ... } else { ... }`, `match .x { V => e; ... }`, and `fn tau(r: Resistance, c: Capacitance): Time = r * c`. A datasheet curve is `steps { ... }` or `linear { ... }` (page 11).
- A named state of the board is a `case` (`case backup { ... }`); a power-up order is a check over `up_at(.p)` and `time_at(...)` (page 14).

## The standard library

`docs/netsmith/language/08-the-standard-library.md` lists it all; `03-standard-parts.md` says how to use the parts. The ones you reach for first:

- `std::sources`: `Rail` (`.voltage`, `.current`, `.peak_current`, `.pos`, `.neg`), `Cell`.
- `std::parts::passive`: `Resistor`, `Capacitor` (`.capacitance` is the marked value, `.effective_capacitance` what is left under bias and tolerance: state needs as the latter), `Inductor`, `FerriteBead`, `Fuse`, `Crystal`, `Led` (`.color &= Color::Red`, `.current`), `NtcThermistor`, `Supercap`, `Switch`.
- `std::parts::regulator`: `BuckConverter` (with `Buck<Ic: BuckIc>` and its ICs), `Ldo<Ic: LdoIc>` and `LinearRegulator`, `Charger`, `Enable` and `AlwaysOn`.
- `std::bus`: `Uart`, `Spi`, `Qspi`, `I2c`, `Swd`, `Usb2`, `Can`, and `PullUp { .supply .line .resistor }`, `PullDown { .reference .line .resistor }`, `I2cPullups`.
- `std::parts::connector` (headers, sockets, USB-C, coax), `std::parts::mechanical` (`MountingHole`, `Fiducial`, `TestPoint`, `Label`, `Logo`), `diode`, `transistor`, `logic`, `switch`, `mcu`.
- `std::env`: a board's `.environment: Industrial` (or `Commercial`, `Automotive`, the AEC grades). Every part's datasheet range is held to it.
- `std::mfg::jlcpcb`: `TwoLayer`, `FourLayer`, `SixLayer`, the HDI processes and `VCutPanel`. A board needs a process to become a PCB.

## Beside the source

- The board's physical file, `<stem>.physical.nsm`, holds its outline, holes, keepouts, case and panel (guide chapters 04 and 05; `netsmith-use-constraints`). Where parts sit is the layout file (`netsmith-use-layout`).
- The pick lock, `<stem>.lock.toml`, is written by netsmith: the picks, the providers, the designators, the footprints and the pins an offer chose. Never edit it by hand; change the source and run `netsmith project lock --update`.

## The loop

1. A part the catalogs lack: write its `part` with a pin table from the datasheet and an order table with a source, or bring a KiCad footprint with `netsmith import footprint FILE [--ref REF] [--footprint NAME] [--name LIB:NAME]`.
2. `netsmith board build src/main.nsm --out out` checks, picks and designs. Read every error and note (`netsmith-read-errors`); each names a spec page and its rule.
3. `netsmith project lint` reports what is legal but likely wrong. Turn a rule off on one line with `// lint: off <rule>` and a reason, only when the finding is wrong there.
4. `netsmith project fmt` formats the source.
