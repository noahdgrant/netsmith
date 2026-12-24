# The new standard library's interface: a proposal

Status: decided by the owner on 2026-12-24. Choices 1, 3, 4 and 5 are accepted as recommended. Choice 2 is **(b)**: every family is a generic, with std's catalog as one provider part, so every part works one way and a project's own part can stand in for any family. The owner's rule behind it: a `part` is a real thing that can be ordered, and a kind of thing (a resistor, an LED) is a generic. Pages 06 (the table, 4.1 rule 0, §5) and 08 §2 say so.

## 1. Summary

**What std holds.** std is written entirely in the reset's language (`docs/spec/`). It holds what the core does not know: parts, circuits and the rules of thumb about them. The five proof files (`docs/spec/proof/`) become its first files. std holds:

- **The environment** and the two generics every part and board provides without saying so: `Part` and `Board`.
- **Rails and sources:** `Rail` and `Cell`.
- **Logic levels and buses:** `Levels`, `Logic`, `I2c`, `Spi`, `Uart`, `Usb2`, `Can`, `Swd`, `Sim`, `Qspi`, and the small circuits that go with them (`I2cPullups`, `PullUp`, `PullDown`, `CanTermination`).
- **Parts:**
  - the families the solver picks from a catalog (resistors, capacitors, LEDs and so on);
  - the contracts a part provides (`BuckIc`, `NMosfet`, `Connector`);
  - the stages built around them (`Buck<Ic>`);
  - a curated set of real ICs and connectors, each with its sources.
- **Fabricators' processes** (`TwoLayer` and its JLCPCB providers). Their members wait for the layout spec.

**Leaving std:**

- `prelude.nsm`: its enums are now built in (page 12), and there is no prelude (page 13).
- `Corner`: cut by page 14.
- `kicad.toml`: cut by page 13.
- The one-row CSV catalogs: each part's own order table replaces its file (page 07).
- The physical definitions (`pcb.nsm`, `layouts.nsm`, the track and pair interfaces): they wait for the layout spec.

**Where things are: the import paths a board author writes.** This is choice 1. The recommendation is to keep today's paths:

| Module | Holds |
|---|---|
| `std::env` | `Environment`, `Commercial`, `Industrial`, `Automotive` and the AEC grades, `Qualification`, `Life`, `Part`, `Board` |
| `std::sources` | `Rail`, `Cell`, `Chemistry` |
| `std::logic` | `Levels`, `Logic` |
| `std::bus` | the bus interfaces, their role enums, the pull-ups and terminations |
| `std::checks` | modules for board checks that carry values of their own (`HoldUp`) |
| `std::radio` | `Radio`, `Antenna` and their bands |
| `std::parts::passive` | `Resistor`, `Capacitor`, `Inductor`, `FerriteBead`, `Fuse`, `Crystal`, `Led`, `Color`, `Dielectric`, `NtcThermistor`, `Supercap` |
| `std::parts::diode`, `::transistor`, `::switch`, `::logic`, `::mcu` | the discrete families and their contracts, the load switch, the logic ICs, the MCU |
| `std::parts::regulator` | `BuckIc`, `Buck`, `BuckConverter`, `FeedbackDivider`, the LDO definitions, the real regulator ICs |
| `std::parts::connector`, `::mechanical` | `Connector`, `Mating`, the headers, USB-C, holes, fiducials, test points |
| `std::mfg::jlcpcb`, `::acme` | the processes |

**How a board author uses it.** The author imports each name they write. A generic member (`BuckConverter` below) is picked from every provider the project can see, so it needs no import of an IC:

```nsm
import std::env::Industrial
import std::sources::Rail
import std::parts::regulator::BuckConverter
import std::parts::passive::{Color, Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Blink {
    .process: TwoLayer                    // the members of Process wait for the layout spec
    .env: Industrial                      // every part is judged against -40 to 85 C
    .vin: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .power_in: Header1x2
    .vin.pos ~ .power_in.p1
    .vin.neg ~ .power_in.p2

    .reg: BuckConverter { .vout.voltage &= 3.3V +/- 3%; .vout.pos.net &= "3V3" }
    .vin ~ .reg.vin

    .led: Led { .current &= 2mA..5mA; .color &= Color::Green }
    .r1: Resistor { .package &= "0603" }
    .reg.vout.pos ~> .r1 ~> .led ~> .reg.vout.neg
}
```

I checked this against pages 02, 05, 06, 08, 10 and 13, and every statement in it is allowed. Two caveats:

- `TwoLayer` cannot be written in the spec as it stands. It provides `Process`, whose members are not yet specified (page 12 §2). The line `.process: TwoLayer` parses, but std cannot define `TwoLayer` until the layout spec does.
- `Header1x2`'s pin names (`.p1`, `.p2`) are std's, not the spec's.

The solver picks `Buck<Ic>` with one of std's buck ICs, the resistor and the LED rows, and the capacitor counts. The lock records the picks.

## 2. The owner's choices

### 1. The import paths

Every board writes these paths, so a later move breaks every board. The spec already disagrees with itself here:

- page 13's example writes `std::regulators::BuckConverter`;
- the physical page P2 writes `std::parts::regulator::BuckIc`.

The options:

- **(a) Keep today's paths** (the table above). The examples, the guide and the skills already write about 150 import lines in this form.
- **(b) Flatten to one level by domain:** `std::power::Rail`, `std::passive::Capacitor`, `std::regulator::Buck`, `std::connectors::Header1x2`, `std::fab::jlcpcb::TwoLayer`. This reads better (`Rail` is not a source), but it is a second break for every port, and it adds no capability.

**Recommended: (a).** Page 13's example would change to `std::parts::regulator`. A module can be added later without breaking anything; moving one breaks every board that imports it.

```nsm
import std::sources::Rail
import std::parts::passive::{Capacitor, Resistor}
import std::parts::regulator::{Buck, Tps54202}
```

### 2. A family of parts: a `part` or a `generic`

A **family** is a part the solver picks from many catalog rows, such as every LED in `led.csv`. Page 06 §5 makes `Resistor`, `Capacitor` and `Led` parts. A part has one pin table per package, so a project can add rows only in packages std's table already has. A project's LED with a pinout of its own must then be a separate type, which copies the family's rules. A board asking for `Led` never gets it.

Today, a family is a generic that is its own first provider (ADR 0068). The examples use this: they provide `Led` twice, and `NMosfet`, `LinearRegulator` and `NtcThermistor` once each.

The options:

- **(a) Every family is a part**, as page 06 says for its three. This cuts substitution, the capability just described.
- **(b) Every family is a generic, with std's catalog as one provider part.** Every resistor then becomes a two-level pick (a provider, then a row) for no gain, since a resistor's pads never vary.
- **(c) Split by whether the pinout varies:**
  - families of two pins whose pads never vary are parts: `Resistor`, `Capacitor`, `Inductor`, `FerriteBead`, `Fuse`;
  - families whose pinout varies by maker are generics: `Led`, `Diode`, `Schottky`, `Zener`, `Tvs`, `TvsBidirectional`, `NMosfet`, `PMosfet`, `Crystal`, `NtcThermistor`, `LevelTranslator` and the LDO IC. Each has std's catalog part as its first provider (`CatalogLed provides Led`, `order ... from "led"`).

**Decided: (b)** (the owner, 2026-12-24): one way for every part. The recommendation was (c). It keeps what the examples use today. It changes the word "part" to "generic" for `Led` in page 06 §5. A board writes the same line under every option. Only under (b) and (c) can that line pick the project's part:

```nsm
part Everlight19217 provides Led {        // a project's LED, with its own pins and order codes
    // pins "0603" { ... }   order (...) { ... }
}
.status: Led { .color &= Color::Green }   // picks from std's LED rows or this part
```

### 3. One shape for every regulator

Today a buck and an LDO take different shapes:

- `Buck<Ic>` is the whole stage: the IC, the inductor, the divider and the capacitors.
- `LinearRegulator` is only the IC, so each board writes its own stage. `examples/linear_regulator.nsm` spends 20 lines on its `LdoStage`.

Pages 11 and 14 already write the shape the buck has for LDOs too: `module Ldo<Ic: LdoIc>` and `.reg: Ldo<Ap2112>`.

The options:

- **(a) Three layers for every regulator.** Each kind has:
  - a contract for the chip (`BuckIc`, `LdoIc`);
  - a std module that builds its datasheet's circuit (`Buck<Ic>`, `Ldo<Ic>`), with page 11's `.enable` (`?= Enable::Tied`);
  - a generic for "any such stage" (`BuckConverter`, and `LinearRegulator`, which becomes the stage).
- **(b) Keep today's split.** The cost is that an LDO board keeps writing its own capacitors, while a buck board does not.

**Recommended: (a).** It renames today's `LinearRegulator`, the bare IC, to `LdoIc`.

```nsm
import std::parts::regulator::{Ldo, LinearRegulator, Xc6206}
.core: LinearRegulator { .vout.voltage &= 3.3V +/- 5% }   // any LDO stage, capacitors included
.aux: Ldo<Xc6206>                                         // that IC, in std's stage
```

One gap in the spec stands in the way: **a stage module cannot yet tie an optional enable pin.** An LDO such as the XC6206 has no EN pin, so `LdoIc`'s `.en` must be `optional` (gap 10), and `Ldo` must tie it with `if given(.ic.en) { .ic.en ~ .vin.pos }`.

- Page 11 4.4.6 refuses a join's condition that reads "anything through a member of a generic type". `.ic` has a type parameter's type, which the rule does not mention.
- The proof's `Buck` has the same gap. It joins no `.ic.en`, and the solver log records that a buck IC with an EN pin fails there.

The fix is to state in 4.4.6 that a type parameter is not a generic member, since it is one known part in each instance.

### 4. Real ICs and connectors in std

Page 13 makes every provider the project can see a candidate for every generic pick, std's included. So std's real parts take part in every new board's picks. Today those are:

- the buck ICs LT8641, LMR16006Y, RT8059 and TPS54202;
- the XC6206 LDO, the ATtiny13A and the SN74LVC1G04;
- eleven headers and sockets, a coax jack, the USB-C parts, the OBD-II plug and the programming pads.

The options:

- **(a) Keep a curated set in std,** beside their contracts. A part enters with a recorded source and a test board.
- **(b) std holds contracts, families and mechanical parts only,** and real ICs move to a separate package that a project names in `netsmith.toml`. Without it, `.reg: BuckConverter` fails with `no part in scope provides BuckIc`.

**Recommended: (a).** A board that asks for "a buck" should work out of the box. The cost is that adding an IC to std may change the pick of a new board, though never of a locked one.

```nsm
.reg: BuckConverter { .vout.voltage &= 5V +/- 3% }      // the solver picks, say, Buck<Tps54202>; the lock keeps it
.reg2: Buck<Lt8641> { .vout.voltage &= 3.3V +/- 3% }    // or the board names the IC
```

### 5. Margins of good practice, as std's warnings

The proof's `Capacitor` holds `abs(.bias) <= .max_voltage`, the rating itself. Page 09 names "a capacitor rated under 1.5 times its voltage" and "a resistor above half its power rating" as warnings. You have not yet chosen a derating margin (issue #331). `docs/research/derating-inventory.md` lists what each factor would newly flag.

The options:

- **(a) std ships named warnings for the two margins page 09 names,** each citing a source for its factor. A board accepts one with a reason. With `warnings = "prefer"` a project lets the warnings steer the picks.
- **(b) std states datasheet limits only.** Each project writes its house margins as checks. Today's `Buck` has a `.voltage_margin` member for this.

**Recommended: (a), at 1.5 times and one half.** Under the default `warnings = "report"` they fail nothing. `Buck`'s `.voltage_margin` is then cut.

```nsm
check voltage_margin: abs(.bias) * 1.5 <= .max_voltage                 // in std's Capacitor
    else warning "{self} sees {abs(.bias)}, over two thirds of its {.max_voltage} rating"
accept .c3.voltage_margin "regulated 3.3 V rail, no surge; checked by hand"  // in a board
```

## 3. Decided without the owner

- The proof files become std files:
  - `proof::sources` becomes `std::sources`;
  - `proof::passive` becomes `std::parts::passive`;
  - `proof::regulator` becomes `std::parts::regulator`;
  - `proof::bus` becomes `std::bus`, with `Levels` moved to `std::logic`;
  - `proof::env` becomes `std::env`.
- `Part` and `Board` live in `std::env`, and `Mating` in `std::parts::connector`. The tool finds these three by those paths.
- All six named environments are kept (`Commercial`, `Industrial`, `Automotive`, `AutomotiveGrade0`, `AutomotiveGrade2`, `AutomotiveGrade3`). As today, none asks for a qualification by default: a board states `.qualification &= Qualification::Aec`.
- Each header and socket states its order codes inline (page 07), since one catalog belongs to one part and `header.csv` is shared today.
- `Connector` stays a generic for the contact ratings. The placer and schematic read the built-in `.kind`, not `provides Connector`.
- Board checks: power-up order is a plain `check` over `up_at` (page 14), with no std helper. `HoldUp` becomes a module in `std::checks`.
- Each bus end carries `.levels: Levels own`, as the proof's `I2c` does, and a lone line is a `Logic`. `Spi`, `Uart`, `Swd` and the other buses follow the same pattern.
- How std writes a check:
  - every `warning` and `note` has a name, so it can be accepted;
  - every message names the datasheet or standard it comes from;
  - errors come only from datasheet limits or physics.
- `Board` is the one place that reports a board with no environment. No part repeats it.
- Doc comments carry the sources and stay short. The long explanations go to the guide, not std.
- Each std file gets a test board per definition, and std lints clean (as `tests/standard_library.rs` asks now).
- The porting order:
  1. `env`;
  2. `sources`;
  3. `parts::passive`;
  4. `parts::diode` and `parts::transistor`;
  5. `logic` and `bus`;
  6. `parts::regulator` (buck, then LDO);
  7. `parts::switch` and `parts::logic`;
  8. `parts::connector` and `parts::mechanical`;
  9. `parts::mcu` and `radio`;
  10. `mfg`, last, once `Process` has members.
- Each one-row CSV becomes the order table of its part, with the row's source and LCSC code kept word for word.
