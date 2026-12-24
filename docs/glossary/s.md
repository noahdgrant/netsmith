# Glossary: S

**Satellite**:
A small part that the editor's schematic draws beside the pin of a main part (an IC, a connector) that it serves: a decoupling capacitor, a pull-up, a bootstrap capacitor, a divider. It is wired to that pin always, and its rail pins have a stub and a power symbol of their own (see _Power symbol_). The main part and its satellites are one block.
_Avoid_: Passive (a satellite may be a transistor), helper

**Scenario**:
A board's statement of a state of its supplies, some taken away and a backup left, in which the solver follows the current that flows backwards through the parts between rails: `scenario backup { remove .usb; source .cell; sense .usb_det }` (issue #1258). A note lists which regulators each source reaches (forwards, or backwards through a body diode) and the loads it powers, and where each sense net settles; a load outside its supply range or a sense net between its reader's levels is an error. What a part does backwards is its `.reverse`.
_Avoid_: Power mode, use case, fault case

**Scene**:
The one three-dimensional description of a board that the Rust side builds and writes as glTF binary (`.glb`): the board, the copper and the part bodies, each node with stable ids in its `extras` (part path, designator, net, finding code, _Height provenance_). The 3D view displays it, netsmith's own rasterizer draws PNG renders of it (ADR 0105), and it is written as a _STEP file_ for CAD (ADR 0107).
_Avoid_: Model, mesh (a mesh is one piece of it), 3D export

**Schematic layout file**:
`<stem>.sch.toml` beside a source file (`src/main.nsm` has `src/main.sch.toml`): where a person moved a part in the editor's schematic, so that the drawing stays as they arranged it across edits. For each board, then each sheet (a module instance, or the board's own sheet), a part is keyed by its path from the sheet and holds an offset of its block (`dx`, `dy`, millimetres on the 1.27 mm grid) from where the automatic drawing puts it, optionally a `rotate` (0, 90, 180, 270) and a `mirror`, or a `pin` to a place from the sheet's reference part; a note is keyed `<path>#doc` or `<path>#relation` and has an offset; a sheet's table may hold `at = [x, y]`, where the sheet's box goes on the page of a board drawn by module (ADR 0139). A part with no entry is placed automatically; an entry whose part or sheet is gone is a finding (stage `layout`, with the file's line) and is ignored, and so is an entry the drawing cannot honour (its block would lie on another part, stand too far from the drawing, or break a rule of the drawing). The engine applies the file before it routes a wire, so the wires go round what was moved. It never holds a wire, a label or a net, so it can move the drawing and never rewire it. Optional, written by the editor, editable by hand (ADR 0061), and read, written and checked by `netsmith schematic` (issue #1093). The code type is `LayoutHints` (`netsmith_view::hints`) and its entries are _hints_; the block is a main part with the _Satellites_ that serve it.
_Avoid_: Layout file (that is the PCB's), sidecar, positions file, `.layout.toml` (ADR 0019's first name for it)

**Schematic note**:
How the editor's schematic shows the source's own writing: the doc comments (`///`, `//!`) on a board, a module, a part or an interface, and every `==` relation of a board or a module, each as a framed box of wrapped text with no wire or leader line to anything. A doc comment is in the page's sans serif; a relation is in a monospace face under a small heading (`Relation`), with what the solver settled on for the field it gives a value to. The box of a part's note stands beside the part in free room, a board's or a module's stands at the top left of its sheet under the title, and a note with no room near its part goes to the margin. Which text is a note comes from the checker's model (`Design::notes`, ADR 0060), never from a `//` comment, which is not drawn. It joins nothing: `netsmith_view::check` leaves it out of the netlist and reports a note that lies on anything else (`note-overlap`) or whose text escapes its frame (`note-text-overflow`). The code type is `Note`; the word for the drawing is the schematic note, because a build's _note_ (a message that names what the solver left alone) is another thing.
_Avoid_: Annotation, comment (that is the source's `//`), callout, text box, label (that is the silkscreen part, and a _Net label_ is a net's name), title block

**Screw head**:
The room round a mounting hole for the head of the screw (or its washer), stated as the hole's `.head_diameter` (ADR 0045, C3): the hole carries a keepout, centred on it, that forbids parts, tracks, vias and pours on every copper layer. It is the square that holds the head's circle, so it is never smaller than the head, and a finding says it is _the screw head of_ the hole's path. A hole that states no `.head_diameter` has no head.
_Avoid_: Screw clearance, head keepout (a keepout is what the board's file states; the head is the hole's)

**Search provider**:
A source of the parts a supplier has, behind one trait beside the **supply provider**'s (issue #1460, ADR 0143): asked by words, by a manufacturer's number or by parametric filters, it answers with **found parts**, and asked for the record of one part by a supplier's sku or an `mpn`, with that record. Nexar (Octopart's API) and Digi-Key's own API (issue #1477) are built. Each is off unless the project names it in `netsmith.toml` (`[supply.nexar]`, `[supply.digikey]`, with the names of the environment variables of its credentials, never their values) and those variables are set, and `--provider` chooses when a project names both; its answers are cached as a supply provider's are (ADR 0047), and no build, `fab` or test asks it.
_Avoid_: Supply provider (that is asked for the price and stock of a part a catalog has), finder, aggregator (for the trait)

**Seat**:
How far above the face of its board a connector's partner rests when the two are mated, `.mating.seat` (ADR 0110): a header's plastic top, a socket's body top. It is a fact of one part, true whatever it mates with, a range with the maker's tolerance, and comes from the `header` catalog's `mating.seat` column with the drawing in the row's `source` (2.50 +/- 0.20 mm for the std 2.54 mm headers, 8.50 +/- 0.15 mm for the sockets). Unset means unknown, never a default, and never the part's height, which is its tallest point. The connector's body is its seat, one surface with one tolerance, unless the connector states `.mating.body_height` (issue #1324). A soldered joint (`soldered_pin`, `castellated`, `land_grid`, issue #1320) is face to face, and its seat is 0 mm.
_Avoid_: Stack height (that is the _Mated height_), seating plane, insertion depth

**Seed**:
A whole number in the layout file (`seed = 3` in a board's table) that picks which arrangement the placer finds: the same seed always gives the same board, another seed another one (ADR 0033). When it does not place the board, the placer tries the seeds after it, up to `place_seeds` in `netsmith.toml` (8 by default), and `fab` writes the seed that places it to the file; a seed the file states that no longer places the board is stale, and is told as a stale pick lock is (#458). `--place-seeds` sets how many for one run, and a _Place budget_ may end the search before the last.

**Sense pin**:
A pin a part's `kelvin` statement names: it measures the voltage of the pad it senses, the sensed pad, and is routed from that pad alone (_Kelvin connection_, issue #1148).
_Avoid_: Tap pin, Kelvin pin

**Sequence**:
A board's statement of the order in which its rails come up and its enable pins go high at power-up, with the least delay between two events: `sequence { .core.vout; then 2ms; .io.vout; after .radio.en }` (issue #1267). The solver gives each event a window from power-on, from a regulator's `.enable_delay` and `.soft_start_time` and an RC on an enable pin, and refuses an order whose margin is negative, naming the two events.
_Avoid_: Power sequencing (the general practice; the statement is a sequence), timing constraint

**Shared bus**:
A bus whose members have a pin on more than two main parts of a module, or on two and go on to another module: an I2C bus with several devices, an SPI bus with a clock and data lines that every device has. One thick line with a spine at each part and a branch from each spine to the line, and the members' entries as for any bus (ADR 0067). It needs three members between two places and two among three or more.
_Avoid_: Multidrop bus, tap, bus with taps, daisy chain

**Shared resource**:
`shared UARTS limit 2 { UARTE0 UARTE1 UARTE2 .p10 }` in a part: the hardware that at most `limit` of its members use at a time (one without `limit`; a limit is at least 1 and fewer than the members). A member is a peripheral, a function (in use when chosen on a pin) or a pin (in use when its function is chosen or the board connects it). Using more members than allowed is an error that names the part, the resource, every use and its line; it is judged for each instance of the part, before the solve, from the functions the board chose (ADR 0071). In a board or a module, the same statement is a load group.
_Avoid_: Conflict set, exclusive set, group, resource (alone)

**Shove**:
What the editor's track tool does while a track is drawn, and the via tool and a drag of a track's end or a via too (issues #726 and #1009, `netsmith_router::shove`): the unlocked tracks (straight or arcs) and vias of the routes file that keep a space of the design rules check from the new track only if they move are moved aside, each as little as clears, in the same edit as the track. A track moves sideways at right angles to itself (an end that meets another track of its net slides along that track, so the corner keeps its angle and the track its width; an end on a pad stays, and the track turns about it; an arc moves whole; the end of a track on the body of a moved track, a tee, rides it), the shapes that meet a moved end follow, and a piece pushed into another pushes that one in turn, at most 12 pieces and 2 mm each. A locked shape, any shape of a locked net, a pad, a keepout, a zone and the board edge never move: where a piece cannot move far enough, the track goes round it by the _Walkaround_ and the view says which shape stopped the shove. The router's own copper is not shoved: an edit of the routes file throws it away, and the view previews the router's crossed nets routed again round the track. The edit has the drawn track and the moved shapes, of several nets, one check of the design rules and one step of undo.
_Avoid_: push (alone), nudge, bump, reroute (that is the router's)

**Side**:
The face of the board a part is on, front or back. A part on the back is its footprint seen in a mirror, with its surface-mount pads on the back copper.

**Signal layer**:
An inner layer for tracks, which names no net: `.process.inner2.use &= "signal"`. The router draws tracks on it as on the outer layers, joined by through vias; a net with a known current is drawn wider there, for the thinner inner copper (issue #833); it is plotted and checked like the outer layers.
_Avoid_: Routing layer, mixed layer

**Silkscreen text**:
What the silkscreen prints for a part: its reference designator, nothing, or a text of the board's physical file in its place (`.silk`, a word `"show"` or `"hide"` of a part, a module or the board, and `.silk_text` of a part; or `Resistor.silk ?= "hide"` in the `defaults` block of the physical file, for every part of a kind; the most specific statement wins: the part, its kind, its modules outward, the board). Only the text on `F.SilkS` or `B.SilkS` changes: the designator stays on the schematic, in the bill of materials, in the placement file and on `F.Fab`. A part that prints nothing takes no room for text. Not a _Label_, which is a part of its own.
_Avoid_: Silk label, reference text (when the text is not the designator), marking

**Sink current**:
The current a driver can sink while it holds a line at its low level, as a datasheet gives it with the `VOL` it guarantees: `.sink_current` of an `I2c` interface, an **Optional member** that `~` does not equate between two parts (the datasheet's `IOL`, at the part's `.levels.vol`). A driver sets a least pull-up resistance, `(supply.voltage - low_level) / sink_current` (NXP UM10204 Rev. 7.0, section 7.1), a **Closed-form check**: the checker states it for each part on the bus with the part's own figures (ADR 0102, a **Derived figure**), and a board may state the optional `.sink_current` and `.low_level` of `I2cPullups` itself instead. A part with no figure beside parts that have one is named. Not the current a pull-up draws (`.current`) and not the current a supply can give.
_Avoid_: IOL (as a name), sink (alone), drive current

**Sink, source and dual-role receptacle**:
The three generics of a USB Type-C receptacle in `std::parts::connector`, one for each way power goes through the port (#463). A **sink** receptacle (`UsbCSinkReceptacle`) takes power from the cable: its VBUS is a source of the board (`dc source .vbus`). A **source** receptacle (`UsbCSourceReceptacle`) gives power: the board drives VBUS and the device on the cable draws, so `.vbus.current >= 0A`. A **dual-role** receptacle (`UsbCDualRoleReceptacle`) does either, and the board states a signed range for `.vbus.current`. A receptacle that carries no power role is a `Connector` with a plain `Rail`.
_Avoid_: host port, device port (for the power direction), DRP

**Skeleton**:
The first source of a port, which `netsmith import port skeleton <original.kicad_pcb>` writes with the port's _Parts file_ (#452): one member for each footprint of the original, named by its designator, and one join for each net, with the original's net names. A footprint that is not a plain resistor, capacitor, inductor or LED is a **gap** (marked `GAP`) until the project has its part file, so the skeleton does not build until each has one.
_Avoid_: scaffold (the word for `netsmith project init`), template, stub

**Skew**:
The difference of the _Connection length_s of the two nets of a _Diff pair_, in mm, each measured along its centre line (an arc by its chords), so a second way or a dead stub of one net does not count (issue #1487). The router matches a pair to its **skew limit** with a _Meander_ on the shorter net: the top of the pair's `.skew` (a field of `DiffPair`, `PairImpedance`, `Can` and `Usb2`, issue #1234), else 0.1 mm (`netsmith_router::meander::SKEW_TARGET`). `fab`, `board drc` (a note) and the _Net table_ say which pair keeps more (issue #1223).
_Avoid_: Length mismatch, delay skew (netsmith measures length, not time)

**Skill**:
A directory in `.agents/skills/` with a `SKILL.md`: instructions an agent loads when its description matches the task. `netsmith-*` skills are for working in a netsmith project and `netsmith project init` copies them into one and `netsmith project refresh` updates the copies you have not edited; `netsmith-dev-*` skills are for working on netsmith and stay in its repository (ADR 0015).
_Avoid_: Prompt, plugin

**Soft margin**:
A distance that the physical file asks other parts to keep from a part's courtyard (`soft margin 3mm round .u1`, issue 1310): the room a design note asks for round a module to solder, rework or keep an antenna clear. The placer keeps other parts' courtyards out of it where it can, and a part left inside it is a warning of `fab` and `layout check` (`soft_margin`), an error with `--strict`. It is no wall, and it is not a courtyard, a copper keepout or a routing margin.
_Avoid_: Clearance (the process's copper rule), keepout (a drawn area with rules of its own), exclusion zone, courtyard margin

**Source (at DC)**:
A rail that holds its nets over the range of its voltage in the analysis: a `Rail` that the board declares itself, or the rail that a part gives with `dc source` (a connector's supply, ADR 0076, amendment 5). Its `pos` net is held over the range the design states for `.voltage` and its `neg` net at zero; the network on either side of it is an island.
_Avoid_: Supply part, power source part (a source is a rail, and the part that gives it states `dc source` for it)

**Spine**:
How the editor's schematic draws the power path through a regulator: one row from left to right, found from the netlist, the pin kinds and the rails, never from what a part is called, and only where the rails are known. From the left: the chains of series parts of the module whose far end goes on to another module (a fuse and a diode, with a TVS diode on the node they end in), the input chain (a ferrite bead, from where the power comes in to the IC's input pins), the IC with its input on the left and its switching pin on the right, the output chain (the inductor) and the output node. A **series part** is a two-terminal part whose two pins are on two different nets, neither a ground, that is not across two pins of the IC (that is a _Pair satellite_); each stands on the row, turned along it, and a chain goes on through a net only while one more series part is there and no main part has a pin on it. The capacitors to ground hang from the node they serve, the smallest nearest the IC, each with a stub and a ground symbol of its own (side by side they share one wire and one symbol, see _Power symbol_); the feedback divider hangs from the output node with the feedback pin wired to its middle; a rail on the row is wired along it and has one symbol, at its outer end. The pair satellites of the IC (a bootstrap capacitor) stand beside its two pins and the row never crosses them. The metrics `spine_bends` (the bends along the longest series chain) and `detached_chain` (chains that are neither on the IC's row nor wired to it) have target 0.
_Avoid_: Power path (that is the current; the spine is its drawing), backbone, main line

**Stack-through connector**:
A connector that is a socket on one face of its board and long pins on the other (`.mating.gender &= "stack_through"`, ADR 0147). It may be in two _Mates_, one on each face, so the same contact meets the board above and the board below, and the boards of a stack share their lines.
_Avoid_: Stacking header (as a name for the gender), pass-through connector

**Stackup**:
The layers a board is built from: the number of copper layers, the finished thickness, the copper weight and, for a board with inner layers, its _Build-up_. It is a member of a process, `.process.stackup`.
_Avoid_: Layer stack

**Stage picture**:
A PNG of one stage of the router's winning try (`stage-1-first-pass.png` to `stage-4-final.png`, written by `netsmith dev route --stages`): that stage's copper, front and back in two colours, the pads and vias, and the lines still left drawn bright on top; `crowding.png` beside them draws the crowding map. A picture for an agent to open, not a file of the fab package (`netsmith_pcb::picture`).
_Avoid_: Screenshot, render (`netsmith view 3d` draws the 3D scene), snapshot (the router's data a picture is drawn from)

**Stage timings**:
One line on stderr for each stage of a run (`timing: solve LedExample 12.3 ms`), printed when the environment variable `NETSMITH_TIMINGS` is set to anything but empty or `0`, and nothing otherwise (`netsmith_core::timings`). A stage inside another (`solve.dc` in `solve`) is counted in the one around it. The numbers are wall time of one run, taken on whatever the machine was doing.
_Avoid_: Profile, trace (a `Trace` is what a build knows about its source), benchmark

**Standard footprint library**:
netsmith's own `.kicad_mod` footprints and `.kicad_sym` symbols in `std/libs/`, carried by the binary under the library name `netsmith`, for the packages and parts that KiCad's libraries lack and the generators do not make (ADR 0087). A row of `std/kicad.toml` names one as `netsmith:Name`; a board that uses one gets the library written beside its `.kicad_pro` and listed in KiCad's library tables. Each footprint is drawn from a manufacturer's package drawing, with the page and what was measured recorded.
_Avoid_: Bundled library, built-in footprints (the generators of ADR 0043 are the generated footprints)

**Standard height**:
The greatest body height a package's standard allows (the JEDEC outline's `A` maximum, `SOIC-8` 1.75 mm by MS-012), read from a maker's drawing that cites it, for a generated footprint listed in `crates/netsmith-pcb/src/standard_height.rs` (ADR 0106). It stands in for a part with no stated and no catalog height, with the provenance `standard`: a limit it fits is a pass said to rest on the standard, a limit it exceeds leaves the part unchecked. It is never written as the part's `.height`.
_Avoid_: Nominal height (a nominal is the middle of a tolerance), default height, typical height

**Standoff**:
How far the underside of a part's body is above the face of the board it is on (`.standoff`, a length, issue #775): a plug-in module on pins, with a gap under it. The body stands from the standoff up to the part's `.height`; the board's physical file states it as it states `.height`, and a part that states none stands on the board. The gap is a height limit over the body for the other parts on that face (`standoff of J1`), and the body is drawn and checked for overlap from the standoff up. Not a _Pin protrusion_ (the pins on the other face).
_Avoid_: Lift, clearance height, stand-off (a standoff is the part's own member, `.standoff`)

**Starved thermal**:
A pad in a _Pour_, a _Plane_ or a _Zone_ of its net, joined by a thermal relief, that fewer than two of the relief's spokes, and the tracks of its net that run from it onto the fill, join to the fill: the others end in another net's clearance, a keepout, the edge band or a strip of fill thinner than the pour's minimum width, and the fill does not make them, as KiCad's refill does not (issue #1115). A warning of the design rules check, `starved_thermal`, by KiCad's name and its least of two spokes (issue #838), counted as KiCad counts them, less a pad that other copper of its net (a teardrop, a patch, a track over the pour, a via to a plane, a fill on another layer of a pad with a hole) joins to a fill of the net, which KiCad still reports (issue #1771); a pad that no spoke and no track joins is no starved thermal but an _Unjoinable thermal_ (issue #1222).
_Avoid_: Weak thermal, starved pad, thermal starvation (the issue's word for the rule)

**Stated rail**:
A rail whose `.voltage`, or the `.voltage` of any rail joined to it by `~`, a statement of the design narrowed (`.stage.vin.voltage &= 4.2V..5.5V`, a module port's seed or a window), on a node the DC analysis solved. The range it states has to enclose the range the analysis found, and a statement that does is kept as it is; one that does not is an error that names the field, both ranges and the states at the end that goes outside (ADR 0076, amendment 17). Not checked: a rail past a regulator's output, and a node a source holds (a source's voltage is an input).
_Avoid_: Seed (the start window of a circle, which is one use of a stated rail), claim, assumed window (it is never kept, and is not stated)

**STEP file**:
The board and its parts as exact solids for mechanical CAD (ISO 10303-21, AP214), that `netsmith dev board3d --step` writes from the _Scene_ and `netsmith board fab` writes into the fab package as `<board>.step`: an assembly with the board and one product per part, named by its designator; a part of unknown height is its outline only, never a solid (ADR 0107). A part drawn from its _STEP model_ holds that model's own solids, copied in (ADR 0108).
_Avoid_: STEP model (a maker's or KiCad's file of one part, the next term), 3D export, MCAD export

**STEP model**:
A STEP file of one part, kept in the project, that a part names with its built-in `.model` (`.usb.model.file &= "models/usb4105.step"`, with an offset in mm and a rotation in degrees, of the prelude's `StepModel`), drawn in the _Scene_ in place of its _Package shape_ (ADR 0108): placed in KiCad's frame for a model, so a footprint's `(model ...)` numbers can be copied in, read by netsmith's own reader and copied exactly into the _STEP file_. It is a drawing and never a height. netsmith bundles and downloads none; a file that is not there is a warning, and the part keeps its generated shape. A part that names none may take the model of its footprint from the project's _Model table_.
_Avoid_: 3D model (KiCad's word, which also names VRML files), user model, CAD model

**Stitching cluster**:
Stitching vias of one poured net that bunch together (issue #1738): through vias in no pad with no track of their net ending on them, within a radius of each other centre to centre (1.3 mm unless `board nets --stitching-radius` gives another), or through others that are, at least four of them (`--stitching-min-vias`). A pour stitched at its `stitch_pitch` needs one via a pitch, so a cluster is copper over what it needs; `board nets` counts them in its quality section. Not a _Via group_, which is vias side by side by the edge-to-edge group gap, sized for a current.
_Avoid_: Via bunch, clump

**Straight length**:
The shortest tree of straight lines between the centres of a net's pads: no routing of the net is shorter, give or take a junction off a pad. The _Route scorecard_ sums it over the routed nets as their spanning length, and a _Long net_ is routed far over its own (issue #1194).
_Avoid_: Manhattan length (the tree is of straight lines at any angle), airwire length, ratsnest length

**Stray wire**:
Wire or dot in the editor's schematic that serves nothing: an end that touches no pin, power symbol, flag, label, X or other wire of its net (a dead end, such as a rail that runs on past its last tap), two wires of one net along one line, a hook (out, across a grid step or less, and back), a wire that is a point, a dot where fewer than three arms of a net meet, three arms and no dot, a wire along a pin's line, or along the outline of a body or a flag within 0.7 mm. The drawing has none: the engine takes them off when it has routed, and `netsmith_view::check` reports any that is left.
_Avoid_: Dangling wire, spur, stub (a stub is the short wire straight out of a pin)

**Supplier**:
A seller of parts, named by the file of its **offers** and by the **supply channels** that buy from it: `lcsc`, `digikey` and `mouser`, the three netsmith reads offers files of (JLCPCB's assembly stock is a channel of the `lcsc` supplier's numbers, since JLCPCB's parts library uses them); another comes with its own file and channel, and until then an offers file named for it is refused. It is not a **supply provider** (the code that asks it for a quote) and not the board house that assembles (ADR 0143).
_Avoid_: Vendor, distributor (for the same thing), source (a `source` cell is where a number was read)

**Supply budget**:
What a source rail that states its own `.current` gives at most, the magnitude of the low end of the stated range (`.supply.current &= -1A..0A` is 1 A): the DC analysis finds a fault when even the least the loads on the rail's net draw is more than the budget (ADR 0076, amendment 13). A rail that states no `.current` has no budget.
_Avoid_: Current limit (a part's own relation), Load rating

**Supply channel**:
Where a project buys a part and how the stock and price are read: `jlcpcb-assembly` (the stock JLCPCB holds for its assembly), `lcsc-retail`, `digikey-retail` and `mouser-retail` (ADR 0047, ADR 0143). Each reads the **offers** file of one **supplier** (`jlcpcb-assembly` only the `lcsc` offers that have a class) and has its own rule for choosing among the rows that fit a _Generic part_: JLCPCB's Basic, Preferred, Extended for `jlcpcb-assembly`, stock and then price for a retail one. The `channels` of the `[supply]` table of `netsmith.toml` list them in order (default `jlcpcb-assembly`, then `lcsc-retail`) and the first with an offer for a part buys it. A part may name its own in `[supply.parts]` (`[supply.parts.Board]` with `"ldo.regulator" = "digikey-retail"`, keyed as the pick lock is): that channel alone buys it. It is independent of `.assembly`, which says who places the part. The outputs name it: the editor's bill of materials shows each line's channel and sku, `fab-notes.txt` and `order.txt` list the consigned and hand-soldered parts by the channel that buys them, and an order prices each line from that channel's price ladder; `bom.csv` holds an LCSC number only, as JLCPCB reads it. Not a pin's **channel** of a class.
_Avoid_: Source of supply, route (for a channel), store

**Supply peak**:
The `.supply_peak` of a part in a `~>` chain, a `Fuse`: the `.peak` of the rail whose `pos` the chain starts on, which the checker gives the part without being told (ADR 0086). The chain carries it as it carries the current, so a part in series, which is across no rail and has no `.bias`, is checked against the highest voltage it has to interrupt. A part in no chain from a rail has none, and a design states it.
_Avoid_: Chain voltage, input peak

**Supply provider**:
A source of price and stock for a part number, behind one trait: given a part's number it answers with quotes, each saying its **supply channel** (JLCPCB assembly stock, LCSC retail stock), stock, price breaks and when it was read. ADR 0143 has it asked by the **offer**'s `sku` and not by an LCSC number. Asked when the bill of materials or `fab` is made, cached with a timestamp, and when it has no answer price and stock are **unknown**, never guessed and never 0. Configured in the `[supply]` table of `netsmith.toml`; credentials never go there (ADR 0047).
_Avoid_: Supplier feed, price list (a file provider reads one)

**Supply row**:
One row of an input level stated by the supply, as a datasheet prints its thresholds: `.vih &= 0.65 * .vcc.voltage at 1.1V..1.95V, 2.0V at 3.0V..3.6V` is two rows, each the level and, after `at`, the supply it holds at (issue #1305). The supply is the level's reference rail; the solver writes the level from the rows its range reaches, judged against the worse where it reaches two, and gives it no value at a supply no row holds at, unless the part says the level is `interpolated` between rows (issue #1307). Only `vih` and `vil` take rows.
_Avoid_: Supply table entry, threshold band, voltage bin

**Support section**:
The `support { ... }` section of a part: the parts and connections its datasheet's application circuit puts around it (a bootstrap capacitor, the resistor on `RT`), which come with the part wherever it is placed, at the path below it (`reg.ic.boost`, ADR 0115). It is how a part that provides a generic carries what not every provider needs.
_Avoid_: Application module, companion parts, external components, satellite parts

**Swap**:
The editor's action on a generic part that no catalog row stands for (an unresolved part): the bill of materials lists the part's nearest rows, each with what the board's checks say when the board is solved again with that row in the part's place (its stated value left out, every relation kept, ADR 0047), and **Use this** writes the row's value (`240ohm +/- 1%`) into the source over the one statement that states it, or as a new statement in the part's declaration when nothing does, and picks the part again in the _Pick lock_ if the source has one. A value stated in more than one place, in a definition other parts share, in a board's `defaults` or in the standard library is not written: the swap says where it is and the person changes it.
_Avoid_: Replace, substitute, alternative part (an alternative is one of the rows the swap lists)

**Swing**:
The range of voltage a `Logic` line can have, `.swing` of the `Logic` or of the `Levels` of a bus interface (ADR 0081), relative to the line's ground (the `neg` of its `.reference` rail) and read as written, so `-0.3V..1.8V` goes 0.3 V below the ground. A part states it when its outputs swing to a supply that has no pad. The absolute-maximum check holds a receiver's limits against it; a line that states none swings from its ground to the top of its reference rail.
_Avoid_: Output range, internal rail (a rail has pads)

**Synthesized provider**:
The second provider of a standard generic whose catalog is `resistor`, `capacitor`, `inductor` or `led`: the generic parts of an E-series (ADR 0047), offered after the rows of the generic's own catalog (an LED has no series: its generic parts differ only in the package, and the design supplies the color and the forward voltage). It is Rust, not a definition, because the language has no way to say how a value is generated (ADR 0068 open question 10), and there is one for each of the four catalogs `resistor`, `capacitor`, `inductor` and `led`, described by one table of the solver (`standard.rs`: the columns it fills, the value columns of ADR 0065, and the columns a file of rows may leave out, which are the ones it leaves empty). A part or provider that a project writes gets the synthesized parts and the omittable columns when it lists one of the four catalogs, and none otherwise, whatever it provides (ADR 0068 section 14, item 8).
_Avoid_: Series provider, virtual provider

**System**:
Several boards and the joins between their ports, written `system Demo { .main: MainBoard  .io: IoBoard  .main.output ~ .io.input }`. A system holds only boards and says which ports meet, or which connectors are mated; it names no nets. Each board is still made and ordered on its own.
_Avoid_: Assembly, backplane, harness

**System scene**:
The boards of a _System_ placed against each other by their _Mates_, in one scene (ADR 0110): each member's _Scene_ as it is alone, moved by one rigid motion (a turn about z, a flip when it faces the other way, an offset) so that each mated connector's pad centres land on its partner's and the boards' faces are the least _Mated height_ apart, in the frame of the first member. A member no mate places is drawn apart with its reason, never at a guessed height. `netsmith dev board3d --board System` reports it, with the findings across boards (`system_collision`, `system_unchecked`, `mate_misaligned`, `system_apart`, `pin1_unmarked`).
_Avoid_: Assembly (that is `.assembly`, who solders the parts), stack, system model
