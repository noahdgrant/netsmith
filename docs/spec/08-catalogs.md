# 08 Catalogs: families the solver picks from

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What a catalog is

A **catalog** is the list of real parts that one part definition can be: every resistor, or every LED, that the project can order. Each row is one manufacturer's part, with the values it has (its resistance, its rating, its package) and the source those values were read from. The solver picks a row for every use of the part, so that the whole design holds.

A part's own few order codes are written in the part (page 07). A catalog is for a **family** too large to write there: hundreds of resistors, capacitors, LEDs, inductors. Its rows are in a CSV file, because they are data that tools read, write and refresh.

A **supplier's offer** is what a supplier sells a part as: its number at that supplier, how the supplier sorts it, and where that was read. Offers are files of the project, not part of the language. This page says only how a pick reads them.

## 2. Syntax

### In the part

```nsm
part Resistor {
    .designator &= "R"
    pins { .a passive "A" "1"; .b passive "B" "2" }
    .resistance: Resistance
    .max_power: Power
    .temperature_coefficient: Number optional
    dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)
    .drop * .current <= .max_power

    order (.mpn, .manufacturer, .resistance, .max_power, .package, .temperature_coefficient) from "resistor"
}
```

`order (...) from "name"` is the order table of page 07, with its rows in the catalog file `name.csv` instead of inline (question 1). The header lists the part's members that are the file's columns.

### The file

```csv
mpn,manufacturer,resistance,max_power,package,temperature_coefficient,source
0402WGF1001TCE,UNI-ROYAL,1kohm +/- 1%,62.5mW,0402,100ppm,"UNI-ROYAL 0402WGF datasheet rev. 2021, p.2"
0402WGF1002TCE,UNI-ROYAL,10kohm +/- 1%,62.5mW,0402,,"UNI-ROYAL 0402WGF datasheet rev. 2021, p.2"
```

- **The first line names the columns:** the members of the header without their dot, and `source`.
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
3. **A cell must be of its member's type** and inside every narrowing the part itself states. A part that says `.max_power >= 0W` refuses a row with a negative rating when the file loads.
4. **An empty cell is allowed only in the column of an `optional` member,** and means the row does not give that value (page 04). A row with an empty cell for a member that is not `optional` is an error.
5. **A range in a cell is the row's range:** `1kohm +/- 1%` is every value the part may be.

### 4.2 Files

1. **A catalog is one name, and its rows may come from several files of that name:** std's (`data/jlcpcb/catalog/resistor.csv`, shipped inside netsmith) and the project's (`catalogs/resistor.csv`). The project's rows add to std's.
2. **A catalog belongs to one part.** Two parts that read one catalog are an error.
3. **A file whose name is not a catalog of any part in scope** is an error that names the file.

### 4.3 Picking

1. **The solver picks one row for each use of the part,** such that every relation of the whole design holds in the worst case with the row's values.
2. **A board narrows a column to choose among the rows,** as for an order table: `.r1.package &= "0603"`, `.r1.mpn &= "0402WGF1001TCE"`.
3. **A group's members are one row** (page 02).
4. **When no row works, the build fails** and names, for the nearest rows, the relation each one breaks.
5. **Every pick is a real, orderable row** (question 3). There is no picked value that a row is found for later.

### 4.4 Which row, when several work

1. **Among the rows that work, the solver takes the one the project prefers** (question 2), in this order:
   - the rows the project lists as preferred;
   - then by the project's supply channels, in the order its manifest lists them, each by its own rule (JLCPCB's Basic parts, then Preferred, then Extended; in stock, then the lowest price);
   - then the order of the file.
2. **Once picked, a row is kept.** The pick lock records it, and a later build keeps it while it still works, so a change to a catalog does not move a design's parts by itself.

### 4.5 Offers

1. **An offer is a row of the project's `offers/<supplier>.csv`:** the part's manufacturer and `.mpn`, the supplier's number for it, the supplier's class (`Basic`, `Extended`), and the source and day it was read.
2. **A catalog row and an order code carry no supplier's number.** The bill of materials, the order and the preference above read the number from the offers.

### Errors

| Error | Example | Message |
|---|---|---|
| A row with no source | `0402WGF1001TCE,...,` | `resistor.csv line 2: every row states its source` |
| A cell of the wrong type | `10k` in `resistance` | `` resistor.csv line 2, resistance: `10k` has no unit; write `10kohm` `` |
| An empty cell in a column that is not optional | empty `max_power` | `` resistor.csv line 3: `max_power` is empty, and `.max_power` is not optional `` |
| A cell outside the part's own narrowing | `-1W` | `` resistor.csv line 4: max_power -1W is outside what Resistor states (0W..) `` |
| A part twice | two rows of `UNI-ROYAL 0402WGF1001TCE` | `` UNI-ROYAL 0402WGF1001TCE is in resistor.csv line 2 and catalogs/resistor.csv line 7 `` |
| A column the header does not list | `tolerance` in the file | `` resistor.csv: `tolerance` is not a column of Resistor's order header `` |
| No row works | the LED example with a 1.8 V supply | `no row of led fits .led: the nearest, KT-0603R, fails because .led.current ...` |
| A file of no catalog | `catalogs/my-parts.csv` | `` catalogs/my-parts.csv is not a catalog of any part in scope `` |

## 5. What is not here

- **How the solver searches** (its order of work, its backtracking, its limits). The spec says what a pick is, not how it is found.
- **The pick lock, the offers files, the supply channels and the manifest.** These are project files, with page 13.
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

## 7. Open choices for the owner

1. **One statement for what can be ordered.** Recommended: `order (...)` with its rows inline (page 07) or `from "resistor"` (a file), so a part's order codes and a family catalog are one idea. The other way keeps a separate `catalog name { columns }` statement for families.
2. **Which row the solver takes when several work.** Recommended: the project's preference (its preferred parts, then its supply channels' rules, then the file's order), so the part picked is the one the bill of materials would choose. The other way is today's: the first row of the file that works.
3. **Values with no part number** (today's generic parts: a resistor of any E24 value at a package's usual rating, found a real row later). Recommended: cut them. Every pick is a real, orderable row from a catalog, and a value no row has is a row to add, with its source (`netsmith catalog add`). This removes the second stage that resolves values to rows, the "unresolved part" finding, and the series setting. The cost is that std's catalogs must hold the values designs use: today's std catalogs hold 219 resistors, 61 capacitors, 27 inductors and 14 LEDs. The other way keeps today's two stages.
