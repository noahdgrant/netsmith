# Glossary: F

**Fabrication package**:
The files a board house needs: Gerbers and drill files, a bill of materials, and a placement file. netsmith writes them itself from the board file (ADR 0034).

**Family**:
A kind of part the solver picks a real part of, such as `Resistor`, `Capacitor` or `Led`: a **generic** whose rules hold for every provider, and std's catalog part (`CatalogResistor`) one provider of it, whose order table's rows are a catalog file (spec page 08). A project's own part that provides the family is a candidate beside the catalog's rows.
_Avoid_: Category, kind (a part's `.kind` is a `PartKind`), series (E12, E24: the old generic parts)

**Fault current**:
The `.limit_current` of a `Fuse` (its rating: the most it lets through) and the `.supply_fault_current` of a part behind it in a `~>` chain (a `Diode` or a `Schottky`), which the checker gives it as the `.limit_current` of the nearest part in front of it that has one (ADR 0091), so a diode is rated for what the fuse can pass before it opens, and not only for the load's draw (its `.current`).
_Avoid_: Trip current, surge current

**Fed rail**:
A rail that states no voltage, whose positive pin is joined to a held rail's through parts a current runs through (a fuse, a resistor, a diode, a switch) or through a mate's contacts: its voltage is what the DC analysis gives (spec page 07, 4.2 rule 7). A rail that states its voltage is held from outside the board instead.
_Avoid_: Derived rail, downstream rail, stated rail (a _Stated rail_ is one whose voltage a statement narrows)

**Feedback divider**:
The two resistors that set the output of an adjustable regulator, `std::parts::regulator::FeedbackDivider`: the output is `vref * (1 + rtop / rbottom)` and the solver picks resistors that keep it inside the range the board asks for, with the tolerance of the reference and of both resistors.
_Avoid_: Voltage divider (that is any divider; this one sets a regulator's output)

**Fictional fabricator**:
A fabricator std names that does not exist, ACME (`std::mfg::acme`), whose 8- and 10-layer processes have numbers chosen, not sourced (ADR 0112). `fab` makes a board on one into a package that says it is not for ordering, and `project order` refuses it.
_Avoid_: Mock fab, dummy process, generic fabricator

**Flag**:
How the editor's schematic shows a net that goes on to another module: a pentagon pointing at the end of the short stub of a pin, like KiCad's hierarchical label, with the net's name in it (none for a net with a generated name). A net that goes on has a flag at the end of the stub of each group of its pins in the module (a main part and the small parts that serve its pins).
_Avoid_: Port (a `Rail`'s and a module's ports are pins), off-sheet label, sheet

**Float voltage**:
The voltage a rechargeable cell is charged to and held at, as its datasheet's range (`Cell.float_voltage`), and the voltage a charger regulates its output to (`Charger.float_voltage`), which must lie within the cell's (issue #1262).
_Avoid_: Termination voltage, CV voltage

**Footprint**:
The copper pads and outline a part has on a board, named by the CAD tool's library.

**Footprint table**:
The numbers of a datasheet's package drawing that a footprint must have, stated by the `table` of its row in `kicad.toml`: `pads` (counted by number), `pitch` (the least distance between two pads in one row or column) and `body` (what the footprint draws on `F.Fab`, across and along), `table = "pads=8, pitch=1.27mm, body=3.9x4.9mm"` (issue #1281). `build` and `fab` measure the footprint against it and stop on a disagreement. Not a pin table, which says which pad is which pin.
_Avoid_: Land-pattern spec, package spec

**Found part**:
One part a **search provider** answered with (`netsmith catalog search`, issue #1460): the manufacturer and the `mpn` as the provider spells them, the package and the key values as the supplier states them (asked with `--details`), the datasheet's address, and for each **supplier** netsmith has an offers file of its sku, its stock (a count, or why there is none, never a guess) and its price breaks. It is neither a catalog row nor an **offer**: `netsmith catalog add --from <supplier> <sku>` asks for its record again and writes the row and the offers, each with a `source`.
_Avoid_: Candidate (a **Candidate** is a catalog row the solver tries), search hit, listing

**Fragment**:
A piece of source that is not a whole file: definitions and statements in any order, as a spec example often is. `netsmith_syntax::parse_fragment` reads one, and the checker puts its loose statements in the body of an implicit `module Example`. The guide's `nsm-fragment` blocks are fragments.
_Avoid_: Snippet (for a tested block), partial file

**Function**:
Two things, said in full: a **user function**, `fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)`, a formula with a name written once in std or a project, and a **built-in function** (`min`, `max`, `nominal`, `abs`, `sqrt`, `ln`, `exp`, and the **questions**) (spec pages 10 and 11). What a pin of a microcontroller can carry is not a function: it is an **offer** on a **pool**.
_Avoid_: Pin function (`fn GPIO UART1_TX` on a row, which pools and offers replaced), alternate function, mux, mode, macro
