# Glossary: A

**Absolute maximum**:
The voltages a pin survives, `.abs_min` and `.abs_max` of the pin, relative to its ground. The solver holds them against the worst-case voltage of the pin's net (ADR 0046), which for a net the DC analysis solved is the range of its node voltage (ADR 0076, amendment 12). A part states a pin's limits only at the end of its pin row, `abs_min -0.5V abs_max 6V` (ADR 0124, ADR 0126), never with a statement; a `Logic` line or a bus pin is measured from its interface's ground, any other pin from the part's ground or from the pin `from` names (the `Lt8641`'s `SYNC/MODE`); a pin joined to nothing outside its part is not judged.
_Avoid_: Rating (a rating is a field such as `.max_power`)

**Accept**:
`accept .u.no_temperature_range "the datasheet gives it in its appendix"` in a board or a module: a person's decision that a named **check** of one of its instances does not apply there, with the reason (spec page 09). The check is not judged for that instance, and the reason is listed with the findings.
_Avoid_: Waive (a _Waiver_ is a design rules finding a person accepts), suppress, ignore, `lint: off` (which turns a rule of the linter off for one line)

**Acid trap**:
A narrow wedge outside an acute angle where a track meets copper of its net: where it leaves a pad through a straight edge on the slant (or, where a board states `.process.min_round_track_angle`, leaves round copper at less than that angle to its tangent), ends on the middle of another track, or meets another track's end. The etchant pools there and eats into the track. A warning of the design rules check, `acid_trap`, netsmith's own rule (issue #838); a wedge a teardrop or a pour fills is none.
_Avoid_: Etch trap, acid pocket

**Aggregate**:
`count`, `sum`, `min`, `max`, `any` or `all` over a **set**, with a bound name: `sum(c in .bulk: c.effective_capacitance)`, `count(o in {.uart0, .twim0}: used(o))`, and `where` to keep only some members (spec page 10). One form for every total and every "for each", so std writes them and no figure is Rust's. `for e in ends(.bus) { ... }` states relations and checks for each member.
_Avoid_: Reduction, fold, `.total_*` member (what a bank had)

**Alias**:
A pin with no row in the pin table that the part joins to a pin that has one (`.vin.neg ~ .vout.neg`). It is that pin, so it needs no pad of its own and adds no pin to a net in the schematic.

**Assembly**:
Who puts a part on the board: the field `.assembly` of every part, of the type `AssemblyMode`: `AssemblyMode::Fab` (the board house places it), `AssemblyMode::Hand` (soldered by hand), `AssemblyMode::None` (not fitted at all: a hole, a fiducial) or `AssemblyMode::Consigned` (the board house places it, and the owner ships the part to it). It decides the BOM, the placement file and the notes of `fab` (ADR 0024, provisional). A project may set a default for it in `netsmith.toml` (`assembly = "fab"`, ADR 0028; the manifest and the catalog files write the lower-case word). A board may narrow a part inside a module (`.a.j.assembly &= AssemblyMode::Hand`, ADR 0116); a module that offers one choice for all its parts declares a value of the type `AssemblyMode` (`.assembly_mode`) and ties its parts to it with `.j.assembly &= .assembly_mode`; the board's narrowing of that value is the design's own statement for those parts (ADR 0042, ADR 0054).
_Avoid_: Population, fitting, DNP (a passive that is not fitted until it is tuned is _Not fitted_)

**Assumed window**:
The range taken for the input of a regulator while the parts in series with it are picked, before the network can be solved: from the largest of what the part and the design need of it to the highest supply that reaches it. It is an assumption about a valid design, it is never kept (the picks are made again without it, from the one row each was given), and what the pass after the picks writes is the circuit's (ADR 0076, amendment 7).
_Avoid_: Seed, start window (those are written by hand and stay in the model as a claim), enclosure (an enclosure holds whatever a pick chooses; an assumed window holds for the picks that a valid design allows)
