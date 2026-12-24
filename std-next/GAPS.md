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
