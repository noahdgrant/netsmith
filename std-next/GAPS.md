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

## New std, step 6

`parts/regulator.nsm` is written: the buck (`BuckIc`, `Buck`, `BuckConverter`, `FeedbackDivider`, the LT8641, RT8059 and TPS54202), the LDO (`LdoIc`, `CatalogLdo`, `Ldo`, `LinearRegulator`) and `Charger`, which holds a cell to it and `Rail.charge_time_limit`.

| Where | Today's rule | What the spec lacks |
|---|---|---|
| `parts/regulator.nsm`, `BuckIc` | An IC's quiescent current (the LT8641's `.quiescent_current`) is the fourth operand of `dc switching_regulator`, added to what its input draws | Page 07: `switching_regulator` has no `quiescent:` operand |
| `parts/regulator.nsm`, `LdoIc.dropout` | A row may have a curve file of its dropout over the output current and the board's temperature (`curves/ldo/<row>.csv`) | Page 11: a curve has one axis |

Not gaps:

- **Step 4 (diodes):** the LMR16006Y, whose application circuit has a Schottky catch diode, waits for `std::parts::diode`, with its row (`data/jlcpcb/catalog/lmr16006y.csv`) and its layout guidelines (the layout spec).
- **Cut by choice 5:** `Buck.voltage_margin`. Each capacitor is rated for its rail's peak, and std's `Capacitor.voltage_margin` warns under 1.5 times.
- **Reached from outside:** `Buck.max_input_voltage` and `.divider_current`, which a board read because a relation could not reach inside a module. Page 04 lets it: `.reg.ic.max_input_voltage`, `.reg.divider.current`.
