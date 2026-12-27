# 07 Pin tables, the DC statement, and a part's order codes

## 1. What this page covers

A part says three things that no other definition says:

- **its pins:** the datasheet's pin table, by package;
- **what it is at DC:** one statement, which gives the chain its terminals, the DC analysis its model, and the part its basic equations;
- **what can be ordered:** its order codes, each with the values that code has and the source the row was read from.

Pin functions (the choices of a microcontroller's pins, its peripherals and the hardware they share) are page 07b.

## 2. Syntax

### The pin table

```nsm
pins "SOT-23-5" "SOT-353" {
    //  pin       kind        name   pads
    .vin.pos      power       "IN"   "1"
    .vin.neg      power       "GND"  "2"
    .en           input       "EN"   "3"   may_float
    .nc           no_connect  "NC"   "4"
    .vout.pos     power       "OUT"  "5"   abs_max 6V from .vin.neg
}
```

A row is the pin's path, its kind, the name the datasheet prints, its pads, and then optional words. A pin with several pads lists them all (`"1" "2" "9"`). A table names the packages it holds for. A table with no package holds for every package.

| Kind | Meaning | Must be joined |
|---|---|---|
| `power` | A supply pin. Whether it takes or gives is the sign of its rail's current. | yes |
| `input` | A signal the part reads. | yes |
| `output` | A signal the part drives. | no |
| `bidirectional` | Both. | no |
| `tri_state` | An output that drives only while selected. | no |
| `open_drain` | An output that only pulls low; a pull-up sets the high. | no |
| `passive` | A pin with no direction (a resistor's). | no |
| `no_connect` | A pin that must stay open. | never |

The words after the pads:

| Word | Means |
|---|---|
| `may_float` | A pin that must be joined by its kind may be left open (the datasheet pulls it inside). |
| `must_join` | A pin that may float by its kind must be joined (an exposed pad that carries heat). |
| `abs_min V`, `abs_max V`, `from .pin` | The absolute limits of the pin's voltage, against the pin `from` names. Every limit names one. |
| `fn ...` | The functions the pin can take (page 07b). |

### The DC statement

```nsm
dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage, current: .current)
dc nmos(gate: .g, drain: .d, source: .s, threshold: .gate_threshold, on_resistance: .on_resistance)
dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)
dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency)
dc source(rail: .vbatt)
dc open(a: .a, b: .b)
dc load_switch(input: .in, output: .out, enable: .en, on_resistance: .on_resistance)
```

One statement names the element and binds its operands to the part's members, by name. There are nine elements: `resistor`, `diode`, `nmos`, `pmos`, `linear_regulator`, `switching_regulator`, `source`, `load_switch` and `open`, a part that carries no current at DC (a capacitor).

### The order codes

```nsm
order (.mpn, .manufacturer, .package, .vout.voltage, .gnss) {
    "LDO9-33-DFN"   "Acme"  "DFN-8-EP"  3.3V +/- 2%  false   source "Acme LDO9 datasheet rev. C, table 1, p.3"
    "LDO9-33-SOT"   "Acme"  "SOT-23-5"  3.3V +/- 2%  false   source "Acme LDO9 datasheet rev. C, table 1, p.3"
    "LDO9-50-SOT"   "Acme"  "SOT-23-5"  5V +/- 2%    false   source "Acme LDO9 datasheet rev. C, table 1, p.3"
}
```

The header lists the members that each row gives a value. Each row is one order code, with its values in the order of the header and its `source` at the end.

## 3. An example

```nsm
/// A fixed-output LDO in two packages. Invented.
part Ldo9 {
    .designator &= "U"
    .vin: Rail
    .vout: Rail
    .vin.neg ~ .vout.neg                      // `.vout.neg` is an alias: it needs no row
    .dropout: Voltage
    .quiescent_current: Current
    .vin.voltage >= .vout.voltage + .dropout

    dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)

    pins "DFN-8-EP" {
        .vout.pos power      "OUT"   "1" "2"
        .sense    input      "SENSE" "3"
        .vin.neg  power      "GND"   "4" "9"
        .nc       no_connect "NC"    "5"
        .en       input      "EN"    "6"
        .vin.pos  power      "IN"    "7" "8"   abs_max 6V from .vin.neg
    }
    pins "SOT-23-5" {
        .vin.pos  power      "IN"  "1"   abs_max 6V from .vin.neg
        .vin.neg  power      "GND" "2"
        .en       input      "EN"  "3"
        .nc       no_connect "NC"  "4"
        .vout.pos power      "OUT" "5"
    }

    order (.mpn, .package, .vout.voltage, .dropout, .quiescent_current) {
        "LDO9-33-DFN" "DFN-8-EP" 3.3V +/- 2% ..250mV 1uA..5uA  source "Acme LDO9 rev. C, p.3"
        "LDO9-33-SOT" "SOT-23-5" 3.3V +/- 2% ..250mV 1uA..5uA  source "Acme LDO9 rev. C, p.3"
    }
}

board Probe {
    .input: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VIN" }
    .u: Ldo9 { .package &= "DFN-8-EP" }       // leaves one order code
    .input ~ .u.vin
    .u.en ~ .u.vin.pos
    .u.sense ~ .u.vout.pos
    .out: Rail                                // what the board is for: the 3.3 V output
    .u.vout ~ .out
}
```

## 4. Rules

### 4.1 Pin tables

1. **A row declares the pin it names.** The pin is a plain pin of the part (`.en`) or a pin of one of its interfaces (`.vin.pos`). A row may not name a pin already declared with `: Pin`, nor an interface or a value.
2. **A part has one table with no package, or one table per package.** A package appears in one header only. A table that names packages needs the part's `.package` (page 12). The order codes give it as a column. A part with no order codes states it itself, naming one of its tables' packages: `.package &= "QFN-32"`.
3. **A pin has one kind, one datasheet name, one `may_float` or `must_join`, and one set of absolute limits in every package.** Its pads and functions may differ between packages. A pin that a package lacks does not exist in that package.
4. **An alias is a pin that has no row but is joined inside the part to a pin that has one** (`.vout.neg ~ .vin.neg`). It needs no pad. A pin with no row and no alias that is joined to anything is an error.
5. **A pin must be joined by its kind, or by `must_join`, unless `may_float` says otherwise.** A board may say a pin is meant to stay open with `unused` (page 05). "Joined" means a pin of another part, a line of an offer (page 07b), or a pin of a bundle the board declares is on its net. The part's own pins count only through such a net, which is how `Probe`'s `.u.en ~ .u.vin.pos` is joined.
6. **Absolute limits are written only in the row.** A generic's pin states limits that every provider's row must meet or tighten (page 06). A provider's row that states no limit has the generic's.
   A limit may be a range (`abs_max 5.5V..6V`, a datasheet that gives a minimum and a typical). It is judged at its strict end: the low end of an `abs_max`, the high end of an `abs_min`.
7. **The pin's member type in a generic or an interface** is `Pin` with an optional kind, `.signal: Pin passive`, and its limits: the same facts as a row, without a name or pads.

### 4.2 The DC statement

1. **A part has one DC statement for each rail it gives, or one in all.** A generic may state it for its providers, who then do not.
2. **The statement is the part's whole DC physics.** It gives:
   - **the terminals of a chain** (page 05): the first operand and the second (`from` and `to`, `anode` and `cathode`, `drain` and `source`, `input` and `output`) are the pins or rails a chain enters and leaves by;
   - **the model of the DC analysis;**
   - **the equations,** which the language writes once, for the element: a resistor's `.drop == .current * .resistance`, a diode's `.current >= 0A`, a linear regulator's `.input.current == -.output.current + .quiescent`, a switching regulator's power balance. The part does not write them again.
3. **Operands are given by name, and each is a member of the part** of the quantity its place needs. Those marked `?` may be left out:

   | Element | Operands |
   |---|---|
   | `resistor` | `from`, `to`, `resistance`, `current?`, `drop?` |
   | `diode` | `anode`, `cathode`, `forward_voltage`, `current?` |
   | `nmos`, `pmos` | `gate`, `drain`, `source`, `threshold`, `on_resistance` |
   | `linear_regulator` | `input`, `output`, `quiescent?`, `dropout?` |
   | `switching_regulator` | `input`, `output`, `efficiency`, `catch?` |
   | `load_switch` | `input`, `output`, `enable`, `on_resistance` |
   | `source` | `rail`, `on?`, `rise?` |
   | `open` | `a`, `b`, `capacitance?` |

   The regulators and the load switch also take page 14's operands. A rail operand (`input: .vin`) is an interface with two pins, the first declared the positive one, so the element holds the voltage between them and names no member of `Rail`.
   `catch:` names a part, not a pin, a rail or a value: a member of the part that is itself one part with a `dc diode` statement, the catch diode of an asynchronous buck, which the IC's `support` section declares or fills (page 06: `BuckIc`'s `catch: .catch`). A synchronous regulator gives no `catch:`, or names an `optional` member its provider leaves empty.
4. **A part with no DC statement is a boundary:** a DC analysis cannot see through it, and a chain cannot pass through it.
5. **A part's limits stay relations of its own,** written by std: `.drop * .current <= .max_power`.
6. **`open` carries no current at DC** and gives a chain its two terminals. The analysis still gives the voltage across it: a capacitor's bias is `voltage(.a, .b)` (page 10).
7. **A source or a regulator holds its output rail at that rail's `.voltage`,** as a voltage source. The DC analysis and the relations are one system, solved together, so `voltage(.pos, .neg)` of a rail and its `.voltage` are one value. A rail a board states and nothing in the board holds (page 04's `Panel`) is held from outside the board, unless a chain feeds it: a rail that states no voltage, whose positive pin is joined to a held rail's through parts a current runs through (a fuse, a resistor, a diode, a switch) or through a mate's contacts (page 06), is fed by them, and its voltage is the DC analysis's. A rail that states its voltage is held from outside still.
   A relation may read what the analysis gives, and the analysis then reads its value: a header's pin stated as what a regulator draws, `.power_in.p1.current &= -.reg.vin.current`, carries that draw, worked out from the analysis. A value that the analysis reads back while working it out, through the current or the voltage it reads, is a cycle and an error: a header's pin across a coin cell stated as what the cell gives, which is what the header's pin draws. Taken for the owner's review on 2026-12-25 (`docs/research/checker-open-questions.md`).
8. **A pin that drives is low or high at DC,** by its kind: an `output`, `bidirectional` or `tri_state` pin is low or high, and an `open_drain` pin low or released. The analysis judges every state, so a pull-up's current is the range over them. Low and high are the nets of the part's lowest and highest `power` pins, rail to rail; std's checks judge `vol` and `voh`. A pin's kind is the language's, so this names no std member.
9. **An `input` pin whose `.current` nothing states draws none.**
10. **A switching regulator's catch diode carries its share of the period.** The diode its `catch:` operand names is the catch path of an asynchronous buck (the LMR16006Y's Schottky from ground to SW). The analysis holds the output at its average, where such a diode blocks, but it conducts the inductor's current while the switch is off. So the analysis gives it `(1 - D) x I`, with `I` what the output gives and `D = Vout / Vin`, the output's voltage over the input's, held to `0..1`. The share enters the anode, leaves the cathode and is the diode's `current:`, on top of what the network's solve gives it. It is in no balance: the output still gives the inductor's whole current, which the switch pin carries while the switch is on, and the input draws what the output gives. So a net the diode is on carries the switch's current and the diode's together. Where the diode sits is the board's: behind a sense resistor, or on a switch node that is not the regulator's output, it carries the same share. A diode that no `catch:` names gets no share, wherever it is. A regulator or a diode in a tail has no catch path. The owner's decision of 2026-12-27 (`docs/research/checker-open-questions.md`).

### 4.3 Order codes

1. **A row is one thing that can be ordered:** an order code, with the values the code has and the source the values were read from. A row with no source is an error (the data rule of `data/jlcpcb/README.md`).
2. **The header lists members of the part,** by path. A member may be of any value type, an enum, `Bool` or text. A row gives each a constant of its type. A range is allowed, and the member takes it as a narrowing.
3. **`.mpn` is always a column.** Every row's `.mpn` is different.
4. **The solver picks one row,** the way it picks from a catalog (page 08): a row whose values hold for the whole design. A board picks by hand by narrowing a column: `.mpn &= "LDO9-33-SOT"`, or `.package &= "DFN-8-EP"`, or `.gnss &= true`.
5. **A feature that only some order codes have is a column,** usually a `Bool` (`.gnss`), so a board asks for it like any value.
6. **Another manufacturer's part for the same footprint is another row,** with its own `.manufacturer` and `.mpn`.
7. **A part has an `order` table or is picked from a family catalog (page 08), never both.**
8. **A row may end with its supplier codes,** after its source: `source "..." lcsc "C25804" basic` (page 08). Price and stock are in no file.

### Errors

| Error | Example | Message |
|---|---|---|
| A row for a pin already declared | `.en: Pin` and a row `.en ...` | `` `.en` is declared at line 4; a row declares its pin, so drop the declaration `` |
| A package in two headers | `pins "SOT-23"` twice | `` "SOT-23" has two tables (lines 10 and 18) `` |
| A package that no table names | `.package &= "SOT-89"` in a part `P` whose only table is `"SOT-23"` | `"SOT-89" has no pin table in P` |
| A pin that differs between packages | `.en input` and `.en bidirectional` | `` `.en` is input in "DFN-8-EP" and bidirectional in "SOT-23-5"; a pin has one kind `` |
| An unjoined pin that must be joined | `.u.en` joined to nothing | `` `.u.en` (EN, input) is joined to nothing; join it, or mark it unused `` |
| A joined `no_connect` | `.u.nc ~ .gnd` | `` `.u.nc` is a no-connect pin and must stay open `` |
| A DC operand that is not a member | `dc resistor(from: .a, to: .c, ...)` | `` `.c` is not a pin of this part `` |
| A DC operand of the wrong quantity | `resistance: .current` | `` the resistor's resistance is a Resistance, and `.current` is a Current `` |
| A second DC statement for the same rail | two `dc linear_regulator(output: .vout ...)` | `` `.vout` is given twice by DC statements `` |
| A value that the DC analysis reads back | `.hdr.p1.current &= .cell.rail.pos.current`, the header across the cell | `` `.hdr.p1.current` reads `.cell.rail.pos.current` of the DC analysis, which reads it back `` |
| A `catch:` that names no diode | `catch: .boost`, a capacitor | `` `catch:` names `.boost`, a Capacitor; a catch diode is a part with a `dc diode` statement `` |
| A catch diode that is a tail | `.catch: 1..2 x Schottky` | `` `catch:` names `.catch`, a tail of 1..2 parts; a regulator has one catch diode `` |
| One diode named by two regulators | two `dc switching_regulator` (one per rail) with `catch: .catch` | `` `.catch` is the catch diode of two switching regulators (lines 12 and 15); give each its own `` |
| An equation the DC statement already writes | `.drop == .current * .resistance` beside `dc resistor` | `the DC statement already says .drop == .current * .resistance; drop this line` |
| A row with no source | `"LDO9-33-SOT" ... ` with no `source` | `every order code states its source` |
| A value of the wrong type in a row | `"3.3"` for `.vout.voltage` | `` `.vout.voltage` holds V, but this cell is text `` |
| Two rows with one `.mpn` | `"LDO9-33-SOT"` twice | `` "LDO9-33-SOT" is in two rows `` |
| No row fits | `.vout.voltage &= 2.5V` | `no order code of Ldo9 fits: ...`, with the nearest rows and why each fails |

## 5. What is not here

- **Pin functions:** `fn`, peripherals, shared hardware, a pin asked for by its capability (`.status: .u.GPIO`) and the end of a bus a peripheral is. These are page 07b.
- **Family catalogs** and the supplier's offers. These are on page 08.
- **Pad settings** (`pads "PKG" { ... }`), a pad's contact point, and the datasheet's layout guidelines. These are in the physical file, rebuilt later.
- **A pin a control pin turns** (`direction ... when`) and a pin that must share a net with another (`tie`). These become `check`s (page 09).

## 6. The owner's choices

Decided on 2026-12-21:

1. **Pin functions get a page of their own,** 07b.
2. **Whether a pin must be joined is set by its kind,** and `may_float` or `must_join` on a row flips it.
3. **The DC statement takes named operands,** names the current and the drop, and writes the element's equations.
4. **A feature that only some order codes have is a column of the order table,** usually a `Bool`.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **A part with no order codes may state `.package` itself,** naming one of its pin tables' packages.
- **A provider's row with no limit has the generic's;** a row that states one meets or tightens it.
- **A ranged absolute limit is judged at its strict end.**
- **The example's `Probe` uses its output:** `.out: Rail` and `.u.vout ~ .out`.

Decided on 2026-12-27 (`docs/research/checker-open-questions.md`):

- **A switching regulator's catch path is stated, not found by its nets:** the optional operand `catch:` names the diode, which carries `(1 - D) x I` wherever it sits (rule 4.2.10). The guess from the output's nets is gone.
