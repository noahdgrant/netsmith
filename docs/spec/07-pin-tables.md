# 07 Pin tables, the DC statement, and a part's order codes

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What this page covers

A part says three things that no other definition says:

- **its pins:** the datasheet's pin table, by package;
- **what it is at DC:** one statement, which gives the chain its terminals, the DC analysis its model, and the part its basic equations;
- **what can be ordered:** its order codes, each with the values that code has and the source the row was read from.

Pin functions (the choices of a microcontroller's pins, its peripherals and the hardware they share) are a page of their own (question 1).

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
| `abs_min V`, `abs_max V`, `from .pin` | The absolute limits of the pin's voltage, against `from` (the part's ground if none). |
| `fn ...` | The functions the pin can take (the pin-function page). |

### The DC statement

```nsm
dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
dc diode(anode: .anode, cathode: .cathode, forward_voltage: .forward_voltage, current: .current)
dc nmos(gate: .g, drain: .d, source: .s, threshold: .gate_threshold, on_resistance: .on_resistance)
dc linear_regulator(input: .vin, output: .vout, quiescent: .quiescent_current)
dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency)
dc source(rail: .vbatt)
dc load_switch(input: .in, output: .out, enable: .en, on_resistance: .on_resistance)
```

One statement names the element and binds its operands to the part's members, by name. There are eight elements: `resistor`, `diode`, `nmos`, `pmos`, `linear_regulator`, `switching_regulator`, `source` and `load_switch`.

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
        .vin.pos  power      "IN"    "7" "8"   abs_max 6V
    }
    pins "SOT-23-5" {
        .vin.pos  power      "IN"  "1"   abs_max 6V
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
}
```

## 4. Rules

### 4.1 Pin tables

1. **A row declares the pin it names.** The pin is a plain pin of the part (`.en`) or a pin of one of its interfaces (`.vin.pos`). A row may not name a pin already declared with `: Pin`, nor an interface or a value.
2. **A part has one table with no package, or one table per package.** A package appears in one header only. A table that names packages needs the part to have a `.package` (from `Part`, page 06), and the order codes give its value.
3. **A pin has one kind, one datasheet name, one `may_float` or `must_join`, and one set of absolute limits in every package.** Its pads and functions may differ between packages. A pin that a package lacks does not exist in that package.
4. **An alias is a pin that has no row but is joined inside the part to a pin that has one** (`.vout.neg ~ .vin.neg`). It needs no pad. A pin with no row and no alias that is joined to anything is an error.
5. **A pin must be joined by its kind, or by `must_join`, unless `may_float` says otherwise.** A board may say a pin is meant to stay open with `unused` (page 05). "Joined" means another part's pin, or a rail the board declares, is on its net.
6. **Absolute limits are written only in the row.** A generic's pin states limits that every provider's row must meet or tighten (page 06).
7. **The pin's member type in a generic or an interface** is `Pin` with an optional kind, `.signal: Pin passive`, and its limits: the same facts as a row, without a name or pads.

### 4.2 The DC statement

1. **A part has one DC statement for each rail it gives, or one in all.** A generic may state it for its providers, who then do not.
2. **The statement is the part's whole DC physics.** It gives:
   - **the terminals of a chain** (page 05): the first operand and the second (`from` and `to`, `anode` and `cathode`, `drain` and `source`, `input` and `output`) are the pins or rails a chain enters and leaves by;
   - **the model of the DC analysis;**
   - **the equations,** which the language writes once, for the element: a resistor's `.drop == .current * .resistance`, a diode's `.current >= 0A`, a linear regulator's `.input.current == -.output.current + .quiescent`, a switching regulator's power balance. The part does not write them again.
3. **Operands are given by name, and each is a member of the part** of the quantity its place needs. Operands marked optional in the list of elements (a regulator's `quiescent`, a resistor's `drop`) may be left out.
4. **A part with no DC statement is a boundary:** a DC analysis cannot see through it, and a chain cannot pass through it.
5. **A part's limits stay relations of its own,** written by std: `.drop * .current <= .max_power`.

### 4.3 Order codes

1. **A row is one thing that can be ordered:** an order code, with the values the code has and the source the values were read from. A row with no source is an error (the data rule of `data/jlcpcb/README.md`).
2. **The header lists members of the part,** by path. A member may be of any value type, an enum, `Bool` or text. A row gives each a constant of its type. A range is allowed, and the member takes it as a narrowing.
3. **`.mpn` is always a column.** Every row's `.mpn` is different.
4. **The solver picks one row,** the way it picks from a catalog (page 08): a row whose values hold for the whole design. A board picks by hand by narrowing a column: `.mpn &= "LDO9-33-SOT"`, or `.package &= "DFN-8-EP"`, or `.gnss &= true`.
5. **A feature that only some order codes have is a column,** usually a `Bool` (`.gnss`), so a board asks for it like any value (question 4).
6. **Another manufacturer's part for the same footprint is another row,** with its own `.manufacturer` and `.mpn`.
7. **A part has an `order` table or is picked from a family catalog (page 08), never both.**
8. **What a supplier sells and at what price** (the LCSC number, the stock) is not in the part. It is in the project's offers (page 08), keyed by `.mpn`.

### Errors

| Error | Example | Message |
|---|---|---|
| A row for a pin already declared | `.en: Pin` and a row `.en ...` | `` `.en` is declared at line 4; a row declares its pin, so drop the declaration `` |
| A package in two headers | `pins "SOT-23"` twice | `` "SOT-23" has two tables (lines 10 and 18) `` |
| A pin that differs between packages | `.en input` and `.en bidirectional` | `` `.en` is input in "DFN-8-EP" and bidirectional in "SOT-23-5"; a pin has one kind `` |
| An unjoined pin that must be joined | `.u.en` joined to nothing | `` `.u.en` (EN, input) is joined to nothing; join it, or mark it unused `` |
| A joined `no_connect` | `.u.nc ~ .gnd` | `` `.u.nc` is a no-connect pin and must stay open `` |
| A DC operand that is not a member | `dc resistor(from: .a, to: .c, ...)` | `` `.c` is not a pin of this part `` |
| A DC operand of the wrong quantity | `resistance: .current` | `` the resistor's resistance is a Resistance, and `.current` is a Current `` |
| A second DC statement for the same rail | two `dc linear_regulator(output: .vout ...)` | `` `.vout` is given twice by DC statements `` |
| An equation the DC statement already writes | `.drop == .current * .resistance` beside `dc resistor` | `the DC statement already says .drop == .current * .resistance; drop this line` |
| A row with no source | `"LDO9-33-SOT" ... ` with no `source` | `every order code states its source` |
| A value of the wrong type in a row | `"3.3"` for `.vout.voltage` | `` `.vout.voltage` holds V, but this cell is text `` |
| Two rows with one `.mpn` | `"LDO9-33-SOT"` twice | `` "LDO9-33-SOT" is in two rows `` |
| No row fits | `.vout.voltage &= 2.5V` | `no order code of Ldo9 fits: ...`, with the nearest rows and why each fails |

## 5. What is not here

- **Pin functions:** `fn`, peripherals, shared hardware, a pin asked for by its capability (`.status: .u.GPIO`) and the end of a bus a peripheral is. These go on a page of their own (question 1).
- **Family catalogs** and the supplier's offers. These are on page 08.
- **Pad settings** (`pads "PKG" { ... }`), a pad's contact point, and the datasheet's layout guidelines. These are in the physical file, rebuilt later.
- **A pin a control pin turns** (`direction ... when`) and a pin that must share a net with another (`tie`). These become `check`s (page 09).

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `optional` and `required` in a pin row | `may_float` and `must_join` | `optional` is for values only (page 04); the words say what they mean |
| `bridge .a ~> .b`, plus `dc resistor .a .b .resistance` with positional operands, plus the equations, plus `#[role(current)]` | One DC statement with named operands, which writes the equations | A part states its physics once |
| `catalog X by .mpn` and a one-row CSV file for one IC | An `order` table in the part, with a source on every row | The audit's question 7: 50 of 85 CSV files held one row |
| `.variants { "MOD-G" GNSS LTE }` and `.needs &= GNSS` | Columns of the order table: `.gnss: Bool`, `.u.gnss &= true` | A feature is a value like any other |
| `alternate .u: ModuleB { ... }` | Another row of the order table | One table of what can be ordered |
| `tie .a ~ .b` | A `check` (page 09) | A requirement is not a join |
| The source of a part written in its CSV and again in the project's offers file | Once, in the row | |

## 7. Open choices for the owner

1. **Pin functions on their own page.** Recommended: yes, a page 07b between this page and catalogs. Functions, peripherals, shared hardware, pin requests and bus ends are about 1,300 lines of today's guide and use seven words of their own. They need a redesign of their own (the audit: direction stated once, one table form), not a section here.
2. **Whether a pin must be joined.** Recommended: by its kind, as in the table above, with `may_float` and `must_join` to flip it in a row. The other way is that every pin must be joined unless its row says `may_float` or the board says `unused`. That is one rule, but every unused GPIO of a microcontroller would need one of the two.
3. **The DC statement's form.** Recommended: named operands, `dc resistor(from: .a, to: .b, resistance: .resistance, current: .current)`. It says which member is the current, so `#[role(current)]` goes, and the equations follow. The other way is today's positional form, `dc resistor .a .b .resistance`, with the current found by a role.
4. **A feature that only some order codes have.** Recommended: a column of the order table, usually a `Bool` (`.gnss`), so `.u.gnss &= true` picks the code. The other way keeps today's feature words (`.variants` and `.needs &= GNSS`).
