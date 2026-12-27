# Moving a project to a newer netsmith

netsmith keeps one spelling for each thing (ADR 0001). When a release changes a spelling, the old one is an error at once, with no release in which both work. A project that built on an earlier release can then stop with many errors. Each error names the spelling to write, so the errors themselves are the list of what to change; this file says why there are so many and what each change is, release by release, with the old spelling and the new one side by side.

How to move a project:

1. Run `netsmith board check` in the project with the new netsmith. A project whose `netsmith.toml` names an older minor release (`netsmith = "0.1.0"`) gets a warning that points here; one that names none, and whose check fails, ends the run with a note that points here.
2. Read the section of each release after the project's own, oldest first, and fix what the errors name. Most changes are mechanical: the errors' line numbers find every place.
3. Run `netsmith project lock --check`: a release may pick other parts for the same source (a new check, a new catalog row). `netsmith project lock --update` takes the new picks; review the lock's diff. A release also adds rows to the built-in catalogs (its notes list them): when a project's own catalog file already has one of those parts, the build stops with "a part is in a catalog once", naming the built-in row and what differs from the project's. Remove the project's row from its catalog file; a pick lock that names that row (`row = "..."`) is then repaired by `netsmith project lock --update`, which sets it to the built-in row of the same manufacturer part number and changes no other row.
4. When the project builds, set `netsmith = "<release>"` in the `[project]` table of `netsmith.toml`. `netsmith project refresh` brings the project's guide and skills up to the release (ADR 0131); it does not touch the sources.

Every change below that makes source an error was a pull request whose title has `!` (a breaking change in Conventional Commits), and the release notes on GitHub list those commits. A change that will make source an error adds its entry under _Unreleased_ in the same pull request (`AGENTS.md`, ADR 0134).

## Unreleased

### The language is the spec's (ADR 0156)

This release replaces the language. The language netsmith reads is the one in `docs/spec/`, page by page, and the language of 0.12.0 and before is gone: no flag or setting reads it. A source of 0.12.0 stops at its first error. The standard library is rewritten in the new language (`std/`), and so are the examples and the guide. Most of a design reads the same: definitions, members, `&=`, `==`, `~`, `~>`, `?=`, net names and most of std's names keep their spelling. What changed is what the old language said in more than one way, and the rules Rust used to hold by name, which are now std's.

How to move a project:

1. **Keep 0.12.0 for a board you cannot move yet.** It is the last release of the old language. Pin it where you install netsmith (`cargo install netsmith-cli --version 0.12.0`, or the 0.12.0 download), and set `netsmith = "0.12.0"` in the `[project]` table of `netsmith.toml`.
2. **Rewrite the sources by the spec,** with the tables below, page by page. The errors name each line, and `netsmith board check` after each file shows what is left. `netsmith project fmt` lays a file out as the new formatter does, and `netsmith project lint` reports what nothing uses.
3. **Run `netsmith project lock --update`.** It converts the old lock (`version = 2`, with `[<Board>.parts]`) to the new one. Every part keeps its part number, manufacturer, `held` reason and designator; the providers are chosen again, since std's paths changed; the footprints are read again; the pin file (`<stem>.pins.toml`) is folded into the lock and removed. Until then, every command that reads the lock stops with `<file> is a lock of netsmith 0.12 and before; convert it with netsmith project lock --update`.
4. **Review the lock's diff** before you commit it. A pick that moved is a line of the diff, in the form `Board: pick .led: A (maker) -> B (maker)`.

#### Values (page 01)

One spelling for each unit, and two types where there was one.

| Old | New |
|---|---|
| `10kΩ`, `4.7µF`, `3.3V ± 5%` | `10kohm`, `4.7uF`, `3.3V +/- 5%` |
| `5e3`, `0x1A` | `5k` with its unit; no hex form |
| `g` (grams) | cut: no member holds a mass |
| a member of a dimension with no type name | a unit expression is a type: `.slew: V/s`, `.theta: K/W` |
| a rise stored in a `Temperature`, `10degC + 20degC` | `.rise: TemperatureDifference` holds `10K`; `85degC +/- 5K`; two temperatures cannot be added |
| `"top"`, `"hide"`, `"forbid"` and other fixed words as text | an enum each (page 03) |
| hold-up and charge-time sums in `C` and `V²` | `J` and `Energy` |

The spacing of a range no longer changes its meaning: `0A...x` and `0A .. .x` are the same. A widening of a range that decides a result is reported.

#### Members, paths and groups (page 02)

A group is the one way to say "many of one thing", and its count is a value. The naming style is a rule of the language, not a lint.

| Old | New |
|---|---|
| `.bulk: CapacitorBank` with `#[bank]` and `#[role(count)]` | `.bulk: 1..8 x Capacitor`; the solver takes the fewest that pass |
| `.bulk.total_effective_capacitance` | `sum(c in .bulk: c.effective_capacitance)` (page 10) |
| `.lanes: [Pin]` | `.lanes: .width x Pin` |
| `.decoupling[3].package &= "0603"` | a member of its own: the members of a group are one part, from one row |
| a group of at least 2 | at least 1 |
| a bare name as an enum variant, a pin function, a feature, a kind or `true` | a bare name is only a member; `Color::Red`, `true` |
| `.MaxVoltage`, `// lint: off naming` | `.max_voltage`: the name is an error otherwise, and `naming` is no longer a lint rule |

#### Enums (page 03)

| Old | New |
|---|---|
| `Red` after `import std::parts::passive::Color::Red` | always `Color::Red` |
| one variant or every variant | `.dielectric &= Dielectric::{X5R, X7R}` |
| a variant listed for each subset (`SimClasses::BC`) | a set type: `.classes: {SimClass}`, `.classes &= SimClass::{B, C}` |
| `Bool` with bare `true` and `false` from the prelude | the built-in literals `true` and `false` |
| `Mating.kind`, `Rail.isolated` and other text | an enum each |

A variant may carry fields with their source (`X7R { .temp_min &= -55degC; .temp_max &= 125degC }`), so the class ranges Rust used to know are std's now.

#### Relations, defaults and `optional` (page 04)

`?=` is the only default, and every default gives way to a narrowing through a join.

| Old | New |
|---|---|
| `defaults { Resistor.package ?= "0402" }` in a board | `.r1: Resistor { .package &= "0402" }` on each use, or a module that states it |
| `defaults { }` in the physical file | cut: state the value on the part |
| `#[assembly(hand)]` | `.assembly ?= AssemblyMode::Hand` (page 12) |
| `.ic.en ?~ .vin.pos` | a member with a default and a conditional join (page 11) |
| `min(...)`, `max(...)` only inside `<=` and `>=` | functions anywhere (page 11) |
| `optional` on a pin row, a catalog column and a `lines` row | `optional` on a value member only; a pin row says `may_float` (page 07) |
| a relation that reads an unstated `optional` member, skipped | `if given(.max_dcr) { .dcr <= .max_dcr }`, or `.dcr <= (.max_dcr else 50mohm)`; reading it bare is an error |

A narrowing of a member that an equation works out is now a requirement on it: what the equation gives must lie inside it, or the build fails with both ranges. A narrowing may read members, and waits for them.

#### Joins and chains (page 05)

`~` means "join" and nothing else, and a net is what joins make on one board.

| Old | New |
|---|---|
| `.header ~ .chip { gpio4 = io4 } except { gnd vdd }` | `.header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }` |
| `tie .sense ~ .vout.pos` | `check connected(.sense, .vout.pos) else error "..."` (page 09) |
| `bridge .a ~> .b` with `dc resistor .a .b .resistance` | one DC statement, `dc resistor(from: .a, to: .b, resistance: .resistance)` (page 07) |
| `?~`, a default join | a member with a default, and `match` or `if` on it (page 11) |
| the values a join leaves alone, known by their names | `own` after the type: `.current: Current own` |

Two nets of one board with one name, which are not joined, are an error now: join them, or rename one. A system's `~` joins two boards' ports as any join does; it makes no net across them.

#### Definitions (page 06)

| Old | New |
|---|---|
| `interface X provides G` for a part's place | a `generic` the providers name: `part Lp2985 provides LdoIc` |
| a generic's pin table, `.signal passive required` | its pins as members, `.signal: Pin passive` |
| a part that provides `LinearRegulator` | `provides LdoIc`; `LinearRegulator` is the stage a board asks for |
| the 17 members of every part | the 8 built-in members of page 12, and std's `Part` (`.qualification`, `.temp_min`, `.temp_max`) |
| `.process` and `.environment` found by their names | found by their type: a member whose type provides `Process`, and one that provides `Environment` |
| `panel P { .cell: Board; .fab: VCutPanel { ... } }` in the circuit | `.panel: VCutPanel { .name &= "P"; ... }` in the board's physical file |
| `enclosure` in a circuit file | in a physical file of `src/` (`src/case.physical.nsm`); the import stays |
| a provider's one-row catalog | an order table in the part (page 07) |

A part holds no parts, except in its `support` section, the application circuit its datasheet asks for. A board is used only in a system.

#### Pin tables, the DC statement and order codes (page 07)

| Old | New |
|---|---|
| `.en input "EN" "3" optional` | `.en input "EN" "3" may_float` |
| `.ep passive "EP" "9" required` | `.ep passive "EP" "9" must_join` |
| `dc resistor .a .b .resistance`, `bridge`, `#[role(current)]` and the equations | one statement with named operands, which writes the equations: `dc resistor(from: .a, to: .b, resistance: .resistance, current: .current, drop: .drop)` |
| `catalog lp2985 by .mpn { .mpn, .package, ... }` with `catalogs/lp2985.csv` | `order (.mpn, .manufacturer, .package, ...) { "LP2985A-33DBVR" "Texas Instruments" "SOT-23-5" ... source "..." lcsc "C89826" extended }` in the part |
| `.variants { "MOD-G" GNSS LTE }`, `.needs &= GNSS` | a column of the order table: `.gnss: Bool`, `.u.gnss &= true` |
| `alternate .u: ModuleB { ... }` | another row of the order table |
| the source in the CSV file and again in `offers/` | once, in the row |

The DC statement's elements are `resistor`, `diode`, `nmos`, `pmos`, `linear_regulator`, `switching_regulator`, `source`, `load_switch` and `open`. An equation the statement already writes is an error that says to drop it.

#### Pin functions (page 07b)

Seven words of the old pin functions (`fn`, `class`, `of`, `peripheral ... on ... as`, `shared ... limit`, `F:kind` and `.function &=`) are two: `in` and `offer`.

| Old | New |
|---|---|
| `.p02 bidirectional "P0.02" "4" fn GPIO UART1_TX SPI1_SCK` | `.p02 bidirectional "P0.02" "4" in App`, and an `offer` for each peripheral |
| `fn GPIO class`, `peripheral X on CLASS` | `in App` on the rows, `offer ... on App` |
| `AIN1 of ANALOG` | `in Analog "AIN1"` |
| `peripheral SPIM0 ... as Spi SpiRole::Master { SPIM0_SCK:output as sclk }` | `offer .spim0: Spi { .role &= SpiRole::Master } { .sclk on .pa5 }` |
| `.u.pa2.function &= UART1_TX` | `.u.uart1.tx.pin &= .u.pa2` |
| `.mcu.pa2.function == .scl.function` in a module | the module joins the offer to a port, and the tool assigns the pins |
| `.flash_bus: .u.Spi` | `.flash_bus: .u.spi`, or join one offer |
| `.status: .u.GPIO` | `.status: .u.gpio` |
| `shared SERIAL0 limit 1 { UARTE0 TWIM0 }` | `check count(o in {.uarte0, .twim0}: used(o)) <= 1 else error "..."` |
| `lines [ENUM::Variant] [limit N] { ... }` in an interface | the interface's pins, with their kinds set by its role in a `match` |

#### Catalogs and supplier codes (page 08)

| Old | New |
|---|---|
| `catalog resistor { .resistance, .max_power, .package, .tc optional }` | `order (.mpn, .manufacturer, .resistance, ...) from "resistor"`, with `.temperature_coefficient: Number optional` in the part |
| `CapacitorBank` reading the capacitors' catalog | one catalog for one part; a group of `Capacitor` |
| `offers/lcsc.csv`, keyed by `.mpn` | the supplier columns of the row, after `source`: `lcsc`, `lcsc_class` |
| a generic E-series value with no part number | every pick is a real row |
| `derate capacitance by bias: 0:1 5:0.5` in a cell | `"linear { 0V: 1, 5V: 0.5 }"` in the `bias_ratio` column (page 11) |
| the columns `name`, `label`, `price`, `stock`, `date`, `checked`, `notes` | gone: the row's facts, `source`, then the supplier columns. Temperatures in `degC` |

A project's catalog file has the header of page 08: the part's order header without the dots, `source`, then the supplier columns (`mpn,manufacturer,resistance,max_power,package,temperature_coefficient,temp_min,temp_max,height,source,lcsc,lcsc_class`). Its rows add to std's, and a row std already has is an error that names both. Price and stock are in no file; the order tools ask the supplier. Among the rows that pass, the project's preference decides, then its supply channels, then the order of the file.

#### `check` (page 09)

A rule with its own message is a `check`, in std or in your own board.

| Old | New |
|---|---|
| `tie .a ~ .b` | `check connected(.a, .b) else error "..."` |
| `direction .a to .b when .dir high` | a check of the part, inside `if` |
| `shared NAME limit 1 { ... }` | `check count(...) <= 1 else error "..."` |
| a rule of your board house's that netsmith lacks | `check .reg.vout.voltage <= 3.4V else warning "..."` in the board |
| a std rule that does not apply to one part | `accept .u.no_temperature_range "the datasheet gives the range in its appendix"` in the board |

`guidelines = "error"` and `--strict` still make std's warnings fail the build.

#### Questions about the circuit (page 10)

The rules Rust held by name are std's checks over a few questions: `connected`, `voltage`, `parts_on`, `ends`, `chain_start`, `upstream`, `board` and `used`, with the aggregates `count`, `sum`, `min`, `max`, `any`, `all` and `for`. A design that only uses std writes none of them; a part of your own may.

| Old | New |
|---|---|
| `#[role(bias)]` | `.bias == voltage(.a, .b)` |
| a member named `.environment`, read by its name | `board(Environment)` in std's `Part` |
| a chain's peak and fault current, given by role | `chain_start(Rail).peak`, `upstream(Fuse)` |

#### Functions and conditionals (page 11)

| Old | New |
|---|---|
| `.max_voltage &= 5.5V to 70degC, 4.2V to 85degC` | `.max_voltage: Voltage over Temperature`, `.max_voltage &= steps { 70degC: 5.5V, 85degC: 4.2V }` |
| a supply row `... at 1.1V..1.95V interpolated` | `linear { ... }` |
| a logic level `... at 8mA` | `steps { 8mA: ... }` |
| `when` after a relation | `if c { ... }` |
| a formula written out in each place | `fn parallel(a: Resistance, b: Resistance): Resistance = a * b / (a + b)` |

`min`, `max`, `nominal`, `abs`, `sqrt`, `ln` and `exp` are functions of any expression. `if` and `match` give a value (`if .vin.voltage > 5V then 2 else 1`) or hold statements.

#### Built-in members, and no attributes (page 12)

The language has no attributes. What the tools read is a built-in member of every part: `.designator`, `.mpn`, `.manufacturer`, `.package`, `.assembly`, `.fitted`, `.kind` and `.label`, and of every pin: `.net`, `.current`, `.kind`, and `.pin` on a line of an offer.

| Old | New |
|---|---|
| `#[kind(capacitor)]` | `.kind ?= PartKind::Capacitor` |
| `#[value("LED")]` | `.label ?= "{nominal(.capacitance)} {.max_voltage}"` |
| `#[name("...")]` | a doc comment |
| `#[assembly(hand)]` | `.assembly ?= AssemblyMode::Hand` |
| `#[bank]`, `#[role(count)]` | a group with a range count (page 02) |
| `#[series(E12, E24)]` | cut: every pick is a real row |
| `#[role(bias)]`, `#[role(bridge_voltage)]` | `voltage(.a, .b)` |
| `#[role(supply_peak)]`, `#[role(clamping_voltage)]` and the other roles | `chain_start(T)`, `upstream(T)`, and relations of std |
| `.height`, `.standoff`, `.pin_protrusion` as std's members | built-in members of every part; a catalog row may give `height` |

A board's own rail is where its current comes in, and its `.current` is what the parts on its nets draw. A board that stated `.output: Rail { .current &= 0mA..50mA }` for a load off the board states the draw on the header's pins instead: `.power_out.p1.current &= 0mA..50mA`.

#### Imports, files and the project (page 13)

| Old | New |
|---|---|
| a generic picked only from the providers its file imports | every provider the project can see; a board narrows |
| `<stem>.pins.toml` beside the lock | the pins are in the lock, `<stem>.lock.toml` |
| `environment = "..."` and `assembly = "..."` in `netsmith.toml` | cut: `.env: Industrial` in the board, `.assembly ?= ...` on the part |
| `offers/<supplier>.csv` | the supplier columns of the catalog row |
| a source of a project outside its `src/` | an error: move it into `src/` |
| the process of a board that states none, the first by name | the first std lists; a board with no process has a schematic and no layout |

`kicad.toml` and `libs/` are read as before.

#### Cases and time (page 14)

| Old | New |
|---|---|
| `scenario backup { remove .usb; source .cell; sense .mon.det.line }` | `case backup { .usb.on &= false }`; std's checks are judged again in it |
| `sequence { .core.vout; then 2ms; .io.vout }` | `check min(up_at(.io.vout.pos)) >= max(up_at(.core.vout.pos)) + 2ms else error "..."` |
| `.reverse: Reverse { .path &= ReversePath::BodyDiode }` | the DC statement's `reverse_drop:` and `reverse_max_current:` |
| `.enable_delay`, `.soft_start_time`, `.enable_threshold` read by name | the DC statement's `enable_delay:`, `soft_start:`, `enable_threshold:` |
| `.eol: Corner { .temperature &= 25degC; .life &= Life::End }` | cut: ranges and curves judge every temperature, and `.life` is a member of the environment |
| `capacitance_at_end_of_life`, `esr_growth` | members of std's `Capacitor`, with curves in the row |

#### The process (P9)

A board's process is a member whose type provides the built-in `Process`. std's processes keep their names, without the letter of the old ones.

| Old | New |
|---|---|
| `JlcFourLayerA04161H7628`, `JlcSixLayerA06161H3313` | `JlcFourLayer04161H7628`, `JlcSixLayer06161H3313` |
| `.process: FourLayer { .inner1.net &= "GND" }` | `.ground: Plane { .layer &= Layer::Inner1 }` and `.ground.copper ~ .input.neg` |
| `.top.net &= "GND"` with `.top.stitch_pitch` | `.top: Pour { .layer &= Layer::Top; .stitch_pitch &= ..8mm }`, joined by `.copper` |
| `.inner2.use &= "signal"` | no statement: an inner layer with no area is a signal layer |
| `.dielectric1` to `.dielectric9`, `.ply1` to `.ply4` | the groups `.dielectrics` and `.plies` |
| `.kind &= "prepreg"`, `.finish &= "ENIG"` | `PlyKind::Prepreg`, `Finish::Enig` |
| `.buried_vias &= "core"` | `.buried_vias &= true` |
| `import std::mfg::stackup::PadConnection` | built in: no import |

#### The physical file

The physical file keeps its form in this release; its new form (`docs/spec/physical/02-the-physical-file.md`) comes later. The build reads it with a bridge to the new circuit: the outline, cutouts, keepouts, case models, mounting holes, fiducials, labels, the panel, the places, turns and sides of parts, and their heights and pin protrusions. What the bridge does not read is an error that names its line, never a silent loss: a polygon outline, a screw head, `.diameter`, `within`, `route`, `keep ... between`, `soft margin`, an `anchor`, a module's own physical file, and a name the bridge does not know. The layout file and the routes file are read as before.

#### What changed with no error

- **A board with no process has no layout.** It builds a schematic and a bill of materials, and `board fab` stops. State one: `.process: TwoLayer`.
- **Picks may move.** std's catalogs are the same rows, but the rules that pick them are std's checks now, and the preference of page 08 ranks the rows that pass. `netsmith project lock --check` names each pick that moved.
- **Net widths follow the DC analysis.** A net carries the currents the analysis finds, so a track may be drawn wider or narrower than before. A routes file of your own can fail `board drc` where it passed.

#### The command line

| Old | New |
|---|---|
| `netsmith project migrate-offers` | gone: the offers are the catalog rows' supplier columns |
| `netsmith board build --reset`, `board fab --reset`, `NETSMITH_RESET=1` | gone: the new language is the only one |
| `// lint: off naming`, `// lint: off redundant` | refused: the linter has no such rule (`naming` is a rule of the language) |

### Errors in the source, the files beside it and the command line

- **`--constraints` is gone; `--strict` is the one flag of a strict run (the owner's decision of 2026-12-27, `docs/research/checker-open-questions.md`).** `board fab` and `project order` took `--constraints warn|error`, a second strict flag beside `--strict`: `error` made a part of unknown height under a limit (`height_unchecked`) and a case model's fit not checked (`case_unchecked`) errors, and `warn` listed unmet requirements on where parts go as warnings for one run. The flag is now refused with clap's own error, `error: unexpected argument '--constraints' found`. `--strict` makes every warning an error on every command that has it (`board check`, `board build`, `board fab`, `project order`, `layout check`, `project lint`): the guideline findings as before, and now `height_unchecked`, `case_unchecked` and an unmet requirement even where netsmith.toml says `constraints = "warn"`. A requirement is made a warning only in netsmith.toml. `constraints = "warn"` and `constraints = "error"` in netsmith.toml keep working as they did (`"error"`, written out, still makes what `fab` could not check an error).

  | Old | New |
  |---|---|
  | `netsmith board fab --constraints error` | `netsmith board fab --strict` (which also makes the guideline findings errors), or `constraints = "error"` in `[project]` of netsmith.toml |
  | `netsmith board fab --constraints warn` | `constraints = "warn"` in `[project]` of netsmith.toml, or `netsmith board fab --for-review` to look at the board without an order |
  | `netsmith project order NAME --constraints warn` | `constraints = "warn"` in `[project]` of netsmith.toml |

- **`BuckIc` has a member `.catch`, the catch diode its providers fill, and a buck's catch diode is the one its DC statement names (the owner's decision of 2026-12-27, spec pages 04, 06 and 07).** `BuckIc` declares `.catch: Diode optional`, and its `dc switching_regulator` names it (`catch: .catch`). A project's own `part X provides BuckIc` whose `support` section declares a `.catch` fills that member, so it must be a part that provides `Diode` (std's `Schottky` does). One of another type is an error: `` BuckIc's `.catch` is a Diode, and Zener does not provide it `` (`06-fill-not-provider`), and a `.catch` value outside the section is `` `.catch` is declared by BuckIc, which this part provides; do not declare it again ``. Give the catch diode a type that provides `Diode`, or the member another name. An asynchronous provider whose catch diode has another name (`.d1: Schottky`) still builds, but the DC analysis no longer finds it by its nets (page 07 4.2.10 used to take the one diode from the output's negative net to its positive one), so it carries no off-time share: name it `.catch`. A synchronous provider writes nothing.

  | Old | New |
  |---|---|
  | `support { .d1: Schottky; .d1.anode ~ .vin.neg; .d1.cathode ~ .sw.pos }` in a provider of `BuckIc` | `support { .catch: Schottky; .catch.anode ~ .vin.neg; .catch.cathode ~ .sw.pos }` |
  | `support { .catch: MyDiode }`, `MyDiode` a part that provides nothing | `part MyDiode provides Schottky { ... }` (or `provides Diode`) |

  `Schottky` now provides `Diode`, so a `.d: Diode` is picked from the `diode` catalog first and from the `schottky` catalog when no row there holds; a board with a `Diode` member has a provider for it in its pick lock, and `netsmith project lock --check` names it until `netsmith project lock --update` writes it.

- **The `kelvin` guideline statement is cut (question 13 of `docs/spec/physical/questions.md`).** A part's `layout` block took `kelvin NAME SELECTOR to .pin` (issue #1148), a sense pin the router routed alone from the pad it senses, with the pours of its net carved round its copper (issue #1174). No part, example or catalog stated it, so it was cut with the router's code for it. The statement is now an error of the parser: `` expected `source "..."`, a guideline statement (`near`, `away`, `loop`, `keepout`, `edge`, `vias`, `route`) or `}` in a `layout` block, found `kelvin` ``. Delete the line. The sense pin is then routed as any other line of its net; where the datasheet's Kelvin connection matters, draw the sense track in the routes file (`netsmith routes`), lock its net, and keep a pour of the net off it with a keepout. The board file no longer holds the rule areas named `kelvin U1.1`.

  | Old | New |
  |---|---|
  | `kelvin sense_p bridging .in_p .in_n to .in_p` in a part's `layout` block | no statement; the sense track drawn in the routes file |

- **`--route-timeout` is now `--route-budget`, a count of the router's work (ADR 0151).** `board fab`, `project order`, `dev route`, and `view pcb`, `board nets` and `board resistance` with `--route`, took `--route-timeout SECS` (300 by default, 0 for no limit), and the router stopped at that wall clock, so one board could route completely on a fast machine and be INCOMPLETE on a slow one. The router now stops when a budget of work is spent: a count of the states its searches take from their queues, the same on every machine, so a board and a budget give the same copper anywhere. The old flag is an error: `` error: `--route-timeout SECS` is now `--route-budget UNITS, a count of the router's work and not seconds; without it the default budget applies` ``. Drop the flag: the default, 2 billion units, routes every example that routed before with room to spare, and `fab` prints `Board: the router did N units of work of its budget of 2000000000` for each board. To give more, write `--route-budget 4G` (a whole number with `k`, `M` or `G`), or `route_budget = 4_000_000_000` under `[project]` in `netsmith.toml`; for no limit, what `--route-timeout 0` was, `--route-budget none`. A wall clock stays only as a hang guard of an hour, past which the run says the router hung, a fault to report. In `routing-failure.txt` a line the budget stopped is `not finished, the work budget was spent` (was `the time ran out`), and its `stage` in `routing-report.json` is `out-of-budget` (was `out-of-time`); `dev route --format json` has `work` and `hung` beside `stopped`. With `--pins auto` each route of a round gets the whole budget, where the rounds shared the route timeout from the first failure, and the pin search is bounded by 10000 candidates in place of the clock. No source spelling changes.

  | Old | New |
  |---|---|
  | `netsmith board fab --route-timeout 600` | `netsmith board fab --route-budget 4G` (or no flag: the default budget) |
  | `netsmith dev route b.placed.json --route-timeout 0` | `netsmith dev route b.placed.json --route-budget none` |
  | `netsmith view pcb --route --route-timeout 30` | `netsmith view pcb --route --route-budget 400M` |

- **`--place-budget` and `place_budget` are a count of the placer's work, not seconds or tries (ADR 0152).** `board fab`, `dev board3d` and the commands that place took `--place-budget 120s`, `2m`, `5tries` or `120s+5tries`, and `place_budget = "120s"` in `netsmith.toml`; a budget of seconds cut a run short at a different move on a fast machine and a slow one, so one board could place on one and not on the other. The budget is now a count of units, one for each move the annealer tries and each pose a legalising pass tries a part at, so a board and a budget give the same placement on every machine, and every run has one: 30 million by default (it was no limit), which no example comes near. The old values are errors: `` error: `--place-budget SECS|TRIES` is now `--place-budget UNITS, a count of the placer's work and not seconds or tries; without it the default budget applies` ``, and in `netsmith.toml` `` place_budget = "120s" is seconds or tries, and a place budget is a count of the placer's work now (ADR 0152, docs/MIGRATING.md) ``. A bare number under 10k (what was seconds, `--place-budget 120`) is refused with the same reason. Drop the budget, or give a count: `fab` prints `Board: the placer did N units of work of its budget of 30000000` for each board, and `--place-budget 50M` (a whole number with `k`, `M` or `G`) or `place_budget = 50_000_000` under `[project]` gives more; `--place-budget none` is no limit. A wall clock stays only as a hang guard of an hour, as the router's: past it the placer gives no board and says it hung, a fault to report. No source spelling changes.

  | Old | New |
  |---|---|
  | `netsmith board fab --place-budget 120s` | `netsmith board fab` (the default budget), or `--place-budget 50M` |
  | `netsmith dev board3d a.nsm --place-budget 5tries` | `netsmith dev board3d a.nsm --place-budget 2M` |
  | `place_budget = "2m+5tries"` in `netsmith.toml` | no key, or `place_budget = 50_000_000` |

- **A clamp across a rail bounds the rail's `.peak` (issue #1737, ADR 0146).** A `Tvs` or `TvsBidirectional` across a rail whose `.peak` the board left unstated gave the rail no peak, so a fuse in a chain from it, a regulator's `.vin.peak <= .vin_abs_max` and a capacitor rated for `.vin.peak` were not evaluated. The rail's peak is now the lower of the peak that comes in along a `~>` chain and the clamp's `.clamping_voltage`, and what reads it is checked: `` fuse.supply_peak must always be at most fuse.rated_voltage, but 24.4V is not always below 6V (`fuse.supply_peak` is bounded by the clamp `tvs` across the rail, its `clamping_voltage`, ADR 0146) ``. Choose a part rated for the clamp (`.fuse: Fuse { .rated_current &= 3A }` in place of `.rated_current &= 1A`, which only a 6 V fuse fits), or state the rail's peak when you know it is lower (`.input.peak &= 16V`). The line `.vout.peak == .clamp.clamping_voltage` still holds and may be deleted. `netsmith project lock --check` may name a TVS diode or fuse the solver now picks differently; take it with `netsmith project lock --update`.

## 0.10.0: changes since 0.9.0

### A pick lock written by 0.9.0 is not current until `project lock --update` (issue #1653, #1664; issue #1683, #1697)

The pick lock records two more tables for each board: `[<Board>.designators]`, the reference designator of each part (ADR 0144), and `[<Board>.footprints]`, each part's footprint id and a hash of its geometry (pads, courtyard, mask, paste, copper and edge shapes, keepouts; not silkscreen or text; ADR 0145). A lock written by 0.9.0 has neither. `build`, `fab` and `--locked` accept it as before and number the parts by path, as 0.9.0 did, but `netsmith project lock --check` calls it not current and exits 1, so a CI job that runs it fails on the first run of 0.10.0:

```text
Board: designators recorded for 12 parts, as they are numbered now
Board: footprints recorded for 12 parts, as they are built now
```

| Old | New |
|---|---|
| a 0.9.0 lock passed `netsmith project lock --check` | run `netsmith project lock --update` once, review the diff (the two new tables of each board; no row changes) and commit it |

After that a part keeps the designator the lock records, a new part takes the next free number of its letters so adding a part renumbers no other (`--update --renumber` numbers every part by path again), and a footprint whose geometry changes (its file, or a generator in a new release) is `footprint changed: ...` in `--check`, a note of `build` and `fab`, and a pick that moved for `--locked`. Two parts with one designator in a hand-edited lock are an error that names both.

### Errors in the source, the files beside it and the command line

- **A load's `.peak_current` sizes its copper (issue #1712, #1720).** A rail that states `.peak_current` above its `.current` (a load that bursts, whose `.current` is its average, or an inrush) had its nets sized and its track drop measured at `.current`. Its nets, and the parts in series that alone feed it, now carry the peak: the track drop is measured at it, and the tracks and vias are sized for heat by the rail's `.rms_current`, or by the peak where it states none. The router draws such nets wider, and a routes file or copper of your own drawn for the average can now fail `board drc` and `board fab` with `track_current` or `via_current` (``its net `VBAT` carries 2 A (rail `radio`: 2 A (its `.peak_current`; its `.current` reaches 40 mA)), which needs ...``). State the load's heating current beside the peak (`.radio.rms_current &= 0.3A`; for an inrush, its steady current, `.rms_current &= 50mA`) to size the copper for it, then `netsmith routes widen` or re-route the nets the findings name. `.current`, the balance and `board power` are unchanged; no source spelling changes.
- **`Rail` has a member `.rms_current` (issue #1690, #1715).** The heating (rms) current of a load, beside its peak `.current`: the copper is sized for heat by it and the track drop stays at the peak. A rail whose use's block declares a member of that name itself (`.modem: Rail { .rms_current: Current }`) is refused as declaring it twice: delete the line `.rms_current: Current` and keep the narrowing (`.rms_current &= 0.3A`), which now sizes the rail's copper. A rail that states none is sized as before. Every pin of a part also has an `.rms_current`, beside its `.current`.
- **`board build` and `board fab`: a pin on a pad with no copper (issue #1702, #1710).** A pin table that maps a pin to a pad number the footprint has only on pads with no copper (a paste window or a mask opening) built, and the connection was reported unrouted later. It is now an error of the check of the pin table against the footprint: `` U1 (Chip): the pinout has pad 6 (the power pin `gnd` (`GND`)) but pad 6 of the footprint `tiny:SOT-6` has no copper (paste or mask only), so nothing can connect to it; its copper pads are 1, 2, 3, 4, 5 ``. Give the pin the number of its copper pad in the `pins` table (`.gnd power "GND" "5"` for `.gnd power "GND" "6"`), or, when the pad is the one meant, add its copper in the footprint. A paste window that shares the number of a copper pad, and one whose number no pin names, change nothing.
- **`board check`, `board build` and `board drc`: `fab`'s placement check (issue #1654, #1659).** A layout file whose entries `fab` refused (two courtyards that overlap, a part on the bottom under a through-hole part whose pins come out under it, a part past the outline, in a keepout or a cutout) passed `board check` and `board build`, and `board drc` judged only its design rules. They now stop with the error `fab` gives, in its words: `error: <board>: the courtyards of <a part> and <another> overlap by <area> mm2; the pins of the through-hole part <path> come out under the other; ...`. Move the part with `netsmith layout set` (`netsmith layout fit` finds a place), or, when the pins are cut short after soldering, state how far they protrude (`.j1.pin_protrusion &= 0.2mm`) in the physical file. `layout check` lists the same faults with the line of each entry. No source spelling changes.
- **`.pour_connection` and `.spoke_width` on a port of a module or a rail (issue #1674, #1680).** A pad's own connection stated on a port (`.reg.vin.neg.pour_connection &= PadConnection::Solid` on a board, `.vin.neg.spoke_width &= 0.3mm..` in a module's body) or on a rail of the board (`.input.neg.pour_connection ...`) reached no pad and changed nothing. It is now an error: `` `.reg.vin.neg.pour_connection` reaches no pad: `.reg.vin.neg` is a pin of `.reg.vin`, a `Rail` port of module `Stage`, not a pin of a part, and has no pads; ...: state it on the pin of the part you mean, such as `.reg.ic.gnd2.pour_connection`; the pins of parts on its net inside `.reg` are `.reg.ic.gnd2`, `.reg.ic.vin.neg` ``. State it on the pin of the part whose pads it is for, one of those the error lists: `.reg.ic.vin.neg.pour_connection &= PadConnection::Solid` (and one line for each other pin of the part on the net, as `.reg.ic.gnd2...`), or the same in the part's own body to reach every use of it. The fill is then what the line always meant; before, it was as if the line were not there, so deleting the line keeps the board as it built.
- **`board drc`, `board fab`, `board check-footprint`: one `solder_mask_bridge` line for a fine-pitch part (issue #1685, #1699).** A part whose every failing mask web between its own pads is one the process cannot make (the pads' copper nearer than `.min_mask_bridge` plus the board's mask margin on each side, as between the pins of a 0.4 mm pitch QFN) had one warning for each neighbouring pair. It now has one warning for the part and mask layer: `N pairs of U1's own pads have solder mask openings 0.1000 mm apart, under the process's least web of 0.1300 mm; ... (a gang opening)`, with every pad among its items and, in `--format json`, a `pads` list (every finding within one part's own footprint has it now). A script that counts `solder_mask_bridge` findings, or reads the two pads of each, counts one for the part: read its `pads`. A web between pads of two parts, and a part with a pair it could make, are listed pair by pair as before; a waiver of some pairs still covers them, and the rest are summarised; the severity is the warning it was, so a run that fails on warnings still fails. No source file or command line changes.
- **`UndersideKeepout` has members `.solder_allowance` and `.margin` (issue #1726, #1734).** A part's underside may now be several areas (`.underside_keepout` and `.underside_keepout_<word>`), each with its own depth, and each area may state the solder that lifts the body (`.solder_allowance`) and what is kept clear (`.margin`). A block of yours of type `UndersideKeepout` that declared a member of either name is refused as declaring it twice: delete the declaration and keep the narrowing (`.margin &= 0.2mm`), which now takes that much from the depth a part under the body may stand. An area that states neither is judged as before. No process of the standard library gains a member in this release.
- **`catalog add` checks the record's package (issue #1658, #1663).** `netsmith catalog add --lcsc <number> --to <catalog.csv>` (and `--from <supplier>`) wrote the row whatever the record's package was. It now measures the footprint the package names against the package's known size, and the record's description against its package; on a mismatch it asks on a terminal, and in a run with no terminal (a script, an agent, `--format json`) it writes nothing and exits 1, printing both values and the source. Read the datasheet's package drawing, then write the row with the right package by hand, or give `--accept-package-mismatch` and fix the cell. A record whose package agrees is written as before.

### A storage element's discharge current is a current on its terminals' nets (issue #1689, #1711)

A part that states `.discharge_peak_current` (a project's own part with a member of that name; `Supercap` and `Cell` have it now as an optional member and catalog column) left its nets sized for what the DC analysis finds, which sees a supercapacitor block: the net between the capacitor and a diode in its return leg carried the microamps of its leakage. That current is now a current on the nets of the part's terminals, as a part's stated current is (issue #1584), and the router, `track_current`, `via_current` and the track drop read it. A routes file, or copper of your own, drawn for the smaller current can now fail `board drc` and `board fab`:

```text
error [track_current] Track of SC_RET is 0.2000 mm wide; its net `SC_RET` carries 3 A (part `hold` states a `.discharge_peak_current` of 3 A, more than the 10 mA part `leg` carries), which needs ...
```

| Old | New |
|---|---|
| the net carried what the analysis or the other parts found (10 mA) | it carries the part's stated 3 A; widen its tracks and add vias (`netsmith routes route` the net again, or `routes add-via --count N`), or state a smaller `.discharge_peak_current` for what the circuit draws from the part |

`Supercap` and `Cell` of the standard library now declare `.discharge_peak_current` (optional), so a use whose block declares a member of that name itself (`.hold: Supercap<...> { .discharge_peak_current: Current }`) is refused as declaring it twice: delete the declaration and keep the narrowing (`.hold.discharge_peak_current &= 3A`). A part of your own that is not a `Supercap` or a `Cell` keeps its member. `netsmith board nets --currents` lists each net's current with where it comes from.

### A leg into a pad is measured to the pad's centre (issue #1670, #1677)

- **`board nets`, `board drc`, `board fab`.** A net's length measured the copper of its connection, the copper inside its pads too, so a pair whose legs entered their pads at different points had a skew its outside copper did not have (#1594). Each leg into a pad is now measured to the pad's centre: the copper outside the pad, plus the straight distance from where the leg enters the pad to its centre. A track that stops at the edge of a pad 0.6 mm wide, 19.4 mm of copper between two pads, was 19.4 mm long and is now 20 mm, the same as one drawn from centre to centre; a short track drawn inside a pad to its centre no longer adds its length. A net's `length` and `ratio`, each pair's `length_p`, `length_n` and `skew`, each length group's lengths and `spread`, a track path's `length` and the power stage's routed lengths can change (`copper`, all of a net's tracks, does not), so a `pair_skew` finding, or a group or path over its budget, may come or go, and fail a run with `--strict` or `guidelines = "error"`. The router's meanders match by the same measure, so a board routed again may get other meanders. No source file or command line changes: run `board nets` and `board drc` on a board routed by hand and read its pairs and groups again. The route scorecard still measures all of a net's tracks.

### What changed with no error

The new commands and flags (`board check-footprint`, `board resistance`, `board fab --all-refusals`, `board nets --decoupling`, `board fill --islands`, `routes widen`, `routes sites`, `routes fanout`, `routes check-via`, `routes move-via`, `routes route --via`, `--region` and `--layer`, `--at-current`, `layout move --turn`, `layout fit`'s ranking, `project lock --update --renumber`) are read only where they are given. These change what a command reports or writes without an error in the source:

- **A warning when netsmith's minor release is not the project's (issue #1657, #1672, #1673, #1676).** Every command that builds or checks a project warns once, on stderr as it ends, when the running netsmith's major or minor release differs from the `netsmith` key of `netsmith.toml`; in `--format json` of `board check`, `build`, `explain`, `fab`, `drc`, `project lint`, `lock` and `order` it is the first finding, a note with code `release`. A script that reads `findings[0]`, or that fails on any text on stderr, sees it until the key is set to the release. An error for an unknown key of the manifest ends with the release it was written for.
- **The MCP tool list (issue #1721, #1723).** The tools of `netsmith mcp` have no `title` and their descriptions no longer start with the command (the tool's name is the command's words); a positional argument has no value name, and an empty `required` and the `json` default of `--format` and `--progress` are left out. A host that shows or matches the `title` reads the `name`. A first paragraph of help longer than 120 bytes is cut, its detail in the next one, which `--help` keeps.
- **New notes and warnings**: `exposed_pad_paste`, an exposed pad with no solder paste (#1695); a build note for a pick whose package does not fit its footprint (#1663); `fab-notes.txt` lists each designator placed off its own side with what is in the way, and `fab` warns of one the placer could keep off no pad (#1735). The notes fail nothing with `--strict` or `guidelines = "error"`; a script that counts the notes or warnings counts more.
- **Designators on the silkscreen (issue #1729, #1735).** A designator the layout file does not place is placed from its own neighbourhood once the parts are placed, so it moves only when its part or what lies round it moves; a board built again can have its labels in other places than 0.9.0 gave.
- **Paste-only pads (issue #1693, #1701).** A footprint pad with paste and no copper is not a terminal pad: the pitch check, pad counts and escapes no longer count it, so a finding about such a window goes. The paste and mask layers keep it.
- **`track_current`** says how wide the track may be drawn where it lies, or the widest width and each neighbour that holds it; its JSON has `widest` and `held_by` (#1700). **`board fill`**'s regulator-ground warning counts any fill that joins the pad solid and names the pin that has the pad (#1675).
- **`--format json` of `drc`, `fab` and `check-footprint`**: every finding within one part's own footprint has a `pads` list (#1699, above).

## 0.9.0: changes since 0.8.0

### Places in the outline's frame, and the new findings of diff pairs

- **`board fab`: the places of its sentences in the outline's frame (issue #1614, #1623).** The `at (x, y)` of the design rules lines of `fab-notes.txt` (`design rules warnings:`, `design rules notes:`, `design rules waived:`, the errors under `FOR REVIEW` and those listed with `--allow-drc-violations`), the `origin:` line (which now ends `mm from the board's top left corner, used by every file`, where it said `mm on the board`), the same lines as findings of code `fab` in `board fab --format json`, the lines of the errors `fab` stops with, and the `place` and line of a finding `--for-review` waived were in the board file's frame. They are in the outline's frame now, as the rest of the file: subtract (20, 20) mm from a place you read before (a panel's, the panel outline's corner). The first line of `fab-notes.txt` names the frame: `fab-notes for <board>; places in mm from the outline's top left corner, y down` (it was `fab-notes for <board>`); a script that matches the whole line matches its start. With `--frame`, `fab`'s text and JSON move these places, and the first line's words, to the frame asked for. `board drc` keeps the board file's frame. No source file or command line changes.
- **`board fab --format json --for-review`: one frame (issue #1602, #1615).** The `place` of a finding of the design rules check that `--for-review` waived (`waived: "for-review"`) was in the board file's frame, in a document whose other places (`conflicts`, `placement`, `does_not_fit`) are in the outline's. It is in the outline's frame now, as the document's `frame` key says: subtract (20, 20) mm from a place you read before; `board drc` keeps the board file's frame, and `--frame board-file` on `board fab` gives every place of the document in it. No source file or command line changes.
- **`board drc`.** `pair_skew` is a new warning (an error with `--strict` or `guidelines = "error"`): a diff pair whose skew is over its limit, with both lengths, the skew and the limit (issue #1587, #1598). `pair_skews` in `--format json` stays, and the text note `pair skew: ...` is now this finding. A board that passed may get a warning, and one checked with `--strict` that has such a pair now fails.
- **`board fab`.** `fab` runs the same check with the board's diff pairs, so a pair over its skew limit is a `pair_skew` warning in `fab-notes.txt`, and `fab --strict` (or `guidelines = "error"`) now stops with an error for it where it only noted that the meander could not match the pair (issue #1597, #1599). Give the router room for a meander, lengthen the shorter net by hand, or state a larger `.skew` on the pair.

### A part's stated current wins over the DC analysis on its net (issue #1584, #1605)

A net the DC analysis solves carried what the analysis finds into it, even where a part on it states more: a clamp or bypass diode with `.current &= 0A..1A`, blocking in the analysis, left its net sized for the few milliamps of the rest. Now one rail or part on a net that draws more than the analysis finds sets the net's current (ADR 0036), and the router, `track_current`, `via_current` and the track drop all read that one number. A routes file, or copper of your own, drawn for the smaller current can now fail `board drc` and `board fab`:

```text
error [track_current] Track of net-clamp.bypass.cathode is 0.0900 mm wide; its net `net-clamp.bypass.cathode` carries 1 A (part `clamp.bypass` carries 1 A, more than the 1.21 mA the DC analysis finds into the net), which needs 0.3755 mm ...
```

| Old | New |
|---|---|
| the net carried what the DC analysis found (1.21 mA) | it carries the part's stated 1 A; widen its tracks and add vias (`netsmith routes route` the net again, or `routes add-via --count N`), or state a smaller `.current` on the part |

`netsmith board nets --currents` lists each net's current with where it comes from. The other way round, copper that only feeds pins which state more together than their net carries in full (a pin's `.current` that is a rating) is now held to the net's current, so a board may pass where it failed.

### The processes gain six members (issues #1579, #1585, #1591, #1592)

Every process of the standard library (`std::mfg::jlcpcb::TwoLayer`, `FourLayer`, `SixLayer`, the HDI ones, and `std::mfg::acme`'s) declares six new members: `.rule_area_reach` (`near_rule_area`, #1604), `.min_v_cut_edge_clearance` and `.v_cut_edge_clearance_source` (`v_cut_edge`, #1606), `.switch_node_keepout` (`switch_node_copper`, #1607), and `.via_hole_pad_reach` and `.via_ring_pad_reach` (`via_hole_near_pad` and `via_ring_near_pad`, #1639). A provider of yours (`interface MyProcess provides TwoLayer`) that declared a member of one of these names for itself now stops at the declaration:

```text
error: `rule_area_reach` is declared by `TwoLayer`, which this interface provides; do not declare it again: narrow it with `.rule_area_reach &= ...`, or state it with a relation
```

| Old spelling | New spelling |
|---|---|
| `.rule_area_reach: Length` declared in your provider | delete the declaration; keep a narrowing (`.rule_area_reach &= 5mm`), or rename your member if it meant something else |

The findings these members set are notes, which fail nothing with `--strict` or `guidelines = "error"` (below).

### `routes import` leaves out a pour `fab` wrote, by its uuid (issue #1609, #1616)

`netsmith routes import BOARD.kicad_pcb` left out a zone that matched the process's own pour (its net, layer, outline and settings) and took one that differed, a pour of `fab`'s that was changed in KiCad, as a hand zone of the routes file. It now also leaves out every zone with the uuid `fab` gives the process's zone of its layer, changed or not, and lists each zone it left out; the process draws the pour as the source states it, so a change made to the pour in KiCad is made in the source. The same command line now writes a routes file without that zone:

| Old | New |
|---|---|
| `netsmith routes import board.kicad_pcb` took a pour changed in KiCad as a hand zone | `netsmith routes import board.kicad_pcb --process-zones` takes it, as KiCad has it |

### What changed with no error

The new members of the processes are read only where a board states them, and the new flags (`--frame`, `board nets --currents`, `--power-stage`, `--compare`, `--tolerance`, `routes tidy --widen-to-guideline`, `routes import --process-zones`) only where they are given. These change what `board drc`, `board fab`, `board nets`, `board fill` and the `routes` and `layout` commands report or write without an error in the source:

- **New notes of `board drc` and `fab-notes.txt`**, each failing nothing with `--strict` or `guidelines = "error"`: `near_rule_area`, what is near a rule area that forbids copper or parts (#1604); `v_cut_edge`, copper nearer a V-cut edge than the process's figure on a board ordered as a panel, with a `V-cut copper to edge:` line in `fab-notes.txt` (#1606); `switch_node_copper`, copper of another net near a switching regulator's switch node (#1607); `pour_replaced`, a pour a routes-file zone replaces, which a `via_dangling` finding of its net now names as its cause (#1621); `via_hole_near_pad` and `via_ring_near_pad` (#1639). A script that counts the notes counts more.
- **Vias in pads.** A via stands in a pad when its centre is on the pad's copper, not in the pad's box, so a via near the corner of a round, oval or turned pad is no longer counted (or filled) as a via in a pad (#1580). `fab-notes.txt`, `order.txt` and the order's JSON (`vias_touching_pads`) list the vias whose hole comes within `.via_hole_pad_reach` of a pad's edge; the line was added in #1580 and reworded in #1639 (`touches or comes within 0.1 mm of a pad's edge`), so only a tool written against a development build read the first wording.
- **`fab-notes.txt`** gives each signal layer's track count and the impedance of each track width in use on it, where it gave the router's track width alone (#1600). The `height_unknown` warning lists the part with the least room under its limit first, names the limit, lists five parts and counts the rest, and its `parts` in JSON are in that order with a `tightest_limit` (#1601).
- **`board nets`** joins a net's copper by the design rules check's rule, so a branch met through a pad's copper counts in its length and a pair's skew can change (#1594). It now runs the design rules check for its `routing:` line (tracks, connections left, track drops over budget, design rules errors; #1632), lists the path of a net at half its drop budget or more (`track_drops[].path`, #1617), and with `--currents` each net's current with its source (#1605). `--gate` fails on the same totals as before unless `--compare` is given.
- **`routes show`** counts, for each net, the stitching vias `fab` lays that the file does not have (`stitching` in its JSON), and `routes import`'s JSON names the stitching vias it left out (`stitching_vias_left_out`, #1595).
- **`board fill`** warns of each ground pad of a switching regulator a fill does not join solid, and lists them as `regulator_grounds` in its JSON (#1634; the editor's PCB summary shows them, #1638). Its exit code is 0 as before.
- **JSON and frames.** Every JSON output with places has a `frame` key, and `--frame outline|board-file` asks for the other frame; without `--frame` each command keeps the frame it printed in, except the places of `board fab` above (#1603, #1615, #1620, #1624). The first form of `--frame`, which refused a text output with exit code 2, was added and removed after 0.8.0. The design file (`--emit-design`) has the new process fields.
- **New commands and flags.** `layout move PATH DX,DY` (#1631), `routes sites` (#1633), `board nets --power-stage` (#1607) and `--compare` with `--tolerance` (#1632), `routes tidy --widen-to-guideline` (#1619), `layout parts --format json` with a rounded pad's corner radius and ratio (#1630), and a `patch` flag on a routes-file zone, which keeps the process's pour and sets the join inside the zone's outline (#1645).

## 0.8.0: changes since 0.7.0

### A board's `.corner` is its corner style, a `TrackCorner` (issue #1508)

A board's member `.corner` says how its tracks turn: `TrackCorner::Rounded` (the default) or `TrackCorner::Mitered` (no arcs). A board that has a member `.corner` of another type, for its own use, now stops with "`corner` is not a `TrackCorner`" (#1527). Rename the board's own member:

| Old spelling | New spelling |
|---|---|
| `.corner: Length` (a board's own member) | `.corner_radius: Length`, or any other name |

`netsmith routes route` also rounds the bends of the copper it lays now, as `fab` rounds the router's, unless the board is mitered or the run says `--corner mitered`.

### The processes gain `.via_group_gap` (issue #1505)

Every process of the standard library (`std::mfg::jlcpcb::TwoLayer`, `FourLayer` and the rest, and `std::mfg::acme`'s) declares `.via_group_gap: Length`, the most space between the copper of two vias of one net at which they stand side by side as one group: the group the check `via_current` counts, the router's groups and the quality report's via pairs. No process states it, and unstated it is the process's `.min_clearance`; a board states another with `.process.via_group_gap &= 0.15mm`, and `&= 0mm` keeps the old rule, that the copper of the vias of a group touch (#1526). A provider of yours (`interface MyProcess provides TwoLayer`) that declared a member `.via_group_gap` for itself now stops at the declaration:

```text
error: `via_group_gap` is declared by `TwoLayer`, which this interface provides; do not declare it again: narrow it with `.via_group_gap &= ...`, or state it with a relation
```

Delete the declaration and keep its narrowing (`.via_group_gap &= ...`). There is no ADR: the owner decided it on the issue.

A board whose vias of a net that needs several stood near one another, not touching, may now pass `via_current` where it failed, and the quality report counts via pairs within the least clearance where it counted them within 0.5 mm, leaving out a group the net's current needs.

### A catalog row holds no supplier's number, and a hand pick is by `.mpn` (issues #1458, #1459, ADR 0143)

A part is its manufacturer's number now, and what a supplier calls it is an **offer**, a row of `offers/<supplier>.csv` beside the catalogs (`offers/lcsc.csv` for LCSC's numbers; the manifest's `offer_dirs`, default `["offers"]`). JLCPCB's parts library assembles by LCSC's numbers, so its sorting of a part (Basic, Extended or Preferred) is the `class` of the part's `lcsc` offer, empty when its library does not list the part: the `jlcpcb-assembly` supply channel buys the `lcsc` offers that have a class, and `lcsc-retail` any of them. The `lcsc` and `library` columns of a catalog file and the `.lcsc` hand pick are gone (#1465, #1467, #1468):

| What stops | Old spelling | New spelling |
|---|---|---|
| A catalog file with an `lcsc` or `library` column | `catalogs/led.csv`: `lcsc,mpn,...,library,source` with `C2286,KT-0603R,...,Basic,...` | `catalogs/led.csv`: `mpn,...,source` with `KT-0603R,...`; `offers/lcsc.csv`: `,KT-0603R,C2286,Basic,<source>,,` (columns `manufacturer,mpn,sku,class,source,checked,notes`) |
| A hand pick by the supplier's number | `.c5.lcsc &= "C307331"` | `.c5.mpn &= "CL05B104KB54PNC"`, with `.c5.manufacturer &= "..."` when two parts share the number |
| A curve file named by the row's LCSC number | `catalogs/curves/schottky/C2480.csv` | `catalogs/curves/schottky/SS14.csv`, the row's `mpn` |
| A preferred-parts file that names parts by `lcsc` | `preferred.csv`: `lcsc,note` with `C25744,our reel` | `preferred.csv`: `mpn,note` with `0402WGF1002TCE,our reel`, with a `manufacturer` column when two parts share the number |
| `catalog add` into a file with the old columns | `netsmith catalog add --lcsc C2286 --to catalogs/led.csv` wrote `lcsc` into the row | the same command writes the row without it and the number into `offers/lcsc.csv` |

```text
error: catalogs/led.csv:1: the columns `lcsc` and `library` have gone from catalog files (ADR 0143): a catalog row is the part, its `manufacturer` and `mpn`, and what a supplier calls it is an offer, a row of `offers/<supplier>.csv` (the `lcsc` number is the `sku` of the offer in `offers/lcsc.csv`, and the `library` its `class`); `netsmith project migrate-offers` moves them into the project's offers files and removes them here (docs/MIGRATING.md)
error: `.lcsc &= "C307331"` on `c5`: a hand pick is by the manufacturer's part number now, and a supplier's number is an offer (ADR 0143): write `.mpn &= "CL05B104KB54PNC"` in its place, the part the lcsc offer C307331 is of (data/offers/lcsc.csv:36); `netsmith project migrate-offers` rewrites these narrowings in a project's sources
error: preferred.csv:1: the column `lcsc` has gone from a preferred-parts file (ADR 0143): a supplier's number is an offer, so a line names its part by the `mpn`, with the `manufacturer` when two parts share it (the header `mpn,manufacturer,note`); line 2: `C25744` is `0402WGF1002TCE` (data/offers/lcsc.csv:234)
```

The move is mechanical, and one command does it: run `netsmith project migrate-offers` in the project (`--check` first says what it would change and writes nothing). It removes the two columns from the project's own catalog files, every other cell as it was written, appends an offer of `lcsc` for each row with an `lcsc`, with the row's `library` as its `class` (each with the row's `manufacturer`, `mpn`, `source` and `checked`), and rewrites every `.lcsc &= "C..."` of the project's sources as the `.mpn` of the part the number is an offer of. It writes everything or nothing: a row with an `lcsc` and no `mpn`, or a number no offer has, stops it with the place, for you to write the `mpn` by hand. Rename a curve file named by an LCSC number to the row's `mpn` by hand, and write a `preferred.csv` that has an `lcsc` column by `mpn` by hand (its error gives the `mpn` of each number). A dependency's catalogs are migrated in its own project. A row that names a `manufacturer` and no `mpn` stops at the row ("the row names the manufacturer `...` and no `mpn`"): write the datasheet's part number in `mpn`, or leave `manufacturer` empty. Two rows of one `mpn` that name two manufacturers are now two parts, where 0.7.0 refused the second. A rewritten pick is longer than the one it replaces, so each source the command rewrites is formatted as `netsmith project fmt` formats it (a source it does not rewrite is left as it is). Run `netsmith project lock --update` afterwards, because the lock now records each part's offers.

Which supplier buys a part is the project's supply channels now, the `channels` of `[supply]` in order (default `["jlcpcb-assembly", "lcsc-retail"]`, which buys what the old columns bought; `channel = "..."` still reads, as a list of one; #1470): the first with an offer of a part buys it, and JLCPCB's Basic, Preferred, Extended is the rule of `jlcpcb-assembly` (a retail channel goes by stock, then price). Nothing to change for a project that lists none.

Then run `netsmith project lock --update` and commit the lock (below). `netsmith catalog refresh` now checks the offers of LCSC (`offers/lcsc.csv`) and writes the day in their `checked`, not in the catalog's; a refresh's JSON reports each offers file, and `catalog add`'s has an `offer`.

### The pick lock is version 2 (issues #1456, #1458, ADR 0143)

`<stem>.lock.toml` now records each part's `manufacturer` beside its `mpn`, and the `sku` of its offer for each supply channel in place of its `lcsc`, and says `version = 2` (#1465, #1470):

```toml
[LedExample.parts."r1"]
catalog = "resistor"
row = "330Ω 1% 0402 C25104"
mpn = "0402WGF3300TCE"
sku = { jlcpcb-assembly = "C25104", lcsc-retail = "C25104" }
```

A lock of version 1, and one that records `lcsc` (as the lock did before #1458), is still read and holds its parts as before, also with `--locked` (the build says so in a note), but `netsmith project lock --check`, as a CI job runs it, calls it not current and exits 1, with one of:

```text
version 1 -> 2: the file is of version 1 of the lock, and version 2 records each part's manufacturer and mpn, and the sku of its offer for each supply channel in place of its lcsc (ADR 0143)
lcsc -> sku: the file records each part's `lcsc`, and the lock now records the sku of the part's offer for each supply channel in its place (ADR 0143)
```

Run `netsmith project lock --update` once and commit the lock. Its diff is the `version` line, each `lcsc` line replaced by a `sku` line of the same number, and a `manufacturer` line for a part whose catalog row names one; the parts are the same.

### The bill of materials names each line's supply channel, and its JSON says `sku` (issue #1461, ADR 0143)

Nothing that built stops building (#1499), and `bom.csv` and `order-bom.csv` of a project that buys in `jlcpcb-assembly` and `lcsc-retail` alone are the same bytes. What changes:

- The JSON of `netsmith board bom --format json` and `netsmith board show --format json` (the editor's `GET /api/bom` and `GET /api/board`), and of the editor's compare and swap, name a part's number `sku` in place of `lcsc`: it is the number of the supply channel that buys the part, and Digi-Key's or Mouser's for theirs. A line of the bill of materials also has `channel`, `manufacturer` and `consigned`, and the field the compare reports a changed number in is `sku`. A program that read `lcsc` reads `sku`. The text of `board bom` has the columns `CHANNEL` and `SKU` in place of `LCSC`, and `board show` writes `sku C25104` in place of `LCSC C25104`.
- `fab-notes.txt` has a `buy from <channel> (...)` line for each channel that buys a consigned or hand-soldered part, and `order.txt` a section _parts you buy, by supply channel_; `order.txt` prices each line from the channel that buys it.
- A part the board house is to assemble (`AssemblyMode::Fab`) that the project buys in `digikey-retail` or `mouser-retail` is refused by `fab` by name, as a part with no offer is: JLCPCB assembles by LCSC's numbers. Before, its Digi-Key number went into the `LCSC Part #` cell and the package failed. Mark it `AssemblyMode::Consigned` or `AssemblyMode::Hand`, or give it an LCSC offer.

### What changed with no error

The new keys of `netsmith.toml` (`offer_dirs`, `channels`, `[supply.parts]`, `[supply.nexar]`, `[supply.digikey]`, `length_weight`, `via_weight`, `layer_change_weight`, `routing_objective`) and of the layout file (a part's `designator` entry) are read only where they are written, and `[supply] provider` may now be left out. These change what `board drc`, `board fab`, `board nets` and the `routes` commands report or write without an error in the source:

- **Routing.** The router negotiates the lines it cannot route first time, with a price on copper that is fought over (#1567, #1573, #1574, #1576), lays the worst nets again with the nets in their way (#1550), weighs length, vias and layer changes (#1535, #1537), keeps a power net to one layer with one group of vias sized for its current (#1546), draws its ends at pad and via centres with no stair steps or crumbs (#1503, #1558, #1569), and lays one stitching via per grid point (#1490, #1493). A board is routed with other copper than 0.7.0 laid; copper in the routes file is kept as before. The chain of rip-ups is gone, so `routing-failure.txt` and `routing-report.json` no longer name the stage `chain` (#1574).
- **The placer** weighs routing (power chains by current, a part beside its bus pins, nothing under a fine-pitch escape) only when `routing_objective` in `netsmith.toml` or `--routing-objective` turns it on (#1545, #1547).
- **`board drc`.** `pad_island_cut` is a new warning (an error with `fab --strict` or `guidelines = "error"`): a pad's piece of a pour that a track of another net cut off from the rest of the fill, with what cut it off (#1523, #1529). `via_current` and `track_current` judge the copper that only feeds an `input` pin by the current of the pins past it, not the net's whole current (#1520), and name what a track's 1 mm is measured from (#1528). An end that touches an arc's edge is joined, as in KiCad (#1548). The track-drop guideline counts each pin's own current, and `board drc` notes a net over its budget (#1549). A board that passed may get a finding it did not have, or lose one.
- **`routes tidy`** removes tracks inside a pad, duplicate ways, overlapping copper, runs of tiny tracks and tracks of no length (#1491, #1497, #1558). Its JSON names that first pass `in_pad_tracks` (`"kind": "in_pad"`); the pass was added after 0.7.0 and renamed before 0.8.0, so only a tool written against a development build read the earlier `nudges`. `routes lock` is refused only for an error near where a record ran to a pad that moved (#1521).
- **`board nets`** measures each piece of copper once and a net's length on its connection (#1494, #1525), and reports each net's routing quality and track drop; `--gate` (opt-in) makes the exit code 1 when a total is over its limit (#1496, #1549).
- **The KiCad board file** names a Reference and a Value for every footprint (#1554).
- **New commands and flags.** `board rules` (#1522), `catalog search` and `catalog add --from` through Nexar or Digi-Key, opt-in (#1478, #1565), `routes route --rip-depth`, `--tries` and `--corner` (#1510, #1527), `routes add` of many shapes and `routes import --format json` (#1479), `view pcb --stitching` and the rule areas in `view pcb` and the editor (#1501, #1553), and `layout parts` with a custom pad's real shape (#1519). `routes import --no-places` prints `places not imported: N` in place of a note for each part (#1528).

## 0.7.0: changes since 0.6.0

### A provider or a use does not declare a member std now declares (issues #1258, #1324, #1405)

The same break as 0.6.0's below, for members added since that the entries after this one do not cover. Delete the declaration and keep the narrowing:

| Where it is declared | Members it gained | Pull request |
|---|---|---|
| `std::parts::regulator::LinearRegulator`, `BuckIc`, `std::parts::switch::LoadSwitch` | `.reverse`, a `std::sources::Reverse`: how current flows backwards through the part when its output is held up and its input is not (a body diode by default, or `ReversePath::Blocking`), which a board's `scenario` reads | #1369 |
| `std::parts::connector::Mating` | `.body_height`, how far above its board a connector's body reaches where that is not its seat | #1395 |
| `std::mfg::stackup::Stackup` | `.loss_tangent`, the build-up's dissipation factor | #1420 |

```text
error: `reverse` is declared by `LoadSwitch`, which this part provides; do not declare it again: state its values with statements, `.reverse.<field> &= ...`
error: `body_height` is declared by `Mating`; do not declare it again in a use of it: narrow it with `.body_height &= ...`, or state it with a relation
error: `loss_tangent` is declared by `Stackup`; do not declare it again in a use of it: narrow it with `.loss_tangent &= ...`, or state it with a relation
```

A `.reverse` of your own that was not a `Reverse` is renamed; the generic's is a block, narrowed member by member (`.reverse.path &= ReversePath::Blocking`). `.process.stackup.loss_tangent` (with a `TrackPath`'s `.frequency`) is what `.budget_loss` is judged at; no build-up of the standard library states one, so a board that states neither builds as before. `TrackPath` itself is new in 0.7.0 (#1409), so nothing written for 0.6.0 declares its members.

### `LoadSwitch` gains `.needs` (issue #1402)

`std::parts::switch::LoadSwitch` declares `.needs: String optional`, what a board needs of a load switch's order code, so that a board that uses the generic reaches it (`.sw: LoadSwitch`, then `.sw.needs &= QuickDischarge`) and a provider with a `.variants` table fills it. A provider of yours that declared a member `.needs` for itself stops at the declaration (#1416):

```text
error: `needs` is declared by `LoadSwitch`, which this part provides; do not declare it again: narrow it with `.needs &= ...`, or state it with a relation
```

Delete the declaration. An IC sold as several order codes lists them in a `.variants` table (the guide of that release, chapter 10, _Order codes and their features_). There is no ADR: the owner decided it on the issue. A part of your own that provides no generic may still declare `.needs` until it states a `.variants` table.

### `Resistor`, `Capacitor` and `Inductor` gain `.fitted` and `.tune`; `Bool`, `true` and `false` are known everywhere (issue #1273)

A part that provides `std::parts::passive::Resistor`, `Capacitor` or `Inductor`, or a use of one whose block declared `.fitted` or `.tune` for itself (`.r: Resistor { .fitted: String }`), stops at the declaration (#1408):

```text
error: `tune` is declared by `Capacitor`, which this part provides; do not declare it again: narrow it with `.tune &= ...`, or state it with a relation
error: `fitted` is declared by `Resistor`; do not declare it again in a use of it: narrow it with `.fitted &= ...`, or state it with a relation
```

Delete the declaration. `.fitted` is a `Bool` (`.fitted &= false` marks a position that is not fitted until it is tuned on the bench), and `.tune` is the value's own quantity (`.tune &= 1pF..10pF`). `true` and `false` are written bare; `Bool::true` is refused. An `enum Bool` of your own still builds.

There is no ADR: the owner decided it on the issue.

### A provider does not declare `.assembly_size_source` (issue #1393)

`std::mfg::jlcpcb::TwoLayer`, `FourLayer`, `SixLayer`, `HdiFourLayer`, `HdiSixLayer`, `HdiEightLayer` and `std::mfg::acme::EightLayer`, `TenLayer` declare `.assembly_size_source`, the page, service and day of their assembly size figures, which the `assembly_size` finding quotes (#1398). A provider or a use of yours that declared a member of that name (it is unlikely) deletes the declaration and keeps the narrowing (ADR 0134):

```text
error: `assembly_size_source` is declared by `TwoLayer`, which this interface provides; do not declare it again: narrow it with `.assembly_size_source &= ...`, or state it with a relation
```

### A net with a `TrackImpedance` is routed on one layer with no via (issue #1274)

A net of a `TrackImpedance` is now an RF net: the router routes it first, on the outer layer all its pads are on, with no via (#1386). A board whose RF line could only cross other copper through a via now leaves it unrouted, and `fab` stops with `N connections could not be routed`; copper of the routes file that gives such a net a via is a finding of the rule `constraint`:

```text
error [constraint] constraint rf_line route one_layer (an RF net: its impedance is stated; `route any_layer` lets it change layers) is violated: the net `RF` has tracks on B.Cu, F.Cu and 1 via, ...
```

Old: nothing written, and the line changed layers where the router chose. New: give the line room on one layer, or let it change layers with a line in the board's physical file that names a pin on the net:

```nsm-fragment
.rf.p1 route any_layer
```

There is no ADR: the owner decided it on the issue.

### What changed with no error

The new statements (`alternate`, `direction`, `scenario`, `.variants`, and in the physical file `keep ... between`, `soft margin`, `within` and `route`) and the members every part or pin now has (`.underside_keepout`, a pin's `.pour_connection` and `.spoke_width`, a pad's `.contact_offset`) are read only where they are written, so a part of your own that declares a member of one of those names still builds. These change what `board check`, `board drc`, `board fab` and `import` report or write without an error in the source:

- **Heights.** Every row of the built-in resistor, capacitor and LED catalogs has a height, its maker series' greatest (#1421), so a chip part that was `height_unknown` is measured: under a lid, a case or another part's `.underside_keepout` (#1407) it can now be `too tall`, and its height reaches the 3D view and the design file.
- **`board drc`.** An item that only touches a rule area's edge, or sits in a hole of the area, is no longer in it, as in KiCad's check, so `items_not_allowed` flags fewer pads of a footprint's own keepout; each such finding ends with what of the area flags it, `(no tracks)`, `(no vias)`, `(no pads)` or `(no footprints)` (#1378, #1396). A footprint's keepout drawn with arcs is read and written moved with the footprint (#1403). `track_current` and `via_current` name the width or vias the copper has, the width or vias needed, the current and where it comes from, and `--format json` carries them as fields (#1381).
- **The `assembly_size` finding** quotes where the board house's least size comes from and spells out a panel, and its JSON carries `source` (#1398).
- **Bill of materials.** A passive with `.fitted &= false` and each `alternate` of a member are listed not fitted (DNP) in `fab-notes.txt`; `fab` writes `bom-alternates.csv` beside `bom.csv` when a board has an alternate, with the designator each replaces (#1408, #1413, #1428).
- **A routes file record whose pads moved** keeps all its copper; the warning names each end that now runs into nothing of its net, and the router routes the connections left open. `routes lock` is refused only for an error in that net's own copper (#1385).
- **Systems.** Each board of a system has its own process (#1404); a mated connector's body is measured up to its seat (#1395); a board keeps its tall parts out from under the board mated on it (#1390); and logic levels, an open-drain pull-up, a driver behind a series part and the DC analysis are read across a mate (#1425, #1434, #1437, #1442, #1447). A system that built may get a finding it did not have, or lose one.
- **New checks.** A load's burst reflected to the input of the converter that feeds it (#1412), a host's pin budget in `board explain` (#1380), and a contradiction every provider has said at the narrowing rather than at the use (#1419).
- **Land patterns.** The tapped supercapacitor and a coin cell with tabs use netsmith's own footprints and export with no KiCad install (#1417).
- **`netsmith import footprint`** is new: it takes a land pattern from a KiCad, Eagle or Altium file or rebuilds one from a reference board's Gerber files (#1435, #1439, #1443, #1445, #1446).

## 0.6.0: changes since 0.5.0

### A provider, a use or a part does not declare a member the language or std now declares (issue #1371)

The same break as 0.5.0's below, for the members added since. Delete the declaration and keep the narrowing:

| Where it is declared | Members it gained | Pull request |
|---|---|---|
| every part and every board (built in) | `.routing_margin`, the room for routing kept round a part's courtyard | #1356 |
| `std::mfg::jlcpcb::TwoLayer`, `FourLayer`, `SixLayer`, `HdiFourLayer`, `HdiSixLayer`, `HdiEightLayer`, `std::mfg::acme::EightLayer`, `TenLayer` | `.min_single_sided_assembly_size`, `.min_double_sided_assembly_size` | #1358 |
| `std::sources::Rail` | `.voltage_floor`, `.charge_time_limit` | #1346, #1367 |

```text
error: `routing_margin` is already declared in this block: every part has it; do not declare it: narrow it with `.routing_margin &= ...`, or state it with a relation
error: `min_single_sided_assembly_size` is declared by `TwoLayer`, which this interface provides; do not declare it again: narrow it with `.min_single_sided_assembly_size &= ...`, or state it with a relation
error: `voltage_floor` is declared by `Rail`; do not declare it again in a use of it: narrow it with `.voltage_floor &= ...`, or state it with a relation
```

## 0.5.0: changes since 0.4.0

The pull requests below did not have `!` in their titles, so the release notes of 0.5.0 do not list them as breaking (issue #1371).

### A provider does not declare a member its standard generic now declares (issue #1371)

```text
error: `enable_threshold` is declared by `BuckIc`, which this part provides; do not declare it again: narrow it with `.enable_threshold &= ...`, or state it with a relation
  --> src/buck.nsm:12:5
   |
12 |     .enable_threshold: Voltage
   |     ^^^^^^^^^^^^^^^^^
```

A part that provides a generic has every member of the generic and does not declare it again (the guide of that release, chapter 14, _A provider_). 0.5.0 added members to some standard generics, so a part of your own that provides one and declared the same name for itself on 0.4.0 stops at the declaration. Delete the declaration and keep the narrowing (`.enable_threshold &= 1.2V`) and the relations: they now state the generic's member, which the checks read.

| Generic | Members it gained | Pull request |
|---|---|---|
| `std::parts::regulator::LinearRegulator` | `.output_current`, `.enable_delay`, `.soft_start_time`, `.enable_threshold` | #1302, #1350 |
| `std::parts::regulator::BuckIc` | `.high_side_resistance`, `.enable_delay`, `.enable_threshold` | #1302, #1350 |
| `std::parts::passive::Capacitor`, `CapacitorBank` | `.capacitance_at_end_of_life`, `.esr_growth` | #1303 |

| Before | Now |
|---|---|
| `.enable_threshold: Voltage` and `.enable_threshold &= 1.2V` in a `part X provides BuckIc` | `.enable_threshold &= 1.2V` |
| `.output_current: Current` in a `part X provides LinearRegulator` | nothing: the generic states `.output_current == -.vout.current`, the current the regulator gives its load |

Each member keeps the generic's meaning, so read its doc comment in `std/` before you keep a narrowing of your own: `LinearRegulator`'s `.output_current` is the current its output supplies (`-.vout.current`), not the most the part gives (that is `.max_current`); `.enable_delay` is the time from the enable to the start of the output's rise and `.soft_start_time` the length of the rise, which a board's `sequence` reads (the guide of that release, chapter 28, _The power-up order of a board_); `.high_side_resistance` is the resistance of a buck IC's high-side switch held on, which with the inductor's DC resistance gives the buck's dropout; `.capacitance_at_end_of_life` and `.esr_growth` are what a board's corner at `Life::End` applies to the capacitance and the ESR. A member of your own that meant something else is renamed.

### A part does not declare `.height_growth` (issue #1263)

```text
error: `height_growth` is already declared in this block: every part has it; do not declare it: narrow it with `.height_growth &= ...`, or state it with a relation
```

Every part has `.height_growth`, how much its body may grow in height over its life, and the height check adds it to the part's height (#1288). A part of your own that declared `.height_growth: Length` deletes the declaration and keeps its narrowing (0.5.0 itself says only the first half of the message).

| Before | Now |
|---|---|
| `.height_growth: Length` and `.height_growth &= 0.5mm` in a part | `.height_growth &= 0.5mm` |

### A use does not declare a member its standard interface now declares (issue #1371)

```text
error: `burst` is declared by `Rail`; do not declare it again in a use of it: narrow it with `.burst &= ...`, or state it with a relation
```

A use's block may declare a member of its own (`.load: Rail { .on_time: Time }`), and that member is refused once the interface declares the same name. 0.5.0 itself says "`burst` is already declared in this block". Delete the declaration, keep the narrowing, and check that the interface's meaning is the one you meant (its doc comment in `std/`); a member of your own that meant something else is renamed.

| Interface | Members it gained | Pull request |
|---|---|---|
| `std::sources::Rail` | `.burst` (how long a peak lasts), `.duty` (the part of the time the peak is drawn) | #1341 |
| `std::sources::DiffPair`, `PairImpedance`, `std::bus::Usb2`, `Can` | `.skew` (the most the pair's two lengths may differ) | #1253 |

| Before | Now |
|---|---|
| `.load: Rail { .burst: Time; .burst &= 2ms }` | `.load: Rail { .burst &= 2ms }` |
| `.usb: Usb2 { .skew: Length; .skew &= 0mm..0.15mm }` | `.usb: Usb2 { .skew &= 0mm..0.15mm }` |

## 0.4.0: changes since 0.3.1

### The ATtiny13A's I/O pins are plain pins with the part's levels (issue #1190)

```text
error: `Pin` has no member `line`
   --> src/main.nsm:15:20
   |
15 |     .j.p1 ~ .u.pb0.line
   |                    ^^^^
```

A part can state one table of logic levels for its plain pins, as its `.levels` (the guide of that release, chapter 28, "The levels of a part's plain pins"). `std::parts::mcu::Attiny13a` does: its pins `pb0` to `pb4` are plain pins now, not `Logic` lines, and `pb5`, the reset pin with levels of its own, is still a `Logic`.

| Before | Now |
|---|---|
| `.u.pb0.line ~ ...`, `.u.pb0.line.function &= GPIO` | `.u.pb0 ~ ...`, `.u.pb0.function &= GPIO` (the same for `pb1` to `pb4`) |
| `.u.pb0.voh &= 4.0V at 20mA` | `.u.levels.voh &= 4.0V at 20mA`, for all of `pb0` to `pb4` |
| `.u.pb5.line` | unchanged |

A message names the part's levels where it named a pin's: `u.levels.vih` for `u.pb2.vih`.

The rule is general, and only `Attiny13a` is changed for you: any part that gave its I/O pins one table of levels as `Logic` lines (`.pb0: Logic`, `.pb0.vih &= ...`, `.pb0.line` in `pins`) can state the table once as `.levels` and make the pins plain. A project's own part that does so changes the same way for its users:

| Before | Now |
|---|---|
| `.pin.line` in the part's `pins`, `.pin: Logic` with the same `.vih`, `.vil`, `.voh`, `.vol` and `.reference` on each pin | the pin plain in `pins`; `.levels: Levels` with `.levels.reference`, `.vih`, `.vil`, `.voh`, `.vol` stated once |
| `.u.pin.line ~ ...`, `.u.pin.voh`, `.u.pin.vih` in a board | `.u.pin ~ ...`, `.u.levels.voh`, `.u.levels.vih` |

A pin with levels of its own (a reset input) stays a `Logic`: a pin of an interface has its interface's levels and never the part's. The `.levels` gives its levels to the plain pins whose row's kind is `input`, `output`, `bidirectional`, `tri_state` or `open_drain`; a `power`, `passive` or `no_connect` pin takes none. A part that keeps its `Logic` lines still builds, so a part of your own is moved when you choose to.

### What changed with no error

These change what `board drc` and `board fab` report, or what `fab` writes, without an error in the source. A project may see a finding it did not have, or lose one:

- **The rules file.** The `.kicad_dru` that `fab` writes states the pad-to-pad rule as a `physical_clearance` and the hole-to-track rules as `physical_hole_clearance`, which a clearance written on a pad or its footprint (KiCad's own libraries give one to fine-pitch pads) does not silence, as it did the `clearance` constraint before. KiCad's check now reports pads too close, and a track near the hole of a plated pad, where a pad's own clearance made the rule silent; netsmith's check reports the same (`pad_to_pad`, `hole_to_track`), and the cross-check counts KiCad's second finding of two touching pads as the short's (issues #1235, #1231). The guide's chapter on the commands (`docs/language/07-commands.md`) says for each rule whether KiCad reports the case where both items are of one footprint.
- **The pour's fill.** netsmith's fill makes the spokes and islands KiCad's refill makes: a spoke as wide as the pour's `min_width` is made (a narrower `spoke_width` or a smaller `thermal_gap` never starves more pads), an island is found through pieces of the net's zones that touch, and a zone of the net with a higher priority is taken out of the fill last. So `starved_thermal`, `isolated_copper` and `copper_sliver` can name other pads and pieces than on 0.3.1 (issue #1239).
- **`unjoinable_thermal`.** A pad that no spoke and no track joins to the fill (and no other fill of its net) is no longer a `starved_thermal` but `unjoinable_thermal`, a warning of netsmith's own with the reason for each spoke: another net's clearance by name, a thermal gap, the edge, a keepout, or a strip of fill under `min_width`. KiCad leaves such a pad to its connection check; the pad's own via or track, which the router keeps, joins it. A project that listed `starved_thermal` as ignored or as an error in its `.kicad_pro` `rule_severities` sets `unjoinable_thermal` the same way (issues #1239, #1292). `board fill` lists the pads, and the editor's 2D view rings them.
- **A footprint's keepout.** A keepout zone that a library's footprint draws is written to the `.kicad_pcb` in board coordinates, turned and moved with the footprint and mirrored on the back, as KiCad saves it, where it was in the footprint's own frame and KiCad's refill poured copper where the footprint forbids it; a panel moves it with the cell. netsmith reads the zone of a footprint in a `.kicad_pcb` as board coordinates too, so a board ported from KiCad keeps its keepout where KiCad has it (issues #1237, #1242).

## 0.3.0: changes since 0.2.0

### The commands are grouped under nouns (issue #1090)

```text
error: `fab` is now `board fab`
  write: netsmith board fab src/main.nsm --out fab
  (the command line is grouped under nouns now; docs/MIGRATING.md lists every move)
```

Every command is `netsmith <noun> <verb>` now. An old command or flag is an error that names the new spelling and prints the whole line rewritten, so a script or a CI step is fixed by copying the line it prints. The language guide's commands chapter has the table of every command with its flags.

| Before | Now |
|---|---|
| `netsmith init` | `netsmith project init` |
| `netsmith init --refresh` | `netsmith project refresh` |
| `netsmith lock --update`, `--check` | `netsmith project lock --update`, `--check` |
| `netsmith fab --order [NAME]` | `netsmith project order [NAME]` |
| `netsmith check` | `netsmith board check` |
| `netsmith build` | `netsmith board build` |
| `netsmith fab` | `netsmith board fab` |
| `netsmith explain` | `netsmith board explain` |
| `netsmith compare` | `netsmith board compare` |
| `netsmith layout ... --into FILE.NSM` | `netsmith layout ... --file FILE.NSM` |
| `netsmith layout export --out FILE.KICAD_PCB` | `netsmith layout export --kicad-pcb FILE.KICAD_PCB` |
| `netsmith routes ... --into FILE.NSM` | `netsmith routes ... --file FILE.NSM` |
| `netsmith render ... --out FILE.PNG` | `netsmith view 3d ... --picture FILE.PNG` |
| `netsmith editor` | `netsmith view editor` |
| `netsmith view --json ...` | `netsmith view editor-3d --format json ...` |
| `netsmith dxf import` | `netsmith import dxf` |
| `netsmith kicad-libs import` | `netsmith import kicad-libs libraries` |
| `netsmith kicad-libs models` | `netsmith import kicad-libs models` |
| `netsmith part from-symbol` | `netsmith import part from-symbol` |
| `netsmith port skeleton --out FILE.NSM` | `netsmith import port skeleton --write FILE.NSM` |
| `netsmith port tables` | `netsmith import port tables` |
| `netsmith case import` | `netsmith import case model` |
| `netsmith case place` | `netsmith import case place` |
| `netsmith route` | `netsmith dev route` |
| `netsmith parity` | `netsmith dev parity` |
| `netsmith board3d --json` | `netsmith dev board3d --format json` |

The catalog commands (`netsmith catalog refresh`, `add`, `age`) and the verbs of `layout` and `routes` are as they were. No source file changes. A project's agent files name the old commands until `netsmith project refresh` rewrites them (a file you edited is listed with a diff, ADR 0131).

### What changed with no error

These change what `fab` makes or what the checks find, without an error in the source:

- **Routing.** The router has a further stage when connections are still open: rounds that rip up and re-route whole nets (`--rip-rounds`, `rip_rounds` in `netsmith.toml`; 0 turns them off, issue #1088). A board that routed fully is unchanged; one that did not may now route.
- **Pours.** A pour's thermal spokes follow KiCad's refill (a spoke never wider than its pad, none where not enough pour is left at its end), so `starved_thermal` names the pads KiCad's check does and a pad's own via stays where the pour would join it by fewer than two spokes (issue #1115). A pour also has `.clearance`, `.min_width` and `.pads` (issue #1084).
- **Vias in pads.** `fab-notes.txt` and `order.txt` say how many vias stand in pads; `netsmith project order` stops until the extra cost is accepted (`via_in_pad = "accepted"` in the order's table, or `--accept-via-in-pad`; `.process.via_in_pad &= 0mm` forbids them) (issue #1118).
- **Height check.** One `height_unknown` warning lists the parts of unknown height under a limit or under another part's body (issue #1117).
- **`fab --cross-check`** runs netsmith's own comparison of the Gerbers with the board model as well, and runs it alone where KiCad is not installed (it was an error then) (issue #1158).
- **The schematic.** `board fab` writes `<board>-schematic.pdf` into each package (`pdf = false` or `--no-pdf` leave it out) (issue #1091).
- **Layout.** `netsmith project fmt` is the layout of `.nsm` source; the repository's examples and `std/` are formatted (issue #1103). A project's own files need no change.

## 0.2.0: changes since 0.1.0

### A pin's function is a name from its part's pin table (ADR 0118)

```text
error: the function of `u.io.line` is a name from the pin table of its part, not text: write `UART_TX`, without quotes
```

| 0.1.0 | Now |
|---|---|
| `.u.pa2.function &= "UART1_TX"` | `.u.pa2.function &= UART1_TX` |

A misspelt function is an error with the closest name. Packages stay quoted (`.package &= "0402"`), and are now checked against the part's pin tables and its catalog.

### An LED's colour is a variant of `Color` (ADR 0118)

```text
error: `led.color` holds a variant of `Color`, but this value is text; a variant of `Color` is not written as text: write `Color::Green` (...)
```

| 0.1.0 | Now |
|---|---|
| `.led.color &= "Green"` | `import std::parts::passive::Color` at the top, then `.led.color &= Color::Green` |

A variant of any enum is written `Enum::Variant` where the enum is imported, or bare where the variant itself is imported (`import std::parts::passive::Color::Green`, or `import std::parts::passive::Color::{Red, Green}`).

### A pin's absolute limits are written in its pin row (ADR 0124, ADR 0126)

```text
error: a pin's absolute maximum is written in its pin row, not with `&=`: end the row of `.io.line` in the `pins` table of its part with `abs_max 3.6V`, ... (ADR 0126)
```

| 0.1.0 | Now |
|---|---|
| `.io.line.abs_max &= 3.6V` (or `?=`) as a statement of the part | `abs_max 3.6V` at the end of the row of `.io.line` in the part's `pins` table |
| `.io.line.abs_min &= -0.5V` | `abs_min -0.5V` in the row, before `abs_max` |

A row is `.io.line input "IO" "3" fn GPIO UART_TX abs_min -0.3V abs_max 3.6V`. The limit is measured from the ground of the pin's interface; `from .pin` after it names another pin. A limit in a generic's row binds every provider (docs/language/11, "Pins, packages and ties").

### `.mpn` and `.lcsc` are every part's, and a hand pick is a narrowing in the source (ADR 0122)

```text
error: `mpn` is a member every part has, as text: the number of the catalog row it is (ADR 0122); do not declare it, and narrow it with `.mpn &= "..."`
error: board.picks.toml: netsmith no longer reads a picks file (ADR 0122): a hand pick is a narrowing in the source. ...
```

| 0.1.0 | Now |
|---|---|
| `.mpn: String` or `.lcsc: String` declared in a part | delete the line; `catalog chip { .mpn, .package }` still lists the column |
| `<stem>.picks.toml` beside a source, `[Board] c5 = "C1234"` | `.c5.lcsc &= "C1234"` (or `.mpn &= "..."`) in the body of the board, then delete the file |

The error of a picks file lists the narrowings to write for each of its entries.

### A module's user narrows the parts inside it, and `PullUp` and `PullDown` lost `.resistance` (ADR 0116)

```text
error: `resistance` is not a member of this PullUp
```

| 0.1.0 | Now |
|---|---|
| `.pull: PullUp { .resistance &= 10kohm +/- 5% }` | `.pull: PullUp { .resistor.resistance &= 10kohm +/- 5% }` |
| the same in `PullDown` | the same, `.resistor.resistance` |

A board may now narrow any member inside a module by its path, at any depth, with `&=` (`.stage.divider.rtop.resistance &= 100kohm +/- 1%`); the members that only passed one value to one part inside are gone from std. A join, a relation or a default still stops at the module.

### A buck converter is `Buck<Ic>`, and `BuckStage` is gone (ADR 0115)

```text
error: module `std::parts::regulator` has no definition `BuckStage`
error: `Buck` takes a part for `Ic` (a part that provides `BuckIc`): name it, `Buck<...>`, or let the solver pick one by using a generic that `Buck` provides
```

| 0.1.0 | Now |
|---|---|
| `part Zbk2 { .vin: Rail; .buck: Buck { .vref &= ...; ... } ... }`, with pins `.buck.sw.pos` and `.buck.fb` | `part Zbk2 provides BuckIc { .vref &= ...; ... }`: the members of `Buck` are the part's own (`.sw`, `.fb`, `.vref`, `.efficiency`, ...), and so are its pins (`.sw.pos`, `.fb`) |
| `.u: Zbk2` and `.stage: BuckStage { .vout.voltage &= 1.8V +/- 3% }`, joined with `.stage.buck ~ .u.buck`, `.input ~ .u.vin` and `.input ~ .stage.vin` | `.reg: Buck<Zbk2> { .vout.voltage &= 1.8V +/- 3% }`, joined with `.input ~ .reg.vin` and `.reg.vout ~ .output` |
| `.u.en ~ .input.pos` on the board | `support { .en ~ .vin.pos }` in the part, or `.reg.ic.en ~ ...` on the board (ADR 0120, ADR 0130) |
| `.u: Lt8641` with a `BuckStage` | `.reg: Buck<Lt8641>`; the parts its datasheet asks for come with it, in its `support` section |

`.reg: BuckConverter` lets the solver pick the IC from every part that provides `BuckIc`. The guide of that release, chapter 28, "Switching regulators", has the whole example.

### A capacitor has no `.count`: a bank is a `CapacitorBank` (ADR 0123)

```text
error: `count` is not a member of this Capacitor: a `Capacitor` is one part; for a count the solver chooses write a `CapacitorBank` (`.bulk: CapacitorBank { .count &= 1..8 }`), and for a number you know write `3 x Capacitor` (a group of identical members)
```

| 0.1.0 | Now |
|---|---|
| `.bulk: Capacitor { .count &= 1..8 }` and `.bulk.count * .bulk.effective_capacitance >= 60uF` | `.bulk: CapacitorBank` (import `std::parts::passive::CapacitorBank`) and `.bulk.total_effective_capacitance >= 60uF`; `.count` is chosen from 1 to 8 unless narrowed |
| a number you know, written out one by one | `.c: 3 x Capacitor { ... }`, the members `.c[0]`, `.c[1]` and `.c[2]` (ADR 0119); writing them out still works |

The capacitors of a bank have the paths `bulk[0]`, `bulk[1]` and so on.

### A layout file holds no keepout of its own (ADR 0048)

```text
error: ... is stated whole here (it gives `size`): a keepout of its own is a requirement, and it goes in the physical file (ADR 0048). Remove the entry and write `.k: Keepout { ... }` in `physical for Board { }` of `board.physical.nsm`
```

| 0.1.0 | Now |
|---|---|
| `[Board.keepouts.drawn1]` with `size`, `layers`, `tracks`, ... in `<stem>.pcb.toml` (a keepout an earlier editor drew) | the `Keepout` member the error writes out, in `physical for Board { ... }` of `<stem>.physical.nsm`; the layout file's entry, if any, gives only `at` |

### What changed with no error

These change what `fab` makes or what the checks find, without an error in the source:

- **Vias.** The via the router draws is the process's offer, 0.2 mm in 0.45 mm on JLCPCB (it was 0.15 mm in 0.51 mm). `.process.via_drill` and `.process.via_diameter` state another. A footprint that breaks a rule of JLCPCB's capabilities page now fails the design rules check.
- **Tracks** bend by 45 degrees only, and the design rules check refuses a right or acute corner.
- **Checks.** A chain from a logic pin, or between two rails, sets its current before the pick and is held to the pin's test current (ADR 0127); a board whose window is above it is now an error. The DC analysis may find a stated current or voltage inconsistent with the circuit around it.
- **Stackups.** A multilayer process names its build-up, `.process.stackup.build` or `.process.stackup.thickness`, and says what each inner layer is (`.process.inner1.net &= "GND"` for a plane, `.use &= "signal"` for a signal layer, ADR 0111); `Stackup`'s `prepreg` and `core` and the `Plane` interface are gone.
- **Picks.** New catalog rows and checks may move a pick: `netsmith project lock --check` says which. A new built-in row of a part a project's catalog has is an error ("a part is in a catalog once"): remove the project's row, then `netsmith project lock --update` sets the lock's row to the built-in one (issue #1119).
