# Rules of today's std the new std cannot say yet

Each is a `// gap (page N):` comment in the file and definition named.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `sources.nsm`, `Rail.peak_current` | While one end bursts, the other ends' steady current adds to its peak; the capacitance across the rail gives the rest, down to the highest least voltage a load on it states | Page 10: no question gives the least voltage the loads on a net accept |
| `sources.nsm`, `Rail.voltage_floor` | A load's least supply voltage is judged from the floor up | Page 04: a relation that reads `min(.voltage)` cannot be told to read the floor |
| `sources.nsm`, `Rail.isolated` | An isolated ground is refused on the net of a rail that is not isolated, and across a system's mates | Page 10: no question gives the rails on a net |
| `parts/passive.nsm`, `Resistor.tune` | A part not fitted, with no value, gets no row and is judged over its `.tune` range | Page 08 4.3.5: every pick is a real row |

## Not gaps: rules that come with a later step or spec

- **Step 4 (diodes):** a chain's first part with a reverse rating is held to `Rail.reverse_peak`; a diode behind a fuse is rated for `Fuse.limit_current` (`upstream(Fuse)`).
- **Step 6 (regulators):** a charger is held to its `Cell` (float voltage, thermistor window, charge current) and to `Rail.charge_time_limit`.
- **The layout spec:** `Rail.min_track` and `.min_clearance`, the track and pair interfaces of today's `sources.nsm`, and `Supercap.height_growth`.
- **Cut by page 14:** `Reverse` and `ReversePath`, now a DC statement's `reverse_drop:` and `reverse_max_current:`; `Corner`, now `Environment.life`.
- **No source yet:** the margins of `Capacitor.voltage_margin` (1.5) and `Resistor.power_margin` (one half) cite page 09 4.2.2 and the owner's decision of 2026-12-24 (issue #331); no maker's document for either factor has been read.

## New std, step 5: `logic.nsm` and `bus.nsm`

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `logic.nsm`, `Levels.swing` | A driver that states a swing gives its net exactly that range, for the receivers' absolute maxima and a resistor's current | Page 07: a pin that drives is low or high at its part's `power` nets (4.2.8), and no operand gives it another range |
| `logic.nsm`, `Levels.ii`, `.roh`, `.rol` | The DC analysis reads `.ii` as a pin's leakage, and `.roh` and `.rol` in place of the resistance the levels' test currents give | Page 07: a pin that drives is an ideal source, and no element reads either |
| `logic.nsm`, `Logic` | Every output's `voh` on a net is at least the `vih` of every input there, and its `vol` at most their `vil` | Page 10: no question gives the drivers and the receivers of a net, and an interface cannot ask for its own ends (`ends(.x)` names a member). `Logic` judges a receiver's settled voltage instead (page 14's check), which reads the driver's supply, not its `voh` |
| `bus.nsm`, every bus with roles | How many ends of a role a bus may have (`limit 1`: one SPI master, one SWD probe, one USB host and one device, one SIM host and card, two UART ends) | Page 10: an interface cannot ask for its own ends, and no definition holds a bus |
| `bus.nsm`, every bus | Two pins of a net do not both drive it (two SPI masters, a UART's `tx` joined to a `tx`) | Page 10: no question gives the kinds of the pins on a net |
| `bus.nsm`, every bus with roles | A pin's row agrees with its end's role (the `bus role` finding, ADR 0064) | Page 10: the role's narrowing replaces the row's kind, and no question reads the row |
| `bus.nsm`, `Uart` | `~` between two UARTs crosses them, `tx` to `rx` and `rts` to `cts` | Page 05: a join pairs members by name. A DTE joins a DCE with `~`; two DTEs are joined pin by pin |
| `bus.nsm`, `Spi` | A net holds the select of one slave (`single`), and a slave's MISO that shares a net with another slave's is `tri_state` in its row | Page 10: as the two rows above |
| `bus.nsm`, `CanTermination` | The resistor's current is `differential / resistance`, from which its power and its track are worked out | Page 07: a transceiver's `bidirectional` rows drive its lines rail to rail, not at the differential level of ISO 11898-2. The module checks the resistor's rating against the level instead |
| `bus.nsm`, `PullUp`, `PullDown` | A pull-up on a line no part drives draws 0 to `supply.voltage / resistance`, and a board narrows the share of the time the line is low or high (`.line_low`, `.line_high`), how far a driver holds it above the supply (`.overdrive`) and the voltage the draw is worked at (`.supply_top`, `.line_top`); `I2cPullups` the same for its two lines | Page 07: a line no part drives sits at the pull-up's supply (an input draws nothing, and a header's pin what it states), so it draws nothing; a line with a pin whose current nothing states has no voltage; and each state of a driver is judged with no share of time |

Not gaps: the skew of `Usb2` and `Can`, their lines as differential pairs, and the placement of a CAN termination by its connector come with the layout spec.

## New std, step 4

`parts/diode.nsm` and `parts/transistor.nsm`. Step 4's two rules of the list above are written:
the first part of a chain with a reverse rating is held to `Rail.reverse_peak`, and a diode
behind a fuse to the least `Fuse.limit_current` in front of it.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `parts/diode.nsm`, `Diode`, `Schottky` | A diode wired to conduct across a rail is refused, `.bias >= -.forward_voltage` (ADR 0088) | Page 01: a conducting diode's bias is the analysis's forward drop, which the judge, widening the arithmetic, finds a picovolt past the bound, so it would fail every diode in a chain. Page 07: the analysis finds no state for a diode that shorts a rail and reports nothing |
| `parts/diode.nsm`, `Zener` | A Zener is in a `~>` chain (its `bridge`), and the board states its current | Page 07: no DC element for a Zener in breakdown (today's ADR 0076 left it to the owner), so it is a boundary, joined with `~` |
| `parts/diode.nsm`, `Tvs`, `TvsBidirectional` | Across a rail, it bounds the rail's `.peak` by its clamping voltage (ADR 0146) | Page 10: no question gives the rail a part is across |
| `parts/transistor.nsm`, `NMosfet`, `PMosfet` | `.body_diode_voltage` puts the body diode in the circuit the levels check reads | Pages 07 and 14: `nmos` and `pmos` take no `reverse_drop:` |

## New std, step 6

`parts/regulator.nsm` is written: the buck (`BuckIc`, `Buck`, `BuckConverter`, `FeedbackDivider`, the LT8641, RT8059 and TPS54202), the LDO (`LdoIc`, `CatalogLdo`, `Ldo`, `LinearRegulator`) and `Charger`, which holds a cell to it and `Rail.charge_time_limit`.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `parts/regulator.nsm`, `BuckIc` | An IC's quiescent current (the LT8641's `.quiescent_current`) is the fourth operand of `dc switching_regulator`, added to what its input draws | Page 07: `switching_regulator` has no `quiescent:` operand |
| `parts/regulator.nsm`, `LdoIc.dropout` | A row may have a curve file of its dropout over the output current and the board's temperature (`curves/ldo/<row>.csv`) | Page 11: a curve has one axis |

Not gaps:

- **Cut by choice 5:** `Buck.voltage_margin`. Each capacitor is rated for its rail's peak, and std's `Capacitor.voltage_margin` warns under 1.5 times.
- **Reached from outside:** `Buck.max_input_voltage` and `.divider_current`, which a board read because a relation could not reach inside a module. Page 04 lets it: `.reg.ic.max_input_voltage`, `.reg.divider.current`.

## New std, step 7

`parts/switch.nsm` (`LoadSwitch`, `PmosLoadSwitch`), `parts/logic.nsm` (`Sn74lvc1g04`, `LevelTranslator`, `CatalogLevelTranslator`) and the LMR16006Y in `parts/regulator.nsm`. The `Switch` gap of the first table is closed: a closed contact is `dc resistor` over `.contact_resistance` (none by default), so a chain passes through it and the analysis gives it the chain's current.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `parts/switch.nsm`, `LoadSwitch` | The switch's quiescent current is an operand of `dc load_switch`, added to what its input draws | Page 07: `load_switch` has no `quiescent:` operand |
| `parts/switch.nsm`, `LoadSwitch` | The switch is on only when something can drive its enable high; otherwise the DC analysis leaves it open and the power tree says its output has no source | Page 07: `load_switch` is a resistance at DC whatever is on its enable, which only times its output (page 14) |

Not gaps:

- **Closed by page 07 4.2.10 (2026-12-25, stated 2026-12-27):** the LMR16006Y's catch diode carries what it carries while the switch is off, (1 - D) x IOUT. It fills `BuckIc`'s `.catch`, which the DC statement names (`catch: .catch`), and the DC analysis gives it that share on top of the switch pin's current, so its trial is judged with it and the switch node and GND are sized for it.
- **The layout spec:** the LMR16006Y's layout block (SNVSA24 11.1, items 1 to 3).
- **Not checked today either:** a logic level's load (`.y.voh &= ... at 100uA`). The level is a plain voltage, and its doc comment names the load.
- **Page 07 4.3.5:** a feature that only some of a load switch's order codes have is a `Bool` column of its provider's order table, not `.needs` and `.variants`.

## New std, step 9

`parts/mcu.nsm` (the ATtiny13A) and `radio.nsm` are written.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `parts/mcu.nsm`, `Attiny13a.levels` | The levels of a part's plain pins (issue #1190) are judged against what drives and reads the net of each pin it uses as GPIO | Page 07b: an offered `Pin` has no levels, and an offered `Logic` would make its reference rail's pins lines (4.1.2) |
| `parts/mcu.nsm`, `Attiny13a.pb5` | PB5 is the reset and offers dW, ADC0 and PCINT5 | Page 07b: the reset's line is an interface's pin, which is fixed (4.1.5), and a pin joined inside its part carries no line (4.2.3) |
| `parts/mcu.nsm`, `Attiny13a`, the programming pins | `SCK` is an input function of PB2, and `MOSI` and `MISO` functions of PB0 and PB1 (Table 17-7), for an SPI slave end with `.levels` | Page 07b: an offer's optional pin is not a line (4.1.2), and `Spi.miso` and `.cs` are optional, so an offered SPI slave has no MISO and fails its own check on every board. A board joins its programmer to the pins |
| `radio.nsm`, `Radio`, `Antenna` | The check after the solve follows the RF path from `.rf` through two-pin parts, never through a rail's net, and holds each antenna's gain in each overlapping band to the radio's `.max_antenna_gain` | Page 10: no question follows a path through parts, and none gives the members of a type a part declares (its bands) |

Physical, for the layout spec (`// physical:` in `radio.nsm`):

| Where | Today's rule | Where it goes |
|---|---|---|
| `radio.nsm`, the feed net | A radio's RF net is spaced and kept short as RF | P3 4.2 (`.carries &= Carries::Rf`) and 4.3 (`.one_layer`) |
| `radio.nsm`, the feed's impedance | The trace to the antenna has the grant's impedance on the stackup | P3 4.1 (`TrackImpedance`) |
| `radio.nsm`, `Radio.reference_design`, a chip antenna's clearance | The grant's reference design and the antenna's keep-out | P3 3.2 (the part's `layout` block, `keepout ... forbid copper`), and a board's own antenna area P2 4.3 |

Not gaps:

- **Today's std has no decoupling, strapping or boot rule for the ATtiny13A,** and no radio part with a matching network: none is invented here. A microcontroller whose datasheet asks for them states them in its `support` section when it is ported.
- **`std/kicad.toml`'s footprint for the ATtiny13A** is cut by page 13.
- **The VCC + 0.5 V limit of PB0 to PB4** is a check of the pins' voltages, `io_abs_max`, since a row's limit is a constant.

## New std, step 8

`parts/connector.nsm` and `parts/mechanical.nsm` are written: `Mating` (with `MateKind`, `Gender` and `Keying`), `Connector`, `MatingConnector`, the eleven headers and sockets, the coaxial jack, the USB Type-C parts, the OBD-II plug, the programming pads, the holes, the fiducial, the test point, the label and the logo.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `parts/connector.nsm`, `Mating.contacts` | A mate may join some of a connector's contacts (`.mating.contacts &= 3..10`: a 1x8 header in a 1x10 socket) | Page 05: a join of two groups pairs every member, and two groups of different counts do not join |
| `parts/connector.nsm`, every mate | Each contact is judged by what it carries on its two boards: a ground against a power or a signal contact, two outputs, an input nothing on its line drives, a mate with no contact that is ground on both boards | Page 10: no question gives the kinds of the pins on a net, and `connected` is false across boards |
| `parts/connector.nsm`, `Mating.keyed` | A mate whose pinout also works turned end for end warns unless a connector is keyed (the `mating` guideline) | Page 10: no question gives the nets behind the contacts on the other board |
| `parts/connector.nsm`, `MatingConnector` | The two connectors of a mate are on different boards, and a connector is in one mate (a stack-through one in two) | Page 10: no question gives the board of an end, and `ends` reaches through a stack-through connector. std counts the connectors of a stack that are not stack-through, so a header in two stack-through connectors at once is not found |
| `parts/connector.nsm`, every mate | The mate joins the boards' ports whose pins are on its contacts' nets (a card's rail to the carrier's supply) | Page 06 4.7.3: a mate carries the interfaces of the two connector parts, and a header has none but its `.mating`. The DC analysis joins the two boards' nets through the contacts, so a card's rail that states no voltage takes the carrier's voltage (page 07 4.2.7); the rails' other shared values (`.peak`, `.isolated`) are not joined |
| `parts/connector.nsm`, every header and socket | The current of a rail through a mate is held to `N x pin_current` of the N contacts that carry it | Page 07: a contact has no resistance in the DC analysis, so the share of each contact on one net is not known: one may carry the whole current. Each pin is held to `.mating.pin_current` by its `.current`, the current through its contact on a mated header (page 06 4.7.3), what the board states its wires carry otherwise (0 A by default) |
| `parts/mechanical.nsm`, `TestPoint` | A test point draws nothing: the old sum leaves it out of its net's current | Page 07 4.2.4: a part with no DC statement is a boundary, so its `passive` pin's current is unknown and so is every current on its net. As an `input` it draws none (4.2.9), but the search then stops on `two_buck`'s 3.3 V stage (#1845), so it stays `passive` |
| `parts/mechanical.nsm`, `MountingHole`, `PlatedHole` | `.diameter` states a drill of any size, and netsmith draws its footprint | Page 07: a part's footprint is its `.package`, and nothing makes a package from a value. The drill is its package (`"2.375mm drill"`, `"4.5mm plated drill"`), the spelling the design stage already reads |

Not gaps:

- **A part's height** is a part fact (P3 3.1): `.height`, `.standoff` and `.pin_protrusion` are built in, a catalog's `height` column gives a row's (today's `height` cells, each with its evidence in the row's `source`), and a hole, a fiducial and a test point state `.height &= 0mm`.
- **The physical file:** the room a screw's head keeps clear (`MountingHole.head_diameter`), a label's least text and a logo's drawing, where the system scene puts the boards by their seats, the face of each mate of a stack-through connector, and `pin1_unmarked`.
- **No part number:** the coaxial jack, the USB Type-C receptacles and the OBD-II plug have std's pin table and a catalog with no row (`catalogs/coax.csv`, `usb_c_power.csv`, `usb_c2.csv`, `usb_c_receptacle_16p.csv`, `obd2_m.csv`), since no row of theirs has a recorded source. A project adds the part it buys.

## New std, step 10

`mfg/jlcpcb.nsm`, `mfg/jlcpcb_buildups.nsm` and `mfg/acme.nsm` are written: `TwoLayer`, `FourLayer` and `SixLayer` (providing `Process`) with JLCPCB's 12 default offers and its 96 other build-ups, `HdiFourLayer`, `HdiSixLayer` and `HdiEightLayer` (providing `HdiProcess`, with no provider: the board states its build-up), ACME's `EightLayer` and `TenLayer` (`.fictional &= true`), and `VCutPanel`. `stackup.nsm` is not ported: its types are built in (P9).

| Where | Today's rule | What the spec or the tools lack |
|---|---|---|
| `mfg/jlcpcb.nsm`, `mfg/acme.nsm`, every process of more than two layers | Each inner layer is a plane on a net or a signal layer, and each outer layer may have a pour (`.inner1.net`, `.inner2.use`, `.top.net`) | The areas (`Plane`, `Pour`, P9 4.8), which are being built: until then a board on one of these processes has no layout on the reset road (`P9-not-built`), and `reset::process::read_process` reads its build-up with no inner layer's use |

Not gaps:

- **The panel** (`VCutPanel`) is ported as an interface of today's figures; P2 4.6 freezes the panel. The reset road's bridge reads a board's `.panel: VCutPanel { ... }` member with these figures (switch plan C3), and `.name` names the panel.
- **Every provider in std is a candidate** of `FourLayer` and `SixLayer` (page 13 4.4.1), the 96 build-ups too, where today only a file that imports `jlcpcb_buildups` reaches them. std lists `jlcpcb.nsm`'s defaults first, so a board that states nothing, or only a thickness, gets the same build-up as today.

## Example ports, batch 4

`enclosure_sensor` is ported to `crates/netsmith-realize/tests/fixtures/ports/` and `power_manifold_charger` to `tests/fixtures/projects/power_manifold_charger/`, a project folder. What they found that std-next lacks:

| Where | Today's rule | What std-next lacks |
|---|---|---|
| `parts/passive.nsm`, `Switch` | A board places a `Switch` with no part number (the enclosure's write-protect switch) | `Switch` is a generic with no provider, and states no `.kind`: a board writes its own part that provides it (`enclosure_sensor`'s invented `TactSwitch`), which is an `Ic` by default (12 4.1.3) |
| `parts/connector.nsm`, `ProgrammingPads6` | A project narrows `.package` to a footprint of its own `kicad.toml` (`TC2030-NL-connect`, the pads as `connect` pads) | `.package &= "TC2030-NL"` and its pin table are fixed: a project's variant is a part of its own, or the physical file's |

## Example ports, batch 6

`easyduino_esp32s3` and `orbit` are ported to `tests/fixtures/projects/`. What they found that std-next lacks:

| Where | Today's rule | What std-next lacks |
|---|---|---|
| `parts/transistor.nsm` | The example writes its own NPN transistor (`Ss8050`) for the auto-reset circuit | No bipolar transistor and no DC element for one: the port keeps the example's part, a boundary (07 4.2.4) |
| `parts/connector.nsm` | The example's DevKitC headers are one part of 44 pads with no part number, soldered by hand | A part needs a number (12-no-mpn): the port invents one. Its pins state no current, as std's headers do with `.current ?= 0A` |
| `parts/regulator.nsm` | `orbit`'s TPS63802 buck-boost is the example's own part, with no DC element | No buck-boost IC generic (`BuckIc` is a buck): the 3.3 V rail it makes is held by nothing |
