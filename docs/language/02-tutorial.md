## Tutorial: the LED board, from `project init` to `board fab`

This chapter makes one board end to end: an LED on a 5 V supply, with a resistor that sets its current. netsmith picks the resistor and the LED from the catalogs, draws the schematic, places and routes the board, and writes what a board house needs to make and assemble it. It is the board of `examples/led.nsm`.

### Make a project

```sh
netsmith project init blink
cd blink
```

`init` writes a project: `netsmith.toml`, the manifest that names the project and says what it builds; `src/main.nsm`, the source of the board; and, for the people and the agents who work on it, `AGENTS.md`, the skills in `.agents/skills/`, and this guide and the spec in `docs/netsmith/`. Chapter _Projects and netsmith.toml_ says what else a manifest may hold.

### The board

`src/main.nsm` holds the LED board:

```nsm solve report
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board LedExample {
    /// Made by JLCPCB's two-layer process, on a board 1.6 mm thick.
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .led: Led { .current &= 5mA..15mA }

    .r1: Resistor

    /// The supply comes in through this header.
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

```text
board LedExample
  D1   CatalogLed      KT-0603R        LED_SMD:LED_0603_1608Metric                                C2286 Basic
  J1   Header1x2       Conn_01x02      Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical hand-soldered
  R1   CatalogResistor 330ohm          Resistor_SMD:R_0402_1005Metric                             C25104 Basic
  net GND: D1.1, J1.2
  net VCC: J1.1, R1.1
  net net-led.anode: D1.2, R1.2
```

Read it from the top. Each line is one construct of the spec, which the brackets name.

- `import` brings in definitions of the standard library, std ([13 Imports and files](../spec/13-imports-and-files.md)). Chapter _Standard parts_ shows how to use each of them, and _The standard library_ lists them all.
- `board LedExample { ... }` defines one board ([06 Definitions](../spec/06-definitions.md)).
- `.process: TwoLayer { ... }` gives the board a member named `process` of the type `TwoLayer` ([02 Members](../spec/02-members.md)). It says which factory makes the board and with which rules. `.stackup.thickness &= 1.6mm` narrows one of its values ([04 Relations](../spec/04-relations.md)): of the thicknesses the process offers, the board wants 1.6 mm.
- `.supply: Rail { ... }` is the supply that feeds the board from outside. `.voltage &= 5V +/- 5%` narrows its voltage to 4.75 V to 5.25 V ([01 Values](../spec/01-values.md)), and `.pos.net &= "VCC"` names the net on its positive pin.
- `.led: Led { .current &= 5mA..15mA }` is an LED that must carry 5 mA to 15 mA.
- `.r1: Resistor` is a resistor with nothing stated: netsmith picks its value.
- `.supply.pos ~ .power_in.p1` puts two pins on one net ([05 Connections](../spec/05-connections.md)).
- `.supply.pos ~> .r1 ~> .led ~> .supply.neg` is a chain: the positive pin, the resistor, the LED, the negative pin. One current passes through it, and the supply's voltage is shared between the resistor and the LED, so the chain ties the LED's current to the resistor netsmith picks.

A `///` comment is a doc comment of the member under it: the schematic and the editor show it.

### Build it

```sh
netsmith board build src/main.nsm --out out
```

`build` checks the file, picks a row of a catalog for each part ([08 Catalogs](../spec/08-catalogs.md)), and writes the KiCad schematic into `out/`. It prints the report above: each part with its designator, the row picked, its footprint and its part number at JLCPCB, and each net with its pins.

The chain decides the resistor. With the supply at 4.75 V to 5.25 V and the LED's forward voltage over its whole range, netsmith picks the first resistor whose worst case keeps the current between 5 mA and 15 mA, and a package whose power rating holds for the current it really carries. Every value is checked at its worst case, not at its typical one.

`build` also writes the pick lock, `src/main.lock.toml`, beside the source: the row picked for each part and the designator each one got. The next build keeps those picks while they still fit, so a pick never moves because a catalog gained a row. Commit the lock with the source; `netsmith project lock --update` picks again on purpose, and its diff is what to review.

### A mistake

A misspelt member is an error of the checker, with the line and the column that are wrong:

```nsm fails
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board LedExample {
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .led: Led { .curent &= 5mA..15mA }

    .r1: Resistor

    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

```text
main.nsm:10:18: error: `curent` is not a member of this Led; did you mean `.current`? [02-not-a-member]
```

A requirement that no row of a catalog meets is an error too: the message names the nearest rows and why each one fails.

The skill `netsmith-read-errors` says how to read each kind of message, and what to change.

### The shape of the board

With no physical file, netsmith makes the outline as small as the parts allow. A board that must fit somewhere states its outline in its physical file, `src/main.physical.nsm`, beside the source:

```nsm solve place
import std::sources::Rail
import std::parts::passive::{Led, Resistor}
import std::parts::connector::Header1x2
import std::mfg::jlcpcb::TwoLayer

board LedExample {
    /// Made by JLCPCB's two-layer process, on a board 1.6 mm thick.
    .process: TwoLayer { .stackup.thickness &= 1.6mm }
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }

    .led: Led { .current &= 5mA..15mA }

    .r1: Resistor

    /// The supply comes in through this header.
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2

    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

```nsm-physical
import std::pcb::Outline

physical for LedExample {
    case {
        .outline: Outline { .width &= 20mm; .height &= 15mm; .corner_radius &= 1mm }
    }
}
```

The source says what the circuit is and the physical file where it goes: the outline, the holes, the parts that must stand at a place. Chapter _The shape of a board_ has the rest of the physical file, and the layout file, where the placer's positions and a person's are kept.

### Make it

```sh
netsmith board fab src/main.nsm --out fab
```

`fab` builds the board again, places and routes it, runs netsmith's own design rules check, and writes for each board a Gerber zip, `bom.csv` and `cpl.csv` for assembly, the KiCad board, a 3D model and `fab-notes.txt`. It needs no KiCad. Read `fab-notes.txt` before you order: it lists what a person must check in the board house's preview. The skill `netsmith-prepare-fab-order` walks through it, and `netsmith project order` packs the files of every board the manifest orders.

### What next

- `netsmith view editor` opens the project in the editor: the source, the schematic and the board side by side, each rebuilt as you type.
- Chapter _Standard parts_ shows how to use std's supplies, regulators, capacitors, connectors and processes.
- The spec says what each construct of the language means, and the message you get when you misuse it.
