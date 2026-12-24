# Rules of today's std the new std cannot say yet

Each is a `// gap (page N):` comment in the file and definition named.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `sources.nsm`, `Rail.peak_current` | While one end bursts, the other ends' steady current adds to its peak; the capacitance across the rail gives the rest, down to the highest least voltage a load on it states | Page 10: no question gives the least voltage the loads on a net accept |
| `sources.nsm`, `Rail.voltage_floor` | A load's least supply voltage is judged from the floor up | Page 04: a relation that reads `min(.voltage)` cannot be told to read the floor |
| `sources.nsm`, `Rail.isolated` | An isolated ground is refused on the net of a rail that is not isolated, and across a system's mates | Page 10: no question gives the rails on a net |
| `parts/passive.nsm`, `Resistor.tune` | A part not fitted, with no value, gets no row and is judged over its `.tune` range | Page 08 4.3.5: every pick is a real row |
| `parts/passive.nsm`, `Switch` | A chain passes through a closed switch, and its current is held to its rating | Page 07: no DC element for a closed contact |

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
| `bus.nsm`, `PullUp`, `PullDown` | A pull-up on a line no part drives draws 0 to `supply.voltage / resistance`, and a board narrows the share of the time the line is low or high (`.line_low`, `.line_high`), how far a driver holds it above the supply (`.overdrive`) and the voltage the draw is worked at (`.supply_top`, `.line_top`); `I2cPullups` the same for its two lines | Page 07: the analysis gives a line no part drives no voltage, and judges each state of a driver with no share of time |

Not gaps: the skew of `Usb2` and `Can`, their lines as differential pairs, and the placement of a CAN termination by its connector come with the layout spec.
