---
name: netsmith-dev-add-part
description: Add a real part, a capacitor bias curve or a catalog column to netsmith's standard catalogs (CSV files in std/catalogs) or to a std part's order table, with recorded evidence. Use when the solver says no row fits a value, or when asked to support a new LCSC part or IC.
---

# Add a part to std's catalogs

Entry point: `AGENTS.md`. The rules and every past source are in `data/jlcpcb/README.md`. Read it first. The format is spec page 08 (`docs/spec/08-catalogs.md`, a family's catalog file) and page 07 (a part's own order table).

## The sourcing rule

- Never write an LCSC number from memory. Part names are search keywords only.
- A row exists only if a fetched record returned that exact C number with the expected value and package.
- Put the evidence in the row's `source` cell and in `data/jlcpcb/README.md`: the LCSC record (manufacturer number, package), the part's library type as a person read it on JLCPCB's parts page (do not script JLCPCB's parts library, ADR 0039), cross-checked, and the manufacturer's datasheet, with its section and page, for every number a row states. A row with no `source` does not load.
- If you cannot fetch the evidence, stop and say so. Do not add the row.

## Where a row goes

- **A family** (hundreds of resistors, capacitors, LEDs, inductors) is a catalog file, `std/catalogs/<name>.csv`, the rows of a part whose order table says `order (...) from "<name>"` (`CatalogResistor` in `std/parts/passive.nsm` reads `resistor.csv`). The first line names the members of that order header without their dot (`resistance`, `vout.voltage`), then `source`, then the supplier columns the file uses (`lcsc`, `lcsc_class`; `digikey`, `mouser`). Copy the header of the file; a column the header does not list is an error.
- **An IC with a few order codes** (a regulator, a microcontroller) has its rows in its part's own `order (...) { ... }` table, each row ending `source "..." lcsc "C123" basic` (page 07). Some std ICs keep their codes in a one-part file (`lt8641.csv`, `tps54202.csv`); follow what the part already does.
- A cell is a value as page 01 writes it, with its unit (`10kohm +/- 1%`, `1.8V..2.4V`, `0.68V`), an enum variant's name (`X7R`), `true` or `false`, or bare text (`0402`). An empty cell is a value the row does not give: the member's default fills it, or an `optional` member is not given; a member with neither may not be empty.
- A row is a part, its `manufacturer` and `mpn`: two rows with both the same are an error across every file of the catalog. Fill `manufacturer` from the datasheet, with the document in `source`, never from memory.
- A row's offers are its supplier cells: `lcsc` the LCSC number, which JLCPCB's parts library assembles by too, and `lcsc_class` the library type from JLCPCB's parts page (`basic`, `preferred`, `extended`, empty when JLCPCB's library does not list the part). There is no offers file and no `name`, `label`, `price`, `stock`, `date` or `checked` column: price and stock are in no file of the source (page 08 4.5).
- A part you looked at and decided against goes in `data/jlcpcb/considered.csv` with its reason, not in a catalog.

## Starting a row

`netsmith catalog add --lcsc C123 --to std/catalogs/<name>.csv` asks LCSC's record of the number (never JLCPCB's) and appends a row with `mpn`, `manufacturer` as LCSC spells it (check it against the datasheet's spelling), `package`, a `source` that names the record and the day it was read, and the number in `lcsc`. The row is checked against its family's part before it is written: what the record cannot give is listed to fill from the datasheet (name the document, section and page in `source`), with `lcsc_class` from JLCPCB's page for a part JLCPCB assembles, and anything else wrong refuses the row. Check the `package` against `std/kicad.toml`; LCSC spells some packages its own way. Without `--to` it prints the record and writes nothing.

Before it writes, `catalog add` checks the record's package against the footprint it names (pad count, body size) and against the record's description (LCSC has listed `SOT-23` for a part its description calls a SOT-323). On a mismatch it asks on a terminal, and in a run with no terminal (an agent's) it writes nothing and exits 1: read the datasheet's package drawing, and write the row with the datasheet's package (by hand, or with `--accept-package-mismatch` and then fix the cell). `netsmith catalog check` runs the same check over the project's and std's catalogs; a new row must pass it, and a package it does not know the size of is listed (add one only with a maker's drawing, in `crates/netsmith-core/src/package_sizes.rs` and the README's "Package sizes" table).

## Finding a part to add

`netsmith catalog search <words> --format json` (or `--mpn <number>`, or `--filter <attribute>=<value>` with Octopart's attribute short names, `case_package=0402`) asks the project's search provider, Nexar (Octopart's API, `[supply.nexar]`) or Digi-Key's own API (`[supply.digikey]`, `--provider digikey`, which has only Digi-Key's offers and no `--filter`), for parts: each with its `manufacturer` and `mpn` as the provider spells them, and for `lcsc`, `digikey` and `mouser` its sku, stock (a count, or null with the reason) and price breaks. It needs `[supply.nexar]` in `netsmith.toml` with the names of two environment variables that hold a Nexar application's client id and secret (never the values), and a person who has read Nexar's terms of use; without them it says how to set it up and asks nothing. `netsmith catalog add --from <supplier> <sku or mpn> --to <catalog.csv> --details` then asks for the record of one part again, checks it names that part, and appends the row with the supplier codes the record names in the row's own columns. It lists the ratings to fill, like `--lcsc`. A search result is where a part was found, never the evidence for a rating, and a std row still needs its LCSC code with JLCPCB's class from JLCPCB's page. Tests never ask a provider: `crates/netsmith-cli/tests/catalog_search.rs` and `catalog_search_digikey.rs` run both commands against a fake on 127.0.0.1.

## Checking the numbers

`netsmith catalog refresh --dry-run --lcsc C5446` (or `--only resistor`) checks a row's `lcsc` code against LCSC's product record (never JLCPCB's): the record's `mpn` against the row's, and its package against the row's `package`. It writes nothing. A `CONFLICT` (LCSC names another `mpn` or package) or `MISSING` (the number is gone) row is left as it was: look at it, then fix it or move it to `considered.csv`. When LCSC lists stock 0, read JLCPCB's stock on its page; if that is 0 too, move the row to `considered.csv`. Do not run it over a whole catalog without being asked: it makes one request for each row to an unofficial endpoint whose terms of use are unread (ADR 0039).

## Which row the solver takes

Among the rows that work, the solver takes the project's preferred parts, then the rows its supply channels rank first (JLCPCB's Basic, then Preferred, then Extended), then the order of the file (page 08 4.4). So the order of a file is the last tie-break: put a new row after the Basic rows of its kind. To change the policy itself, ask the user (`netsmith-dev-decision`).

## Where the model's numbers come from

- Resistors: 1%, from the supplier's value, with `max_power` from the record's `Power(Watts)` (check it on the LCSC record too). A 0 ohm link is left out.
- Capacitors: value, tolerance and rated voltage from the supplier's record, `dielectric` from the datasheet. `bias_ratio` is the manufacturer's DC-bias curve as a curve cell (page 11), the fraction of the capacitance left at each bias, from `0V: 1` up to the rated voltage, volts rising: `"linear { 0V: 1, 0.8V: 0.99, 1.6V: 0.987, ... }"`. Say where the curve is in `source`. A part with no published curve leaves the cell empty, and the part's default (no loss) holds. Do not estimate a curve, and do not add a class-level fallback.
- LEDs: color and forward-voltage range from the datasheet; say how in `source`.
- Diodes, TVS, ferrite beads, inductors, fuses, MOSFETs and crystals (ADR 0025): the worst case of the datasheet table for each rating (maximum forward voltage at the rated current, minimum to maximum Zener voltage, largest RDS(on), an inductor's Isat and maximum DC resistance, a crystal's whole range over temperature), a package that `std/kicad.toml` maps so the pick can be exported, and the JLCPCB and LCSC records agreeing on the part. When the record and the datasheet disagree, leave the part out and put it in `considered.csv`.
- A figure over two axes (a diode's forward voltage over current and temperature, an LDO's dropout over its load) has no cell yet: a curve has one axis (page 11, `std/GAPS.md`). Write the worst case at the rated current.
- Regulators: output voltage, dropout, current, power and package from the datasheet; say how in `source`. The `dropout` cell is the maximum at the rated current. A buck IC's `high_side_resistance` is the datasheet's largest high-side RDS(on), stated only where the datasheet says the IC runs at 100 % duty cycle. The pads are not a column: the part's `pins` table has a block for the package, so a row for a new package needs its table too.
- `temp_min`, `temp_max` from the datasheet's operating range, saying in `source` whether it is ambient or junction; `height` from the package drawing.

## ICs in `std/` with datasheet numbers

A part in `std/` that states logic levels or ratings (`std/parts/logic.nsm`, ADR 0046) puts the datasheet's number, revision and table next to each value in its doc comment, and a paragraph in `data/jlcpcb/README.md`. Read the numbers from the PDF text (`pdftotext -layout`), not from a summary. A value that depends on the supply is stated only for the datasheet row it comes from, and the part refuses supplies outside that row. If you cannot fetch the datasheet, do not write the part.

## Footprints and placement

A new package needs a footprint in `crates/netsmith-kicad/src/mapping.rs` (the row in `std/kicad.toml`). If the footprint is a chip, SOT-23, SOIC/TSSOP/MSOP, QFN/DFN or pin header, netsmith generates it by the KiCad name (ADR 0043, `crates/netsmith-pcb/src/generate/`): a name in `generate::names()` needs no library. For another package add a row to the generator that fits (its parameters are a table in that file), run `cargo test -p netsmith-pcb --test main generated_vs_kicad:: -- --nocapture`, and make it agree with KiCad's footprint of the same name or record why in `DIFFERENCES`; otherwise the footprint comes from a library file. Its pick-and-place rotation is unverified until a board with it has been assembled, so `crates/netsmith-fab/src/rotation.rs` leaves it out and `fab-notes.txt` flags it.

While you choose a footprint's pad sizes (a library file, a generator row, a land-pattern variant), check the pads against the process before any board is run: `netsmith board check-footprint Part.kicad_mod board.nsm` judges a footprint file on that board's process, every pad number on a net of its own, and `netsmith board check-footprint U3` judges a part of a board with its own nets (two pads of one net are then not held apart). It lists each pair that breaks a rule, the rule (`pad_to_pad`, `solder_mask_bridge`, `clearance`, ...), the space required and measured and the shortfall (`--format json` for the figures); widen the gap or shrink the pads until it says `no rule broken`, then run the board. The process states no space between paste openings, so check a split paste pattern against the datasheet's stencil drawing.

## Tests

`netsmith catalog check` first, then the tests that hold std's rows: `cargo test -p netsmith-realize --test main std` (every std definition with a test board, and every catalog loading against its part) and `cargo test -p netsmith-catalog --test main reset::`. Then the gates in `netsmith-dev-verify`.

Then `cargo test -p netsmith-tools --test main guide::`. A new row can change the guide's messages (the nearest rows named in a failure): run it with `GUIDE_BLESS=1` and read the diff. A guide example that is meant to fail must fail for a reason no row can remove (a rating or a value far beyond any real part, or a requirement that contradicts itself), never because the catalog happens to lack a row; if a new row makes one build, change the example, not the row. The examples' pick locks may move too: `scripts/check-example-locks.sh` says which, and `netsmith project lock --update` in the example, with the diff reviewed, records it.

## Refuse

- A number you cannot cite.
- A curve you read from nowhere.
- Marking a part Basic that JLCPCB's page lists as Extended.
- A part JLCPCB shows with zero stock.
