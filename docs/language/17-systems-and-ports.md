## Systems and ports

A system holds boards and says which of their ports meet. A port is an interface that a board declares directly, such as `.output: Rail`. Everything else of a board is private (ADR 0010).

```nsm solve
import std::parts::connector::Header1x2
import std::parts::passive::{Led, Resistor}
import std::parts::regulator::LinearRegulator
import std::sources::Rail

module Stage {
    .vin: Rail
    .vout: Rail
    .regulator: LinearRegulator
    .vin ~ .regulator.vin
    .regulator.vout ~ .vout
}

/// Turns the 5 V it is given into 3.3 V for another board.
board Source {
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN" }
    .stage: Stage { .vout.voltage &= 3.3V +/- 5% }
    .output: Rail { .pos.net &= "3V3"; .current &= 0mA..50mA }
    .input ~ .stage.vin
    .stage.vout ~ .output
    .in_header: Header1x2
    .out_header: Header1x2
    .input.pos ~ .in_header.p1
    .input.neg ~ .in_header.p2
    .output.pos ~ .out_header.p1
    .output.neg ~ .out_header.p2
}

board Lamp {
    .input: Rail { .pos.net &= "3V3" }
    .led: Led { .current &= 5mA..20mA }
    .r1: Resistor
    .in_header: Header1x2
    .input.pos ~ .in_header.p1
    .input.neg ~ .in_header.p2
    // The LED is a part, so the board states what it takes from its input.
    .input.current == -.led.current
    .input.pos ~> .r1 ~> .led ~> .input.neg
}

system Demo {
    .power: Source
    .lamp: Lamp
    .power.output ~ .lamp.input
}
```

Rules.

- A system holds boards and nothing else. The same board may be placed twice, each as its own member.
- `~` in a system joins two ports of the same kind on different boards. It equates their values and balances their currents. It does not put pins on a net. A connector that carries a port is mated instead, which joins the ports it carries (below).
- A system narrows a board through the board's ports and declared values: `.power.output.voltage &= 3.3V +/- 5%`.
- A system names no nets.
- `build` and `fab` write each board of a system to `<out>/<System>/<member>/`.
- Each board of a system has its own process: two boards may state the same generic process differently (`FourLayer` at 1.6 mm on one and 1.2 mm on the other), and a contradiction about a process is reported at the board that states it (issue #1326; chapter _The process of a board_).
- A board of a system defined in another file reads the layout file beside that file, as it does when it is built alone, and the system's layout file holds only the tables of the boards defined in the system's file (issue #1327; chapter _The shape of a board_, _The layout file_). Its physical file is the one beside the file it is defined in too.

Misuse.

```nsm fails
import std::sources::Rail

board A {
    .output: Rail
}

board B {
    .input: Rail
}

system S {
    .a: A
    .b: B
    .a.output.pos.net &= "X"
    .a.output ~ .b.input.pos
}
```

```text
error: `a.output.pos.net` names a net, and a system does not: each board names its own nets, and a system only says which ports meet
   --> main.nsm:14:5
   |
14 |     .a.output.pos.net &= "X"
   |     ^^^^^^^^^^^^^^^^^^^^^^^^
error: a system joins two ports of the same kind; a pin is not a port
   --> main.nsm:15:17
   |
15 |     .a.output ~ .b.input.pos
   |                 ^^^^^^^^^^^^
```

### Connectors that mate

Boards that plug into each other do it through connectors, and a system says which. `~` between the `.mating` of two connectors says they are mated, contact N to contact N (ADR 0040). Every pin header and socket of the standard library states its `.mating` (`std::parts::connector::Mating`): its `kind`, `gender`, `pitch`, `rows` and `positions`, and, when its datasheet rates it, the current of one contact, `pin_current`, and when its drawing gives it, its `seat` (below). A system can reach a connector's `.mating` and nothing else of it. A connector inside a module is named by its path through the modules, as a board names it (`.carrier.bay.sock.mating`, below).

The system names no pin and no net. After the nets of the boards are known, the checker reads what each board has behind each contact, a role: ground (the net is the `neg` of a rail), power (the `pos` of a rail), a signal (a part's `input`, `output` or `bidirectional` pin is on it) or open. Then:

- The two connectors must mate: the same kind, rows, positions and pitch, and a header with a socket (a module with its host, for a soldered joint, below). A header does not mate with a header. A connector is in one mate, unless it is stack-through ("Boards stacked on stack-through connectors", below). A connector that takes a smaller one (a 1x8 header in a 1x10 socket) says which of its contacts are mated with `.mating.contacts` (below).
- Contact N of one board meets contact N of the other, with the rules a board already has on a net: two outputs are refused, an `input` with nothing that drives it on either board is refused (a driver or a rail behind a series part, such as `.u1.out.line ~> .r ~> .slot.p3` or a pull resistor, drives the contact, as on one board; issue #1440), ground against power or a signal is a short. A power contact against a power contact equates their voltages, as `~` of rails does, and an open contact is fine against anything but an input.
- A signal line can go through several mates, and is judged as one line (issue #1426). A carrier with nothing of its own on a net, which only joins contact 3 of one socket to contact 3 of another, passes the line from one card to the other: the `input` of one card is driven by the `output` of the other, though neither mate on its own has both. An `input` that nothing drives on any board the line reaches is refused at each mate, with `on any board the line reaches through the mates`, and two drivers that only the carrier joins (two outputs, an output and a `tri_state` output, a push-pull and an `open_drain` output) are refused once, at the first mate on the line, with the nets of every board the line joins. A contact that is power or ground on either board carries no line.
- An `open_drain` line is pulled up on any board it reaches (issue #1436): a card whose open-drain output goes out on a header needs no pull-up of its own when the carrier, or another card the carrier passes the line to, has a resistor from the line to a rail. When no board on the line has one, the card's net is refused with `and no pull-up, on this board or on the boards its mated connectors lead to`, and the message names the nets it looked at. A board checked alone, whose line leaves through a connector that no mate accounts for, is not judged: the pull-up may be behind the connector, as for an I2C line.
- A mate that carries power or a signal must carry a ground: a contact that is ground on both boards.
- A driver on one board and a receiver on the other meet at their logic levels, each from the supply of its own board ("Logic levels across a mate", below).
- The ports the mate carries are joined by it: a port of one board whose pins are all on contacts that a port of the same kind on the other board has its pins on is joined to it, as an explicit `~` of the two would join them (values equated, currents balanced). A `~` between ports that the mate carries is refused with a message naming the mate, so a join has one spelling. A port no connector carries (a soldered lead) is still joined with `~`. If a board has two ports on the same contacts, the mate cannot say which is joined, and says so.
- Each board keeps its own ground net. The system reports the ground groups: which boards share a ground through the mated ground contacts. A group holds no isolated ground of a board with another ground of the same board ("Isolated grounds", below).
- The contacts carry the current. The rated current of one contact (`pin_current`) times the contacts that carry a rail's `pos`, or the ground the rails return through, is at least the current of the rail, in either direction. A connector that is rated is picked from the `header` catalog (`data/jlcpcb/catalog/header.csv`, one row for each series and pin count from a public datasheet), so the solver chooses a row that works. A connector with no rating is not checked, and the check is listed as not evaluated.
- A pinout that also works with one connector turned end for end, and that neither connector keys (`.mating.keyed`), is a guideline finding (`mating`): the plug-in can go in the wrong way round and the checker cannot tell.
- A mate that neither connector keys can go together the wrong way round whatever its pinout, so `fab` looks on each connector's pads for what shows a person which end is pin 1 (`pin1_unmarked`, below).

A carrier with two sockets and two plug-in cards, with power, a UART and an SPI bus over the mates. The parts are invented, so the example is checked and solved and not exported:

```nsm evaluate file=examples/carrier_and_cards.nsm
//! A carrier board with two sockets and two plug-in cards, mated in a system.
//!
//! Every board is a PCB of its own with its own `GND` and `3V3` nets. The carrier has a controller
//! and two 1x10 sockets; the sensor card plugs into one and the serial card into the other. A
//! card has a 1x10 header wired to what it takes from the carrier: power on one card and an SPI
//! bus on the other. The system mates each socket with a header, and the checker does the rest:
//! it pairs contact N with contact N, finds what each board has behind each contact, joins the
//! rails the mates carry (so there is no `~` of the ports to write), checks that a signal has
//! one driver and that every mate carries a ground, and reports which grounds are one.
//!
//! The controller and the two chips are invented parts, written here to keep the example
//! whole; they have no KiCad symbol, so this file is checked and solved but not exported.

import std::bus::{Spi, SpiRole, Uart}
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::{Header1x10, Socket1x10}
import std::parts::passive::Fuse
import std::sources::Rail

/// A controller with a UART and an SPI master. Invented; not a real part.
part Controller {
    .vdd: Rail
    .uart: Uart
    .spi: Spi
    // Its table drives `sclk`, `mosi` and `cs` and reads `miso`: the master's end of the bus.
    .spi.role &= SpiRole::Master

    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "VSS"  "2"
        .uart.tx  output "TX"   "3"
        .uart.rx  input  "RX"   "4"
        .spi.sclk output "SCK"  "5"
        .spi.mosi output "MOSI" "6"
        .spi.miso input  "MISO" "7"
        .spi.cs   output "CS"   "8"
    }
}

/// An SPI sensor. Invented.
part SpiSensor {
    .vdd: Rail
    .spi: Spi
    // Its table reads `sclk`, `mosi` and the select and drives `miso`: a slave's end of the bus.
    .spi.role &= SpiRole::Slave

    pins {
        .vdd.pos  power  "VDD"  "1"
        .vdd.neg  power  "GND"  "2"
        .spi.sclk input  "SCLK" "3"
        .spi.mosi input  "SDI"  "4"
        .spi.miso output "SDO"  "5"
        .spi.cs   input  "CSN"  "6"
    }
}

/// A UART transceiver. Invented.
part SerialChip {
    .vdd: Rail
    .uart: Uart

    pins {
        .vdd.pos power  "VDD" "1"
        .vdd.neg power  "VSS" "2"
        .uart.tx output "TX"  "3"
        .uart.rx input  "RX"  "4"
    }
}

/// The carrier: it takes 3.3 V from outside, gives it to the cards through its sockets, and
/// brings the controller's UART and SPI to them.
///
/// Both sockets have the same pinout, 1 GND, 2 3V3, 3 to 6 the SPI bus (the card is the
/// slave), 7 and 8 the UART (7 is the controller's `tx`), 9 3V3 and 10 GND.
board Carrier {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }

    /// Supplied from outside the system.
    .supply: Rail {
        .voltage &= 3.3V +/- 5%
        .peak &= 3.6V
        .pos.net &= "3V3"
        .min_track &= 0.5mm..
    }
    /// What the carrier gives to its cards, through a fuse: up to 500 mA.
    .cards: Rail { .pos.net &= "3V3_CARDS"; .min_track &= 0.5mm..; .current &= 0mA..500mA }
    .fuse: Fuse
    .supply.pos ~> .fuse ~> .cards.pos
    // The fuse drops a little of the supply; the cards get what is left.
    .cards.voltage == .supply.voltage - .fuse.drop

    .mcu: Controller { .vdd.current &= 20mA..60mA }
    .supply ~ .mcu.vdd

    .slot_a: Socket1x10
    .slot_b: Socket1x10

    .cards.neg ~ .slot_a.p1
    .cards.pos ~ .slot_a.p2
    .mcu.spi.sclk ~ .slot_a.p3
    .mcu.spi.mosi ~ .slot_a.p4
    .mcu.spi.miso ~ .slot_a.p5
    .mcu.spi.cs ~ .slot_a.p6
    .cards.pos ~ .slot_a.p9
    .cards.neg ~ .slot_a.p10

    .cards.neg ~ .slot_b.p1
    .cards.pos ~ .slot_b.p2
    .mcu.uart.tx ~ .slot_b.p7
    .mcu.uart.rx ~ .slot_b.p8
    .cards.pos ~ .slot_b.p9
    .cards.neg ~ .slot_b.p10
}

/// A card with a sensor on SPI. Its header goes into the carrier's first socket.
board SensorCard {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }

    .supply: Rail { .pos.net &= "3V3_CARD"; .current &= -30mA..-5mA }
    .sensor: SpiSensor
    .supply ~ .sensor.vdd

    .j1: Header1x10
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
    .sensor.spi.sclk ~ .j1.p3
    .sensor.spi.mosi ~ .j1.p4
    .sensor.spi.miso ~ .j1.p5
    .sensor.spi.cs ~ .j1.p6
    .supply.pos ~ .j1.p9
    .supply.neg ~ .j1.p10
}

/// A card with a UART chip. Its header goes into the carrier's second socket. The UART
/// crosses: the card's `tx` is on contact 8, where the controller has its `rx`.
board SerialCard {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }

    .supply: Rail { .pos.net &= "3V3_CARD"; .current &= -60mA..-10mA }
    .chip: SerialChip
    .supply ~ .chip.vdd

    .j1: Header1x10
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
    .chip.uart.rx ~ .j1.p7
    .chip.uart.tx ~ .j1.p8
    .supply.pos ~ .j1.p9
    .supply.neg ~ .j1.p10
}

system CarrierAndCards {
    .carrier: Carrier
    .sensor: SensorCard
    .serial: SerialCard

    // The sensor card's header goes into socket A, the serial card's into socket B. A mate
    // joins contact N to contact N and derives the rails it carries, so no port is joined here.
    .carrier.slot_a.mating ~ .sensor.j1.mating
    .carrier.slot_b.mating ~ .serial.j1.mating
}
```

Mistakes in a mate. Some invented parts for the examples:

```nsm module=src::kit
import std::parts::connector::Mating

/// A part with one output pin. Invented.
part Out {
    pins {
        .y output "Y" "1"
    }
}

/// A part with one input pin. Invented.
part In {
    pins {
        .a input "A" "1"
    }
}

/// A 1x4 header at 2 mm pitch, which does not fit a 2.54 mm socket. Invented.
part Header1x4Fine {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
        .p3 passive "P3" "3"
        .p4 passive "P4" "4"
    }

    .mating: Mating {
        .kind &= "pin_header"
        .gender &= "header"
        .pitch &= 2mm
        .rows &= 1
        .positions &= 4
    }
}
```

A header does not go into a header:

```nsm fails
import std::parts::connector::Header1x4
import std::sources::Rail

board Carrier {
    .gnd: Rail
    .slot: Header1x4
    .gnd.neg ~ .slot.p1
}

board Card {
    .gnd: Rail
    .j1: Header1x4
    .gnd.neg ~ .j1.p1
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
error: `.carrier.slot` and `.card.j1` are both headers (Header1x4 and Header1x4); a header mates with a socket
   --> main.nsm:19:5
   |
19 |     .carrier.slot.mating ~ .card.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

The count and the pitch must agree:

```nsm fails
import std::parts::connector::{Header1x2, Socket1x4}
import std::sources::Rail

import src::kit::Header1x4Fine

board Carrier {
    .gnd: Rail
    .slot_a: Socket1x4
    .slot_b: Socket1x4
    .gnd.neg ~ .slot_a.p1
    .gnd.neg ~ .slot_b.p1
}

board Short {
    .gnd: Rail
    .j1: Header1x2
    .gnd.neg ~ .j1.p1
}

board Fine {
    .gnd: Rail
    .j1: Header1x4Fine
    .gnd.neg ~ .j1.p1
}

system Kit {
    .carrier: Carrier
    .short: Short
    .fine: Fine
    .carrier.slot_a.mating ~ .short.j1.mating
    .carrier.slot_b.mating ~ .fine.j1.mating
}
```

```text
error: `.carrier.slot_a` (Socket1x4) has 4 positions and `.short.j1` (Header1x2) has 2; a mate joins contact N to contact N, so both need the same number, or the larger one says which of its contacts are mated (`.carrier.slot_a.mating.contacts &= 1..2`)
   --> main.nsm:30:5
   |
30 |     .carrier.slot_a.mating ~ .short.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
error: `.carrier.slot_b` (Socket1x4) has a pitch of 2.54mm and `.fine.j1` (Header1x4Fine) has 2mm; they do not fit together
   --> main.nsm:31:5
   |
31 |     .carrier.slot_b.mating ~ .fine.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A signal needs one driver. Two outputs on one contact, or an input that nothing drives, are refused:

```nsm fails
import std::parts::connector::{Header1x4, Socket1x4}
import std::sources::Rail

import src::kit::{In, Out}

board Carrier {
    .gnd: Rail
    .tx: Out
    .rx: In
    .slot: Socket1x4
    .gnd.neg ~ .slot.p1
    .tx.y ~ .slot.p2
    .rx.a ~ .slot.p3
}

board Card {
    .gnd: Rail
    .tx: Out
    .rx: In
    .j1: Header1x4
    .gnd.neg ~ .j1.p1
    .tx.y ~ .j1.p2
    .rx.a ~ .j1.p3
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
error: contact 2 of the mated connectors is an output on both boards, and two outputs cannot share a net: `.carrier.slot` pin 2 is on net `net-slot.p2`, a signal (output `carrier.tx.y`); `.card.j1` pin 2 is on net `net-j1.p2`, a signal (output `card.tx.y`); a mate joins contact N to contact N, so if one is meant to be turned end for end, its pin 2 would meet pin 3
   --> main.nsm:29:5
   |
29 |     .carrier.slot.mating ~ .card.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
error: contact 3 of the mated connectors has an input and nothing that drives it on either board: `.carrier.slot` pin 3 is on net `net-rx.a`, a signal (input `carrier.rx.a`); `.card.j1` pin 3 is on net `net-j1.p3`, a signal (input `card.rx.a`); a mate joins contact N to contact N, so if one is meant to be turned end for end, its pin 3 would meet pin 2
   --> main.nsm:29:5
   |
29 |     .carrier.slot.mating ~ .card.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A mate that carries a signal and no ground is refused, because the two boards would share no reference:

```nsm fails
import std::parts::connector::{Header1x4, Socket1x4}

import src::kit::{In, Out}

board Carrier {
    .tx: Out
    .slot: Socket1x4
    .tx.y ~ .slot.p2
}

board Card {
    .rx: In
    .j1: Header1x4
    .rx.a ~ .j1.p2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
error: the mate of `.carrier.slot` and `.card.j1` carries power or signals (contact 2 is a signal on `.carrier.slot` and a signal on `.card.j1`) but no ground: no contact is ground on both boards, so the two boards share no ground
   --> main.nsm:20:5
   |
20 |     .carrier.slot.mating ~ .card.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A port that a mate carries is not joined again with `~`:

```nsm fails
import std::parts::connector::{Header1x2, Socket1x2}
import std::sources::Rail

board Carrier {
    .out: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3"; .current &= 0mA..100mA }
    .slot: Socket1x2
    .out.neg ~ .slot.p1
    .out.pos ~ .slot.p2
}

board Card {
    .supply: Rail { .pos.net &= "3V3"; .current &= -50mA..-10mA }
    .j1: Header1x2
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
    .carrier.out ~ .card.supply
}
```

```text
error: `.carrier.out` and `.card.supply` are already joined by the mate of `.carrier.slot` and `.card.j1` at contacts 1, 2; the mate derives this join, so remove this one (a port join is for ports that no connector carries)
   --> main.nsm:22:5
   |
22 |     .carrier.out ~ .card.supply
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A system reaches a connector's `.mating` and nothing else of it:

```nsm fails
import std::parts::connector::{Header1x2, Socket1x2}
import std::sources::Rail

board Carrier {
    .slot: Socket1x2
}

board Card {
    .supply: Rail
    .j1: Header1x2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.p1 ~ .card.supply.pos
}
```

```text
error: `p1` is inside `slot`, a `Socket1x2`; a system can reach only the `.mating` of a connector
   --> main.nsm:16:19
   |
16 |     .carrier.slot.p1 ~ .card.supply.pos
   |                   ^^
```

A pinout that reads the same from both ends is insertable the wrong way round, and the two rails here would swap. The finding is a guideline (ADR 0036): `warning:` on the command line, an error with `--strict`. A keyed connector (`.slot: Socket1x4 { .mating.keyed &= "polarised" }`) goes in one way and is not reported:

```nsm solve warns
import std::parts::connector::{Header1x4, Socket1x4}
import std::sources::Rail

board Carrier {
    .a: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "RAIL_A"; .min_track &= 0.5mm.. }
    .b: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "RAIL_B"; .min_track &= 0.5mm.. }
    .slot: Socket1x4
    .a.neg ~ .slot.p1
    .a.pos ~ .slot.p2
    .b.pos ~ .slot.p3
    .b.neg ~ .slot.p4
}

board Card {
    .a: Rail { .pos.net &= "RAIL_A"; .min_track &= 0.5mm.. }
    .b: Rail { .pos.net &= "RAIL_B"; .min_track &= 0.5mm.. }
    .j1: Header1x4
    .a.neg ~ .j1.p1
    .a.pos ~ .j1.p2
    .b.pos ~ .j1.p3
    .b.neg ~ .j1.p4
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
Kit/carrier: mating guideline: the pinout of the mate of `.carrier.slot` and `.card.j1` also works with one connector turned end for end, and neither is keyed: contact 2 (RAIL_A on `.carrier.slot`, RAIL_A on `.card.j1`) and contact 3 (RAIL_B on `.carrier.slot`, RAIL_B on `.card.j1`) would swap places and every contact would still be accepted; only a keyed connector (`.mating.keyed`) goes in one way
```

#### Pin 1 on the pads

A plain pin header cannot be keyed, so what shows a person which end of an unkeyed mate is pin 1 is the board: pad 1 of a different shape or size from the pad at the other end (issue #795). When `fab` makes a system, it turns the pads of each connector of a mate that neither connector keys half round about their centre, as a person turning the connector end for end would. If some pad then lands where no pad is, the pads key the connector (a missing pin) and nothing is said. Otherwise pad 1 lands on another pad, and when that pad has the same shape, size and hole, pin 1 cannot be told from the pads: a guideline finding, `pin1_unmarked`, that names the connector, the pad and the shape. It is a `warning:` line, an error with `--strict` or `guidelines = "error"`, and `dev board3d --board System --format json` lists it among the system's findings. Every std header and socket has a rectangular pad 1 and oval others, so it is never reported; a project's connector whose footprint has round pads only is:

```text
Kit: warning: pin1_unmarked: pin 1 of `card.j1` cannot be told from its pads, and neither connector of its mate with `carrier.slot` is keyed: turned end for end, its pad 1 lands where pad 4 is, and both are round pads 1.70 x 1.70 mm, so a person fitting the boards together cannot see which end is pin 1; use a footprint whose pad 1 has another shape or size, or a keyed connector (`.mating.keyed`)
```

The check reads the copper pads and no silkscreen mark, since every footprint has pads, and it is the same whether or not the system scene could place the member, since it is a fact of the footprint.

#### Logic levels across a mate

A mated contact joins a net of one board to a net of the other, so a driver on one board drives a receiver on the other, and the logic levels are checked across it as on one net (issue #1323; chapter _Standard parts_, _Logic levels and absolute maximums_). The nets are paired by the mate's contacts, contact N of one connector with contact N of the other (or the contacts a partial mate names), through as many mates as join them: a card's output through the carrier to a second card. Each part's levels are those of its own board's supply, measured from its own ground, and the two grounds are one where the mate's ground contacts join them. Levels stated as fractions of two rails that the mate's power contacts join are compared at one supply voltage, as on one board; rails of their own on the two boards are two voltages. An open-drain line takes its high from the pull-ups on every board it reaches, also for a receiver on the driver's own board (issue #1436): a pull-up on the carrier to its 1.8 V rail sets the high that a receiver beside the driver on the card reads, and a receiver that needs 2 V fails there. Each pull-up's high is the supply of its own board. A contact that is power or ground on either board carries no line. The fault is reported at the mate and names both nets, their boards and the contacts between them. What else the check reads of a line's circuit crosses the mate too (below).

A carrier at 3.3 V drives a card whose receiver runs from 5 V of its own:

```nsm fails
import std::logic::Logic
import std::parts::connector::{Header1x4, Socket1x4}
import std::sources::Rail

/// Invented: drives a high to its supply less 0.1 V and a low to 0.1 V.
part Driver {
    .vdd: Rail
    .out: Logic
    .out.reference ~ .vdd
    .out.voh &= .vdd.voltage - 0.1V
    .out.vol &= 0.1V
    pins {
        .vdd.pos  power  "VDD" "1"
        .vdd.neg  power  "GND" "2"
        .out.line output "OUT" "3"
    }
}

/// Invented: reads a high from 70 % of its supply and a low up to 30 %.
part Receiver {
    .vdd: Rail
    .in: Logic
    .in.reference ~ .vdd
    .in.vih &= 0.7 * .vdd.voltage
    .in.vil &= 0.3 * .vdd.voltage
    pins {
        .vdd.pos power "VDD" "1"
        .vdd.neg power "GND" "2"
        .in.line input "IN"  "3"
    }
}

board Carrier {
    .vcc: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .u1: Driver
    .u1.vdd ~ .vcc
    .slot: Socket1x4
    .vcc.neg ~ .slot.p1
    .u1.out.line ~ .slot.p3
}

board Card {
    .vcc: Rail { .voltage &= 5V +/- 5%; .pos.net &= "5V" }
    .u2: Receiver
    .u2.vdd ~ .vcc
    .j1: Header1x4
    .vcc.neg ~ .j1.p1
    .u2.in.line ~ .j1.p3
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
error: the nets `net-slot.p3` of `carrier` and `net-j1.p3` of `card`, mated at `carrier.slot` pin 3 against `card.j1` pin 3: `carrier.u1.out.voh` is 3.035V..3.365V but `card.u2.in.vih` needs 3.325V..3.675V: a high of 3.035V is not always read as a high, which takes 3.675V
   --> main.nsm:54:5
   |
54 |     .carrier.slot.mating ~ .card.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

#### The circuit of a line across a mate

The nets that mated contacts join are one node for the DC analysis and for the checks of a line's circuit (issue #1427). The analysis solves the circuit of both boards at once: an open-drain line whose pull-up is on one board and whose pull-down, driver or receiver is on the other has its high from the solved circuit, with every driver letting go, and not only from the pull-ups. A supply that a power contact carries, and the grounds that ground contacts join, are one node as well. A contact is a wire: it draws nothing from the line. A port of a board whose nets a mate joins to another board is not something outside the board that may draw from it or drive it: what is outside is the other board, and the analysis has it.

The other checks of a line follow the mate too. A pin with no levels on one board, on a line that a part with levels on the other board drives or reads, is named as not evaluated. A receiver whose level comes through a series resistor or a two-resistor divider is judged when the driver is on the other board, whichever board the resistor is on. These messages name the line as `the nets ... mated at ...`, the nets in the order of their boards in the system. A carrier at 3.3 V drives a card that divides the line in two before its receiver:

```nsm fails
import std::logic::Logic
import std::parts::connector::{Header1x4, Socket1x4}
import std::parts::passive::Resistor
import std::sources::Rail

/// Invented: drives a high to its supply less 0.1 V and a low to 0.1 V.
part Driver {
    .vdd: Rail
    .out: Logic
    .out.reference ~ .vdd
    .out.voh &= .vdd.voltage - 0.1V
    .out.vol &= 0.1V
    pins {
        .vdd.pos  power  "VDD" "1"
        .vdd.neg  power  "GND" "2"
        .out.line output "OUT" "3"
    }
}

/// Invented: reads a high from 70 % of its supply and a low up to 30 %.
part Receiver {
    .vdd: Rail
    .in: Logic
    .in.reference ~ .vdd
    .in.vih &= 0.7 * .vdd.voltage
    .in.vil &= 0.3 * .vdd.voltage
    pins {
        .vdd.pos power "VDD" "1"
        .vdd.neg power "GND" "2"
        .in.line input "IN"  "3"
    }
}

board Carrier {
    .vcc: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .u1: Driver
    .u1.vdd ~ .vcc
    .slot: Socket1x4
    .vcc.neg ~ .slot.p1
    .u1.out.line ~ .slot.p3
}

board Card {
    .vcc: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .u2: Receiver
    .u2.vdd ~ .vcc
    .r1: Resistor { .resistance &= 10kohm +/- 1% }
    .r2: Resistor { .resistance &= 10kohm +/- 1% }
    .j1: Header1x4
    .vcc.neg ~ .j1.p1
    .j1.p3 ~> .r1 ~> .u2.in.line
    .u2.in.line ~> .r2 ~> .vcc.neg
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
error: net `net-r1.b`: with `carrier.u1.out` driving high, the divider of `card.r1` from the nets `net-slot.p3` of `carrier` and `net-j1.p3` of `card`, mated at `carrier.slot` pin 3 against `card.j1` pin 3 and `card.r2` to ground `GND` holds the line at 1.502V..1.7V but `card.u2.in.vih` needs 2.194V..2.426V: a high of 1.502V is not always read as a high, which takes 2.426V
   --> main.nsm:45:5
   |
45 |     .u2: Receiver
   |     ^^^^^^^^^^^^^
```

#### A connector inside a module

A board that puts its connector in a module (a bay with its socket and the parts beside it, used twice) is mated the same way: the system names the connector by its path through the board's members, `.carrier.bay.sock.mating`, as a path in the board would (issue #1325). The mate reads what the board has behind each contact, whatever module the connector is in, and every check of a mate holds: the roles, the ground, the ports of the boards it joins, the current and a partial mate's `.contacts`. Messages, the system scene and `fab` name the connector by the same path. Inside a module a system reaches a connector's `.mating` and nothing else: a module's ports and values are its board's, and the system joins the board's ports.

```nsm evaluate
import std::parts::connector::{Header1x2, Socket1x2}
import std::sources::Rail

/// A socket and the rail it carries, as a board would use it once for each card.
module Bay {
    .power: Rail
    .sock: Socket1x2
    .power.neg ~ .sock.p1
    .power.pos ~ .sock.p2
}

board Carrier {
    .supply: Rail { .voltage &= 3.3V +/- 5%; .current &= 0mA..100mA }
    .bay: Bay
    .supply ~ .bay.power
}

board Card {
    .supply: Rail { .current &= -30mA..-5mA }
    .j1: Header1x2
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
}

system Kit {
    .carrier: Carrier
    .card: Card
    // The mate joins `.carrier.supply` and `.card.supply`, the rails behind its contacts.
    .carrier.bay.sock.mating ~ .card.j1.mating
}
```

A module's port is not a port of the system:

```nsm fails
import std::parts::connector::Socket1x2
import std::sources::Rail

module Bay {
    .power: Rail
    .sock: Socket1x2
    .power.neg ~ .sock.p1
    .power.pos ~ .sock.p2
}

board Carrier {
    .bay: Bay
}

board Card {
    .supply: Rail
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.bay.power ~ .card.supply
}
```

```text
error: `power` is inside module `.carrier.bay`, a `Bay`; a system reaches inside a module only the `.mating` of a connector, by its path through the modules
   --> main.nsm:22:18
   |
22 |     .carrier.bay.power ~ .card.supply
   |                  ^^^^^
```

#### A partial mate

A 1x2 header goes into two of the four contacts of a 1x4 socket. Which two is a fact of the mate, and the system says it with the `.contacts` of the socket's `.mating`: `.carrier.slot.mating.contacts &= 2..3`, its first and last mated contact. Contact 1 of the mate is then contact 2 of the socket and contact 1 of the header, and so on, one for one; the socket's contacts 1 and 4 stay free and meet nothing. Every check of the mate reads the subset and nothing else: the roles of the contacts, the ports it joins, the ground it must carry, the current through its contacts and the guideline for a pinout that works turned end for end. A connector whose `.contacts` nothing states mates every contact, and either connector may state one, so a 1x10 header with only eight of its pins in a 1x8 socket is said too. The two subsets have as many contacts as each other, and each is a range of whole contact numbers of its own connector.

```nsm
import std::parts::connector::{Header1x2, Socket1x4}
import std::sources::Rail

board Carrier {
    .own: Rail { .neg.net &= "GND" }
    .cards: Rail { .neg.net &= "GND" }
    .slot: Socket1x4
    .own.pos ~ .slot.p1
    .cards.neg ~ .slot.p2
    .cards.pos ~ .slot.p3
    .own.neg ~ .cards.neg
}

board Card {
    .supply: Rail
    .j1: Header1x2
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
}

system Kit {
    .carrier: Carrier
    .card: Card
    // The card's header sits in contacts 2 and 3 of the socket: its ground on the socket's
    // ground, its supply on the socket's `cards` rail. The mate joins `.carrier.cards` and
    // `.card.supply`.
    .carrier.slot.mating ~ .card.j1.mating
    .carrier.slot.mating.contacts &= 2..3
}
```

Without the subset the two connectors have different numbers of contacts, and the message says how to state it. A subset of a different size from the other side's is refused too:

```nsm fails
import std::parts::connector::{Header1x2, Socket1x4}
import std::sources::Rail

board Carrier {
    .gnd: Rail
    .slot_a: Socket1x4
    .slot_b: Socket1x4
    .gnd.neg ~ .slot_a.p1
    .gnd.neg ~ .slot_b.p1
}

board Card {
    .gnd: Rail
    .j1: Header1x2
    .gnd.neg ~ .j1.p1
}

system Kit {
    .carrier: Carrier
    .left: Card
    .right: Card
    .carrier.slot_a.mating ~ .left.j1.mating
    .carrier.slot_b.mating ~ .right.j1.mating
    .carrier.slot_b.mating.contacts &= 1..3
}
```

```text
error: `.carrier.slot_a` (Socket1x4) has 4 positions and `.left.j1` (Header1x2) has 2; a mate joins contact N to contact N, so both need the same number, or the larger one says which of its contacts are mated (`.carrier.slot_a.mating.contacts &= 1..2`)
   --> main.nsm:22:5
   |
22 |     .carrier.slot_a.mating ~ .left.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
error: the mate joins `.carrier.slot_b` 3 of its contacts (1..3) and `.right.j1` all its 2 contacts; a mate joins its contacts one for one, so both sides need the same number (`.mating.contacts` says which contacts of a connector are mated)
   --> main.nsm:23:5
   |
23 |     .carrier.slot_b.mating ~ .right.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

The checker does not know where in the socket the header goes on the bench: a 1x2 header fits any two neighbouring contacts of a 1x4 socket, and nothing checks that it cannot go in at another place.

#### Boards stacked on stack-through connectors

A stack-through header is a socket on one face of its board and long pins on the other: one part with one footprint, so the same contact meets the board above and the board below, and every board of a stack shares one bus. A connector says it is one with `.mating.gender &= "stack_through"` (a `pin_header` only). The standard library has no such part yet: a project writes its own, as below. A system writes the mates of a stack as it writes any other, one for each pair of connectors that touch (ADR 0147).

```nsm evaluate
import std::parts::connector::Mating
import std::sources::Rail

/// A 1x4 header with a socket on top and long pins below. Invented, with an invented rating.
part StackHeader1x4 {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
        .p3 passive "P3" "3"
        .p4 passive "P4" "4"
    }

    .mating: Mating {
        .kind &= "pin_header"
        .gender &= "stack_through"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 4
        .pin_current &= 3A
    }
}

/// The bottom board: it feeds the stack.
board Power {
    .v5: Rail { .voltage &= 5V +/- 5%; .current &= 0A..8A; .pos.net &= "5V" }
    .j1: StackHeader1x4
    .j2: StackHeader1x4
    .v5.pos ~ .j1.p1
    .v5.neg ~ .j1.p2
    .v5.neg ~ .j2.p1
}

/// A board with nothing on the bus: every contact passes through it.
board Spacer {
    .j1: StackHeader1x4
    .j2: StackHeader1x4
}

board Sensor {
    .v5: Rail { .current &= -1A..-100mA; .pos.net &= "5V" }
    .j1: StackHeader1x4
    .j2: StackHeader1x4
    .v5.pos ~ .j1.p1
    .v5.neg ~ .j1.p2
    .v5.neg ~ .j2.p1
}

system Stack {
    .power: Power
    .spacer: Spacer
    .low: Sensor
    .top: Sensor

    // Each mate says which two boards are neighbours, so together they give the order.
    .power.j1.mating ~ .spacer.j1.mating
    .power.j2.mating ~ .spacer.j2.mating
    .spacer.j1.mating ~ .low.j1.mating
    .spacer.j2.mating ~ .low.j2.mating
    .low.j1.mating ~ .top.j1.mating
    .low.j2.mating ~ .top.j2.mating
}
```

- **Which mates there can be.** An ordinary header or socket is still in one mate. A stack-through connector is in up to two, to two different boards: a plain header plugs into its socket face, its pins go into a plain socket, and another stack-through connector goes on either side. The boards of a stack are one above another, so mates that close a ring of boards, a column of connectors that ends in a header at both ends or a socket at both ends, and two columns that put the same two boards opposite ways round are refused. A `.mating.contacts` subset is refused on a stack-through connector that is mated on both faces.
- **A line is judged whole.** The checks of a mate read the nets that the contacts join, through every board on the way. Power against ground, or either against a signal, is refused with any number of boards between them. A board that only passes power or ground through has that role on its contacts and needs no wiring of its own; the voltages of the rails on a line agree, and drivers, pull-ups and logic levels are read along it (as through any mate). A board that takes power or a signal from the stack wires at least one contact to its ground.
- **Ports.** Ports of one kind on a stack's lines are joined, whether or not their boards are neighbours, and a `~` between two of them is refused. A board that only passes a rail declares no port for it. A port a board does declare counts as what that board draws or gives.
- **The current through the contacts** is worked out between each two neighbouring boards: what the loads on one side draw from the sources on the other, whichever board is fed. The contacts there that carry the rail, and those that carry the ground it returns on, are asked for that much, not for what the supply could give. Each connector is asked for the whole of it on its own: two connectors side by side that both carry a rail are not taken to share it. Only declared ports count, so what a board draws is seen only if the rail is a port of that board.
- **One supply for each rail.** As at any join, two boards that both supply one rail are each asked to cover everything drawn from it (chapter above), so a stack is fed at one board, any board.
- **The system scene** does not place boards by a stack-through mate yet: they are drawn apart (`system_apart`), and nothing is checked across them.

Here two sensor boards draw 2 A each, through one connector a board. Both loads are fed across the gap between `power` and `low`, which carries 4 A, more than a 3 A contact. The gap between `low` and `top` carries only 2 A, and nothing is said about it:

```nsm fails
import std::parts::connector::Mating
import std::sources::Rail

/// A 1x4 header with a socket on top and long pins below. Invented, with an invented rating.
part StackHeader1x4 {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
        .p3 passive "P3" "3"
        .p4 passive "P4" "4"
    }

    .mating: Mating {
        .kind &= "pin_header"
        .gender &= "stack_through"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 4
        .pin_current &= 3A
    }
}

board Power {
    .v5: Rail { .voltage &= 5V +/- 5%; .current &= 0A..8A; .pos.net &= "5V" }
    .j1: StackHeader1x4
    .v5.pos ~ .j1.p1
    .v5.neg ~ .j1.p2
}

board Sensor {
    .v5: Rail { .current &= -2A; .pos.net &= "5V" }
    .j1: StackHeader1x4
    .v5.pos ~ .j1.p1
    .v5.neg ~ .j1.p2
}

system Stack {
    .power: Power
    .low: Sensor
    .top: Sensor
    .power.j1.mating ~ .low.j1.mating
    .low.j1.mating ~ .top.j1.mating
}
```

```text
error: (1 * power.j1.mating.pin_current) must always be at least (the lower of -(low.v5.current + top.v5.current) and power.v5.current), but 3A is not always above 0A..4A (the currents on net `5V` in `power`: power.v5.current (0A..8A) add up to zero; net `5V` in `top`: top.v5.current (-2A) add up to zero; net `5V` in `low`: low.v5.current (-2A) add up to zero)
   --> main.nsm:41:5
   |
41 |     .power.j1.mating ~ .low.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
error: (1 * low.j1.mating.pin_current) must always be at least (the lower of -(low.v5.current + top.v5.current) and power.v5.current), but 3A is not always above 0A..4A (the currents on net `5V` in `power`: power.v5.current (0A..8A) add up to zero; net `5V` in `top`: top.v5.current (-2A) add up to zero; net `5V` in `low`: low.v5.current (-2A) add up to zero)
   --> main.nsm:41:5
   |
41 |     .power.j1.mating ~ .low.j1.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

#### Isolated grounds

A board with a barrier, an isolated DC-DC converter or a digital isolator, has two grounds on purpose, and no copper may join them. The rail on the far side of the barrier says so with its `.isolated` (`std::sources::Rail`): `"none"`, the same as stating nothing, or what keeps its ground apart, in words, which the messages say back. It names its ground too, since a rail with no ground statement is on `GND` (ADR 0121):

```nsm
import std::parts::connector::{Header1x2, Socket1x2}
import std::sources::Rail

board Carrier {
    .main: Rail
    .iso: Rail { .isolated &= "isolated DC-DC"; .neg.net &= "ISO_GND" }
    .slot_a: Socket1x2
    .slot_b: Socket1x2
    .main.neg ~ .slot_a.p1
    .main.pos ~ .slot_a.p2
    .iso.neg ~ .slot_b.p1
    .iso.pos ~ .slot_b.p2
}

board Card {
    .supply: Rail
    .field: Rail { .neg.net &= "FIELD_GND" }
    .j1: Header1x2
    .j2: Header1x2
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
    .field.neg ~ .j2.p1
    .field.pos ~ .j2.p2
}

system Kit {
    .carrier: Carrier
    .card: Card
    // Two ground groups: carrier.GND + card.GND, and card.FIELD_GND + carrier.ISO_GND.
    .carrier.slot_a.mating ~ .card.j1.mating
    .carrier.slot_b.mating ~ .card.j2.mating
}
```

Each ground is a net of its own, so nothing else is read differently: a voltage is measured from its rail's own ground, the currents balance on each net apart, and the current through the ground contacts of a mate is that of the rails returning through them. Rails joined with `~` share `.isolated`, so a module's rail joined to the isolated one is on the same side, and a mate carries it to the rail of the other board it joins.

Two things are refused. An isolated rail of a board whose ground is the ground of another rail of the board that is not isolated, and not joined to it: the isolated rail that forgets its `.neg.net` is on `GND` with the rest. And mates that join an isolated ground to another ground of its board through the grounds of other boards: a card whose one `GND` meets both sockets above bridges the barrier.

```nsm fails
import std::parts::connector::{Header1x2, Socket1x2}
import std::sources::Rail

board Carrier {
    .main: Rail { .neg.net &= "GND" }
    .iso: Rail { .isolated &= "isolated DC-DC"; .neg.net &= "ISO_GND" }
    .slot_a: Socket1x2
    .slot_b: Socket1x2
    .main.neg ~ .slot_a.p1
    .main.pos ~ .slot_a.p2
    .iso.neg ~ .slot_b.p1
    .iso.pos ~ .slot_b.p2
}

board Card {
    .supply: Rail { .neg.net &= "GND" }
    .field: Rail { .neg.net &= "GND" }
    .j1: Header1x2
    .j2: Header1x2
    .supply.neg ~ .j1.p1
    .supply.pos ~ .j1.p2
    .field.neg ~ .j2.p1
    .field.pos ~ .j2.p2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot_a.mating ~ .card.j1.mating
    .carrier.slot_b.mating ~ .card.j2.mating
}
```

```text
error: the mates of `.carrier.slot_a` and `.card.j1`, `.carrier.slot_b` and `.card.j2` join `carrier.ISO_GND`, the ground of the isolated rail `.carrier.iso` (isolated DC-DC), to `carrier.GND`, another ground of `carrier`, through the grounds of other boards (the ground group card.GND + carrier.GND + carrier.ISO_GND); an isolated ground meets no other ground of its board, so the contacts on one side of the barrier need a ground of their own on the other board
   --> main.nsm:30:5
   |
30 |     .carrier.slot_b.mating ~ .card.j2.mating
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

The checker does not read the barrier part: it checks no isolation voltage, and it does not know which parts sit on which side.

#### The seat and the mated height

A connector states its seat, `.mating.seat`: how far above the face of its board its partner rests when the two are mated (ADR 0110). A header's seat is the top of its plastic, a socket's the top of its body. It is a fact of the part, whatever it mates with, so a mate's mated height, the distance between the faces of the two boards, is the two seats added, with both tolerances. The std 2.54 mm headers and sockets state it through their `header` catalog row, from the maker's drawing the row's `source` names: 2.50 +/- 0.20 mm for a header and 8.50 +/- 0.15 mm for a socket, so the header of `examples/two_boards.nsm` in its socket gives a mated height of 10.65 mm to 11.35 mm. The column is `optional`: a project's `header` row may leave it empty. The system scene places the boards by the mated height; a mate whose seat nothing states has none, and is never given a default or one from a part's `.height`, which is the tallest point of the part and not where its partner rests.

A project's own connector states its seat as its drawing gives it:

```nsm
import std::parts::connector::{Connector, Mating, Socket1x2}

/// A low-profile 2-pin header of a project's own. Its maker's drawing gives the plastic
/// 1.50 +/- 0.10 mm above the board.
part LowHeader provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
    }
    .mating: Mating {
        .kind &= "pin_header"
        .gender &= "header"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 2
        .seat &= 1.5mm +/- 0.1mm
    }
}

board Card {
    .j1: LowHeader
}

board Carrier {
    .slot: Socket1x2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

A seat is at or above the face of its board, and one below it is refused with its number:

```nsm fails
import std::parts::connector::{Connector, Mating, Socket1x2}

part SunkHeader provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
    }
    .mating: Mating {
        .kind &= "pin_header"
        .gender &= "header"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 2
        .seat &= -1mm
    }
}

board Card {
    .j1: SunkHeader
}

board Carrier {
    .slot: Socket1x2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

```text
error: Kit: `card.j1.mating.seat` is -1mm, and a connector's partner does not rest below its board's face
```

#### Contacts that are not at the pads' centres

The system scene lines two mated connectors up by a least-squares fit that puts each contact of one on its partner's, and checks that each lands within 0.1 mm (`mate_misaligned`, an error that `fab` of a system refuses on, ADR 0110). A contact is the centre of its pad's copper, which is where the pin is for a through-hole header or socket. The feet of a surface-mount pin header alternate either side of its pins, so the centres of its pads zigzag about the pins' axis: fitted on them, the second board would come out turned and the mate misaligned by more than a millimetre, for a connector that fits. Such a part states where each contact is with a `pads` block, `"1" .contact_offset = (-1.175mm, 0mm)` from the pad's centre (chapter _Pins, packages and ties_, _Where a pad's contact is_), and the fit and the check read the contacts and not the copper.

#### The body and the seat

A connector's body is its seat unless it says otherwise (issue #1324): the top of a header's plastic and the top of a socket's body are the surfaces the partner rests on, one surface with one tolerance. So the system scene measures a mated connector's body against the other board of its mate up to its seat, not up to its `.height`: the body moves with the seat across the whole tolerance, and the other board, which rests on the partner at the two seats added, never meets it, whatever the tolerance. The part's `.height`, its tallest point (the contacts that go into the partner), is still its body against every other part and board of the system.

Where the partner rests on something lower than the top of the body, the connector states its body apart, `.mating.body_height`, and the tolerance of the seat no longer moves it. The system scene then keeps the body out of the other board for the whole tolerance: the body at its most against the boards at the least mated height. Here the socket's least seat, 8.35 mm, keeps the 1.80 mm body well clear of the carrier:

```nsm
import std::parts::connector::{Connector, Mating, Socket1x2}

/// A 2-pin header of a project's own whose partner rests on a ledge 1.50 +/- 0.10 mm above the
/// board, below the top of its body, 1.80 mm.
part LedgeHeader provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
    }
    .mating: Mating {
        .kind &= "pin_header"
        .gender &= "header"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 2
        .seat &= 1.5mm +/- 0.1mm
        .body_height &= 1.8mm
    }
}

board Card {
    .j1: LedgeHeader
}

board Carrier {
    .slot: Socket1x2
}

system Kit {
    .carrier: Carrier
    .card: Card
    .carrier.slot.mating ~ .card.j1.mating
}
```

A body that reaches into the other board at its most is a `system_collision` whose message ends with the field and both numbers:

```text
the body of J1 (`card/j1`) and the board `carrier` fill the same space: ...; `card.j1.mating.body_height` reaches 1.800 mm at its most, and the boards' faces are 1.700 mm apart at the least mated height
```

A body below the face of its board is refused as a seat is (`` `card.j1.mating.body_height` is -1mm, and a connector's body does not reach below its board's face ``).

#### The area another board covers

A mate holds two boards rigidly to each other, so a board knows where the board mated on it lies before either is placed: over its own connector, the mated height above its face. Nothing about it is stated by hand (issue #1331). For each mate, each of its two boards gets a keepout-by-height that its connector carries:

- its area is the box round the other board's outline, put where the system scene puts that board: contact N on contact N, the other board turned over when its connector is on its top face;
- its limit, `.max_height`, is the mate's least mated height, the distance between the two boards' faces: a part taller than that stands in the other board;
- it is on the face the connector is on, wherever the placer puts the connector, forbids nothing else, and is named `System/member over connector` (`Kit/lamp over power_out`).

The board's placer keeps the parts too tall for it out from under the other board, and `layout check`, `fab` and the editor say a part that stands in it in the words of any height limit (_Height limits_ in [The shape of a board](23-the-shape-of-a-board.md)); the connector that carries it is not measured against it. `dev board3d --board System/member --format json` lists it among the board's `height_limits`, with the connector as its `carrier`:

```text
`tall` (R1) stands 12.00 mm tall on the top face, and the keepout `Kit/lamp over power_out` allows 10.65 mm there (1.35 mm too tall), where its body is, around (14.0, 10.0) mm from the board's top left corner
```

The area is known before placing only when the other board's connector has a place before its board is placed, a locked entry of its layout file or requirements of its physical file that pin it, and the other board's outline has a size (the largest its range allows). Otherwise there is no keepout, and `fab` says why with a note that names the connector to lock:

```text
Kit/power: note: the area `lamp` covers over `power_out` is not known before placing, so the placer of `power` does not keep the parts taller than the mated height (10.65 mm) out from under it: `lamp.power_in` has no place until `lamp` is placed; lock it in the layout file of `lamp` ...
```

The system scene checks the boards after placing in any case (`system_collision`), and it alone measures what stands on the other board's facing face and the pins through it: the keepout is the other board's face, not what hangs below it, and its box may be larger than an outline that is not a rectangle. A mate with no mated height gives no keepout.

#### A soldered joint

A board soldered to another is a mate too, of one of three soldered kinds (issue #1320): `soldered_pin` (pins soldered in the other board's plated holes), `castellated` (a board's edge half-holes soldered to the other's lands) and `land_grid` (a module's lands soldered to a land pattern, a surface joint). Its two genders are `module`, the board with the pins, the castellations or the lands, and `host`, the board with the holes or the land pattern: a module mates with a host. Contact N meets contact N with every check a header in a socket has, contact by contact: the roles, the ground the mate must carry, the ports it joins, the current and the contacts a partial mate names.

A soldered joint is face to face: the seat of each side is 0 mm, whether or not the part states it, so the mated height is 0 mm. The system scene places the module on the host with no gap, and does not count either connector against the other's board, where its pins or lands are soldered. A module's castellations and the host's lands, as a project writes them:

```nsm
import std::parts::connector::{Connector, Mating}
import std::sources::Rail

/// The castellated edge of a radio module, four half-holes at 1.27 mm. Invented.
part RadioEdge provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
        .p3 passive "P3" "3"
        .p4 passive "P4" "4"
    }
    .mating: Mating {
        .kind &= "castellated"
        .gender &= "module"
        .pitch &= 1.27mm
        .rows &= 1
        .positions &= 4
    }
}

/// The lands a host gives `RadioEdge`. Invented.
part RadioLands provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
        .p3 passive "P3" "3"
        .p4 passive "P4" "4"
    }
    .mating: Mating {
        .kind &= "castellated"
        .gender &= "host"
        .pitch &= 1.27mm
        .rows &= 1
        .positions &= 4
    }
}

board Radio {
    .supply: Rail { .pos.net &= "3V3"; .current &= -40mA..-5mA }
    .edge: RadioEdge
    .supply.neg ~ .edge.p1
    .supply.pos ~ .edge.p2
}

board Host {
    .rail: Rail { .pos.net &= "3V3"; .voltage &= 3.3V +/- 5% }
    .lands: RadioLands
    .rail.neg ~ .lands.p1
    .rail.pos ~ .lands.p2
}

system Kit {
    .host: Host
    .radio: Radio
    .host.lands.mating ~ .radio.edge.mating
}
```

A seat stated other than 0 mm on a soldered kind is refused with its number:

```nsm fails
import std::parts::connector::{Connector, Mating}

part PinnedModule provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
    }
    .mating: Mating {
        .kind &= "soldered_pin"
        .gender &= "module"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 2
        .seat &= 2mm
    }
}

part PlatedHoles provides Connector {
    pins {
        .p1 passive "P1" "1"
        .p2 passive "P2" "2"
    }
    .mating: Mating {
        .kind &= "soldered_pin"
        .gender &= "host"
        .pitch &= 2.54mm
        .rows &= 1
        .positions &= 2
    }
}

board Module {
    .j1: PinnedModule
}

board Host {
    .holes: PlatedHoles
}

system Kit {
    .host: Host
    .module: Module
    .host.holes.mating ~ .module.j1.mating
}
```

```text
error: Kit: `module.j1.mating.seat` is 2mm, and a `soldered_pin` joint is soldered face to face, so its seat is 0mm; remove the seat or state 0mm
```
