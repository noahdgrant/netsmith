# 08 Catalogs: families the solver picks from

Status: accepted by the owner on 2026-12-21.

## 1. What a catalog is

A **catalog** is the list of real parts that one part definition can be: every resistor, or every LED, that the project can order. Each row is one manufacturer's part, with the values it has (its resistance, its rating, its package) and the source those values were read from. The solver picks a row for every use of the part, so that the whole design holds.

A part's own few order codes are written in the part (page 07). A catalog is for a **family** too large to write there: hundreds of resistors, capacitors, LEDs, inductors. Its rows are in a CSV file, because they are data that tools read, write and refresh.

A **supplier's offer** is what a supplier sells a part as: its number at that supplier and how the supplier sorts it. It is written in the part's own row, after `source`, so a part's facts and its supplier codes are in one place. The language does not read it; the order tools and the ranking of 4.4 do.

## 2. Syntax

### In the part

A family is a generic: the contract a board asks for, with its rules once (page 06). The catalog is one provider part of it, which holds the pin table and the order table.

```nsm
generic Resistor {
    .designator ?= "R"
    .a: Pin passive
    .b: Pin passive
    .resistance: Resistance
    .max_power: Power
    .temperature_coefficient: Number optional
    .current: Current
    .drop: Voltage
    dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
    .drop * .current <= .max_power
}

part CatalogResistor provides Resistor {
    pins { .a passive "A" "1"; .b passive "B" "2" }
    order (.mpn, .manufacturer, .resistance, .max_power, .package, .temperature_coefficient) from "resistor"
}
```

`order (...) from "name"` is the order table of page 07, with its rows in the catalog file `name.csv` instead of inline. The header lists the part's members that are the file's columns. A project's own part that provides `Resistor` (a four-pad shunt, with its own pins and order codes) is a candidate for `.r1: Resistor` beside the catalog's rows.

### The file

```csv
mpn,manufacturer,resistance,max_power,package,temperature_coefficient,source,lcsc,lcsc_class
0402WGF1001TCE,UNI-ROYAL,1kohm +/- 1%,62.5mW,0402,100ppm,"UNI-ROYAL 0402WGF datasheet rev. 2021, p.2",C11702,basic
0402WGF1002TCE,UNI-ROYAL,10kohm +/- 1%,62.5mW,0402,,"UNI-ROYAL 0402WGF datasheet rev. 2021, p.2",C25744,basic
```

- **The first line names the columns:** the members of the header without their dot, `source`, and then the supplier columns the file uses (4.5).
- **A cell is a value as page 01 writes it,** with its unit (`10kohm +/- 1%`, `1.8V..5.5V`), an enum variant's name (`X7R`), `true` or `false`, or text with no quotes (`0402`).
- **A cell may hold a curve,** a value that depends on another (a capacitor's capacitance over its bias), in the form page 11 gives.

## 3. An example

```nsm
board Indicator {
    .supply: Rail { .voltage &= 3.3V +/- 5%; .pos.net &= "3V3" }
    .led: Led { .current &= 5mA..15mA; .color &= Color::Red }
    .r1: Resistor
    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

The solver picks a row of `led.csv` that is red and a row of `resistor.csv` such that, for every supply voltage, every resistor value inside its tolerance and every forward voltage of the LED's row, the current stays inside 5 mA to 15 mA. Among the combinations that hold, it takes the one the project prefers (4.4). The pick lock records the two rows, so the next build keeps them.

## 4. Rules

### 4.1 Rows

1. **A row is a part, known by its manufacturer and `.mpn`.** Two rows with the same manufacturer and `.mpn` are an error, across every file of the catalog.
2. **Every row has a source.** A row without one does not load (the data rule of `data/jlcpcb/README.md`).
3. **A cell must be of its member's type** and inside every narrowing the part itself states. A part that says `.max_power >= 0W` refuses a row with a negative rating when the file loads. The headers are checked with the source; the rows when the solver loads them, and std's by a test of its own.
4. **A cell is a narrowing of its member,** so it replaces the member's default (page 04).
5. **An empty cell means the row does not give that value.** The member's default fills it, from the part or from a generic it provides (`.bias_ratio ?= 1`, for rows that publish no curve). With no default, an `optional` member is not given (page 04). An empty cell for a member that has no default and is not `optional` is an error.
6. **A range in a cell is the row's range:** `1kohm +/- 1%` is every value the part may be.

### 4.2 Files

1. **A catalog is one name, and its rows may come from several files of that name:** std's (`data/jlcpcb/catalog/resistor.csv`, shipped inside netsmith) and the project's (`catalogs/resistor.csv`). The project's rows add to std's.
2. **A catalog belongs to one part.** Two parts that read one catalog are an error.
3. **A file whose name is not a catalog of any part in scope** is an error that names the file, and so is an `order ... from "name"` with no file of that name in std or the project.

### 4.3 Picking

1. **The solver picks one row for each use of the part,** such that every relation of the whole design holds in the worst case with the row's values.
2. **A board narrows a column to choose among the rows,** as for an order table: `.r1.package &= "0603"`, `.r1.mpn &= "0402WGF1001TCE"`. A row is taken only when its cell lies inside the narrowing: `.r1.resistance &= 1kohm..1.1kohm` takes a 1 % part of 1 kohm, and never makes it tighter.
3. **A group's members are one row** (page 02).
4. **When no row works, the build fails** and names, for the nearest rows, the relation each one breaks. A row that has every value the board narrows a column to comes before every row that does not, however far its relation is broken: a 10 ohm row refused for its power is named before an 11 ohm row refused for its value.
5. **Every pick is a real, orderable row.** There is no picked value that a row is found for later.

### 4.4 Which row, when several work

1. **Among the rows that work, the solver takes the one the project prefers,** in this order:
   - the rows the project lists as preferred;
   - then by the project's supply channels, in the order its manifest lists them, each by the class it gives a part (JLCPCB's Basic parts, then Preferred, then Extended);
   - then the order of the file.

   A group whose count the solver chooses takes the fewest members first (page 02), then the preference; several such groups take the fewest in the order of their paths. Stock and price do not rank rows, so a build gives the same picks on any day; `netsmith project lock --update` reads them when it picks again.
2. **Once picked, a row is kept.** The pick lock records it, and a later build keeps it while it still works, so a change to a catalog does not move a design's parts by itself.

### 4.5 Offers

1. **A row's offers are its supplier columns,** after `source`: the supplier's number (`lcsc`, `digikey`, `mouser`) and, for a supplier that sorts its parts, its class (`lcsc_class`: `basic`, `preferred`, `extended`). The suppliers are the tool's, as the built-in members are (page 12). An empty cell is a supplier that does not sell the part. The row's `source` also says where its supplier codes were read (`"UNI-ROYAL 0402WGF datasheet, p.2; LCSC record, read 2026-11-01"`), as every part number needs a recorded source.
2. **An order table in a part (page 07) writes them after its source:** `source "..." lcsc "C25804" basic`.
3. **Price and stock are in no file of the source.** They change daily; the order tools read them from the supplier when they rank or order.
4. **There is no offers file.** A part's facts and its supplier codes are one row, in one place.

### Errors

| Error | Example | Message |
|---|---|---|
| A row with no source | `0402WGF1001TCE,...,` | `resistor.csv line 2: every row states its source` |
| A cell of the wrong type | `10k` in `resistance` | `` resistor.csv line 2, resistance: `10k` has no unit; write `10kohm` `` |
| An empty cell in a column with no default that is not optional | empty `max_power` | `` resistor.csv line 3: `max_power` is empty, and `.max_power` is not optional `` |
| A cell outside the part's own narrowing | `-1W` | `` resistor.csv line 4: max_power -1W is outside what Resistor states (0W..) `` |
| A part twice | two rows of `UNI-ROYAL 0402WGF1001TCE` | `` UNI-ROYAL 0402WGF1001TCE is in resistor.csv line 2 and catalogs/resistor.csv line 7 `` |
| A column the header does not list | `tolerance` in the file | `` resistor.csv: `tolerance` is not a column of Resistor's order header `` |
| No row works | the LED example with a 1.8 V supply | `no row of led fits .led: the nearest, KT-0603R, fails because .led.current ...` |
| A file of no catalog | `catalogs/my-parts.csv` | `` catalogs/my-parts.csv is not a catalog of any part in scope `` |

## 5. What is not here

- **How the solver searches** (its order of work, its backtracking, its limits). The spec says what a pick is, not how it is found.
- **The pick lock, the supply channels and the manifest.** These are project files, with page 13.
- **Curves** (a capacitance over bias, a rating over temperature). These are on page 11.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `catalog resistor { .resistance, .max_power, .package, .tc optional }` beside the order codes of `catalog X by .mpn` | One `order (...)` statement, with rows inline or `from "resistor"` | One statement for what can be ordered |
| `optional` marked on a catalog column | The member is `optional` | `optional` means one thing (page 04) |
| Two parts may share one catalog (`Capacitor` and `CapacitorBank`) | A catalog belongs to one part | Groups replaced the bank (page 02) |
| The order of the file decides the pick, then preferred parts and channels decide the row a generic value resolves to | The project's preference decides, and the file's order last | The pick and the bill of materials agree |
| Generic parts: an E-series value with no part number, found a real row at the bill of materials, or "unresolved" | Every pick is a real row | A pick that cannot be ordered is not a pick |
| `derate capacitance by bias: 0:1 5:0.5` in a cell | A curve (page 11) | One form for a value over another |
| A catalog file for the part, and an offers file per supplier keyed by `.mpn` | One row with the supplier columns after `source` | One file per family, one place per part (page 13) |

## 7. The owner's choices

Decided on 2026-12-21:

1. **What can be ordered is one statement,** `order (...)`, with its rows inline (page 07) or `from "name"`, a catalog file.
2. **Among the rows that work, the solver takes the project's preference:** its preferred parts, then its supply channels' rules, then the file's order.
3. **Every pick is a real, orderable row.** Values with no part number (today's generic parts, the series setting, the resolution at the bill of materials) are cut.
4. **A row holds its supplier codes, and there is no offers file** (decided with page 13): one CSV per family, in std and in a project.

Decided on 2026-12-22, with the readings of the new stages (`docs/research/checker-open-questions.md`):

- **A member's default fills an empty cell.** An empty cell for a member with no default that is not `optional` is an error.
