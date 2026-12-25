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
