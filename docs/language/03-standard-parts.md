## Standard parts

The standard library, std, is written in the language: every part, every interface and every rule it holds a design to is a definition in `std/` that you can read. This chapter shows how to use its parts on a board, module by module. Chapter _The standard library_ lists every definition with its one-line description, and the spec says what each construct means.

std's parts are generics (page 06 of the spec): `Resistor`, `Capacitor`, `Led` say what a resistor, a capacitor and an LED are, and a part of the library provides each one from a catalog of real rows (`CatalogResistor` from `resistor.csv`, page 08). A design asks for a `Resistor` and states what it needs; netsmith picks the row. The report names the part that provides it (`CatalogResistor`), and the pick lock keeps the row.

The modules:

| Module | What it holds |
|---|---|
| `std::sources` | `Rail`, the supply rail every power pin is on, and `Cell`, a rechargeable cell |
| `std::env` | `Environment` and its grades (`Commercial`, `Industrial`, `Automotive` and the AEC-Q100 grades), and the checks every part and every board are held to against it |
| `std::logic`, `std::bus`, `std::radio` | logic levels; the buses (`I2c`, `Spi`, `Uart`, `Usb2`, `Can`, `Swd`, ...) and their pull-ups and terminations; radios and antennas |
| `std::parts::passive` | resistors, capacitors, inductors, ferrite beads, fuses, crystals, LEDs, thermistors, supercapacitors, switches |
| `std::parts::diode`, `std::parts::transistor` | diodes, Schottky and Zener diodes, TVS diodes; MOSFETs |
| `std::parts::regulator`, `std::parts::switch` | linear and switching regulators, chargers, load switches |
| `std::parts::connector`, `std::parts::mechanical` | headers, sockets, USB-C and other connectors; holes, fiducials, test points, labels and logos |
| `std::parts::logic`, `std::parts::mcu` | logic gates, level translators, microcontrollers |
| `std::mfg::jlcpcb`, `std::mfg::jlcpcb_buildups`, `std::mfg::acme` | the processes boards are made by, and the panel |

### Supplies and load current (`std::sources`)

A `Rail` is two pins, `.pos` and `.neg`, and the voltage between them. A rail that a board states, with a voltage, and that nothing on the board drives is supplied from outside the board (page 07 of the spec, 4.2.7): `.input: Rail { .voltage &= 5V +/- 5% }` is what comes in through the board's power header. A regulator holds its output rail at that rail's `.voltage`, so the rail a module's regulator gives states the voltage it must have.

The currents are the DC analysis's. Each part on a rail draws what its DC statement says (a resistor's `voltage / resistance`, a regulator's input what its output gives and its quiescent current), and each pin's `.current` is what the analysis gives it. A rail of a board or a module carries what the parts on its nets inside draw: it is where current enters the board (page 12, 4.2), so it is not where a board states what it gives out. What leaves the board through a connector is stated on the connector's pins:

```nsm solve
import std::sources::Rail
import std::parts::passive::Capacitor
import std::parts::regulator::LdoIc
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

/// A linear regulator with a capacitor on its input and on its output.
module LdoStage {
    .vin: Rail
    .vout: Rail

    .regulator: LdoIc
    .input_cap: Capacitor { .effective_capacitance >= 1uF }
    .output_cap: Capacitor { .effective_capacitance >= 4.7uF }

    .vin ~ .regulator.vin
    .regulator.vout ~ .vout

    .input_cap.max_voltage >= .vin.voltage * 1.5
    .output_cap.max_voltage >= .vout.voltage * 1.5

    .vin.pos ~> .input_cap ~> .vin.neg
    .vout.pos ~> .output_cap ~> .vout.neg
}

board RegulatorExample {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    /// The input rail is supplied from outside the board.
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN" }

    .stage: LdoStage { .vout.voltage &= 3.3V +/- 5% }

    .output: Rail { .pos.net &= "3V3" }

    .input ~ .stage.vin
    .stage.vout ~ .output

    .power_in: Header1x2
    .power_out: Header1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2
    .output.pos ~ .power_out.p1
    .output.neg ~ .power_out.p2

    /// What the outside world draws from the output, through its header.
    .power_out.p1.current &= 0mA..50mA
    .power_out.p2.current &= -50mA..0mA
    .power_out.p2.current == -.power_out.p1.current
}
```

The header's first pin carries 0 mA to 50 mA out of the board, and its second pin brings the same back: each pin states its range, and the last line ties the two. A pin whose current nothing states carries none. The regulator gives that, and its input draws it and its own quiescent current, so the input header's pins, the regulator's pins and the copper between them are all sized for it. `LdoIc` is a generic too: netsmith picks the regulator whose dropout, current and power hold over the whole range.

A current may be read from the analysis: `.power_in.p1.current &= -.stage.regulator.vin.current` states that the input header carries what the regulator draws, worked out by the analysis (page 07, 4.2.7).

**Peaks, bursts and the rest of a rail.** A rail states more than its voltage when the design knows more. The members marked _own_ are this end's, and each end of a join has its own; the others are shared by every end a join joins.

| Member | What it says |
|---|---|
| `.peak` | the highest voltage the rail reaches, transients included (a clamp's voltage, a load dump); at least the highest of `.voltage`, and that by default |
| `.reverse_peak` | the highest voltage the wrong way round, as a positive number: the first part of a chain from the rail that has a reverse rating is held to it |
| `.peak_current` (own) | the most this end draws at an instant, an inrush or a burst |
| `.max_peak_current` | the most the source behind the rail gives at an instant; an end's `.peak_current` may not pass it |
| `.burst`, `.duty` (own) | how long one burst lasts, and the share of the time spent in bursts; an end that bursts states `.current` as its average, which cannot be less than its bursts' share |
| `.rms_current` (own) | the heating current, which sizes copper for heat; never above the current, or above the peak for an end that bursts |
| `.voltage_floor` | the least the rail may fall to while the regulator behind it is in dropout |
| `.charge_time_limit` | the longest a charge of the storage on the rail may take; the charger on the rail is held to it |
| `.isolated` | `"none"`, or what keeps this rail's ground apart from the board's other grounds; a rail that states it states its own `.neg.net` |

An end that asks for more than its source gives is an error at the line that states it:

```nsm fails
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Burst {
    .process: TwoLayer
    .supply: Rail {
        .voltage &= 5V +/- 5%
        .pos.net &= "VCC"
        .max_peak_current &= 100mA
        .peak_current &= 300mA
    }

    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

```text
main.nsm:7:6: error: no provider of TwoLayer works for .process: every provider fails because .supply.peak_current must be at most .supply.max_peak_current, but 300mA can be above 100mA [06-no-provider]
```

**A cell.** `Cell` is a rechargeable cell, a source whose terminals are a rail: its chemistry, capacity, internal resistance, temperature windows, float voltage and charge current are its datasheet's, from its row. std's `cell` catalog has no row yet, since no cell has a recorded source, so a project that uses one adds its rows in `catalogs/cell.csv`. A charger on the cell's rail (`std::parts::regulator::Charger`) is held to the cell's float voltage, thermistor window and charge current.

### Resistors and LEDs (`std::parts::passive`)

A `Resistor` is its row's resistance, with its tolerance, and its power rating, `.max_power`. Its DC statement makes it Ohm's law (page 07), so its `.current` and its `.drop` are what the DC analysis gives, over the ranges of everything around it: the supply's voltage, the other parts' values within their tolerances. Every row is judged at that worst case, `.drop * .current <= .max_power`, so netsmith picks a resistor that is big enough as well as one of the right value; a design that needs more says so with the rating or the package, `.r.max_power >= 250mW`. A resistor that dissipates over half its rating is a warning (`power_margin`).

An `Led` is its row's colour (`.color &= Color::Red`), forward voltage and, where the row records it, the most continuous current its datasheet allows, `.max_forward_current`: a check holds `.current` to it. In a chain (page 05), the LED's current is the chain's, so `.led.current &= 5mA..15mA` is a window the current must stay in for every resistor netsmith tries, as the tutorial's board shows.

### Capacitors: marked value, effective capacitance and bias (`std::parts::passive`)

A capacitor's `.capacitance` is its marked value, with its tolerance: what its row says. What a circuit can count on is less. A ceramic capacitor loses capacitance under DC bias, by its maker's curve (the row's `bias_ratio`, a ratio over the voltage across it), and the tolerance takes its share. `.effective_capacitance` is what is left: the marked value, at its worst end, times what the curve leaves at the voltage across the part. A row with no curve keeps none that can be counted on, so a design that asks for some never picks it.

So a design states what it needs as effective capacitance, and netsmith picks a row that keeps it on the rail it is on:

```nsm solve
import std::sources::Rail
import std::parts::passive::Capacitor
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Decoupled {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    /// At least 1 uF left at 5 V, with a rating of one and a half times the rail.
    .bulk: Capacitor { .effective_capacitance >= 1uF }
    .bulk.max_voltage >= .supply.voltage * 1.5
    .supply.pos ~> .bulk ~> .supply.neg

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
}
```

The capacitor's `.bias` is the voltage across it, `voltage(.a, .b)`, which the DC analysis gives (page 10): a capacitor across a rail has the rail's voltage. `abs(.bias) <= .max_voltage` always holds, and a capacitor that sees more than two thirds of its rating is a warning (`voltage_margin`, a check of `Capacitor`), so the line `.max_voltage >= .supply.voltage * 1.5` above is what keeps the pick clear of it.

**Dielectric and package.** `.dielectric` is a ceramic's class (`Dielectric::X5R`, `X7R`, `C0G`, ...), and its temperature range is the part's when the row states none. A design that needs a stable value states the class, `.dielectric &= Dielectric::C0G`, and one that has room for a larger part states its package, `.package &= "0805"`: a larger package of the same value usually keeps more of it under bias.

**At the end of its life.** On a board whose environment says `.life &= Life::End` (below), a capacitor keeps the share of its capacitance its maker's endurance test states (`.capacitance_at_end_of_life`), and its ESR grows by `.esr_growth`. A row that states neither is judged as losing nothing, with a note.

**Several in parallel.** A bank is a group (page 02): `.bulk: 1..8 x Capacitor`, and what the bank holds is an aggregate over it (page 10), `sum(c in .bulk: c.effective_capacitance) >= 47uF`. netsmith takes the fewest members that hold.

### Diodes (`std::parts::diode`)

std has five kinds of diode, each a generic with one provider that reads its catalog: `Diode` (rectifier and switching diodes, `diode.csv`), `Schottky`, `Zener`, `Tvs` and `TvsBidirectional`. The pads are KiCad's, cathode 1 and anode 2, as for `Led`.

**In a chain.** A `Diode` or a `Schottky` conducts from anode to cathode in a `~>` chain: it drops its `.forward_voltage`, the datasheet's maximum at the rated current, and carries the chain's current, which is held to `.max_forward_current`. Its `.bias` is the voltage the other way, cathode against anode, from the DC analysis, and is held to `.max_reverse_voltage`: a diode joined across a rail with its cathode on `.pos` blocks the whole rail and is rated for it. A `Schottky` has the same members and rules. It is a generic of its own because a design says which one it needs: a Schottky for the low drop of a reverse-polarity diode.

**A supply wired the wrong way round.** A rail that may be reversed states how far, as a positive number: `.reverse_peak &= 30V`. The first part of a chain from it that has a reverse rating (a `Diode`, a `Schottky`, a `Tvs`) meets the reversed supply and is held to it, and what is behind that part is protected by it. A unidirectional TVS diode first in such a chain would conduct the reversed supply, so a TVS diode on an input like this goes behind the blocking diode:

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::diode::{Schottky, Tvs}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Protected {
    .process: TwoLayer
    /// A 12 V input that may be wired the wrong way round.
    .supply: Rail { .voltage &= 12V +/- 10%; .reverse_peak &= 30V; .pos.net &= "VIN" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    /// Blocks the reversed supply, so nothing behind it sees it.
    .blocking: Schottky
    /// Clamps a surge under what the parts behind it survive.
    .clamp: Tvs { .protected_limit &= 60V }
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor

    .supply.pos ~> .blocking ~> .clamp ~> .supply.neg
    .blocking.cathode ~> .r1 ~> .led ~> .supply.neg
}
```

The Schottky is picked to block 30 V, and the TVS diode behind it is not held to the reversed supply. Without the Schottky, the TVS diode is first in the chain from `.supply`, and the board is refused:

```nsm fails
import std::sources::Rail
import std::parts::diode::Tvs
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Unprotected {
    .process: TwoLayer
    .supply: Rail { .voltage &= 12V +/- 10%; .reverse_peak &= 30V; .pos.net &= "VIN" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .clamp: Tvs { .protected_limit &= 60V }
    .supply.pos ~> .clamp ~> .supply.neg
}
```

```text
main.nsm:7:6: error: no provider of TwoLayer works for .process: the nearest, JlcTwoLayer1oz, fails because Unprotected.clamp is a unidirectional TVS diode first in a chain from a rail that reaches 30V the wrong way round, so it conducts the reversed supply (ADR 0091): put a blocking diode in front of it, or use a TvsBidirectional; JlcTwoLayer2oz fails because Unprotected.clamp is a unidirectional TVS diode first in a chain from a rail that reaches 30V the wrong way round, so it conducts the reversed supply (ADR 0091): put a blocking diode in front of it, or use a TvsBidirectional [06-no-provider]
```

**Behind a fuse.** A diode behind a `Fuse` in its chain carries what the fuse lets through before it opens, the least `.limit_current` of the fuses in front of it, and is rated for that, not only for the load's current. A fuse behind the diode gives it nothing.

**TVS diodes.** A `Tvs` carries nothing at DC: across a rail, cathode on the protected line and anode on ground, it stands off the rail (`.bias <= .standoff_voltage`) and clamps a transient to `.clamping_voltage`. A design states the lowest absolute maximum of what is behind it, `.protected_limit`, and the clamp is held to it. `.breakdown_voltage`, the minimum breakdown voltage, is recorded by few rows: a design that needs a margin from its line's peak states `.clamp.breakdown_voltage >= .supply.peak * 1.1`, and is offered only the rows that record one. A `TvsBidirectional` has the same members and two pins, `.a1` and `.a2`, and works either way round: it is for a line that swings both ways or may be wired backwards (a power input, a CAN or LIN line), and a rail's reverse peak is not held against it.

**Zener diodes.** A `Zener` is used in its reverse direction: it conducts from cathode to anode above `.zener_voltage`, the datasheet's range at `.test_current`. The DC analysis has no element for a diode in breakdown, so a Zener is in no chain: a board joins its pins with `~` and states its current where it needs one. Across a rail, cathode on `.pos`, it is held to its power rating, and to not conducting for sure: the least voltage across it is at most its greatest breakdown. A design that uses it as a clamp says that the rail stays below the breakdown, `.z.bias <= .z.zener_voltage`.

Over the board's temperatures its breakdown moves by the datasheet's `.temperature_coefficient`, and `.voltage_over_temperature` is the breakdown at its worst over the environment's range (the high end at the hot end, the low end at the cold end). The coefficient is a typical figure, not a bound, so a design keeps its own margin:

```nsm solve
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::diode::Zener
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer
import std::env::Industrial

board Clamped {
    .process: TwoLayer
    .environment: Industrial
    .supply: Rail { .voltage &= 12V +/- 5%; .pos.net &= "VIN" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .z: Zener { .zener_voltage &= 13V..16V }
    .z.cathode ~ .supply.pos
    .z.anode ~ .supply.neg
    .load: Resistor { .resistance &= 10kohm +/- 1% }
    .supply.pos ~> .load ~> .supply.neg

    check .z.voltage_over_temperature <= 17V
        else error "the clamp reaches {.z.voltage_over_temperature} at -40 C to 85 C"
}
```

`.temperature_shift`, the board's temperatures less the datasheet's 25 C, is what the coefficient is multiplied by; a board states it to judge another range than its environment's.

### Transistors (`std::parts::transistor`)

`NMosfet` and `PMosfet` are enhancement MOSFETs, each a generic with a catalog (`n_mosfet.csv`, `p_mosfet.csv`). Their pins are `.gate`, an input, `.source` and `.drain`, and every voltage and current of theirs is a magnitude, so the two are held by the same rules. They are two generics because the current runs the other way in a chain: a low-side N-channel switch is entered at its drain, a high-side P-channel switch at its source.

The DC statement makes the part off, or on with its `.on_resistance` from drain to source, by the voltage on its gate. What the part is put through, only the design knows, so it states it:

- `.drain_source_voltage`, the voltage the channel blocks while it is off, held to `.max_drain_source_voltage`;
- `.gate_source_voltage`, the voltage the gate is driven to while it is on, held to `.max_gate_source_voltage`, and to at least `.gate_threshold`, the datasheet's range, so the channel is on in the worst case.

The current is the DC analysis's, held to `.max_drain_current`. `.on_resistance` is the datasheet's guarantee at one drive, `.on_resistance_vgs`, the test condition of its table, and a smaller drive gives a larger resistance than the guarantee: so the drive must be at least that voltage, and a check refuses a part driven below it. The 2N7002 is guaranteed at 5 V and the AO3400A at 2.5 V, so a gate driven from 3.3 V logic gets the AO3400A:

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::transistor::NMosfet
import std::parts::connector::Header1x4
import std::mfg::jlcpcb::TwoLayer

board LowSide {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    /// The logic that drives the gate.
    .logic: Rail { .voltage &= 3.3V +/- 3%; .pos.net &= "LOGIC" }
    .logic.neg ~ .supply.neg

    .power_in: Header1x4
    .supply.pos ~ .power_in.p1
    .logic.pos ~ .power_in.p2
    .supply.neg ~ .power_in.p3
    unused .power_in.p4

    .q: NMosfet
    .q.gate ~ .logic.pos
    .q.gate_source_voltage == .logic.voltage
    .q.drain_source_voltage == .supply.voltage

    .led: Led
    .r1: Resistor { .resistance &= 330ohm +/- 1% }
    .supply.pos ~> .r1 ~> .led ~> .q ~> .supply.neg
}
```

Held to the 2N7002 (`.q: NMosfet { .mpn &= "2N7002" }`), the same board is refused:

```nsm fails
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::transistor::NMosfet
import std::parts::connector::Header1x4
import std::mfg::jlcpcb::TwoLayer

board LowSide {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .logic: Rail { .voltage &= 3.3V +/- 3%; .pos.net &= "LOGIC" }
    .logic.neg ~ .supply.neg

    .power_in: Header1x4
    .supply.pos ~ .power_in.p1
    .logic.pos ~ .power_in.p2
    .supply.neg ~ .power_in.p3
    unused .power_in.p4

    .q: NMosfet { .mpn &= "2N7002" }
    .q.gate ~ .logic.pos
    .q.gate_source_voltage == .logic.voltage
    .q.drain_source_voltage == .supply.voltage

    .led: Led
    .r1: Resistor { .resistance &= 330ohm +/- 1% }
    .supply.pos ~> .r1 ~> .led ~> .q ~> .supply.neg
}
```

```text
main.nsm:8:6: error: no provider of TwoLayer works for .process: the nearest, JlcTwoLayer1oz, fails because no row of n_mosfet fits .q: the nearest, 2N7002, fails because its check fails: LowSide.q is driven at .q.gate_source_voltage, under the .q.on_resistance_vgs its datasheet guarantees its .q.on_resistance at (ADR 0092); AO3400A fails because .q.mpn is "AO3400A" in this row, and the board states "2N7002"; JlcTwoLayer2oz fails because no row of n_mosfet fits .q: the nearest, 2N7002, fails because its check fails: LowSide.q is driven at .q.gate_source_voltage, under the .q.on_resistance_vgs its datasheet guarantees its .q.on_resistance at (ADR 0092); AO3400A fails because .q.mpn is "AO3400A" in this row, and the board states "2N7002" [06-no-provider]
```

A row that records no `.on_resistance_vgs` is offered all the same, with the check not evaluated for it; a design that wants the check states a bound, `.q.on_resistance_vgs <= 3V`, and is offered only the rows that record one.

A `PMosfet` is the same with the signs of a high-side switch: its source on the supply, its drain on the load, and `.gate_source_voltage` the magnitude of a gate driven below its source. `std::parts::switch::PmosLoadSwitch` (below) is one wired as a load switch. `.body_diode_voltage` records the body diode's drop for a design that needs it, but nothing reads it yet: the DC statement has no body diode. std has no bipolar transistor; a project that needs one writes its own part, which is a boundary (page 07, 4.2.4).

### Regulators (`std::parts::regulator`)

A regulator comes in three shapes, one for each thing a design may want to say:

| Shape | What it is | Example |
|---|---|---|
| a generic for the stage | any regulator of its kind, for a board that does not name the IC | `BuckConverter`, `LinearRegulator` |
| a module of the datasheet's circuit | the IC and what its application circuit puts around it | `Buck<Ic>`, `Ldo<Ic>` |
| a generic for the IC | what the module needs of a chip; each real IC is a part that provides it | `BuckIc`, `LdoIc` |

Each stage has `.vin` and `.vout`, two rails that share a ground. Its DC statement holds its output rail at that rail's `.voltage` and draws from its input what its output gives, so a stage states the voltage it makes, `.vout.voltage &= 3.3V +/- 5%`, and the DC analysis gives every current behind it.

**Switching regulators.** `.reg: BuckConverter { .vout.voltage &= 3.3V +/- 5% }` asks for any buck converter: its provider is `Buck<Ic>`, a candidate for each part in scope that provides `BuckIc`, and netsmith takes the first that holds. std's ICs are the LMR16006Y (4 V to 60 V, 0.6 A), the RT8059 (2.8 V to 5.5 V, 1 A), the TPS54202 (4.5 V to 28 V, 2 A) and the LT8641 (3 V to 65 V, 3.5 A), each with its datasheet's numbers and the parts its own circuit needs in its `support` section (the LMR16006Y's catch diode and bootstrap capacitor). The output's tolerance must leave room for the IC's reference and the divider: std's ICs are good to 2 % or 2.5 %, so 5 % holds for each and 3 % for none. A board that names the IC writes `Buck<Tps54202>`:

```nsm solve
import std::sources::Rail
import std::parts::regulator::{Buck, Tps54202}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board TwelveToThree {
    .process: TwoLayer
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .output: Rail { .pos.net &= "3V3" }

    .reg: Buck<Tps54202> { .vout.voltage &= 3.3V +/- 5% }
    .input ~ .reg.vin
    .reg.vout ~ .output

    .power_in: Header1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2

    .power_out: Header1x2
    .output.pos ~ .power_out.p1
    .output.neg ~ .power_out.p2
    /// What the outside world draws from the output.
    .power_out.p1.current &= 0mA..500mA
    .power_out.p2.current &= -500mA..0mA
    .power_out.p2.current == -.power_out.p1.current
}
```

`Buck` picks the inductor, the two resistors of the feedback divider and the fewest capacitors in parallel on each side, from one to eight, whose effective capacitance meets the IC's figure. It holds the input to the IC's range, the load to its output current, the inductor to the IC's least inductance and its saturation current to the load and half the ripple, and every capacitor to its rail's peak. It works out what a board may read or bound:

| Member | What it is |
|---|---|
| `.ripple` | the inductor's peak-to-peak ripple current |
| `.output_ripple` | the output's peak-to-peak ripple voltage, a closed-form estimate from the capacitance and the ESR; optimistic in burst mode and for a stepping load |
| `.on_time`, `.off_time` | the high-side switch's time on and off in a period; past either of the IC's minimums the IC lowers its frequency, and the stage is refused |
| `.dropout` | the headroom of the input over the output at the load, for an IC that states its high-side switch's resistance |
| `.soft_start_time` | the output's rise at start-up, the IC's own; a board bounds it, `.reg.soft_start_time <= 5ms` |

A board reaches inside the stage to narrow a part: `.reg.inductor.package &= "1210"`, `.reg.divider.current_range &= 50uA..200uA`, `.reg.output_ripple <= 30mV`. The divider is `FeedbackDivider`, two resistors that set the output from the IC's reference, `vout = vref * (1 + rtop / rbottom)`; its current is the IC's recommended range, or 10 uA to 1 mA. The loop's stability is not modelled. There is no buck-boost generic yet: a project writes its buck-boost IC as a part with its own DC statement.

**Linear regulators and dropout.** `LinearRegulator` is any linear stage, and `Ldo<Ic>` its provider: the IC and a capacitor on each side, each with the effective capacitance the IC's datasheet asks for. std's catalog `ldo.csv` has fixed-output LDOs whose pads are ground 1, output 2 and input 3, read by `CatalogLdo`. An LDO needs its input above its output by its `.dropout`, the datasheet's maximum at its rated current, and it holds its own heat, `(vin - vout) * iout + vin * quiescent <= .max_power`. An input that leaves too little headroom is refused at the stage:

```nsm fails
import std::sources::Rail
import std::parts::regulator::LinearRegulator
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Headroom {
    .process: TwoLayer
    /// A single lithium cell, too close to 3.3 V for the LDO's dropout.
    .input: Rail { .voltage &= 3.6V +/- 5%; .pos.net &= "VBAT" }

    .reg: LinearRegulator { .vout.voltage &= 3.3V +/- 5% }
    .input ~ .reg.vin

    .power_in: Header1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2
}
```

```text
main.nsm:7:6: error: no provider of TwoLayer works for .process: the nearest, JlcTwoLayer1oz, fails because no row of ldo fits .reg.ic: the nearest, XC6206P332MR-G, fails because .reg.ic.vin.voltage must be at least min(.reg.ic.vout.voltage) + .reg.ic.dropout, but 3.42V can be below 3.815V; JlcTwoLayer2oz fails because no row of ldo fits .reg.ic: the nearest, XC6206P332MR-G, fails because .reg.ic.vin.voltage must be at least min(.reg.ic.vout.voltage) + .reg.ic.dropout, but 3.42V can be below 3.815V [06-no-provider]
```

A rail whose regulator may be in dropout states the least it may fall to, `.vout.voltage_floor`, and the loads on it are judged from there.

**Enable, and the order the rails come up in.** A stage's `.enable` says how its IC's enable pin is driven: `Enable::Tied` (the default) runs the stage whenever its input is up, as the IC's datasheet keeps it on (joined to the input, or left open for an IC that pulls it up inside, `AlwaysOn::Float`); `Enable::External` gives the stage a `.control` pin that the board drives, and is refused for an IC with no enable pin. A stage starts when its input is up and its enable crosses the IC's `.enable_threshold`, waits the IC's `.enable_delay` and rises over its `.soft_start_time`. Page 14 of the spec asks when a rail is up with `up_at`, and a power-up order is a check over it. Here a project's own LDO, invented, with an enable pin, makes a 1.8 V rail that must come up after the 3.3 V one:

```nsm solve
import std::sources::Rail
import std::parts::regulator::{CatalogLdo, Enable, Ldo, LdoIc}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

/// Invented: a 1.8 V LDO with an enable pin.
part DemoLdo18 provides LdoIc {
    .vout.voltage &= 1.8V +/- 2%
    .dropout &= 0.25V
    .max_current &= 300mA
    .max_power &= 0.4W
    .enable_threshold &= 0.9V..1.2V
    .enable_delay &= 50us..150us
    .soft_start_time &= 200us..500us

    pins {
        .vin.pos  power   "IN"  "1"
        .vin.neg  power   "GND" "2"
        .en       input   "EN"  "3"
        .nc       passive "NC"  "4" may_float
        .vout.pos power   "OUT" "5"
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-LDO-18" "Invented" "SOT-23-5" source "invented for the guide"
    }
}

board Sequenced {
    .process: TwoLayer
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN" }

    .main: Ldo<CatalogLdo>
    .core: Ldo<DemoLdo18> { .enable &= Enable::External }
    .input ~ .main.vin
    .input ~ .core.vin
    /// The core's LDO starts when the 3.3 V rail crosses its threshold.
    .core.control ~ .main.vout.pos

    .power_in: Header1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2

    check min(up_at(.core.vout.pos)) >= max(up_at(.main.vout.pos))
        else error "1.8 V must come up after 3.3 V: 3.3 V is up by {max(up_at(.main.vout.pos))}, 1.8 V from {min(up_at(.core.vout.pos))}"
}
```

A time the engine cannot know is not given, and a check that reads it is not evaluated, with the reason: an IC that states no soft-start, or an enable a microcontroller's pin drives (its time is the firmware's).

**Chargers.** `Charger` is a charger IC for one rechargeable cell: it takes power from `.vin` and charges the cell on `.out`, joined to the cell's terminals. std has no charger part and no cell row, so a project writes the charger it buys as a part that provides `Charger`, and adds its cell's row to std's `cell` catalog. Every cell on `.out` is held to the charger: the float voltage within the cell's, the thermistor window within its charge temperatures, the charge current at most its largest. A rail that states `.charge_time_limit` has the charge time judged too: the cells' capacity and the charge of the capacitance across the rail, at the least charge current, from empty. The charger's own heat, its preconditioning and the constant-voltage tail of a charge are not modelled.

```csv file=catalogs/cell.csv set=charger
mpn,manufacturer,chemistry,capacity,internal_resistance,charge_temperature,discharge_temperature,float_voltage,max_charge_current,package,discharge_peak_current,temp_min,temp_max,qualification,source,lcsc,lcsc_class
DEMO-CELL-1000,Invented,LiIon,3.6kC,0.1ohm,0degC..45degC,-20degC..60degC,4.2V +/- 50mV,0.5A,JST_PH_S2B-PH-K_1x02_P2.00mm_Horizontal,,-20degC,60degC,,invented for the guide,,
```

```nsm solve catalogs=charger
import std::sources::{Cell, Rail}
import std::parts::regulator::Charger
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

/// Invented: a linear charger for one lithium-ion cell.
part DemoCharger provides Charger {
    .float_voltage &= 4.2V +/- 1%
    .charge_current &= 450mA..500mA
    .thermistor_window &= 0degC..45degC

    pins {
        .vin.pos power "VIN" "1"
        .vin.neg power "GND" "2"
        .out.pos power "BAT" "3"
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-CHARGER" "Invented" "SOT-23" source "invented for the guide"
    }
}

board Charging {
    .process: TwoLayer
    .usb: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VBUS" }

    .power_in: Header1x2
    .usb.pos ~ .power_in.p1
    .usb.neg ~ .power_in.p2

    .charger: DemoCharger
    .battery: Cell { .terminals.voltage &= 3V..4.2V }
    .usb ~ .charger.vin
    .charger.out ~ .battery.terminals
    /// A full charge within three hours.
    .battery.terminals.charge_time_limit &= ..10.8ks
}
```

### Load switches (`std::parts::switch`)

A load switch passes its input rail, `.in`, to its output rail, `.out`, while its enable turns it on. It is a converter between two rails, as a regulator is: the loads on the output are drawn from the input, and the output is the input less the drop across the switch's on resistance, both worked out by the DC analysis. A push button or any other contact is not this: it is `std::parts::passive::Switch`, which a chain passes through.

`LoadSwitch` is the generic of a load switch IC, on while its `.enable` is high, and std has no part that provides it: a project writes the IC it buys, with its pin table, its datasheet's numbers and its order codes. It is held to its largest current, steadily and at an instant (`.max_current` is the most its output may give), and its `.enable_threshold`, `.enable_delay` and `.soft_start_time` time its output as a regulator's do. A feature that only some order codes have (a quick output discharge) is a `Bool` column of its order table, which a board narrows, `.sw.quick_discharge &= true`.

```nsm solve
import std::sources::Rail
import std::parts::switch::LoadSwitch
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

/// Invented: a 2 A load switch IC.
part DemoSwitch provides LoadSwitch {
    .on_resistance &= 0mohm..60mohm
    .max_current &= 2A
    .enable_threshold &= 0.4V..1.2V

    pins {
        .in.pos  power   "IN"  "1"
        .in.neg  power   "GND" "2"
        .enable  input   "EN"  "3"
        .out.pos power   "OUT" "4"
        .nc      passive "NC"  "5" may_float
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-LSW-2A" "Invented" "SOT-23-5" source "invented for the guide"
    }
}

board Switched {
    .process: TwoLayer
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN" }
    .output: Rail { .pos.net &= "VSW" }

    .sw: DemoSwitch
    .input ~ .sw.in
    .sw.out ~ .output
    /// The switch is on whenever the input is.
    .sw.enable ~ .input.pos

    .power_in: Header1x2
    .input.pos ~ .power_in.p1
    .input.neg ~ .power_in.p2

    .power_out: Header1x2
    .output.pos ~ .power_out.p1
    .output.neg ~ .power_out.p2
    .power_out.p1.current &= 0mA..500mA
    .power_out.p2.current &= -500mA..0mA
    .power_out.p2.current == -.power_out.p1.current
}
```

`PmosLoadSwitch` is a P-channel MOSFET wired as one: its source on the input, its drain on the output and its gate the `.enable` pin, low to turn it on. netsmith picks the MOSFET from the `p_mosfet` catalog, driven at the input's voltage and blocking it, and a board narrows it from outside, `.sw.q.max_drain_current >= 2A`. The board puts the pull-up that holds the gate at the input while the host lets go (a resistor from `.enable` to the input's `pos`), and a level shifter where the host's high is below the input.

Two things the DC analysis does not do yet: a load switch is on whatever is on its enable (the enable only times its output), and its `.quiescent_current` is not added to what its input draws.

### Connectors (`std::parts::connector`)

Every connector provides the generic `Connector`, which says it is one: its `.kind` is `PartKind::Connector`, which the placer and the schematic read, and its designator starts with `J`. A project's own connector provides it too, `part MolexPicoBlade provides Connector { ... }`.

**Headers and sockets.** There is one part for each size: single-row headers of 2, 4, 8 and 10 pins (`Header1x2` to `Header1x10`), the sockets of the same sizes (`Socket1x2` to `Socket1x10`), and `Header2x3`, `Header2x5` and `Header2x10`. Pin N is `pN`, on pad N, whatever the rows are. Each has its order code inline, with its contacts' rating, `.mating.pin_current`, from the maker's drawing. A header is where a board's wires attach, and what the wires carry is the board's to state on its pins, as the supplies section shows (`.power_out.p1.current &= 0mA..50mA`); a pin whose current nothing states carries none. Each pin is held to the rating:

```nsm fails
import std::sources::Rail
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Overloaded {
    .process: TwoLayer
    .supply: Rail { .voltage &= 12V +/- 5%; .pos.net &= "VIN" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    /// Wires that carry far more than a 2.54 mm contact takes.
    .power_out: Header1x2
    .supply.pos ~ .power_out.p1
    .supply.neg ~ .power_out.p2
    .power_out.p1.current &= 0A..50A
    .power_out.p2.current &= -50A..0A
    .power_out.p2.current == -.power_out.p1.current
}
```

```text
main.nsm:6:6: error: no provider of TwoLayer works for .process: the nearest, JlcTwoLayer1oz, fails because no order code of Header1x2 fits: the nearest, PH2.54-1X2P-H25, fails because its check fails: Overloaded.power_out: .power_out.p1 carries abs(.power_out.p1.current), over the .power_out.mating.pin_current its datasheet rates a contact for (ADR 0040); JlcTwoLayer2oz fails because no order code of Header1x2 fits: the nearest, PH2.54-1X2P-H25, fails because its check fails: Overloaded.power_out: .power_out.p1 carries abs(.power_out.p1.current), over the .power_out.mating.pin_current its datasheet rates a contact for (ADR 0040) [06-no-provider]
```

**Mates.** A connector that another meets contact for contact provides `MatingConnector`, and its `.mating` says how: its kind (`MateKind::PinHeader`, `SolderedPin`, `Castellated`, `LandGrid`), its gender (a header mates with a socket, a module with its host), its pitch, rows and contacts, its seat (how far above its board the partner rests) and its keying. A system mates two connectors by joining their `.mating`: contact N of one is contact N of the other, and the DC analysis joins the two boards' nets through the contacts, so a card's rail that states no voltage takes the carrier's, and each contact's pin carries the current through it.

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::{Header1x2, Header1x4, Socket1x4}
import std::mfg::jlcpcb::TwoLayer

board Carrier {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "5V" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    /// The socket a card plugs into.
    .slot: Socket1x4
    .supply.pos ~ .slot.p1
    .supply.neg ~ .slot.p2
    unused .slot.p3
    unused .slot.p4
}

board Card {
    .process: TwoLayer
    /// The card's supply, which the carrier gives through the mate.
    .supply: Rail { .pos.net &= "5V_CARD" }

    .j1: Header1x4
    .supply.pos ~ .j1.p1
    .supply.neg ~ .j1.p2
    unused .j1.p3
    unused .j1.p4

    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}

system Stack {
    .carrier: Carrier
    .card: Card

    .carrier.slot.mating ~ .card.j1.mating
}
```

A stack-through connector, a socket on one face and long pins on the other, has `.mating.gender &= Gender::StackThrough` and mates on each face, so three boards or more can stack on it; std has none, so a project writes its own. Not checked yet: a mate that joins only some of a connector's contacts (a 1x8 header in a 1x10 socket), what each contact carries on its two boards (a ground against a supply, two outputs), and a mate that also fits turned end for end.

**Other connectors.** std knows the pins and the footprint of these, and no maker's part number, so each catalog has no row and a project adds the part it buys (`catalogs/coax.csv`), with its source:

| Part | What it is |
|---|---|
| `Coax` | an SMA jack in the Amphenol 132134 footprint: `.signal` and `.shield`, with `.impedance` and `.max_frequency` from its row |
| `UsbCPower` | a power-only USB Type-C receptacle: `.vbus`, the supply it gives, and `.cc1`, `.cc2` and the shell |
| `UsbC2` | a USB 2.0 Type-C receptacle, its `.usb` a `Usb2` port that passes the bus through |
| `UsbCSink` | a module: `UsbCReceptacle16P` with the 5.1 kohm pull-down on each CC pin that tells a host to supply VBUS |
| `UsbCSinkReceptacle`, `UsbCSourceReceptacle`, `UsbCDualRoleReceptacle` | the generics of a receptacle that takes power, gives it, or does both, for a project's own receptacle |
| `Obd2M` | an OBD-II plug: `.vbatt`, the vehicle's supply, and the J1962 pins |
| `ProgrammingPads6` | six pads for a Tag-Connect TC2030-NL cable: no part is bought or fitted |

A receptacle that gives a supply (`UsbCPower`, `UsbCSink`, `Obd2M`) is a source: it holds its rail at the `.voltage` the board states, as a board's own supply rail is, and the currents behind it are the DC analysis's.

### Mechanical parts (`std::parts::mechanical`)

What is on the board and not in the circuit: the board makes each one itself and nobody buys or fits it, so each has no order code, is on no bill of materials and no placement file, and has no body (`.height &= 0mm`).

| Part | What it is |
|---|---|
| `MountingHole` | a drill with no copper and no pins; `.head_diameter`, where the board states it, keeps parts, tracks and pours out of the screw head's circle |
| `PlatedHole` | a plated hole whose one pin `p1` a screw bonds to a net, or that floats |
| `Fiducial` | a bare copper mark the pick-and-place machine finds the board by |
| `TestPoint` | one pad on a net for a probe; its pin `p1` must be joined |
| `Label` | a line of `.text` on the silkscreen |
| `Logo` | a drawing from an SVG or DXF file of the project, on the silkscreen or in copper, `.size` across |

A hole's package is its drill: `"M3"` (3.2 mm, the default) or `"M2"`, or a drill of any size, `"2.375mm drill"` (`"4.5mm plated drill"` for a plated hole), whose footprint netsmith draws. A test point is 1.5 mm across unless the board states `"D1.0mm"` or `"D2.0mm"`. The placer puts the holes and the fiducials in the corners of a fixed outline.

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::parts::mechanical::{Fiducial, Label, MountingHole, TestPoint}
import std::mfg::jlcpcb::TwoLayer

board Mounted {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .supply.pos ~> .r1 ~> .led ~> .supply.neg

    /// Four M3 holes, one in each corner.
    .holes: 4 x MountingHole
    .fiducials: 2 x Fiducial
    .tp_vcc: TestPoint
    .tp_vcc.p1 ~ .supply.pos
    .revision: Label { .text &= "rev A" }
}
```

### Logic levels (`std::logic`, `std::parts::logic`)

A logic pin's levels are four voltages, relative to its reference rail's `neg`, as its datasheet gives them: `vih`, the lowest an input reads as high; `vil`, the highest it reads as low; `voh`, the lowest an output drives a high to; and `vol`, the highest it drives a low to, each at the load the datasheet names. A part states those it has. Two interfaces hold them:

- `Logic` is a lone line with its own levels: `.line`, `.reference` and the four voltages. A join of two `Logic` ends joins their lines and their references and leaves each end's levels alone, since a driver's `voh` and a receiver's `vih` are two parts' figures. A driver and a receiver on different supplies are joined line to line, `.a.line ~ .b.line`.
- `Levels` is the levels of the lines of one bus end, stated once for the bus (`.spi.levels.reference ~ .vdd`, `.spi.levels.vih &= 0.7 * .vdd.voltage`); every bus end but `Usb2`'s and `Can`'s has one, as the next section shows.

`Logic`'s check is that a line that reads its level settles where it reads one: the voltage the DC analysis gives the line, each driver on it low or high at its own supply, is at most `vil` or at least `vih`. A pin's absolute limits are not levels: they are in its pin row, `abs_min -0.5V abs_max 6.5V from .vcc.neg`, and are judged against the voltage of its net.

`Sn74lvc1g04` is TI's single inverter, modelled for a supply of 3 V to 3.6 V, the row of its datasheet that gives its input thresholds: a supply outside it is refused. Its input `.a` reads 2 V as high and 0.8 V as low, and its output `.y` drives to within 0.1 V of each rail at a light load. Here its input is strapped to the supply, and its output drives an LED:

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::logic::Sn74lvc1g04
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Inverted {
    .process: TwoLayer
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .u: Sn74lvc1g04 { .vcc.current &= 10uA }
    .supply ~ .u.vcc

    /// The input strapped high, so the LED is off until the strap is cut.
    .u.a.line ~ .supply.pos

    .led: Led
    .r1: Resistor { .resistance &= 1kohm +/- 1% }
    .u.y.line ~> .r1 ~> .led ~> .supply.neg
}
```

The datasheet's static supply current, 10 uA at most, is all it gives; what the part draws while it switches depends on the use, so a board states `.vcc.current`. On a 5 V supply the part is outside the row its levels come from, and is refused:

```nsm fails
import std::sources::Rail
import std::parts::logic::Sn74lvc1g04
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board FiveVolt {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "5V" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .u: Sn74lvc1g04 { .vcc.current &= 10uA }
    .supply ~ .u.vcc
    .u.a.line ~ .supply.pos
    unused .u.y.line
}
```

```text
main.nsm:7:6: error: no provider of TwoLayer works for .process: every provider fails because .u.vcc.voltage must be at most 3.6V, but 5.25V can be above 3.6V [06-no-provider]
```

**A level translator.** `LevelTranslator` is a single-supply buffer whose input accepts a lower level than its own supply, so a signal from a 1.8 V part reaches a 3.3 V one. Its input's levels are its thresholds' worst cases (`.vt_plus_max`, `.vt_minus_min`), its supply is held to its recommended range and its absolute maximum (against the rail's `.peak`), and a design states the highest voltage it puts on the input, `.a_peak`, and what it draws from the output, `.output_current`. Its output states no level, since the catalog has no column for one; a design that has the datasheet's pair states it, `.u.y.voh &= .u.vcc.voltage - 0.1V`. std's `level_translator` catalog has no row yet, so a project adds its rows, or its own part provides the generic.

Not checked yet: that every driver's `voh` on a net is at least every receiver's `vih` there, and its `vol` at most their `vil` (the check above judges where the line settles, from the driver's supply, not its `voh`), and a driver that swings to a supply with no pad (`.swing`).

### Buses (`std::bus`)

A bus is an interface whose members are the lines of one serial link, so a part has one member for it and a board joins two ends with one `~`. std has these:

| Bus | Lines | Roles |
|---|---|---|
| `Uart` | `tx`, `rx`, and the flow-control `rts` and `cts`, which a device without flow control has not | `UartRole::Dte`, `Dce` |
| `Spi` | `sclk`, `mosi`, `miso`, and `cs`, each slave's own | `SpiRole::Master`, `Slave` |
| `Qspi` | `sclk`, `cs` and the data lines `io0` to `io3` | `QspiRole::Master`, `Slave` |
| `I2c` | `sda` and `scl`, both open drain | `I2cRole::Controller`, `Target` |
| `Swd` | `swdio`, `swclk`, `swo` and `reset` | `SwdRole::Probe`, `Target` |
| `Usb2` | the pair `dp` and `dm`, and the bus power `vbus`, a rail | `UsbRole::Host`, `Device`, `Passthrough` |
| `Can` | `canh` and `canl` | none: every node is the same |
| `Sim` | the supply `vcc`, `rst`, `clk` and `io` | `SimRole::Host`, `Card` |

**Roles.** A bus end states the role it plays, `.spi.role &= SpiRole::Slave`, and the role gives each line its kind: a master's `mosi` is an output and a slave's an input, and a slave with no `miso` or no `cs` is refused. An end that states no role, such as a connector, keeps the kinds of its pin rows. A UART's lines are named as each end sends and reads, so a `Dte` (a microcontroller, a USB bridge) joins a `Dce` (a modem) with `~`; two DTEs are joined crossed, a pin at a time, `.a.uart.tx ~ .b.uart.rx`.

**Shared values and each end's own.** The clock, the rate and the mode are shared: `~` makes them one value along the bus, the board states the one it runs (`.mcu.spi.frequency &= 8MHz`), and each part bounds it by its datasheet (`.spi.frequency <= 10MHz`), so a part whose bound the board's value breaks is named. The role, the select and the levels are each end's own. Every bus but `Usb2` and `Can` has `.levels: Levels own`, the levels of its lines, which a part states once for the interface.

**Pull-ups and terminations.** `PullUp` and `PullDown` are one resistor from a line to a rail's `pos` or its `neg`, for a reset, an enable, a boot-mode pin or an open-drain output; the board states the resistance. `CanTermination` is the 120 ohm resistor at one end of a CAN bus, rated for the dominant level across it. `I2cPullups` is the two pull-ups of an I2C bus, sized from every end on it, across boards too:

- the rise time, `ln(7/3) * R * C`, is held to the most the bus's clock allows (1000 ns up to 100 kHz, 300 ns up to 400 kHz, 120 ns above), where `C` is every end's `.capacitance` and the traces' estimate the board states, `.trace_capacitance`;
- the weakest driver must hold a line at its `vol` against the pull-up, `R >= (supply - vol) / sink_current`, for each end that states its `.sink_current`;
- every end reads the pull-ups' supply as high and every driver's `vol` as low.

Here an invented controller and an invented sensor share a bus at 400 kHz:

```nsm solve
import std::sources::Rail
import std::bus::{I2c, I2cPullups, I2cRole}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

/// Invented: a controller with an I2C port.
part DemoController {
    .vdd: Rail
    .vdd.current &= 1mA..5mA
    .vdd.neg.current == -.vdd.current
    .i2c: I2c { .role &= I2cRole::Controller }
    .i2c.levels.reference ~ .vdd
    .i2c.levels.vil &= 0.3 * .vdd.voltage
    .i2c.levels.vih &= 0.7 * .vdd.voltage
    .i2c.levels.vol &= 0V..0.4V
    .i2c.capacitance &= 10pF
    .i2c.sink_current &= 3mA

    pins {
        .vdd.pos power         "VDD" "1"
        .vdd.neg power         "GND" "2"
        .i2c.sda bidirectional "SDA" "3"
        .i2c.scl bidirectional "SCL" "4"
        .nc      no_connect    "NC"  "5"
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-CTRL-1" "Invented" "SOT-23-5" source "invented for the guide"
    }
}

/// Invented: a sensor that answers on I2C.
part DemoSensor {
    .vdd: Rail
    .vdd.current &= 0.1mA..1mA
    .vdd.neg.current == -.vdd.current
    .i2c: I2c { .role &= I2cRole::Target }
    .i2c.levels.reference ~ .vdd
    .i2c.levels.vil &= 0.3 * .vdd.voltage
    .i2c.levels.vih &= 0.7 * .vdd.voltage
    .i2c.levels.vol &= 0V..0.4V
    .i2c.capacitance &= 10pF
    .i2c.sink_current &= 3mA

    pins {
        .vdd.pos power      "VDD" "1"
        .vdd.neg power      "GND" "2"
        .i2c.sda open_drain "SDA" "3"
        .i2c.scl input      "SCL" "4"
        .nc      no_connect "NC"  "5"
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-SENSOR-1" "Invented" "SOT-23-5" source "invented for the guide"
    }
}

board Sensing {
    .process: TwoLayer
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .mcu: DemoController
    .sensor: DemoSensor
    .supply ~ .mcu.vdd
    .supply ~ .sensor.vdd

    .bus: I2c { .frequency &= 400kHz }
    .pullups: I2cPullups {
        .resistance &= 4.7kohm +/- 5%
        .trace_capacitance &= 20pF..40pF
    }
    .supply ~ .pullups.supply
    .mcu.i2c ~ .bus
    .sensor.i2c ~ .bus
    .pullups.bus ~ .bus
}
```

The bus's capacitance is the two ends' 20 pF and the traces' 20 pF to 40 pF, so 4.7 kohm rises in at most about 250 ns, inside fast mode's 300 ns. A pull-up too strong for the drivers to pull low is refused: at 1 kohm, a driver that sinks 3 mA leaves the line above its 0.4 V low.

Not checked yet: how many ends of a role a bus may have (one SPI master, one USB host and one device), two pins that both drive one net, and a pin row that disagrees with its end's role. The skew of `Usb2` and `Can` and their lines as differential pairs wait for the layout spec.

### Radios and antennas (`std::radio`)

A radio module is sold with a modular grant (an FCC ID, an ISED number, a RED certificate) that holds only under its maker's conditions: the most gain an antenna may have in each band, the type of antenna it was tested with, often a reference design of the trace to the antenna, a least distance to a person, and limits on other radios beside it. A radio part states them as data: a `Radio` for the grant and a `RadioBand` beside it for each band. An antenna part states an `Antenna` (its `.feed` pin and its `.type`) and an `AntennaBand` for each band it works in. Gains are in dBi, written as a plain number (`2` is 2 dBi).

A board joins the radio's `.rf` pin to the antenna's feed. Both parts here are invented:

```nsm
import std::sources::Rail
import std::radio::{Antenna, AntennaBand, AntennaType, Radio, RadioBand}
import std::mfg::jlcpcb::TwoLayer

/// Invented: a 2.4 GHz radio module with its RF pin on a pad.
part DemoRadio {
    .vdd: Rail
    .radio: Radio {
        .grant &= "FCC ID 2ABCD-EXAMPLE"
        .antenna_type &= AntennaType::Chip
        .exposure_distance &= 200mm
    }
    .wifi: RadioBand { .band &= 2.4GHz..2.4835GHz; .max_antenna_gain &= 2 }

    pins {
        .vdd.pos  power   "VDD" "1"
        .vdd.neg  power   "GND" "2"
        .radio.rf passive "RF"  "3"
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-RADIO-1" "Invented" "LGA-3" source "invented for the guide"
    }
}

/// Invented: a chip antenna for 2.4 GHz.
part DemoAntenna {
    .designator &= "AE"
    .antenna: Antenna { .type &= AntennaType::Chip }
    .wifi: AntennaBand { .band &= 2.4GHz..2.5GHz; .gain &= 1.5 }

    pins {
        .antenna.feed passive "FEED" "1"
    }

    order (.mpn, .manufacturer, .package) {
        "DEMO-ANTENNA-1" "Invented" "1206" source "invented for the guide"
    }
}

board Wireless {
    .process: TwoLayer
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .radio: DemoRadio
    .ant: DemoAntenna
    .supply ~ .radio.vdd
    .radio.radio.rf ~ .ant.antenna.feed
}
```

netsmith judges none of the grant's conditions yet: they are data for a person to check against the grant. The check that held each antenna's gain, in each band that overlaps the radio's, to the band's `.max_antenna_gain`, along the RF path through two-pin parts (a DC block, a 0 ohm link, a matching inductor), waits for a question that follows a path through parts (page 10). What the copper from the radio to the antenna must be (a net that carries RF, its impedance, the grant's reference design and the antenna's keep-out) is the physical file's.

### Microcontrollers (`std::parts::mcu`)

A microcontroller is a real part with the pin functions and the logic levels of its datasheet: its supply and its fixed pins (a reset) in its pin table, and what it offers on its other pins (page 07b of the spec): plain GPIO, analog inputs, timer and interrupt pins. Each offer is a pool of pins, and a board takes one by naming it, `.led_pin: .u.gpio`: netsmith gives it a pin of the pool.

std has one, Microchip's ATtiny13A in its 8-pin SOIC (`Attiny13a`). Its offers are `.gpio` (PB0 to PB4), `.adc` (ADC1 to ADC3), `.pcint`, the comparator's `.ain0` and `.ain1`, the timer's `.oc0a`, `.oc0b` and `.t0`, `.int0` and `.clki`. Its I/O levels are its `.levels`, 0.3 VCC and 0.6 VCC, stated for a supply of 2.4 V to 5.5 V, so a supply outside it is refused; PB5 is the reset, a `Logic` line with the levels of its own rows. Its outputs state no level, since the datasheet gives them at two supplies and two loads; a board that wants a pair states it (`.u.levels.voh &= 2.3V`, at 3 V and 10 mA). The supply current depends on the mode and the clock, so a board states `.vcc.current`.

```nsm solve
import std::sources::Rail
import std::parts::passive::{Capacitor, Led, Resistor}
import std::parts::mcu::Attiny13a
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Blinky {
    .process: TwoLayer
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .u: Attiny13a { .vcc.current &= 1mA..5mA }
    .supply ~ .u.vcc
    .decoupling: Capacitor { .effective_capacitance >= 100nF }
    .decoupling.max_voltage >= .supply.voltage * 1.5
    .supply.pos ~> .decoupling ~> .supply.neg

    /// Any GPIO pin drives the LED.
    .led_pin: .u.gpio
    .led: Led
    .r1: Resistor { .resistance &= 1kohm +/- 1% }
    .led_pin ~> .r1 ~> .led ~> .supply.neg
}
```

A programmer joins the serial programming pins directly: SCK to PB2, MOSI to PB0, MISO to PB1 and its reset to PB5 (`.prog.spi.mosi ~ .u.pb0`). The part cannot offer them as an `Spi` slave end yet, since an offer's optional pin is not a line and a slave needs its `miso` and `cs`; and PB5's other functions (debugWIRE, ADC0, PCINT5) are not offered, since the reset's line is fixed. Not checked yet: the levels of a pin used as GPIO against what drives and reads its net (an offered pin has no levels). PB0 to PB4 are held to VCC + 0.5 V by a check of their voltages, `io_abs_max`.

### The process of a board (`std::mfg`)

A board's process says who makes it and with which rules: the narrowest track, the least clearance, the smallest drill, the stackup. It is a member whose type provides the built-in `Process` ([P9](../spec/physical/09-the-process.md) of the spec's physical side), found by its type, so its name is the board's to choose. std's `TwoLayer`, `FourLayer`, `SixLayer` and the HDI families of `std::mfg::jlcpcb` are generics, one for each family of JLCPCB's board, with a provider for each offer of it: `TwoLayer` is made with 1 oz outer copper (`JlcTwoLayer1oz`) or 2 oz (`JlcTwoLayer2oz`), and netsmith picks the first that holds the board's rules. The lock keeps the pick, under `providers`.

A board narrows what it chooses:

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board HeavyCopper {
    /// Two-layer, 1.6 mm thick, with tracks no narrower than 0.15 mm and 2 oz copper.
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
        .min_track &= 0.15mm..
        .stackup.copper_weight &= 2
    }
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

`.stackup.copper_weight &= 2` leaves only the 2 oz offer, whose narrowest track is 0.16 mm, so the board's 0.15 mm holds. A board's value narrows what the house offers and never widens it: `.min_track &= 0.05mm..` leaves the house's 0.1 mm as it is.

- **Planes.** A board of four layers or more joins its inner layers to nets as planes, `.ground: Plane { .layer &= Layer::Inner1 }` and `.ground.copper ~ .input.neg` (P9 4.8): an area's pin carries no current.
- **Blind and buried vias, impedance.** The HDI families (`HdiFourLayer`, `HdiSixLayer`, `HdiEightLayer`) offer vias that do not pass through the whole board, and the stackups of `std::mfg::jlcpcb_buildups` give the dielectrics the router computes a track's impedance from. P9 has their members.
- **A board with no process** has none: it builds a schematic, and every stage after the design (placing, routing, `fab`) refuses it (P9 4.7).

### The environment of a board (`std::env`)

A board's environment says what it is exposed to: the temperatures it works in, whether its parts must be qualified to the automotive standards, and whether they are judged new or at the end of their life. It is a member whose type provides `Environment`, at most one on a board. std gives the grades:

| Grade | Temperature |
|---|---|
| `Commercial` | 0 to 70 C |
| `Industrial` | -40 to 85 C |
| `Automotive` | -40 to 125 C (AEC-Q100 grade 1) |
| `AutomotiveGrade0`, `AutomotiveGrade2`, `AutomotiveGrade3` | -40 to 150 C, -40 to 105 C, -40 to 85 C |

```nsm solve
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer
import std::env::Industrial

board Outdoor {
    .process: TwoLayer
    /// Mounted outdoors: -40 to 85 C.
    .environment: Industrial
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

Every part is held to it by `std::env::Part`, whose checks read the board's environment (page 10, `board(Environment)`): a part's operating range from its datasheet (`.temp_min`, `.temp_max`, from its row) must cover the board's temperatures, and on a board that asks for `.qualification &= Qualification::Aec` the part must be qualified to the AEC standard of its kind. A part that states no range is not judged, with a note. netsmith picks only rows that hold, so a board whose environment no row of a part survives is an error at that part, which names the nearest rows and why each one fails.

- **A rating that falls with temperature** is a curve of the row, read at the board's temperatures: a capacitor's `.esr` over temperature is read so (`.esr_here`).
- **The end of life.** `.life` has no default: unstated, it is either `Life::New` or `Life::End`, so every rule that reads it is judged both ways (page 14, 4.3). A board states `.environment.life &= Life::New` to judge its parts only as fitted.
- **A board with no environment** has the checks that read it not judged, with one note on the board (`std::env::Board`).
- **Corners.** A board's environment is one of the cases a rule is judged in; page 14 of the spec says how a design names other cases (a cold start, a hot soak) and judges a rule in each.

### The DC analysis

Every current and every voltage in this chapter that no line states comes from the DC analysis (page 07 of the spec, 4.2). Each std part has a DC statement, its whole physics at DC, and a part with none is a boundary that the analysis cannot see through and a chain cannot pass:

| DC element | std's parts |
|---|---|
| `resistor` | `Resistor`, `Inductor` and `FerriteBead` (their DC resistance), `Fuse`, `NtcThermistor`, a closed `Switch` |
| `diode` | `Diode`, `Schottky`, `Led` |
| `open` (no current) | `Capacitor`, `Supercap`, `Tvs`, `TvsBidirectional` |
| `nmos`, `pmos` | `NMosfet`, `PMosfet` |
| `linear_regulator`, `switching_regulator` | `LdoIc`, `BuckIc` |
| `load_switch` | `LoadSwitch` |
| `source` | `Cell`, and the connectors that give a supply: `UsbCPower`, `UsbCSinkReceptacle`, `Obd2M` |
| none, a boundary | `Zener`, `Crystal`, and a project's part that states none |

The analysis and the relations are one system, solved together: a source or a regulator holds its output rail at that rail's `.voltage`, a board's rail that states a voltage and that nothing on the board holds is held from outside, and each part's `.current`, `.drop` and `.bias` are what the network gives over the whole range of everything in it. A pin that drives is low or high at its part's supply, and every state is judged. An input pin whose current nothing states draws none.

**A chain carries the voltage.** A rail that states no voltage and is fed through parts a current runs through (a resistor, a diode, a fuse, a switch, a mate's contacts) has the voltage the analysis gives it: the supply's, less what each part in series drops at the current it carries. The board does not write it again as a sum of drops, which would list the chain a second time; it states what it needs of the rail:

```nsm solve
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::diode::Schottky
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Fed {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "5V" }
    /// What is left after the sense resistor and the diode.
    .protected: Rail { .pos.net &= "5V_PROT" }
    .protected.neg ~ .supply.neg

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .sense: Resistor { .resistance &= 1ohm +/- 1% }
    .blocking: Schottky
    .supply.pos ~> .sense ~> .blocking ~> .protected.pos

    /// The load on the protected rail.
    .load: Resistor { .resistance &= 470ohm +/- 1% }
    .protected.pos ~> .load ~> .protected.neg

    .protected.voltage >= 4V
}
```

The load draws about 9 mA, so the diode always conducts. At its low end the supply is 4.75 V, the resistor drops under 10 mV and the Schottky at most 0.6 V, so the rail stays above 4.1 V. A board that asks for more is refused with the voltage the chain leaves (here with `.protected.voltage >= 4.5V`):

```nsm fails
import std::sources::Rail
import std::parts::passive::Resistor
import std::parts::diode::Schottky
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board Fed {
    .process: TwoLayer
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "5V" }
    .protected: Rail { .pos.net &= "5V_PROT" }
    .protected.neg ~ .supply.neg

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .sense: Resistor { .resistance &= 1ohm +/- 1% }
    .blocking: Schottky
    .supply.pos ~> .sense ~> .blocking ~> .protected.pos

    /// The load on the protected rail.
    .load: Resistor { .resistance &= 470ohm +/- 1% }
    .protected.pos ~> .load ~> .protected.neg

    .protected.voltage >= 4.5V
}
```

```text
main.nsm:8:6: error: no provider of TwoLayer works for .process: the nearest, JlcTwoLayer1oz, fails because no row of schottky fits .blocking: the nearest, SS14, fails because .protected.voltage must be at least 4.5V, but 4.1909V can be below 4.5V; SS34 fails because .protected.voltage must be at least 4.5V, but 4.1909V can be below 4.5V; SS54 fails because .protected.voltage must be at least 4.5V, but 4.1909V can be below 4.5V; JlcTwoLayer2oz fails because no row of schottky fits .blocking: the nearest, SS14, fails because .protected.voltage must be at least 4.5V, but 4.1909V can be below 4.5V; SS34 fails because .protected.voltage must be at least 4.5V, but 4.1909V can be below 4.5V; SS54 fails because .protected.voltage must be at least 4.5V, but 4.1909V can be below 4.5V [06-no-provider]
```

**Reading what it found.** `netsmith board explain <path>` prints the members at a path with the ranges the solve left them (`netsmith board explain blocking` gives the diode's `.current`, `.drop` and `.bias`), and `netsmith board build --emit-solved <file>` writes every member of every board as JSON (chapter _Commands_). A relation may read what the analysis gives, and the analysis then uses it: `.power_in.p1.current &= -.stage.regulator.vin.current` states that a header carries what a regulator draws (page 07, 4.2.7).

**What it does not do yet.** A Zener in breakdown has no element, so it is a boundary joined with `~`; a load switch is on whatever is on its enable; a regulator's and a load switch's quiescent current is not added to their input, except an LDO's; a pin that drives is an ideal source, so a part's `.ii`, `.roh` and `.rol` are not read; and a line that only a resistor holds, with no part driving it, has no voltage of its own (`PullUp`). Each is a `// gap` comment in std, listed in `std/GAPS.md`.
