# Glossary: P

**Package shape**:
The solids a part's body is drawn as in the _Scene_ where a footprint generator made its footprint: leads, terminals, balls, pins and marks made from the generator's own numbers (the body, the span, the lead width and length, the exposed pad), built to the part's known height and never giving one (`crates/netsmith-pcb/src/body3d.rs`, ADR 0105). A footprint read from a file whose name and pads are those of a vertical pin header or socket (`PinHeader_2x18_P2.54mm...`, a full grid of round plated holes at that pitch) is drawn as the generated header is; another footprint, or a generated one not shaped, is the box of its _Body_; a part of unknown height is its flat outline.
_Avoid_: 3D model (KiCad's or a maker's file), parametric model, mesh

**Pad**:
The text identifier of a pin that its symbol and footprint share, such as `1`, `A1`, or `EP`. A pin can have several (a regulator's output on pads 1 and 2). The part's pin table gives them, for the package the part is in; a pin has no `.pad` field.
_Avoid_: Number, pin number

**Pad connection**:
How a _Pour_ or a _Zone_ joins the pads of its net: a thermal relief (the default), solid copper, not at all, or a relief round a through-hole pad and solid copper up to a surface pad. A pour states it as a variant of the std enum `PadConnection` (`.process.top.pads &= PadConnection::Solid`), a zone of the routes file as `pads = "solid"`; KiCad's zone writes it as `connect_pads` (issue #1084). A pin of a part may state its own for its pads, solid or a relief with spokes of its own width (`.gnd.pour_connection &= PadConnection::Solid`, `.gnd.spoke_width &= 0.3mm..`), which every pour, plane and zone of its net takes over its own; KiCad's pad writes it as `zone_connect` and `thermal_bridge_width` (issue #1276). `board fill` warns of each ground pad of a switching regulator (a part that provides `BuckIc`) that no fill of its net on its layer joins solid (issue #1586; a patch zone that joins it solid is enough, issue #1666), and names the IC's pin that has the pad: a pin's setting reaches its own pads alone, not those of another pin on the net (issue #1667).
_Avoid_: pad connect mode, zone connection

**Pair pitch**:
The distance, centre to centre, at which the two lines of a _Diff pair_ run: half of each width and the pair's gap, which is the stated spacing of a `PairImpedance` and, for any other pair, its nets' clearance, rounded up to the router's grid (issue #1223). The router pulls every pair to it from its pads by 45 degree jogs, so that the pair runs as one object; the _Net table_ gives the least and the largest gap where it runs coupled.
_Avoid_: Diff pair gap (KiCad's field of a net class, which `fab` writes for a `PairImpedance`), coupling distance

**Pair satellite**:
A satellite whose two pins are on two different pins of one main part, such as a crystal across `XL1` and `XL2`, a resonator, or a series element across two pins. The schematic stands it beside both pins, turned so that its two wires are short, have as few bends as can be, and cross nothing, and never writes a name on its nets. The metric `pair_crossings` (target 0) counts the crossings on those wires.
_Avoid_: Crystal rule, two-pin satellite

**Panel**:
A `panel` definition: one board repeated in a grid on one fabrication panel, cut apart by V-cuts, `panel P { .cell: Board  .fab: VCutPanel { .columns &= 3  .rows &= 2  .rail &= 5mm } }` (ADR 0040). The board stays a stand-alone `board`; the panel names no nets and joins nothing. `fab` writes one Gerber set, drill file, bill of materials and placement file for the whole panel (designators carry the cell, `R1_3`), and the panel as a `.kicad_pcb`. The board house's rules for it are the `.fab` member, as a board's process is its `.process`.
_Avoid_: Array, step and repeat, panelisation (the word for the act of making one)

**Part**:
A component on a board, with pins and quantities, a designator and a line in the bill of materials. A `part` definition makes one (`.u1: Lt8641`), and so does a generic that is its own provider (`.r1: Resistor`). The part is the member `.r1`; `Resistor` is a **generic**, a definition and not a part. A generic with no pads (`CoaxReceptacle`) is placed through a provider, and the provider is the part. A checker message says "part" of a definition that is placed as one, `Resistor` included.
_Avoid_: Component, device

**Part identity**:
What makes two catalog rows one part: the same `mpn` and, when both rows name one, the same `manufacturer`, each as the datasheet spells it (ADR 0143). A row with an empty `manufacturer` is its `mpn` whoever makes it, so it is the same part as any row of that `mpn`; two rows of one `mpn` from two named manufacturers are two parts. A part is in a catalog once by it; the _Pick lock_ records it, and a supply provider's quote and a line of the _Preferred parts file_ are matched by it, and by the `lcsc` where a side has no `mpn` (`PartKey`).
_Avoid_: Part number (for the pair: it is the `mpn` alone, which two manufacturers may share), SKU (a supplier's number for a part)

**Part's range**:
What a part's own relations on a field bound, written as `>=` and `<=` with values (`.vin.voltage >= 3V`, `<= 65V`): the lowest lower bound and the highest upper bound. The solver starts a circle of values only inside it; a state below it is the part switched off, which its equations do not describe (ADR 0053, proposed).
_Avoid_: Operating domain, valid range, working window

**Partial mate**:
A _Mate_ that joins only some contacts of a connector, such as a 1x8 header in contacts 3 to 10 of a 1x10 socket. The system says which with the connector's `.mating.contacts` (`.carrier.slot.mating.contacts &= 3..10`); contact k of one side's subset meets contact k of the other's, the rest stay free, and every check of the mate reads the subset (issue #792).
_Avoid_: Offset mate, shifted header

**Parts file**:
`reference/parts.toml` of a ported board: the original's reference designator of each part of the design, by the part's member path (`[parts]`, `"usb_uart.receptacle" = "J1"`, #456). The nets proof of the port's tests names the design's parts as the original does by it, and `netsmith dev parity` pairs the original's parts with the board `fab` wrote by it and the member path `fab` writes on each footprint as a hidden property (`netsmith_path`). A member renamed in the source is renamed in the file; nothing else maps designators.
_Avoid_: designator map, `designators.toml` (the map of the fab board's designators that it replaced, which went stale when a member was renamed or a part was added ahead of another)

**Pass-through**:
A role that is not an end of the bus, such as `UsbRole::Passthrough`, which a receptacle (`std::parts::connector::UsbC2`) states: the bus goes through the part, so the role that counts is the one of the end behind it, and std's bus rules do not judge the part as an end.
_Avoid_: Transparent end, bypass, receptacle role, none (there is no role `none`)

**Patch**:
A zone of the routes file of the net of a pour or plane on its layer that says `patch = true` (`routes add-zone --patch`, issue #1608): the pour is kept, and the zone's settings (its pad connection, clearance and thermal relief) hold inside its outline alone, such as one pad joined solid in a pour with thermal reliefs. A zone of that net without the mark replaces the pour on its layer.
_Avoid_: Override zone, overlay

**Peak current**:
The most current one load draws at an instant, transients included: the `.peak_current` of a `Rail`, such as the inrush of a capacitor charged through a resistor. `.current` is the steady range, and the DC analysis never reads the peak, so it enters no balance or power. The copper does (issue #1712): the load's nets and the parts in series in front of it carry the peak, the track drop is measured at it, and its heat is sized by the rail's `.rms_current`, or by the peak where it states none. Each rail has its own (`~` does not share it), and it is checked against the rail's `.max_peak_current`, what the source gives at an instant, which a regulator states and joined rails share (issue #750). A load that states `.burst` draws it for that long at a stretch, and its `.current` is its average; see _Burst_.
_Avoid_: Inrush current (the inrush is one cause; the peak is the number), surge current

**Peak voltage**:
The highest voltage a rail reaches, transients included: the `.peak` of a `Rail`, where `.voltage` is the steady range. A _Clamp_ across the rail (a TVS diode) bounds it to the lower of the peak that comes in and its clamping voltage (ADR 0146), joined rails share it, and the parts on the rail are rated for it. A peak below the rail's steady voltage is refused as a mistake (where a stage checks the ratings, as `BuckStage` does).
_Avoid_: Surge voltage, transient voltage (the transient is the event; the peak is the number)

**Peripheral**:
A unit of a microcontroller that carries an interface (a UART, an SPI): in the language, an **offer** of that interface on the part's pins (spec page 07b). Hardware two peripherals share is a **check** of the part over `used(...)`: `check count(o in {.uart0, .twim0}: used(o)) <= 1 else error "..."`.
_Avoid_: `peripheral` statement, group, block, mode, mux, shared resource (`shared NAME limit N`, which the check replaced)

**Physical**:
What the case, the product and the layout designer require of a board, as opposed to what the circuit requires: the outline, openings, mounting holes, where a connector, antenna or sensor must be, a spacing or alignment between two parts, a module's face, a region with a height limit, a pattern of test pads, keepouts a board draws, local pours. It is requirements, never solutions. It is written in the **physical file** of a board, `<stem>.physical.nsm` beside the source, as `physical for Board { ... }` with a nested `case { ... }` section for the outline, cutouts, mounting holes, fiducials and labels (owner decisions 2026-11-04, ADR 0048). Its statements are the language of a board's body, and a path in it may cross a module boundary, only to state physical intent. A module may own one too: it names the file in its circuit source (`physical "radio.physical.nsm"`, the file beside its source by stem), the unit is `physical for Module { ... }`, it states only how the module's parts stand to one another, every board that uses the module gets it, and a board's file may only narrow it (the module layer, issue #813). The circuit source keeps what the circuit's checks consume (process, stackup, plane nets, assembly, designator letters, currents, impedance, pairs). The word `physical` is not a definition kind: `physical for` begins a unit, and `physical intent` is the thing it states.
_Avoid_: PCB constraints (it is not the circuit's constraint and not a result), sidecar (the layout file is the sidecar)

**Pick lock**:
`<stem>.lock.toml` beside a source file, written by the tool: for each board, the row each part was picked as (`[B.picks]`, by the part's path, with its manufacturer and part number), the provider each use of a generic was picked as, the pin each **line** took, each part's designator (`[B.designators]`, ADR 0144) and the footprint it is built with, with a hash of its geometry (`[B.footprints]`, ADR 0145) (spec page 13). `build`, `fab` and `project order` write it when it is absent and hold every choice to it while it holds; `--locked` makes a run that would change it an error. Only `netsmith project lock --update` rewrites it, printing each change (`--part` and `--except` choose which picks move), and `project lock --check` says whether it is current. A pick a person marks `held = "reason"` stays. A lock of netsmith 0.12 and before (a number `version` at its top) is read only by `--update`, which converts it and folds in its pin file. It holds no price, no stock and no solved value.
_Avoid_: Lockfile (Cargo's word), pin file (`<stem>.pins.toml`, folded into the lock), solved-design file

**Pick-time analysis**:
The DC analysis run inside the search of picks, with the last part of a group chosen: the island of the network that has a part of the group is solved with the picks in it, cut at the rails whose voltage an earlier pass worked out, and the rails on it that nothing gave get its voltage, so the checks that read them judge the pick. It is what a hand-written `.vout.voltage == .vin.voltage - .r.drop` did for a series resistor in front of a clamp. It solves only an island with no regulator in it (ADR 0076, amendment 10). The pass after the picks is the analysis that every pick is finally judged on.
_Avoid_: Trial analysis, inner analysis, solver loop

**Pin**:
A connection point of a part, interface, or module.

**Pin kind**:
What a pin is electrically, from a closed set: `power`, `input`, `output`, `bidirectional`, `tri_state`, `open_drain`, `passive` and `no_connect` in a pin row, the built-in enum `PinKind` as a value (spec pages 07 and 12). The kind says whether the pin must be joined (`power` and `input` must; `no_connect` never) and, for a pin that drives, that it is low or high at DC. `may_float` and `must_join` after a row move a pin from its kind's rule. A bus end's role narrows its pins' `.kind`.
_Avoid_: Pin type, direction (`direction .a to .b when ...`, which a check replaced)

**Pin map**:
The pins that the **lines** of a board's offers took, as the _Pick lock_ records them. The editor shows the map of the selected part (the pin, its pad, the offer, whether it came from the lock or this run). `fab` writes it for the firmware as `.pins.h` and `.pins.json`.
_Avoid_: Pinout (a part's table), pin assignment, pin table

**Pin optimizer**:
What `fab` does when the router leaves connections of a board whose lines may move (`--pins auto`, the default): it swaps the pins of lines with other pins their offer allows, scored on the placed board by the ratsnest (crossings, then length), and goes round the pipeline again with the new _Pin map_, at most three rounds, writing the lock's pins only when it swapped. With `--pins locked` it moves nothing and writes `pins.proposed.toml` in the output folder.
_Avoid_: Pin autorouter, pin shuffler, pin swapper (a swap is one move of it), auto-assign (the first assignment is made by the check, before any layout)

**Pin protrusion**:
How far the pins of a through-hole part protrude out of the far side of the board (`.pin_protrusion`, a length, ADR 0045, header of `crates/netsmith-pcb/src/protrusion.rs`; the owner chose the name on 2026-11-04), whether they were cut after soldering or bought short. The board's physical file states it for one part, narrowing it as it narrows `.height`; a part that states none has an unknown protrusion, which is not zero, and its pads stay an obstacle for a part on that face. A part on that face may stand over the pins when it is fitted by hand, states its height, and the protrusion plus that height fits the height limit there. `fab-notes.txt` and `order.txt` then say how to cut the pins (a `trim:` line).
_Avoid_: Tail, tail height, lead length, stub

**Pinout**:
The pin table of a part in one or more packages, `pins "SOT-23-5" "SOT-353" { ... }`: for each pin its path, its kind, the name the datasheet prints, its pads, and then `may_float` or `must_join`, its absolute limits (`abs_max 6V from .vin.neg`) and the **pools** it is in (spec page 07). A row declares its pin. A table with no package holds for every package. It names no CAD tool (ADR 0002).
_Avoid_: Pin table (say pinout or the `pins` table), pin map (the pins that lines took, _Pin map_)

**Place budget**:
How much work the placer may do for a board before it gives the closest try (issue #764, ADR 0152): a count of its moves and of the poses it tries parts at, never a time (`--place-budget 50M`, `place_budget` in `netsmith.toml`; 30 million by default), so it stops at the same move on every machine. When it is spent the placer ends the run it is in with what it has and begins no other seed, and `fab` and `dev board3d` stop with `placed nothing in ...` and what blocks the closest try. Unlike a cancel, it keeps what was made, as the router's Stop does. It is not a current _budget_ (see _Balance_).
_Avoid_: Timeout (for the placer: the router's limit is its _Route budget_, a count of work), place limit

**Placed board**:
A board as `fab` placed it, just before routing, saved as `<board>.placed.json` in the board's output folder by `board fab --save-placed` (the `netsmith_pcb::Board` with the track margin `fab` routes with; `crates/netsmith-fabricate/src/placed.rs`). `netsmith dev route` routes it again alone, with no checking, solving or placing, for experiments on the router. A file of a working tool, not of the design: it is not committed, a `fab` without the flag removes it, and a file of another version of netsmith is refused.
_Avoid_: Layout (the layout file holds positions a person or the editor keeps), snapshot, checkpoint

**Placed-board cache**:
What the placer gave a board, kept on disk in `.netsmith/placed/<stem>.<board>.toml` in the project's folder, never committed (P5 §4 of the physical spec): each part's pose, the seed that placed the board, the seeds that missed and the placer's work, under a key of every input of the placement and the build of netsmith. `fab`, the editor and `layout capture` keep it; every command that places a board reads it, and makes the board from it with no placing when the key is its own. It never changes a result: a clean checkout places the same board.
_Avoid_: Placement cache file, saved placement (the layout file holds what a person keeps; a placed board is `--save-placed`'s file)

**Placement requirement**:
A range on where a part, or the parts of a module, may go, stated in the board's physical file on the built-in `.place` of the part or module (`.usb.place.left &= -0.5mm +/- 0.05mm`, ADR 0045, ADR 0048). The fields are `x`, `y`, `left`, `right`, `top`, `bottom`, `rotation` and `side` (on a module, `side` is a requirement on every part of it); a part's `.place` also has its _Turn step_, which says what the placer may do, not where the part is. It comes from the case, panel or carrier, not from the part, so a board states it. The placer keeps to it, and `fab` stops with the numbers if the board does not meet it (`constraints = "warn"` or `--constraints warn` lists it instead; `--constraints error` overrides the manifest, and `--allow-drc-violations` does not waive it). The solved position is not in the physical file: it stays in the layout file. The same line in a board's circuit source is an error that names the physical file.
_Avoid_: Constraint (as the name of the thing a person writes: a finding is a `constraint` finding), position (a position is what the layout file holds)

**Plane**:
An inner copper layer that is one sheet of copper on one net, such as ground. The board names the net (`.process.inner1.net &= "GND"`); a through-hole pad or a via on that net joins it where it stands, and any other pad is joined by a via. netsmith fills it, with the clearances and thermal reliefs KiCad's fill makes, for the Gerbers and the zone of the KiCad board `fab` writes (issue #1184). KiCad's type for its layer is `power`.
_Avoid_: Copper fill, power layer (a pour is a different thing)

**Planned crossing**:
Two lines of different nets that the coarse plan takes through one tile on one layer with their places on the tile's edges alternating round it, so that one must change layer to pass the other. Each line takes a numbered place on every tile edge it crosses, in one order along the edge from both tiles. The plan pays for a crossing more than the two vias that avoid it, so a plan with none plans those vias instead.
_Avoid_: intersection (of two tracks' copper, a short)

**Ply**:
One sheet of a _Dielectric layer_ pressed from several: a sheet of prepreg, or a core with no copper on it, a `DielectricPly` (`.stackup.dielectric1.ply1`), with the fields of a one-sheet layer. The layer's thickness is the plies' sum and its permittivity theirs in series. JLCPCB's impedance page writes each as `7628*1`.
_Avoid_: Sublayer (KiCad's word for a ply after the first in its board file)

**Pool**:
A named set of a part's pins that an offer may use, written `in App, Analog "AIN0"` after a row's pads (spec page 07b). The text after a pool is the pin's name in it, for the firmware's pin map. `offer .gpio: Pin bidirectional on App` offers a plain pin on any pin of the pool.
_Avoid_: Class (`fn GPIO class`, the old word), bank, port (of a microcontroller), mux group

**Port**:
A pin of an interface on a module or board. A port only passes a connection along to the terminals behind it. An interface that a board declares directly (`.output: Rail`) is also the port of that board in a system, which can join it to another board's port and reach nothing else of the board.

**Pour**:
Copper filled on an outer layer round the tracks and joined to one net, such as ground: `.process.top.net &= "GND"`. Unlike a plane it leaves room for the tracks, netsmith fills it as KiCad would (the fill is in the Gerbers and in the zones of the KiCad board `fab` writes, issue #1184), and vias at a pitch the board states (`.stitch_pitch`) join it to the other layers of its net. Its thermal reliefs are KiCad's unless the process states the gap and the spoke width (`.thermal_gap`, `.spoke_width`), and it states its clearance, narrowest copper and pad connection as a zone does (`.clearance`, `.min_width`, `.pads`).
_Avoid_: Copper fill, ground plane (that is a plane)

**Power symbol**:
How the editor's schematic draws a rail: the negative side of a rail (where the current returns) with the ground symbol, bars that shrink away from a wire, and the positive side with the supply symbol, a stem with an arrow head and the net's name beside it. Which nets are which comes from the checked model (a `Rail`'s `pos` and `neg`), never from the names; the ground symbols carry their names only when a board has more than one ground. Each pin of a main part on a rail has a wire to its own symbol, and pins next to each other on one rail share a bus and a symbol; a satellite's rail pin has a short stub and a symbol of its own (a supply symbol up, a ground symbol down), except that satellites side by side in a row, and satellites on the same rail within 20 grid steps of each other (two pull-ups of a bus, one above the other), share a short wire and one symbol where nothing is crossed. A supply whose pins on the sheet are on two or more parts that stand close together (stub ends within 16 grid steps, four pins or fewer), none of them a small part to ground (a decoupling or bulk capacitor, a TVS diode), has no symbol: it is wired, as a signal net is, with its name on a short stem up (else down) from the wire, because a symbol would only join what the wire joins already and would read as a port to somewhere (owner decision 2026-11-07). A supply with one pin on the sheet, or far-apart pins, keeps its symbol; grounds are always drawn with theirs. The KiCad schematic file does not use them.
_Avoid_: Power port (a net label is the name of a signal net at the end of a stub, and a power symbol is never one)

**Power tree**:
The view of a board's rails as cards: the voltage of each net a rail draws from, the total of the currents on it, and what the part that supplies it can give, joined left to right, from the sources to the loads, by the regulators and stages that make one rail from another and by the joins of a system. The numbers are the solver's, in the worst case.
_Avoid_: Power diagram, rail map

**Power-up order**:
The order in which a board's rails come up, written as a **check** over the times `up_at(.p)` and `time_at(.p, v)` that the engine works out over the power tree: `check min(up_at(.io.vout.pos)) >= max(up_at(.core.vout.pos)) + 2ms else error "..."` (spec page 14). A regulator's DC statement gives its `enable_delay:`, `soft_start:` and `enable_threshold:`.
_Avoid_: Sequence (the `sequence { ... }` statement of 0.12), power sequencing (the general practice), timing constraint

**Preferred parts file**:
`preferred.csv` beside `netsmith.toml`: the parts, by `mpn` (with an optional `manufacturer`), matched as a _Part identity_ is, that the solver takes first among the rows that fit a use, in the order of the file, before the **supply channels** and their rules (JLCPCB's Basic, then Preferred, then Extended in `jlcpcb-assembly`; stock, then price in a retail channel), then file order. An `lcsc` column is refused, with the `mpn` of each number (ADR 0143). A listed row a provider says has no stock is passed over. It does not change what the solver picks from rows (issue #802, ADR 0047).
_Avoid_: Approved vendor list, AVL, house parts (for this file), favourites

**Process**:
The design rules and stackup of the factory that makes a board: a member of the board whose type provides the built-in generic `Process`, found by its type (spec P9). std's `std::mfg::jlcpcb::TwoLayer` is a generic, and each copper weight is an interface that provides it (`JlcTwoLayer1oz`, `JlcTwoLayer2oz`), picked by narrowing `.stackup.copper_weight` (ADR 0113). Each rule is the least the factory can make, a range the board may narrow upward. A plane or a pour is an area of the board on its net, not a member of the process (ADR 0153). A board with no process has a schematic and no layout.
_Avoid_: Fab house, rule set, technology

**Project**:
A directory with a `netsmith.toml` at its root, found from any directory below it. Its `src/` files are modules named by their path (`src/power.nsm` is `src::power`), and the commands with no file argument act on the files its manifest lists.
_Avoid_: Workspace, package, repo

**Project library**:
A symbol file (`.kicad_sym`) or footprint folder (`.pretty`) of a project's own, listed in its `kicad.toml` as a `[[library]]`, so that its parts map to symbols and footprints KiCad does not ship.

**Proof**:
`docs/spec/proof/`: std's hardest definitions (`Rail`, `Capacitor`, `Buck`, `I2cPullups`, the environment) written in the spec's language before its tools were built, so that a rule the spec could not say showed a gap in it. The proof became `std/`; a gap std still has is listed in `std/GAPS.md`.
_Avoid_: Prototype, draft std

**Provider**:
A `part`, `module`, `interface` or `generic` whose header says `provides Name`, naming a generic (spec page 06): it has every member and relation of the generic, does not declare them again, and adds its own pin table, order codes or catalog, and, for a module, parts. All providers of one generic are of one kind. Every provider the project can see (std, the project, its dependencies) is a candidate for a use, with no import needed (spec page 13). A provider is never a **supply provider**, the source of price and stock; say which one is meant.
_Avoid_: Implementation, implementer, subtype, instance (of a generic), synthesized provider (the E-series parts of 0.12; every pick is a real row now)
