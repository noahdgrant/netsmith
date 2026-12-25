# Glossary: O

**Offer**:
Two things, said in full. A **pin offer** is `offer .uart0: Uart { .role &= UartRole::Dte } on App` in a part: an interface, or a `Pin` with a kind, that the part offers on the pins of a **pool** or on pins it names (`{ .sclk on .pa5 }`) (spec page 07b). A board uses it by joining it, or takes one instance with a declaration (`.status: .u.gpio`), and the tool puts each **line** on a pin. Hardware some offers share is a check over `used(...)`. A **supplier's offer** is what a supplier sells a part as: the supplier columns of its row, after `source` (`lcsc`, `lcsc_class`), which the order tools and the ranking of rows read (spec page 08).
_Avoid_: Peripheral (`peripheral X on CLASS as ...`, the old statement), listing, SKU row, offers file

**Ohm bound**:
The largest size of the current through a resistor that Ohm's law allows when the voltage at each of its two ends lies in a range the solver knows: the largest difference between the ends over the least resistance (ADR 0026, amendment). It is used only to prove a check that waits on a current that nothing states: a relation it satisfies is made and its note goes, one it does not satisfy stays not evaluated and says nothing. It is not the part's current: the model never holds it as a value, and a pick, a range or a track width reads no current from it, except that the track note goes when the width already drawn carries the known current and every Ohm bound together (ADR 0036, amendment 4).
_Avoid_: Estimated current, assumed current, worst-case current (a current is worked out or stated; this is neither)

**On-resistance test voltage**:
The `.on_resistance_vgs` of a `NMosfet` or a `PMosfet` and the column of that name in the `n_mosfet` and `p_mosfet` catalogs: the gate-source voltage that the datasheet guarantees `.on_resistance` at, the test condition of its RDS(on) row (ADR 0092). The gate drive the design gives the part (`.gate_source_voltage`) must always be at least it. An optional column: a row that records no voltage is offered and the check is not evaluated for it, and a design that states a requirement on the member is offered only the rows that record one.
_Avoid_: Test Vgs, drive voltage (for the member), gate rating

**Open circle**:
A circle of values that stayed without a value after the solver's own start, with a bound (`>=` or `<=`) that reads it, or a value worked out from it, left unevaluated. The build says so as a guideline finding (rule `open circle`): a `warning:` that names the fields, the checks and a field to start from, and an error under `--strict`. A circle that also reads a value nothing states names that value instead (ADR 0057, proposed). A circle may close through the currents of a net instead of an equation: a net of more than two currents, where the solver does not work a part's current out (ADR 0026), as a divider behind a fuse or a resistor does (issue #18); the finding then names the net and its currents, and a range on the part's current or a voltage in the circle starts it. A current that is exactly zero is not a term of the net.
_Avoid_: Unstarted loop, stuck cycle

**Open port**:
A module's port that the board joins to nothing: no statement leads through it to a part's pin, a rail or a port of the board, or a net name. The pin behind it is unconnected (ADR 0149).
_Avoid_: Dangling port, unwired net

**Open-drain line**:
A line that a device only pulls low or releases, and a resistor to a rail holds high, such as the `sda` of an `I2c` bus. The levels check (ADR 0075) recognises a driver of one by what its part states, a `vol` and no `voh`, on a net that a resistor joins to the positive pin of a rail: the line's high is that rail's voltage range, which the receivers' `vih` is judged against. When the DC analysis solves the line (every driver states `vol` at a test current), the high is the voltage of the line with every driver let go, which also sees a divider or a diode in the pull-up (ADR 0076, amendment 8, provisional). There is no kind or marker for it in the language.
_Avoid_: Open-collector (KiCad's name for the pin type, which netsmith does not have), wired-AND

**Operating point**:
One solution of the network of the picked parts at DC: a voltage at each node and a current in each element, for one choice of a value in each range and one state of each diode. The analysis solves every one of them in an island and keeps, for each current and voltage, the range it takes over all of them (ADR 0076).
_Avoid_: Bias point, quiescent point, snapshot (a result is the range over the operating points, not one of them)

**Optional member**:
A value declared with the word `optional` after its type, `.max_inductor_dcr: Resistance optional`: a datasheet may leave it out, and that is no fault (spec page 04). Every relation that reads it says what happens when it is not given, with `if given(.x) { ... }`, `.x else fallback` or in a check; reading it bare is an error. A pin of a generic or an interface may be optional too (`.en: Pin input optional`), a pin a provider may lack. A pin row says whether its pin may float with `may_float` and `must_join`, not `optional`.
_Avoid_: Nullable, maybe, optional column (a catalog column is optional when its member is)

**Order**:
A named list of boards and quantities in `netsmith.toml` (`[order.devkit.boards]`, each key a board as its folder is named, `Board` or `System/member`, a system for all its members, or a panel), made by `netsmith project order devkit` into `fab/orders/devkit/`: the package of each board, an `order.txt` summary and a combined bill of materials for the quantities, priced at the quantity of the whole order when a supply provider is configured (ADR 0035). It chooses which separate packages are ordered together; a panel's quantity counts panels. A board's package a plain `fab` just made from the same inputs is copied, not made again (issue #841).
_Avoid_: Batch, job, build set

**Order code**:
One number a part is sold as: a row of its **order table**, with the values that code has and the source they were read from (spec page 07). A feature only some codes have is a column, usually a `Bool` (`.gnss`), so a board asks for it as any value (`.u.gnss &= true`). Another manufacturer's part for the same footprint is another row.
_Avoid_: Variant (a variant is a value of an enum), alternate (`alternate .u: ModuleB`, which another row replaced), feature (`.variants { "MOD-G" GNSS }`, a column now), SKU, build

**Order table**:
`order (.mpn, .manufacturer, .package, ...) { ... }` in a part: the header lists the members each row gives a value, and each row is one **order code** with its values and its `source`, then the supplier codes (`source "..." lcsc "C89826" extended`) (spec page 07). `order (...) from "resistor"` takes its rows from the catalog file `resistor.csv`. The solver picks one row; a board picks by hand by narrowing a column (`.u.package &= "DFN-8-EP"`). A part has an order table, or is picked from a family's catalog, never both.
_Avoid_: One-row catalog (`catalog X by .mpn` with its CSV file, which an order table replaced), variants table (`.variants`), BOM table

**Outline**:
The board edge, the board's member `.outline` (`std::pcb::Outline`): a width, a height and a corner radius, or a **polygon**, the statement `polygon (x, y) (x, y) ...` in its block, an ordered run of corners where `round R` after a corner is a tangent fillet and `arc through (x, y)` makes the edge to the next corner an arc (issue #57). Without one the board is as big as its parts need. The origin of the board's frame is its top left corner (of the polygon's bounding box).
_Avoid_: Board size, board shape

**Output ripple**:
The peak-to-peak ripple of a buck stage's output voltage, `.output_ripple` of `BuckStage`: `dI / (8 * fsw * n * C) + dI * ESR / n` for the inductor's ripple current `dI`, the bank's count `n`, one capacitor's effective capacitance `C` and `.output_esr` (an **Optional member**: the board states it, or the picked capacitor's row records it in its `esr` column), a **Closed-form check**. A board bounds it (`.stage.output_ripple <= 20mV`); with no ESR stated and none in the row it has no value and the bound is listed as not evaluated. Not the ripple current of the inductor (`.ripple`).
_Avoid_: Voltage ripple, output noise, ripple voltage

**Overhang**:
A part whose courtyard is past an edge of the outline on purpose, such as a plug that sticks out of the case. The design says it may (ADR 0045; the rule is in the header of `crates/netsmith-pcb/src/overhang.rs`): a requirement on the part's own `.place.left`, `.right`, `.top` or `.bottom` whose whole window is at or beyond the same edge of the outline, A lock in the layout file does not say it: a locked part states every edge it is past, like any other part (owner decision, 2026-11-03). Then the courtyard past that edge is not an error and counts as clipped to the outline, also in the placer's overlap cost; pads are still checked, an edge not stated is still an error (also for a locked part), and `fab` prints each overhang as a warning and lists it among the warnings in `fab-notes.txt`. The body (`F.Fab`) is not checked.
_Avoid_: Hang-over, protrusion, outside the board (an undeclared overhang is the error `not wholly inside the board outline`)
