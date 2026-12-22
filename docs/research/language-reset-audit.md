# The language reset: an audit, and a proposed core

Status: a proposal for the owner, written 2026-12-21. The questions in section 5 are decided; the verdicts are not yet reviewed. Language-design choices are the owner's. Each verdict below is a recommendation, and the open questions are at the end.

On 2026-12-21 the owner decided to rebuild netsmith for quality, starting with the language:

- **Spec first, then rebuild.** A short, complete spec, one page per construct, is reviewed construct by construct. Then the parser and checker are rebuilt against it, the examples are ported, and the ADRs it replaces are retired.
- **Circuit knowledge moves into std, written in netsmith.** The core language stays small and generic.
- **This document is the first step:** every construct there is today, a verdict on each, and a proposed minimal core.
- **Scope: the `.nsm` circuit language.** The physical file, the layout files, `pcb.toml`, `kicad.toml` and the design file wait for the layout and fab rebuild. Constructs that belong there are marked _later_ below, not judged.

## 1. What there is today

| What | Count |
|---|---|
| Definition kinds | 9 (`board part interface module enum generic system panel enclosure`), plus `physical for` and `layout "MPN" for` |
| Words the parser treats specially (all contextual, none reserved) | 98, plus about 50 fixed words the checker reads (`dc` kinds, roles, `#[kind]` words, `forbid` words) |
| Statement kinds (`ast::Item`) | 32 |
| Operators | 15 meaningful: `&= ?= == >= <=`, `~ ~> ?~`, `+ - * /`, unary `-`, `+/-`, `..` |
| AST node types | 78 |
| Guide | 21,800 lines, 29 chapters, 175 sections |
| ADRs | 152 (two numbers used twice; 25 still "proposed" though shipped) |
| std | 24,800 lines in 22 files, 54 % comments, about 245 definitions (110 of them fab data) |
| Rust that reads std by name | about 150 member names and about 40 type names |
| Checker and solver, non-test | about 72k lines: 44k generic machinery, 12.5k electrical core (the DC simulator, ERC, mating), 15.5k rules for particular circuits |

The core is good and has held up: members, values with units, ranges and tolerances, narrowing with `&=`, the worst-case relations, `~` and `~>`, and catalogs that the solver picks from. The examples that use only the core read well (`examples/led.nsm` is 22 lines and needs no explanation). What has grown is everything around that core.

## 2. Why it grew: six causes

### 2.1 The language could not say general things, so each case got its own syntax

The language has no way to ask about the circuit: no "the rail this part sits across", no "every part on this net", no sum over a set, no check with its own message, and no reference to the board's environment. So each rule that needed one of these became Rust with its own statement or field.

That is where most of the special words come from:

- **Statements for one case:** `sequence`, `scenario`, `direction`, `kelvin`, `shared`, `peripheral`, `lines`, `crosses`, `.variants`, `alternate`, `pads`, `support`.
- **Clause words for one case:** supply rows with `interpolated`, steps with `to`, the load suffix `at`.
- **Fields that only one name may carry:** steps over temperature work only on `max_voltage` (`check/lower.rs:916`).

### 2.2 std is a schema for Rust, not a library

ADR 0105 said "a field the checker reads by its name is on a list", and ADR 0125 turned that list of 9 names into `#[role]`. In practice Rust still reads about 150 std member names and about 40 std type names as string literals. For example, `holdup.rs`, `burst.rs`, `corners.rs`, `sequence.rs`, `charge.rs` and `radio.rs` each read a dozen fields. `sequence.rs:223` and `scenario.rs:291` match `"Inductor" | "FerriteBead" | "Fuse"` by name.

The result is that a std definition cannot be renamed, split or rewritten without changing Rust, and a user cannot write their own `Rail` or `Capacitor` that the tool understands. The rules for a buck stage, the pull-ups of an I2C bus, a chain's peak and fault current, a capacitor's bias and an environment's temperature are, in effect, part of the language.

### 2.3 One symbol, several meanings

`~` means six things:

1. The same net, between pins.
2. A whole-interface join, between interfaces of one kind.
3. A join member by member, by name, between ports of different kinds (with renames and `except`).
4. In a system, values made equal and currents balanced, with **no net**.
5. On `.mating`, a connector mate, contact N to contact N.
6. Inside `tie`, a requirement, not a join.

Many words also mean two or more things: `at` (3 meanings), `to` (4), `from`, `on`, `as`, `source`, `kind`, `route`, `within`, `round`, `case`, `physical`, `layout`, `limit`, `x`, `..`, `:`, `[ ]` and `{ }`. A bare name is looked up in about six namespaces. The full list is in section 6.

### 2.4 Several mechanisms for one job

This is against the first design rule, "one correct way".

| Job | Mechanisms today |
|---|---|
| A default | `?=`; `defaults { Kind.f ?= }` (reaches every depth, uses a path form found nowhere else); the physical file's own `defaults` (`.silk` only); `#[assembly(hand)]`; `?~` for joins. An interface's `?=` gives way across a join, other `?=` do not (ADR 0148). |
| Many of one thing | a group `4 x Kind`; a list `[Pin]` (interfaces only); a bank `#[bank]` + `#[role(count)]` (ADR 0123) |
| One exact part | `.mpn &=`; `catalog X by .mpn`; the `.variants` table with `.needs`; `alternate` |
| Who assembles a part | `#[assembly(hand)]`; `.assembly &= AssemblyMode::None`; the manifest default; a module's `.assembly_mode` |
| Two pins of a part | `~` (an alias); `?~`; `tie`; an unrowed `.x: Pin`; `bridge` |
| A part's DC physics | equations (`.drop == .current * .resistance`) **and** a `dc resistor .a .b .resistance` statement **and** `bridge .a ~> .b`: three statements for one fact, in every DC part |
| A pin's direction | pin kind; function kind `F:output`; the kind in a `lines` row; `crosses`; `direction ... when`; `peripheral ... as` |
| A choice from a list | enums (`AssemblyMode`, `Dielectric`, ...) and also text (`"top"`, `"hide"`, `"forbid"`, `"signal"`, `"core"`, `Mating.kind`, `Rail.isolated`) |
| A specific part's order codes | a catalog CSV of its own (50 of the repo's 85 CSV files hold one row, 4 hold none), `catalog X by .mpn`, `.variants`, `alternate`, and the source again in the project's offers file |
| Plus-minus | `+/-` and `±` |
| A check a board asks for | an interface joined with `~` (`HoldUp`, `TrackPath`, `DiffPair`); a statement (`shared`, `sequence`, `scenario`, `unused`); an attribute |
| A setting with `=` | "there is no `=`" (ADR 0018), yet `=` is parsed in rename maps, `anchor` and `pads` |

### 2.5 The physical and layout language lives inside the circuit language

These statements share the circuit grammar and its words, and they overlap each other:

- the eight datasheet layout guideline forms (`near`, `away`, `loop`, `keepout`, `edge`, `vias`, `route`, `kelvin`);
- `within ... of`;
- `route one_layer`;
- `soft margin`;
- `keep ... between`;
- `row`, which the guide calls sugar for `.place` equations;
- `polygon`, `case` and `enclosure`, and `anchor`.

They are _later_ (their own rebuild), but the new grammar should leave no room for them in the circuit language.

### 2.6 Drift

The docs contradict the parser and each other:

- `provides` on an interface: the parser allows it, ch 14 forbids it and then documents it.
- `A::B` types: ch 24 says they are not supported, but the parser accepts them.
- Functions: ch 07 says "only `min` and `max`", but `nominal` exists.
- `Bool`: ch 23 says "no boolean", but `Bool` exists.

The design rules and ADRs have drifted too:

- DESIGN-RULES cites ADR 0004, which ADR 0116 superseded.
- ADR numbers 0105 and 0113 are each used twice.
- 25 ADRs are "proposed" but shipped.
- Large features have only issue numbers, no ADR: peak and burst, hold-up, corners, sequence, scenario, radio, SIM, cell and charger.

A spec written from scratch fixes this by construction, so the reset should not spend effort patching it.

## 3. Verdicts, construct by construct

The verdicts are:

- **keep:** in the core as it is.
- **change:** keep, but change its meaning or syntax.
- **merge:** fold into another construct.
- **std:** becomes std, written in the language.
- **cut:** drop.
- **later:** the physical and layout rebuild.

### Definitions

| Construct | Verdict | Why |
|---|---|---|
| `part` | keep | The physical component |
| `interface` | keep | The typed bundle; also the type of a port |
| `module` | keep | The reusable circuit |
| `board` | keep | One PCB |
| `system` | keep | Boards and the ports that meet |
| `enum` | change | Let a variant carry values (`Dielectric::X7R` has a temperature range), so data that Rust hard-codes today (`CLASS_RANGES`, the SIM classes) moves to std |
| `generic` | merge? | A contract that providers meet, chosen by the solver. Question 1: a kind of its own, or an `interface` that a `part` or `module` `provides` |
| `provides`, type parameters `<Ic: BuckIc>` | keep | How a part stands for a contract; how a module takes a part |
| `panel` | later | Board-house panelization, not a circuit |
| `enclosure`, `case`, `physical for`, `layout "MPN" for` | later | Physical |

### Members, values and relations

| Construct | Verdict | Why |
|---|---|---|
| `.m: Type`, a body `{ }`, paths, outward paths | keep | The core |
| Built-in part members (17: `.assembly .designator .mpn .height .place .silk ...`) | change | Declare them in std on a base that every part has, not in `checker.rs`. Most are physical (_later_) |
| Group `4 x Kind`, index `[i]` | keep | The one form for "many of one thing" |
| List `[Pin]` | merge | A group whose count is open |
| Bank `#[bank]` + `#[role(count)]` | merge | A group whose count the solver picks (`n x Capacitor` with `n` a range). `CapacitorBank` then stops repeating `Capacitor`'s 13 fields |
| Values: numbers with units, `degC`, ranges, open ranges, tolerances, arithmetic | keep | The core |
| `±` | cut | One spelling, `+/-` |
| Text where an enum exists (`"top"`, `"hide"`, `"forbid"`, ...) | cut | An enum each |
| `Bool` with bare lowercase `true`/`false` | change | A plain enum, or literals that are part of the language. No exception |
| `min`, `max`, `nominal` | keep | They become the first built-in functions (see 4.3) |
| Steps over temperature `5.5V to 70degC, ...` | change | A curve value any field may have, evaluated at the board's environment, not only `max_voltage` |
| Supply rows `... at 1.1V..1.95V interpolated`, load suffix `at 2mA` | change | Both are "a value as a function of another". Same mechanism as steps |
| `&=` narrow | keep | The core |
| `==`, `<=`, `>=` | keep | Relations that hold in the worst case. `==` remains the way a field with no range takes a value |
| `&=` with a field on its right | change | `&=` takes a constant; a relation to a field is `==` |
| `?=` default | keep | The one default. It gives way to any `&=`, the same rule everywhere, across a join too (ADR 0148 for all, not only interfaces) |
| `defaults { Kind.f ?= v }` | cut | Decided (question 3): `?=` is the only default |
| `#[assembly(hand)]` | merge | `.assembly ?= AssemblyMode::Hand` in the part |
| `optional` member | keep | A value that may stay open. Its other three uses are renamed or go (pin rows: `may_float`, or the pin kind; catalog columns: say it in the catalog statement once) |
| `required` in pin and `lines` rows | change | A pin must be joined unless marked: make it the default, and drop the word |
| `unused` | keep | A board says a function or port is used by nothing |
| `=` in rename maps, `anchor`, `pads` | cut | No `=` anywhere |

### Connections

| Construct | Verdict | Why |
|---|---|---|
| `~` between pins | keep | One net |
| `~` between interfaces of one kind | keep | Member by member, by name, values made equal |
| `~` between ports of different kinds, with renames and `except` | change | Keep the join by name. Write the renames with the same operator they mean (`{ .gpio4 ~ .io4 }`), not `=` |
| `~` in a system (no net) | question 2 | It does not make a net, so either `~` means "join" everywhere and "net" is what it makes on one board, or a system uses a word of its own |
| `~` on `.mating` | merge | A mate is a system join between two connectors' ports |
| `~>` chain | keep | It says series, and the chain's current, in one line |
| `?~` default join | merge | A default join is `?=` on a pin's net, or it goes |
| `tie` | change | A requirement that two pins share a net is a check (4.2), not a join form |
| `bridge`, `dc <kind> ...` | merge | One statement of a part's two-terminal DC behaviour, from which the equations, the bridge and the DC model all follow. Each DC part states its physics once |
| Inline group in a chain `~> 2 x Capacitor ~>` | keep | Falls out of groups and chains |

### Part tables

| Construct | Verdict | Why |
|---|---|---|
| `catalog name { columns }`, `optional` columns | change | Only for a family the solver picks from many rows (resistors, capacitors, LEDs). Decided (question 7) |
| `catalog X by .mpn` (a catalog for one specific part) | merge | Into the part's own table of order codes (question 7) |
| `pins "PKG" { rows }`, pin kinds, `abs_min`/`abs_max` | keep | The datasheet's pin table. Absolute limits only in the row (ADR 0126 for all, including `Lt8641`) |
| Functions `fn ... class ... of`, `peripheral ... on ... as`, `shared ... limit` | change | Pin muxing is real and needed, but it uses 7 words of its own. Give it one table form, with direction stated once, by the function |
| `lines` (bus roles) | keep | Already data-driven. Add `open_drain` lines, so "an open-drain line needs a pull-up" is one generic rule, not an I2C rule |
| `direction ... when ... high` | std | A check of the translator's own, once the language can say it |
| `.variants { }`, `.needs` | merge | The part's table of order codes, with features as columns (question 7) |
| `alternate` | merge | Another order code on the same footprint is a row of the same table (question 7) |
| `support { }` | keep | The application circuit that comes with a part |
| `pads "PKG"`, `layout { }` guidelines | later | Physical |

### Board-only statements and the checks a board asks for

| Construct | Verdict | Why |
|---|---|---|
| `sequence { }` | std | A power-up order is a check. Its timing engine can stay in Rust, behind a query |
| `scenario { }` | std | Same, for reverse current |
| `HoldUp`, `TrackPath`, `DiffPair`, `LengthGroup`, `TrackImpedance` joined with `~` | change | All checks a board asks for take one shape (question 4) |
| Attributes `#[kind]`, `#[role]`, `#[series]`, `#[value]` | change | One rule: everything Rust reads about a std definition is declared by an attribute on it. No name is read by its spelling. `#[pair(.p, .n)]` and `#[shared_by_join]` (or its opposite) join them, replacing name tables in `features.rs` and `model.rs` |

## 4. A proposed core

This is the smallest language that keeps what works, says each thing once, and lets std hold the circuit knowledge. It is a sketch to react to, not a spec.

### 4.1 What stays the same

- The six definitions (section 3), members, groups, values with units and ranges, `&=`, `==`, `<=`, `>=`, `?=`, `optional`, `~`, `~>` and imports.
- Catalogs and pin tables.
- A user who writes `led.nsm` today writes the same 22 lines.

### 4.2 One new statement: a check with a message

```nsm
check .float_voltage within .cell.float_voltage
    else error "{.float_voltage} charges past the cell's {.cell.float_voltage}"
```

- A relation already holds or fails in the worst case. `check` adds what a domain rule in Rust exists to add: a severity (`error`, `warning`, `note`) and a message that speaks the circuit's language.
- A check that reads an `optional` value nobody stated is reported as "not evaluated", never as a pass.
- About half of the 15.5k lines of circuit rules in Rust are messages.
- `tie`, the soldering rule, the environment rules, the bus clock wording and the charger, SIM and radio rules become checks in std.

### 4.3 Questions about the circuit: built-in functions

Rust keeps the graph and answers the questions; std writes the rule.

| Function | Answers |
|---|---|
| `rail_across(.a, .b)` | The rail whose `pos` and `neg` are on these two pins' nets |
| `chain_start()` | The rail the `~>` chain this part is in starts on |
| `parts_on(net)`, `pins_on(net)` | What is on a net, filtered by `provides`, `#[kind]` or a role |
| `bus_ends(.bus)`, `bus_ends(.bus, Role)` | The ends of a bus, across connectors and mates |
| `sum`, `count`, `all`, `any`, `min`, `max` over a set; `for x in S { relations }` | Aggregates |
| `board` | The board a part is on: `board.environment.temperature` |
| `ln`, `exp`, `sqrt`, `abs` | Math the formulas need |

With these, the rules move out of Rust:

```nsm
generic Capacitor {                                   // replaces #[role(bias)] and connect.rs's bias rule
    .bias == rail_across(.a, .b).voltage
    .bias <= .max_voltage                             // a bare capacitor is rated for its rail, at last
}

module I2cPullups {                                   // replaces connect.rs's bus figures, about 240 lines
    .bus_capacitance == sum(e.capacitance for e in bus_ends(.bus)) + .trace_capacitance
    for e in bus_ends(.bus) { .resistance >= (.supply.voltage - e.levels.vol) / e.sink_current }
}

part base {                                           // replaces environment.rs, about 1000 lines over three crates
    check board.environment.temperature within .temp_min .. .temp_max
        else error "{self} is rated {.temp_min}..{.temp_max}, the board is {board.environment.temperature}"
}
```

These rules move:

- bias, peak, clamp and the chain's peak, reverse peak and fault current;
- the Zener shift;
- the environment range and qualification;
- the dielectric ranges (as enum data);
- the I2C figures;
- the charger against its cell;
- the SIM classes;
- burst loads;
- soldering against assembly.

### 4.4 What stays in Rust, and why

- **The solver:** interval propagation, search, the catalog picker and the pick lock.
- **The DC network analysis with its device models** (resistor, diode, nmos, pmos, linear regulator, switching regulator, source, load switch), like SPICE primitives. std gives their operands by a role or the DC statement, never by a field name.
- **ERC on pin kinds and bus `lines`.**
- **Graph engines behind a query:** the net's high and its range (`high_of(net)`, `voltage(net, ground)`), and the timing of a power-up order and a reverse-current scenario. std states the per-part numbers and the rule; Rust does the walk.
- **Everything on geometry** (_later_).

So the line between language and library is: **Rust knows electricity and graphs, std knows parts and circuits.** No Rust names a std definition or member by its spelling.

### 4.5 Cut from the circuit language

- `tie` (a check).
- `?~`.
- `bridge`, `dc` and the duplicate equations (one DC statement per part).
- The bank and the list (groups).
- `.variants` and `alternate` (the catalog).
- `direction`, `sequence` and `scenario` as statements (std checks).
- `#[assembly]`, `±` and text values that should be enums.
- Every use of `=`.
- About 60 of the 98 special words go with them. The physical and layout statements leave with the _later_ files.

### 4.6 How it gets built

1. **The spec**, one short page per construct, in the order of section 3. Each page is reviewed with the owner before the next. Each says what the construct means, its syntax, one example and its rules. Target: under 3,000 lines for the whole spec, against 21,800 today.
2. **A std rewrite against the spec** comes second, not last. The spec is proven by writing `Rail`, `Capacitor`, `Buck`, `I2cPullups` and the environment in it. A rule that cannot be written shows a gap in the spec.
3. **The parser and checker are rebuilt** against the spec, and the examples are ported. Each ADR the spec replaces is marked superseded by the spec page.

## 5. Questions for the owner

Decided 2026-12-21: 1 merge `generic` into `interface` (reversed on 2026-12-21 while writing spec page 06: `generic` stays its own kind, so a member of a generic type is picked and `interface` means only a bundle); 2 keep `~`, a net is what a join makes on one board; 5 option (b), conditionals and user functions as well as `check`, queries and aggregates; 6 a clean break; 3 cut board-wide defaults per kind, so `?=` is the only default; 4 a board check is a `check` that calls std functions, with an std module only where the check carries values of its own.

1. **`generic`: a definition kind of its own, or an `interface` that parts and modules `provide`?** Recommended: merge. An interface already is a typed contract, `provides` already says "stands for", and one less kind means one less set of rules.
2. **`~` in a system, where no net is made: the same operator, or a word of its own?** Recommended: keep `~` as "join" everywhere, and define "a net" as what a join makes on one board. A system's join is then the same join with no shared board. The alternative, a word like `mates`, makes the difference visible in the source.
3. **Board-wide defaults per kind (`defaults { Capacitor.package ?= "0603" }`): keep, or cut?** Recommended: keep, as the one other default form, since boards use it (orbit), but with the same reach and give-way rule as `?=`. Cutting it makes every board repeat its house packages.
4. **One shape for "a check the board asks for": an interface joined in (`HoldUp` today), or a `check` that calls a std function?** Recommended: the `check` statement, with std modules for the checks that carry their own values (a hold-up's duration and power).
5. **How much new expression power?**
   - (a) `check` plus the queries and aggregates of 4.3.
   - (b) Also conditionals and user functions.
   - (c) Attributes only, keeping the rules in Rust.

   Recommended: (a). It moves most rules, and keeps the language declarative. Conditionals can wait until a rule needs one that `?=` and `optional` cannot say.
6. **Compatibility: does the new language read today's `.nsm`, or is it a clean break with a migration of the examples and std by hand?** Recommended: a clean break, with `docs/MIGRATING.md` and a one-off tool only for the spellings that are mechanical.

7. **Where does a specific part's order codes live?** (Raised by the owner: too many CSV files with one part in each.) Decided 2026-12-21: **in the part, in `.nsm`.** A part states its own order codes in a table in its definition: the manufacturer's number, the package, the features and the source of each row. The table replaces `catalog X by .mpn`, `.variants` and `alternate`. CSV catalogs stay only for families the solver picks from many rows. Supplier offers stay one file per project, and they say only what the supplier sells, not the source of the part again.

## 6. Source notes

The inventories behind this document were read from:

- `crates/netsmith-lang/src` (the lexer, the parser and `ast.rs`);
- `crates/netsmith-check/src`, `crates/netsmith-solve/src` and `crates/netsmith-design/src`;
- every chapter of `docs/language/`;
- `std/` and `examples/`;
- the ADR index.

The line references above are to main at `d7ffd9a6` (release 0.11.0). The 98 words the parser treats specially:

> import board system panel part interface module enum generic enclosure provides physical for layout bridge dc catalog by optional required tie unused alternate direction to when high low sequence then after scenario remove source sense peripheral on as shared limit lines single crosses pins fn class of abs_min abs_max from pads row along x y pitch anchor soft margin round keep between and polygon arc through support near away loop keepout edge vias route kelvin bridging kind within beyond at size forbid width length defaults case except one_layer any_layer interpolated, the 8 pin kinds, and `variants` after a leading dot
