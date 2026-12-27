# The checker's open questions, for the owner

The checker (`crates/netsmith-semantics`, design in `checker-design.md`) was built package by package. Where the spec was silent, each package took the recommended answer of the design's section 6, or a reading of its own. This page lists those answers so they can be confirmed or changed. Each is one change in the checker if you choose otherwise.


## Decided by the owner, 2026-12-22

These answers replace the readings below where they differ. Each still has to be made in the spec and the code.

- **An `if` whose condition has no value** leaves everything that reads its branch not evaluated. Not evaluated is not a severity. std reports a board with no environment once, as a note (`check given(board(Environment)) else note ...`). This replaces the solver's reading that such an `if` takes its `else` arm.
- **A bound is judged at each point, on `a - b`,** so an atom read on both sides cancels and `.x <= .x + 1V` holds. Page 04 4.3.1 changes.
- **A member's default fills an empty catalog cell.** An empty cell for a member that has no default and is not `optional` is an error. Page 08 4.1.4 changes.
- **Units that cannot be added are named by their quantities everywhere:** `a Capacitance and a Voltage cannot be added`. Page 01 changes.
- **An `on:` that may be either is two states.** DC takes the union of on and off, and checks are judged over both.
- **A ranged absolute limit is judged at its strict end.**
- **Page 07's `Probe` is fixed:** it gains `.out: Rail` and `.u.vout ~ .out`.
- **A part with no order codes may state `.package` itself,** naming one of its pin tables' packages. Page 07 4.2.2 adds the rule.
- **Only a part offers pins:** an offer in a module is its own error, `only a part offers pins`. Page 07b adds the row.
- **A member that takes an offer may not be joined to a pin of its own part.** That is `07b-line-joined`; the way to choose its pin is `.status on .u.pa0`.
- **A literal index on the left of a relation is allowed** (`.u.serial[0].tx.pin &= .u.pa9`). A computed index is still refused. This reverses Q9 below.
- **`Environment` stays in std.** The elaborator's message for two environments on one board is enough.
- **A provider's pin row with no limit inherits the generic's limit.** A row that states a limit must meet or tighten it.
- **A system may join two whole boards** when every pair the join makes is a port pair. A port with no partner is an error.
- **Providers are ranked** by the lock first, then the project's preferred list, then the program's order.
- **Two checks with one name in a part,** from two generics it provides, are an error on the part.
- **Two unjoined nets with one name on a board** are an error: `two nets are named GND: .a.neg's and .b.neg's; join them or rename one`.
- **The messages the spec gives no text for** are to be collected on one page, each with its rule and an example input, for the owner to mark. The rest then go into the spec's rules tables.
  The page is `messages-for-review.md` (2026-12-27): 304 messages, each with its rule, an input and what the build prints.
- **Every other reading on this page is accepted.** Each becomes a rule in its spec page.
- **ADR 0150 is accepted.**

### Decided while making the decisions

The owner decided the first two. The rest were taken while doing the work, on the owner's instruction to decide and log for a review at the end. Each was taken as the reading that is sound under ADR 0150 and fits the spec.

- **A literal index into a group of parts stays refused.** A group of parts is one pick, so the way to vary one element is a member of its own.
- **Every board provides std's generic `Board` without saying so,** as every part provides `Part`. std's board-wide checks live there, and the solver's rule that a check reading only `board(...)` belongs to the board is removed.
- **An enum member nobody states (not `optional`) is every variant,** and an `if` or `match` that may take several arms gives the hull of those arms. Only a condition with no value at all leaves its branch not evaluated. A check whose whole condition is `a == b`, with one side a member that may be several variants, is not evaluated, with the reason ``.g` may be Grade::Low or Grade::High` (awaiting review).
- **A `Bool` nobody states** stays unstated, with no value. The decision above names enums only, though page 03 calls an unstated `Bool` either value.
- **A line is put on a pin with `.status.pin &= .u.pa0`.** `.status on .u.pa0` does not parse in a board.
- **The fixture boards state an environment.** One test board keeps none, to test the note.
- **No catalog row gives an end-of-life figure,** so every capacitor is judged as losing nothing at end of life, with std's note. The fixture bucks pick the same banks new and at end of life.

Gaps that are still open:
- A bootstrap capacitor's bias has no DC value, so its effective capacitance is the whole curve's range.
- A member like `.r.current` keeps its base value in a case (page 14 4.1.4), even when the case leaves an `on:` either.

## The design's 23 questions

Each was answered as `checker-design.md` section 6 recommends. These are the ones that shape the language most:

1. **Dotted paths in a declaration's block** (Q1): `.x` means the new member, and the outer one is written bare (`supply.voltage`). Page 02's `.bulk` example was changed to match.
2. **A `K` literal is a difference** (Q5): `Temperature` is written in `degC`. `.temp_max &= 10K` is refused, and so is a `Number` tolerance on a temperature.
3. **An index on the left of a relation is refused** (Q9), which means a group offer's lines (`.u.serial[0].tx.pin &= ...`) cannot be narrowed at all.
4. **Generics get the part built-ins and `Part`'s members** (Q13). A generic may narrow one of them only when every provider is a part.
5. **Conditions on joins and declarations** (Q18) may not read a DC operand, an order or catalog column, a pin's `.current`, the left of an `==`, anything through a generic-typed member, or `voltage`/`up_at`/`time_at`/`connected`.
6. **Inline chain groups** (Q19): named after their type and the paths of both ends, `.v.pos ~> 2 x Capacitor ~> .v.neg` declares `.capacitor_v_pos_v_neg`. The full paths keep two rails' decouplings apart.
7. **Messages the spec doesn't give** (Q22): written in the spec's style. Each test file's header lists its own, awaiting review.

## Readings the packages chose

### Values and types

- **The spec contradicts itself in two places.** The checker follows page 03 in both:
  - **`AssemblyMode`'s order:** page 03's message lists `Fab, Hand, None, Consigned`, while page 12 declares `Fab, Consigned, Hand, None`. The checker lists the variants in the order they are declared.
  - **Backticks:** page 12's "wrong kind of value" message has no backticks around `PartKind::Capacitor`, while page 03's has them.
- **Two wordings for one error:** page 01 says `cannot add V and A`, page 10 says `a Capacitance and a Voltage cannot be added`. Constants use page 01's, and anything that reads a member uses page 10's. Choose one.
- **`a else b` of two types** is refused, except when one side is Text; then the result is Text (env.nsm's `{.qualification else "not stated"}`).
- **A prefix in a type's unit expression** (`mV/s`) is refused.

### Optional values

- **What counts as handling an optional member:**
  - the `else` arm of `if not given(.x)`;
  - `if given(.x) then .x else ...`;
  - an aggregate filtered by `given(...)`.
- **`given(.reg.en)` in a join's condition** reads `.reg.en`. So when `.reg.en` is reached through a generic member, the condition is refused.

### Sets and questions

- **Sets:**
  - **`Part`:** sets do not count `Part` as a generic the elements share; otherwise page 10's own `{.r1, .c1}` example would pass.
  - **Offers:** a set of offers of different interfaces (page 07b's `{.uart0, .twim0}`) is accepted.
- **`chain_start` in a generic** is reported at each provider part that has no DC statement.

### Catalogs

- **An empty catalog cell for a member with a default** is an error. Page 08 4.1.4 allows an empty cell only for an `optional` member, but page 11 and `passive.nsm` say `.bias_ratio ?= 1` is "for rows that publish none". Should a default fill an empty cell?

### Systems, cycles and boards

- **Two environments on one board** is not checked. It needs `Environment` as a language item, beside `Part` and `Mating`.
- **A cycle through a generic** is refused (`M contains itself (M > G > M)`), counting a generic as containing each of its providers.
- **A pin of the board itself** is not a port for a system (06 4.6.4 says interfaces only).

### Cases

- **A case under an `if` or `match` in a board** is refused (`14-case-in-branch`).

### Pin functions

- **Interface lines** are the interface's pins, recursively, leaving out optional pins.

### Added by the integration pass

- **A group line can be given pins:** `.data on .pa0, .pa2, .pa5, .pa6` puts its elements on those pins.
- **A member that takes an offer, joined to its own part's pin** (`.status ~ .u.pa0` after `.status: .u.gpio`), is not reported as `07b-line-joined`. Should it be?
- **New messages:**
  - `support` that is not at the top of a part's body (`06-support-not-at-top`)
  - a case narrowing a line's `.pin` (`14-case-narrows-pin`)

## From the spec examples

No example is left awaiting the owner: each block that is not clean is a snippet, names a std definition the proof lacks, or was fixed (`tests/spec_examples.rs`). Two readings came up on the way:

- **A part with pin tables per package and no order codes.** 07 4.2.2 says the order codes give `.package`, so `07-package-unset` fires on a part with no `order` (07b's `Zmcu` had none; it now has one row). Page 12 lets a part with no order code state `.mpn` itself. May it state `.package &= "QFN-32"` itself too?
- **An offer in a module.** It is reported as a pool no row names (`07b-pool`), as no rule says only a part offers. Should it be `only a part offers pins`, like `07-pins-outside-part`?

### From the second review's fixes

- **Joining two whole boards:** a system's `.a ~ .b` is allowed when every pair it makes is a port pair. The stricter reading of 06 4.7.2 refuses any join of whole boards.
- **Generics that provide generics:** 06 4.4.1 lists only part, module and interface as providers. But 06 §3 and 4.6.1 need `.process: TwoLayer`, a generic, to provide `Process`. Generics may provide; boards and systems may not.
- **A generic holding a generic:** a generic may hold a generic member that has only values (a process). One with pins is refused.
- **A provider's pin row with no limit,** where the generic gives one, is refused (07 4.1.6, "meet or tighten", read literally). An earlier package read it as keeping the generic's limit.
- **One check name from two generics:** a part that provides two generics, each with a check named `margin`, is not reported.
- **Open-end messages:** an open end in a curve point names the point (`01-open-end`), since there is no member to name.
- **Unknown DC elements:** only the parser reports them now, and its message has no "did you mean". The suggestion should move into the parser.

## Elaboration (`crates/netsmith-elaborate`)

The elaboration design (`elaborate-design.md`) lists 15 open questions in its section 6, each answered as it recommends. These are the readings the packages added:

### Nets

- **An unnamed net** is named after its first part pin, in the board's order of declaration (`net-led.anode`, as page 05 4.5.4 writes it).
- **Two defaults in two files** are named with their files: `at proof/sources.nsm line 49 and src/t.nsm line 5`.
- **Two separate nets with one name** (two `GND`s on one board) are an error nowhere.

### Values and branches

- **Defaults:**
  - **An order column with a default** is `Either` before the solve (question 10: a catalog cell replaces a default, and the default stands only for rows whose cell is empty). This is the same question as the empty-cell question under Catalogs above.
  - **A default-only member** read by a statement in an undecided arm stays `Either`.
  - **A default inside an open generic** is `Pending`.
- **Messages:**
  - **Absent members:** row 8 for an `if` reads `` `.w.p` exists only when `.on`, and it is false ``.
  - **New message:** two members found by `board(T)` give `` `.a` and `.b` are both an Environment; a board has one ``.

### Choices

- **A pick that is not a provider** of its generic is refused (`06-not-a-provider`), and the key stays open.
- **The order of candidates** is the order std and the project list them. The project's preference (13 4.4.3) is the solver's.

### Systems

- **Each board keeps its own nets**; a system's join links pins and merges values, but makes no net.
- **A connector carries an interface** only when the mate pairs every one of its pins.
- **A chain in a system's body** makes nothing; the checker should refuse it.
- **In `ends`,** an interface on a connector part counts as an end.

### Fixes made to the proof while elaborating

- **The buck's grounds:** `Buck` now joins `.vout.neg ~ .vin.neg`, which `BuckConverter`'s `connected(.vin.neg, .vout.neg)` check needs.
- **The pull-ups' levels:** `I2cPullups` now joins `.bus.levels.reference ~ .supply`. Without it, their levels' rail sat on nets of its own.

### From the elaboration gate

- **Page 07's `Probe`:** the example reports `.u.vout.pos` as unjoined, because its net holds only `.u`'s own pins. The example needs `.out: Rail` and `.u.vout ~ .out`. The page is left unchanged for you to decide.
- **Page 07b's SPI chip select:** an `own` pin of an offered interface is not a line. Page 07b's SPI example works only if `.cs` is `own`, so std's `Spi` will declare it that way.
- **A new message:** a chain in a system's body is refused (`06-system-chain`).

## The solver (`crates/netsmith-resolve`)

The solver design (`resolve-design.md`) lists 16 open questions in its section 8, each answered as it recommends. Several are language choices:
- Q2: a narrowed column's cell must lie inside the narrowing.
- Q3: a guarded relation is judged pointwise.
- Q5: a board's stated rail with no source is held from outside.
- Q9: `open` takes an optional capacitance.
- Q15: a `dropout:` operand.

The packages added these readings:

- **A bound and one quantity read twice:** page 04 4.3.1 says `a <= b` holds when `a`'s highest value is at most `b`'s lowest. The solver judges it that way, on each side's range. With 01 4.1's "one quantity, the same wherever it is read", `.x <= .x + 1V` with a wide `.x` then fails, though it holds at every point. Should a bound be judged on `a - b` at each point instead?
- **Decimal literals:** they become the nearest float, which can be half an ulp narrower than the source. Page 01 allows wider, never narrower.
- **Messages awaiting review:**
  - the widening clause, `; the range was widened by 41.6667mW (it reaches at least 25mW)`;
  - `04-equal`, `04-agree` and `04-circle`;
  - the two `07b-pool-short` forms.
- **DC over ranges and cases (P6):**
  - Two messages await review:
    - ``the supply of `.reg` cannot give what it asks: at 12V in and 5A out its input falls to nothing`` (rule `07-collapse`, an error);
    - ``the DC network of `.r1` has 2 values with ranges, more than 1; state some of them, or the checks that read it are not evaluated`` (rule `07-dc-budget`, a note).
  - Four readings were the package's own:
    - an `on:` that may be either counts as on;
    - a load switch stays on in every case;
    - a regulator whose input may fall below its output gets one tracking pass: its output is 0 V up to the lower of its value and its input;
    - a net counts as on when either net of a held pair feeds it, so a divider to ground is on.
- **The judge (P9):**
  - Messages that await review:
    - ``nothing to accept: `.c.no_dcr_limit` holds``;
    - `<message>; accepted (line N): <reason>`;
    - `.c.vdd.pos can reach 6.6V from .c.vdd.neg, above its absolute maximum of 6V` (and the same for a minimum);
    - the reasons given for a check that is not evaluated;
    - the related note under a failure, `.x is 3.3V`.
  - Readings:
    - in a case, only checks that read DC are judged again;
    - a contract left open has its checks skipped (09 4.4.2);
    - a guard that reads a value not given makes the check not evaluated.
  - A gap in the elaborator: `connected(...)` inside an open contract gives `false` where it should be pending.
- **Time (P7):**
  - The reasons a time is not given are new wording that awaits review, for example ``.core` gives no soft_start, so when its output comes up is not known``.
  - Readings:
    - a pin pulled up through a resistor has no time until `open` takes a capacitance (Q9);
    - a rail held from outside the board is up at 0;
    - an enable whose node nothing else touches follows its input (14 4.2.4);
    - an enable with no `enable_threshold` counts from its net's `up_at`;
    - a missing `enable_delay` is 0;
    - the low side of a supply has no time.
- **The solver's review (fixed):** a review found seven bugs, six of which could let a design pass when it should fail. All are fixed, each with a test. The fixes added two readings and two messages:
  - readings:
    - a relation that reads a circle member which has not settled fails widened;
    - a DC end that the solves give as exactly 0 is exactly 0;
  - messages, awaiting review:
    - ``these equations share no value inside their narrowings: `.a` (line 4) and `.b` (line 5)`` (`04-circle`);
    - ``the accept of `.c.margin` is not settled: its guard may be true or false, so it accepts nothing`` (`09-accept-not-settled`, a warning).
  - Left as they are, for the owner:
    - a source whose `on:` may be either counts as on, so its off state is never analysed;
    - a ranged absolute limit is judged at its lenient end.
- **The value search (P8):**
  - Messages that await review:
    - the part of S4 and S6 after the spec's prefix: `the nearest, X, fails because …; Y fails because …`;
    - the form for a row the filter refuses: `.u.vout.voltage is 3.234V..3.366V in this row, and the board states 2.5V`;
    - `04-unlimited`, `04-picked-unevaluated`, `08-search-stopped` (`the search stopped after N tries, and left ... with no row`, an error since 2026-12-25) and `02-open-count`.
  - Readings:
    - the count with the fewest values is chosen first (Q6);
    - an open count stops at 64, with a note (Q13);
    - rows are ranked by class and file only (Q10);
    - a case's error checks do not refuse picks yet (Q7 says at the leaf);
    - lines get no "next matching" yet.
- **Providers and the lock (P10):**
  - Messages that await review:
    - S3's text after its prefix, which follows the search's listing: "every provider fails because …", " with .reg.x: Foo", "its elaboration fails: …";
    - the lock notes (`13-lock-moved`): ``the lock's GaugeA for `.g` no longer works; picked GaugeB``, ``the lock's GONE-1 for `.led` no longer fits; picked KT-0603R``, ``the lock's pin `.u.p9` for `.a` is no longer allowed; put it on `.u.p0` ``;
    - the lock file's format.
  - Readings:
    - the project's preferred list does not rank providers; only the lock does, then the program's order;
    - a provider whose elaboration fails ranks after every static failure;
    - a failure at an independent key below a candidate counts as that candidate's failure.
  - A correction to the design: `buck_open` at 12 V picks `Buck<Zbuck2>`, not `Buck<Zbuck>` as the design expected. Zbuck has an EN pin that `buck_open` never joins, so that provider's elaboration fails, which is right.
- **The DC sign fix (P8b):**
  - **Needs your decision: an `if` whose condition is not given takes its `else` arm.** On a board with no environment, `board(Environment).life == Life::End` is not given. Before this reading, every effective capacitance was then not given too, and a bank's sum came out as 0 F. With it, a capacitor is judged as new. The other reading, closer to ADR 0150, would leave everything that reads such a branch not evaluated.
  - A number cell read as a curve (a `.bias_ratio` of 1) is the same value at every x.
  - When the rails' shares of one pin's current do not add up, the message is the `04-agree` wording, named after the first pin.
  - Fixture changes:
    - BuckTps's output went from ±3 % to ±5 %, because the TPS54202's reference alone is ±2.5 %;
    - page 07's Probe with `.out` joined joins `.u.sense`, which only the DFN package has, so the SOT row is no longer picked.
- **The gate (P11):**
  - Page 14's `Logger` now fails in `backup` as the page says, `in the case backup: Logger.mon.det settles at 456.043mV..840.32mV, …`. It took one fixture change: the invented `SupplyMonitor` states its supply current (5 uA to 10 uA). With no current on a power pin, the 3.3 V rail's network has no value once the regulator stops holding it, and the check was not evaluated.
  - The `04-picked-unevaluated` note is reworded, still awaiting review: ``.r` was picked while `.r.drop * .r.current <= .r.max_power` is not evaluated: a member it reads has no value``.
  - Known gaps the snapshots show, each a note and not an error:
    - `SensorNode`'s and the systems' parts draw no stated current, so most of their operating point has no value and their picks are made without the relations that read it;
    - a bootstrap capacitor's voltage (`.cboot.bias`) has no DC value in any buck.

## The design-stage seam (`crates/netsmith-realize`)

`design-seam-design.md` lists 14 open questions in its section 8. Each is taken as it recommends, on the owner's instruction to decide and log for the review at the end. The ones that shape the language or the files:
- **The crate is `netsmith-realize`.** It depends on none of the old crates.
- **The process is an input** from the caller, until the layout spec makes `Process`'s members built in.
- **`Part.kind` is the definition's name.** `declared_kind` is always set, and is `Ic` when nothing says otherwise.
- **A net name inside a group tail that stands for several nets is an error.**
- **A group of one keeps its index in the path** (`caps[0]`).
- **The lock gains a table of designators.**
- **Power flow comes from the DC elements,** then from the sign of the pin's own current.
- **Rail nets are the nets of the pairs the DC analysis holds at a voltage.**
- **The stage judges nothing.** The environment and soldering rules become std checks.
- **Footprints:** the KiCad exporter maps `(PartKind, package)` to a footprint, then the package alone. `kicad.toml` is deleted with the old path.
- **Choosing the new path:** for now the pipeline takes it behind a hidden `--reset` flag or `NETSMITH_RESET=1`.

Taken while building the seam:
- **A rail net is a pair the board holds at a voltage.** That is a held pair, or a pair an alias makes one value with a held pair. A switching regulator's `output` is left out when another pair has its value, because that output is the switch node. So a buck's rails are GND, VIN and 3V3, as the old path listed them.
- **Passive labels print their nominal value** (`{nominal(.resistance)}`, so `68kohm` rather than `67.32kohm..68.68kohm`), as a schematic does.
- **Footprints:** the lookup is by definition name and package first, then by kind and package, then by package alone. Headers name their arrangement as KiCad's footprints do (`PinHeader_1x04_P2.54mm`).
- **Pins and currents:**
  - A pin is listed with its own current only when it carries less than its net.
  - A net where current enters from outside lists no pin currents.
  - Every bound used is the outer one.
- **Settled values:** a guarded narrowing settles as either, because evaluating its guard needs the solver's graph.
- **Pin groups:** a pin in a pin group's tail is not reached yet, so it is left out of the part.

### Taken while moving reads to declared_kind (#1780)

**One new kind, `PartKind::BuckIc` (`buck_ic`).** It is the only read that had no kind. A label, a logo, the two holes, a test point and a fiducial already had one. `BuckIc` states it in today's std (`#[kind(buck_ic)]`) and in the proof (`.kind ?= PartKind::BuckIc`), and page 12's enum lists it. The power-stage report and the switch-node note find a regulator by this kind, not by `provides` naming `BuckIc`. Every other tool treats a `BuckIc` as an `Ic` (`PartKind::is_ic`). One thing changes: the height warning ranks a buck IC with the ICs, where it used to rank it as a part with no kind. The design files of `buck_converter` and `two_buck` change only by the new `declared_kind`.

**A drilled hole's package states its plating** (`2.375mm drill` or `2.375mm plated drill`). The footprint mapping chooses the `PlatedHole` or `MountingHole` generator from the package alone, so it no longer reads the part's definition name. The unplated spelling is unchanged, and no example states a `.diameter`.

**Artwork is a kind.** `netsmith_core::is_artwork(&str)` is gone. `Part::is_artwork`, `Placed::is_artwork` and `PartKind::is_artwork` read `declared_kind` instead. This covers the callers in pcb, pipeline, kicad, view, 3d and tools.

**Not moved:** the footprint generator names in `netsmith-pcb` (`gen:MountingHole(...)`, the `MountingHole`/`TestPoint`/`Fiducial` libraries) are the names of KiCad footprints and generators, not reads of `Part::kind`. The mapping's rows (`kicad.toml`) are still keyed by the definition name until the old path's mapping is deleted. Elaboration's `BuckIc` reads (`netsmith-elaborate/src/tree.rs`) come before the design stage and are outside this issue.

### Taken while building the reset road (#1781)

- **The process is `TwoLayer` by default, and the caller may give another.** `reset::Settings::default()` gives JLCPCB's two-layer process, kept as `crates/netsmith-pipeline/src/reset/two_layer.json`. A test holds it equal to the process of the three examples' committed design files. So `board build --reset` gets the process the parity test passes, with no read of an example's file.
- **The road is chosen for the whole process.** `--reset` on `board build` and `board fab` sets a switch in the pipeline (`reset::choose`), and `NETSMITH_RESET=1` sets it for the editor. `outcome_observed` checks the switch first, so `fab`, the editor and every other caller take the road with no change of their own.
- **Its std is the proof and the stages' fixtures, read from the checkout.** The road reads the set that `netsmith-realize`'s tests check against: `proof`, `src` and `fx`, with their catalogs. It reads them from the checkout the binary was built in, or from `NETSMITH_RESET_STD`. The folder of the file built is a module root named after the folder, so `ports/led.nsm` is `ports::led`. The rows in the `catalogs/` folder beside that folder are added to the project's catalog file of the same family. A folder named as one of std's roots is refused.
- **The lock is the new road's, beside the source as `<stem>.lock.toml`.** `board build --reset` writes it when there is none, says when the one there differs, and refuses both cases with `--locked`. `board fab --reset` reads it and writes none. The ports' locks are committed, made from the part numbers of the examples' locks. A test holds them to those part numbers, so the command line picks what the parity test picks.
- **The ports' designs are committed beside them** (`ports/<stem>.design.json`). `scripts/check-example-designs.sh` builds each port that has a lock with `--reset` and compares. The pipeline's `reset::` test holds each file equal, byte for byte, to what the parity test realizes. A change to the stages' fixtures or the ports now runs the pipeline's tests and the `designs` job (`scripts/ci-changes`).
- **Footprints come from the package table.** The old mapping is keyed by a kind's name, so `reset::add_packages` adds a row for each part that `kicad.toml` cannot map and `netsmith_kicad::package_row` can, keyed by the definition's name and package. Export uses it, and so do `build` and `fab` for what follows: models, the placement check and the library tables. `fab --reset` builds once with no KiCad library first, to learn which rows it needs.
- **Guidelines are the judge's failing warnings.** The rule is the check's name, kept as a `'static` word once per name. An unnamed check gives `09-check` and a relation gives `04-bound`. For a system, a finding goes to the member board it is under, or to the first board when it is under none. The notes of the resolve (the env checks' `note`s) are the solver's notes, with `Cause::Other`. The design stage's notes are `Cause::Track`.
- **Sourcing:** a part is bought from the first of its row's offers that a channel takes, in the project's channel order (the default channels when it names none). The offer's class word gives the old library (`basic`, `extended`, `preferred`).
- **`Built::trace` is `Trace::Old(Box<OldTrace>)` or `Trace::Reset(ResetTrace)`.** The reset trace holds the check, the resolve, the board's root and each part's instance. A reader of the old model handles a reset board in one of three ways:
  - It skips it: the power tree, the track drops, the radio notes, the environment, the pin budget and the solved file.
  - It says that the reset road has no answer yet: a swap and the board view.
  - It reads the reset trace: the editor's part list and the board digest give each part's declaration.
- **Elaboration's per-board cache is shareable between threads** (`Mutex` and `Arc` in place of `RefCell` and `Rc`). A resolve can then travel in a `Built`, which the editor sends between threads.

### Families as generics (2026-12-24)

The owner decided that a `part` is a real thing that can be ordered, so every family is a generic and std's catalog one provider part of it (page 06 4.1 rule 0, page 08 2). Choices made while applying it:

- **The proof's families.** `Capacitor`, `Resistor` and `Inductor` are generics with every rule, default and DC statement they had; `CatalogCapacitor`, `CatalogResistor` and `CatalogInductor` hold only the pin table and the `order ... from` table. The test fixture `fx::parts::Led` has the same shape (`CatalogLed`).
- **A lone part provider is no choice.** A generic member whose generic has one provider, and that provider is a part, is that part: elaboration builds it and opens no key (`netsmith-elaborate/src/choices.rs`). So a board's passives are not trials, not in the lock's `providers`, and a row that does not fit is reported as `08-no-row`, not wrapped in `06-no-provider`. A module provider is still a choice, so the messages of `Buck<Zbuck>` stay.
- **The lock lost one entry.** `linear_regulator.lock.toml` no longer records `"stage.regulator" = "ports::parts::Xc6206p332"`, since that regulator is its generic's one part provider. Its picks and designators are the same. A lock records a provider only where there was a choice.
- **A design's `kind` is the provider's name.** It is `CatalogResistor`, and `provides` is `["Resistor"]`, as for any chosen provider (the seam's open question 4). The ports' committed design files and the realize snapshots changed only there. Parts, rows, nets and designators are the same. The parity test names it as the exception `catalog provider kind`.
- **The mapping reads `provides`.** `reset::add_packages` maps a part whose kind has no row as the first std generic it provides that has one, so `CatalogResistor` gets `Resistor`'s symbol and footprint. Only after that does it fall back to the package table. A test holds this for every port.
- **The ports' `Led` stays a part.** `ports::parts` is not std, so a provider of a generic defined there would list no `provides`. It would also lose the old road's `Led` kind in the mapping and the parity. It becomes a generic with the new std.
- **Two fixtures got a second provider.** `Zopen2` in elaboration's `src::parts` and `P2` in one `e06_choices` test, so that the tests of an open key still have one.
- **Open: the order of candidates.** A project's own provider of a family comes before std's catalog part when its module sorts first (`fx::t::Shunt` before `proof::passive::CatalogResistor`). Each resistor then tries the project's part first. Nothing pins std's part as the first candidate yet.
- **Open: the S3 message hides the row failure.** With two providers, a failure of the whole board (an LED with no row that fits) is reported under the first open key, as `no provider of Resistor works for .r1: ...`. Only a lone provider avoids it.

## New std, step 1 (2026-12-24)

Porting steps 1 to 3 of `docs/research/std-interface-proposal.md` section 3 (`std::env`, `std::sources`, `std::parts::passive`). Choices made:

- **The folder is `std-next/`,** loaded by the reset road as the module root `std`, with `std-next/catalogs/` as std's catalogs (`reset::std_set`); `NETSMITH_RESET_STD` still names the checkout. It becomes `std/` at the switch, and its catalogs replace `data/jlcpcb/catalog/`.
- **The reset road reads only the new std.** The proof stays the spec examples' std, and the stages' fixtures stay their own tests'; neither is the road's any more.
- **`LangItems::std()`** finds `Part` and `Board` in `std::env` and `Mating` in `std::parts::connector`, which is not written yet and so is not found.
- **The ports build on the new std.** `Header1x2`, `LinearRegulator` and `Logic` stay in `ports::parts` until steps 8, 6 and 5 write them; `ports::parts::Led` is gone for std's `Led`.
- **netsmith-realize's tests read two sets:** the fixtures (proof, `src`, `fx`) and the new std with the ports, chosen by the module's root (`set_of`). The inline tests that used the ports' parts moved to the second.
- **`tests/fixtures/catalogs` of netsmith-realize is gone.** std's catalogs have its two rows, and the reset road would have read them as project rows twice.
- **The linear regulator port has no environment,** as its example has none: effective capacitance is now judged on a board with none.
- **The catalogs are today's rows in page 08's format:** the order's columns, `Part`'s `temp_min` and `temp_max` (and `qualification` where today's file has it), then `source`, `lcsc` and `lcsc_class`. Height, label, price, stock and notes are left out. A test holds each row to today's file.
- **A row's manufacturer is the brand its notes name,** cut before a parenthesis (`UNI-ROYAL`, `FH`), as the fixtures' rows write it. Today's files have no manufacturer column.
- **Temperatures are written in degC:** a `K` literal is a temperature difference (open question 5), so `218.15K` is `-55degC`.
- **A derating is a curve:** `derate capacitance by bias: 0:1 2.5:0.99` is `linear { 0V: 1, 2.5V: 0.99 }`, and an empty one an empty cell.
- **A capacitor row with no bias curve keeps no capacitance that can be counted on.** `.bias_ratio` is `optional` and read as `else 0`, so a design that asks for effective capacitance never picks the row, as today. The proof's `?= 1` would count it whole.
- **A board with no environment is judged new,** `board(Environment).life else Life::New`, as today. The proof left effective capacitance not evaluated there.
- **The dielectric's range is a default written bare into the optional `.temp_min`** (page 04 allows it). Written inside `if given(.dielectric)`, resolve did not apply it.
- **`no_temperature_range` is a note only on a board with an environment,** as today's finding was. A board with none gets `Board`'s one note.
- **A part that states no qualification counts as `Qualification::None`,** so an AEC board refuses it, as today. The proof's check was not evaluated there.
- **The margins are named warnings:** `Capacitor.voltage_margin` (1.5 times) and `Resistor.power_margin` (one half). They cite page 09 4.2.2 and the owner's choice 5, since no maker's document for either factor has been read.
- **Errors are datasheet limits and physics only:** ratings, temperature ranges, a supercapacitor's polarity and soldering. The AEC check stays an error, as today's refusal was.
- **Ratings are on `abs(.current)`** for `Inductor`, `FerriteBead`, `Fuse` and `Switch`, since current the other way heats the same; today's were one-sided.
- **`Inductor` keeps today's `.current <= .saturation_current`** and its `rms_current` column, which the proof left out.
- **`Led` drops `.current >= 0mA`,** which its DC diode states (`07-dc-equation`). Its label is the built-in `{.mpn}`, as today's catalog label is the part number. `.max_forward_current` is optional, held by an error check.
- **Pin names are today's** (`A` and `B`), so the parity exception `resistor datasheet names` is gone.
- **`Switch` is a generic in `std::parts::passive`,** where today's part is, with no provider. `Soldering` sits beside `Supercap`, whose checks hold the assembly rule.
- **`NtcThermistor` and `Switch` have no std provider.** `Supercap` and `Cell` have catalog providers with header-only files, so a project can add rows.
- **`Reverse` and `ReversePath` are cut** (page 14). The track and pair interfaces wait for the layout spec.
- **`Rail.rms_current` keeps today's rule as relations:** never above the current, or above the peak for an end that bursts. `.isolated` is `Text ?= "none"`.
- **CI:** a change to `std-next/` runs netsmith-realize's and the pipeline's tests and the `designs` job (`scripts/ci-changes`). A change to the stages' fixtures no longer runs the pipeline's.
- **The linter does not read the new std:** netsmith-lint reads the old language. The checker holds std clean instead (`std_next::the_new_std_checks_clean`).
- **The tests are `crates/netsmith-realize/tests/std_next.rs`:** a board for every definition, through all four stages.
- **Open: a no-row message names the rows nearest by value,** not the relation that fails every row (a burst's `.duty`, `.rms_current`).
- **Open: a cell of the wrong temperature kind** reads "`.temp_min` holds K, but `218.15K` is K".
- **Open: an environment that leaves `.life` judges every capacitor at the end of life too,** so each std row (none states an end-of-life figure) gives a `no_end_of_life` note.

## New std, step 5 (2026-12-24)

Porting step 5 of `docs/research/std-interface-proposal.md` section 3 (`std::logic`, `std::bus`). Choices made:

- **The files are `std-next/logic.nsm` and `std-next/bus.nsm`.** The loader reads the folder, so no module is registered. `Levels` and `Logic` are in `std::logic`; the buses, their roles, the pull-ups and the CAN termination are in `std::bus`.
- **`Levels`' and `Logic`'s levels are `optional`:** a part states those its datasheet gives, as today. `Logic`'s levels are `own` and its `.reference` is shared, as today: a join of two lines joins their reference rails.
- **`Logic` has page 14's check:** a line that reads its level settles where it reads one, `voltage(.line, .reference.neg) <= .vil or ... >= .vih`. Each driver is low or high at its own supply, so it judges the driver's supply, not its `voh` (see GAPS.md).
- **`Levels.swing` gives the unloaded levels as defaults,** `.voh ?= max(.swing)` and `.vol ?= min(.swing)`, as ADR 0081's amendment 1 does.
- **`Levels.reference.current &= 0A` is cut, and so is `PullDown`'s.** In the reset a bundle's pins are the pins of the parts behind it (page 12 4.2.4), so a reference joined to a part's supply carries that supply's current, and the narrowing contradicted it. Today's narrowing kept the reference from adding an unknown to its net's balance, which the reset's pin currents do not have.
- **`Rail` lost `.neg.current == -.current`** (`std-next/sources.nsm`). Page 12 4.2.5 makes a module's port the sum of the part pins on its net inside the module. A pull-up's `supply` gives current through `pos` and none returns through its `neg` inside the module, since the current returns through the line. So the equation refused every pull-up whose line was driven low. What returns through `neg` is now Kirchhoff's law's. No other test changed, and the ports' designs are the same. Page 12's example `Rail` and the proof's `sources.nsm` still write the equation, and I left them alone: removing it from the proof moves the elaborate and resolve snapshots of ten fixtures and trips `s_search::its_rules_are_quiet_on_the_fixtures`. **Decided (2026-12-24):** the spec's example follows std-next when the proof's fixtures move onto std-next, with those snapshots re-blessed and reviewed in that change. It is not an owner question, since it is std's content, not syntax.
- **Roles are `own optional`, and narrow `.kind` in a `match`** (page 12, the proof's `I2c`). An end with no role, such as a connector or the pull-ups, keeps its rows' kinds. The role's narrowing replaces a row's kind, as elaboration's effective kind reads it, so today's `bus role` finding (a row against its role) is gone (GAPS.md).
- **`Uart` has a role, `UartRole::Dte` or `Dce`** (page 07b's example, resolve's `fx::bus`): a DTE sends on `tx`, a DCE reads it. `~` pairs by name, so a DTE joins a DCE line by line, and two DTEs (a microcontroller and a USB bridge) are joined pin by pin. Today `~` crossed them (`crosses`).
- **`Spi`'s and `Qspi`'s `cs` are `own`** (page 07b 4.1.2: each end has its own select), so `~` no longer joins a select; the board joins each slave's to a pin of the master. Today `~` joined it.
- **I2C's lines are open drain for both roles,** as the proof's, not today's `bidirectional`: the reset's DC analysis drives a `bidirectional` pin rail to rail (page 07 4.2.8), so two ends would fight. SIM's `io` is open drain for the same reason. An SPI slave's MISO is `tri_state`, high impedance while not selected.
- **Required lines are checks:** an SPI slave's `miso` and `cs`, a QSPI slave's `cs` and an SWD target's `reset` (`check given(.miso) else error ...`). Today's optional lines are `optional` pins.
- **An optional pin of an interface may have no row.** `netsmith-semantics` no longer refuses it (`07-not-alias`), and `netsmith-elaborate` makes it not given in a part that neither lists it nor joins it (`tree.rs`), as it did for a part's own optional pin. A whole join then leaves the other end's pin unjoined, which is refused when it must be joined (a DCE's `rts` input with a DTE that has no flow control), as today.
- **`I2cPullups` keeps today's rules where the proof differs:**
  - the bus capacitance is not worked out with no estimate of the traces;
  - an end that states no capacitance leaves it not given (the proof counted it as 10 pF);
  - `.bus_capacitance` is a default, so a board may state its own figure;
  - a board may state `.sink_current` and `.low_level`;
  - an end with no sink current is the named note `no_sink_current` when another end states one;
  - `.package` ties both resistors.

  From the proof it takes the rise-time limit by the bus's frequency (UM10204 table 10). It does not take the check that the pull-ups' supply is at most 0.5 V over an end's, which the pins' rows' absolute limits judge. It adds the levels of an open-drain line (ADR 0075): every end's `vih` against the pull-ups' supply, and its `vil` against the highest `vol` of the ends.
- **The pull-ups' draw models are cut:** `.line_low`, `.overdrive`, `.supply_top`, `.line_high`, `.line_top`, `.sda_low` and `.scl_low`. The DC analysis judges each state of the line's driver (page 07 4.2.8). A line no part drives has no current (GAPS.md).
- **`CanTermination` checks its resistor's rating against `.differential`.** It no longer states the resistor's current, which would contradict the analysis wherever a transceiver drives the lines.
- **A SIM end is held to a supply inside one of its classes,** each end on its own. The classes' ranges do not overlap, so a host and a card on one bus share the class the supply is in, as today's check of both asked.
- **`Spi.mode` is `optional`,** since a part that supports several modes states none.
- **The status indicator port uses `std::logic::Logic`.** `ports::parts` no longer has it. Its design file and lock are unchanged.
- **The tests are `crates/netsmith-realize/tests/std_next_bus.rs`:** a board for every definition.
- **Open: a default gives way to an error check in the pick.** `CanTermination`'s `.resistor.resistance ?= 120ohm +/- 1%` gave way, and a 510 ohm 0402 was picked when 5 V across 120 ohm was more than any 0402 could carry. The test holds the value with a check of its own. A termination's resistance should perhaps be a narrowing a board replaces, which page 04 does not have.
- **Open: a driven pin's current does not return through its part's `power` pins.** A part that states its supply's current, with an open-drain pin pulled up, is refused by Kirchhoff's law at its ground, since the current the pin sinks is not in its ground pin's. The test parts state no supply current.
- **Open: a no-row message hides the I2C rule that failed** (as step 1's open question): a pull-up too high for the rise time or too low for a driver's sink current is reported as `no row of resistor fits .pullups.sda_pullup`, naming the rows nearest by value.

## New std, step 4 (2026-12-24)

Porting step 4 (`std::parts::diode`, `std::parts::transistor`). Choices made:

- **Every family is a generic with a `Catalog*` provider:** `Diode`, `Schottky`, `Zener`, `Tvs`, `TvsBidirectional`, `NMosfet` and `PMosfet`. `Led` stays in `std::parts::passive`, where step 3 put it. Today's std has no bipolar transistor, so none is written.
- **The catalogs are today's seven files in page 08's format,** as in step 1. A manufacturer is the notes' text before `. JLCPCB`, cut before a parenthesis (`ST`, `MDD`); `Jiangsu Changjing Electronics Technology Co., Ltd.` stays whole. `diode` and `schottky` keep today's `qualification` column.
- **The reverse peak goes to the first part with a reverse rating:** a `Diode`, `Schottky` or `Tvs` with none of the three in `upstream`, as ADR 0091's "first part that has the field". It is read as `(chain_start(Rail).reverse_peak else 0V)`. `given()` refuses a path through a question (`04-given-member`), so `else` is the form. A rail that states none checks nothing and lists nothing, as today.
- **The fault current is the least `.limit_current` of `upstream(Fuse)`,** not the nearest fuse's. `upstream` is a set, and ADR 0091 named the least as the exact bound, which waited for `min`. The check sits in `if count(upstream(Fuse)) > 0`, so a diode with no fuse in front of it lists nothing.
- **The roles are cut:** `.supply_fault_current`, `.supply_reverse_peak`, `.bridge_voltage` and `#[role]`. The questions and `voltage()` replace them. `.bias` is always `voltage(.cathode, .anode)`, so a design can no longer state the bias of a diode across no rail (today's reverse-polarity input). `Rail.reverse_peak` covers that case.
- **The orientation rule `.bias >= -.forward_voltage` is dropped** (a gap, `std-next/GAPS.md`). Its DC element already says the same.
- **A Zener is a boundary,** with no DC statement (a gap). Its `.temperature_shift` (a `TemperatureDifference`) defaults to the environment's temperature less 25 C on every board. Today it was derived only when a board bounded `.voltage_over_temperature`. Its four datasheet columns are `optional` members, and `.voltage_over_temperature` is given when the shift and the coefficient are. So a bound on it is not evaluated for a row without a coefficient, where today's optional column refused the row (ADR 0078). Every std row states one.
- **A TVS diode is `dc open`:** below its stand-off it carries nothing. So it is in a chain, and `chain_start` works for it. `TvsBidirectional`'s bias is `abs(voltage(.a1, .a2))`. `.breakdown_voltage` is `optional`, and a board reads it with `else` (`(.t.breakdown_voltage else 0V) >= 35V`), since a bare read is refused. `.protected_limit` is not `optional`: unstated, the clamp's bound is not evaluated, as today.
- **A MOSFET's current is its pin's:** `.current == .drain.current` for `NMosfet` and `.source.current` for `PMosfet`, since `nmos` and `pmos` take no `current:`. The rating is on `abs(.current)`, as in step 1. `.on_resistance_vgs` is `optional`, held by an error check: a row without it is offered, and the check is listed as not evaluated, as today.
- **A MOS switch's chain terminals are its drain and source.** The semantics took the first two operands, the gate and the drain. `builtins::terminals` now gives `drain`, `source` for `nmos` and `source`, `drain` for `pmos`, the way the current runs. **Open:** page 07 4.2.2 lists "`drain` and `source`" for both, and should say the `pmos` order.
- **`voltage(a, b)` and `voltage(b, a)` are one quantity.** A part whose bias reads its pins the other way round from a rail had a second pair "held from outside", with no value, and its bias was not known. Step 1's `Capacitor` had the same fault when its `.a` was on the rail's `neg`. Now only one orientation is an alias (`graph::alias::orientations`): the one an interface's member names, else the first written. The netlist reads a held pair's value by the same choice. The judge reads the other orientation as the negative (`crates/netsmith-resolve/tests/d07_orientation.rs`).
- **The DC analysis keeps both states of a MOS switch** (`dc/range.rs`), so a switch's current runs from 0 A up to its on-state value. A board that needs it on reads `max(.q.current)`.
- **Kinds:** `PartKind::Diode` for every diode, `Transistor` for the MOSFETs. The mapping finds today's `kicad.toml` rows through `provides`.
- **No forward-voltage curve.** Today's doc names `curves/diode/<row>.csv` (issue #1260), but no such file is in `data/`. `.forward_voltage` is a plain `Voltage`.
- **No port moves.** No port in `crates/netsmith-realize/tests/fixtures/ports` uses a diode or a MOSFET.
- **Open: a no-row message prints an aggregate unevaluated,** as in `the fuse in front of it lets min({.f.limit_current}) through`.

## New std, step 6 (2026-12-24)

Porting step 6 of `docs/research/std-interface-proposal.md` section 3 (`std::parts::regulator`, buck then LDO), in choice 3's shape: a chip contract, a module that builds its datasheet's circuit, and a generic for any such stage. Choices made:

- **Reading taken: a type parameter is not a generic member** (page 11 4.3.6). `.ic` of `Buck<Ic: BuckIc>` is one known part in each instance, so a join's condition may read through it: `if given(.ic.en) { .ic.en ~ .vin.pos }`. The checker no longer counts `Ty::Param` as the solver's pick; a DC value through it (`.r.resistance` of `M<R: G>`) is still the solver's. Elaboration already decided such a condition per instance; `e11_branches` holds it.
- **Reading taken: a pin that is a DC operand is not the solver's.** `given(.ic.en)` reads `.en`, which is `dc switching_regulator`'s `enable:` operand; a pin holds no value, and whether it is given is its pin table's. Every other DC operand still is.
- **`Enable` (`Tied`, `External`) is std's**, in `std::parts::regulator`, as page 11's example writes it. `External` declares `.control` and joins the IC's enable to it; on an IC with no enable pin it is the error check `external_enable`.
- **How an IC is kept on is the IC's:** `BuckIc.always_on: AlwaysOn` (`TieToInput` by default, `Float`). The TPS54202's datasheet says "Float the EN pin to enable", and its EN takes 7 V at most, so `Enable::Tied` leaves it open. The ties that today's `support` sections made (the RT8059's EN, the LT8641's EN/UV) are `Buck`'s `Tied` now, so a board can drive either pin.
- **The LT8641's `.bias ?~ .vin.neg`** is `.bias_to_ground: Bool ?= true` and `if .bias_to_ground { .bias ~ .vin.neg }`, page 11's replacement for `?~`.
- **`FeedbackDivider` bounds its current by a member of its own, `.current_range`** (`Buck` gives it the IC's figure, else 10 uA to 1 mA), and states what that bound says of each resistor alone. Bounding `.current` itself left the solver's search to pair every two of the 219 resistor rows: a 12 V to 3.3 V buck stopped at its work budget after 55,440 tries, with no pick. With the per-resistor bounds a buck resolves in about 20 s of a debug build. A board that wants another bound narrows `.reg.divider.current_range`.
- **Each buck IC has its own catalog file** (`std-next/catalogs/tps54202.csv`, `rt8059.csv`, and `lt8641.csv` with no row, as today), not an inline order table, so `std_next::the_catalogs_keep_todays_rows_and_sources_word_for_word` holds their sources and LCSC codes to today's. Section 3 of the proposal says a one-row file becomes its part's inline table; the test is the reason to keep files until then.
- **The LDO family stays a catalog:** `CatalogLdo provides LdoIc`, with today's pin table for SOT-23 and SOT-223 and `catalogs/ldo.csv` (the XC6206P332MR-G), so a project still adds LDO rows. The proposal's `Ldo<Xc6206>` is `Ldo<CatalogLdo>`.
- **`Ldo` has one capacitor on each side** (`.input_cap`, `.output_cap`), each held to the IC's optional `.min_input_capacitance` and `.min_output_capacitance`. Today's `ldo` row states neither, so a board states what it needs.
- **The linear-regulator port keeps its `LdoStage`,** with `.regulator: LdoIc`. Moved onto `Ldo<CatalogLdo>`, its IC's path is `stage.ic`, which sorts before `stage.input_cap`: the parity test compares the design's parts and nets by index, so every one of them would differ, and the lock's keys would move. The picks, the designators and the lock are unchanged; the design file's part is `CatalogLdo`, providing `LdoIc` (the parity exception `provider kind`).
- **`Charger` reads its cells with `parts_on(.out.pos, Cell)`,** not `ends(.out)`, which gives rails. The charge time is the cells' capacity and the charge of the capacitance on the rail over its window, at the least charge current less the supercapacitors' leakage; a `Charger` states `.vin.peak_current ?= max(.charge_current)`.
- **The tests are `crates/netsmith-realize/tests/std_next_regulator.rs`:** a board for every definition, through all four stages. The LT8641's takes a project row in memory.
- **Open: a search that stops at its budget is a note, not an error.** A buck whose divider no pair can hold (a 3.3 V output to 3 %) gives no error and a design whose parts have no row. Today's solver refuses it.
- **Open: the divider's search.** With the per-resistor bounds it still pairs about 96 by 94 rows; a solver that narrows one row's partners by the ratio would make a buck's resolve a fraction of a second.

## New std, step 7 (2026-12-24)

Porting step 7 of `docs/research/std-interface-proposal.md` section 3 (`std::parts::switch`, `std::parts::logic`), and the LMR16006Y that step 6 left for `std::parts::diode`. Choices made:

- **The passive `Switch` is `dc resistor` over `.contact_resistance`,** `?= 0ohm` unless a part states its datasheet's maximum. A chain passes through it, taken as closed as today, and the analysis gives it the chain's current, which its rating holds. A zero resistance is a link in the analysis (`MIN_RESISTANCE`). This closes step 1's `Switch` gap.
- **`LoadSwitch` takes page 14's operands** (`enable_threshold`, `enable_delay`, `soft_start`, `reverse_drop`). Its reverse path is `BuckIc`'s and `LdoIc`'s: `.reverse_drop ?= 0.4V..1.2V` unless `.reverse_blocks`. Today's `.reverse: Reverse` and `.needs` are gone; a feature of some order codes is a `Bool` column of the provider's table (page 07 4.3.5). Its output's voltage, today a relation, is the analysis's. `.quiescent_current` stays, read by nothing (a gap, as `BuckIc`'s).
- **`PmosLoadSwitch` drops `.out.voltage == .in.voltage - .on_resistance * .q.current`:** the `pmos` element gives it, and the analysis keeps the switch's off state too, so the relation would compare one value with a range.
- **One-row catalogs became inline order tables** for the two new real parts, `Sn74lvc1g04` and `Lmr16006y`, with today's source and LCSC code word for word, as section 3 of the proposal says. Step 6's buck ICs keep their files. `std_next_switch::the_inline_order_rows_keep_todays_sources_word_for_word` holds the two inline rows to today's files, since `the_catalogs_keep_todays_rows_and_sources_word_for_word` reads only `catalogs/`.
- **`level_translator.csv` is a header and no row,** as today, in page 08's format with `temp_min` and `temp_max`.
- **`LevelTranslator`:** today's design-stated `.vcc_peak` is the rail's `.peak`, held to `.vcc_abs_max`, as `Lt8641` holds its input. `.a_peak` stays design-stated: no question gives a line's peak. `.a.reference.current &= 0A` and `.y.reference.current &= 0A` are cut, as `Levels`' was in step 5.
- **A limit that reads a member is in parentheses:** `abs_max (.vcc.voltage + 0.5V) from .vcc.neg`. A row's limit is a cell, so `abs_max .vcc.voltage + 0.5V` does not parse. **Open:** `std-next/logic.nsm`'s header cites page 07 for `abs_max .vdd.voltage + 0.3V`, and page 07 writes only `abs_max V`. Either the parser reads an expression there or the page should say a member expression needs parentheses.
- **The SN74LVC1G04's `voh` and `vol` are plain voltages.** Today's `at 100uA` checked nothing, and `steps { 100uA: ... }` (page 11) would need `Logic.voh` to be a curve over the load.
- **The LMR16006Y's SHDN is `BuckIc.en` with `AlwaysOn::Float`:** its `support` section keeps Figure 9's 100 kohm from VIN, so `Enable::Tied` joins nothing to it. `Enable::External` joins the board's pin beside that pull-up, and the pins' absolute limits judge a host's pin there. The catch diode's `.current` is no longer stated (a gap); `.catch.max_reverse_voltage >= max(.vin.voltage) * 1.25`.
- **`BuckConverter` now picks the LMR16006Y** on the 12 V to 3.3 V test board, as today's std did (it was first in today's file). `std_next_regulator::a_buck_converter_is_picked_from_stds_ics` says so.
- **The tests are `crates/netsmith-realize/tests/std_next_switch.rs`,** and the LMR16006Y's in `std_next_regulator.rs`.
- **Open: a board's rail on a load switch's output is held from outside.** Page 07 4.2.7 holds a rail at its `.voltage` when a source or a regulator gives it, and a board's rail that nothing holds is held from outside the board. `load_switch` is neither, so `.out: Rail` with `.sw.out ~ .out` gave the output no voltage, and the switch's rating was not judged. The tests join the load to `.sw.out` directly. Either `load_switch` holds nothing and a board's rail that a part's DC element feeds is not held from outside, or the rule should say so.
- **Open: a failing rule is blamed on another order's row,** as step 1's open question: a switch over its rating behind a project's one-row resistor is `no order code of TestResistor fits: ... abs(.sw.current) must be at most .sw.rated_current`.


## New std, step 9 (2026-12-24)

Porting step 9 of `docs/research/std-interface-proposal.md` section 3 (`std::parts::mcu`, `std::radio`). Choices made:

- **The ATtiny13A is a `part` with an inline order table,** not a catalog file: it is one real part (page 06 4.1 rule 0), and the proposal's section 3 makes a one-row file its part's table. `std_next_mcu::the_attiny13a_row_keeps_todays_source_and_offer` holds the row's source to `data/jlcpcb/catalog/attiny13a.csv` and its LCSC code and class to `data/offers/lcsc.csv` word for word. Its manufacturer is `Microchip`, its notes' word. There is no `Mcu` generic: today has none, and a microcontroller is not picked as a family.
- **The ATtiny13A states -40 C to 85 C,** the range its ordering code is sold for (Order Information, section 22, quoted in the row's source). Today's file has no temperature columns, so today's part got the `no_temperature_range` note.
- **Today's `fn` functions are pools and offers:** `Gpio` on PB0 to PB4 (`offer .gpio: Pin bidirectional`), `Adc` with ADC1 to ADC3, `Pcint`, and one pool of one pin for each dedicated function (`Ain0`, `Ain1`, `Oc0a`, `Oc0b`, `T0`, `Int0`, `Clki`), each offered as a `Pin` of the kind Table 10-3 gives. `PCINTn` carried no kind today; its offer is `bidirectional`, as the rows are.
- **PB5 offers nothing** (a gap): the reset's `Logic` line is fixed. dW, ADC0 and PCINT5 are cut until page 07b lets a fixed pin offer a function. Modelling PB5 as a plain row with `.reset.line ~ .pb5` was tried: the pin is then joined inside its part, and the assignment gives the pool no pin.
- **The programming pins are not an `Spi` offer** (a gap): `Spi.miso` is optional, so it is not a line of an offer, and the slave's own check fails on every board. A board joins its programmer to the pins, and `std_next_mcu::an_attiny13a_is_programmed_through_its_pins` does.
- **The absolute maximum of PB0 to PB4, VCC + 0.5 V,** is the named check `io_abs_max` over the five pins, since a row's limit is a constant (the parser refuses `abs_max .vcc.voltage + 0.5V`). `.pb5.reference.current &= 0A` is cut, as step 5 cut `Levels.reference.current`.
- **A radio's and an antenna's bands are members of the part beside its `Radio` or `Antenna`,** not nested in them: a use's block cannot declare members (page 02 4.2). `String` is `Text`. The gain check is a gap (page 10), and the RF rules are `// physical:` (P3).
- **The tests are `crates/netsmith-realize/tests/std_next_mcu.rs`:** a board for the ATtiny13A (offers, programming, supply range, pin limit, its row) and for the radio interfaces.
- **Open: the DC analysis gives no voltage to a line put on a pin.** An ADC input of the ATtiny13A pulled to 5 V through a resistor on a 3.3 V supply leaves `io_abs_max` not evaluated ("the operating point gives no value it reads"); the same resistor on the pin joined directly gives a voltage. `an_attiny13a_holds_its_pins_under_its_supply` records it.
- **Open: a `bidirectional` pin joined to another part's `output` gives no operating point.** Both are sources rail to rail (07 4.2.8), so a microcontroller's GPIO driven by a gate is not judged at all.
- **Open: `cm` is not a unit.** `Radio.exposure_distance` is written `200mm`; grants state 20 cm.

## New std, step 8 (2026-12-24)

Porting step 8 of `docs/research/std-interface-proposal.md` section 3 (`std::parts::connector`, `std::parts::mechanical`). Choices made:

- **`Mating` is page 12 4.3.2's interface with today's members.** `.contacts: .positions x Pin passive` are the pins a mate pairs, and each header joins them to its pins (`.mating.contacts[0] ~ .p1`), so the pins keep today's names and pads. `.kind`, `.pitch`, `.rows` and `.positions` are shared, so a join makes them one; `.gender`, `.pin_current`, `.seat`, `.body_height` and `.keyed` are each end's own.
- **`.kind`, `.gender` and `.keyed` are enums** (`MateKind`, `Gender`, `Keying`), as page 01 and page 03's table ask of a fixed set of words. So is a logo's `.layer` (`ArtworkLayer`).
- **`MatingConnector provides Connector`** holds the rules that read the other end of a mate (`ends(.mating)`): the genders that meet, one mate per connector, and a stated body height against the mated height. `Connector` is today's: `.kind ?= PartKind::Connector`, `.designator ?= "J"`. A header lists both generics, so the ports' design files list `["MatingConnector", "Connector"]` where today's list `["Connector"]` (the parity exception `header provides`).
- **A header's `.mating` is an interface on its nets** in the design file (`power_in.mating Mating contacts[0]=VCC,...`), since it now has pins; today's had none. The parity test takes the `Mating` interfaces out of the list before it compares (the exception `header mating`). The ports' picks, designators and locks are unchanged.
- **Each header and socket has its order code inline** (the proposal's section 3), today's row of `header.csv` with its source word for word, its LCSC code and class from `data/offers/lcsc.csv`, its manufacturer the brand of its notes (`JXTCONN`, `hanxia`), its rating and seat, and its temperatures in degC. Its package is KiCad's name for its arrangement (`PinHeader_1x04_P2.54mm`, `PinSocket_1x08_P2.54mm`), as the package table names it. `std_next_connector::every_header_and_socket_keeps_todays_row_and_source_word_for_word` holds them.
- **A header's pins draw 0 A by default** (`.p1.current ?= 0A`), as the ports' `Header1x2` had it: a board states what its wires carry, and that is held to `.mating.pin_current`. The ports' currents are the same.
- **The connectors with no recorded part number** (`Coax`, `UsbCPower`, `UsbC2`, `UsbCReceptacle16P`, `Obd2M`) are parts with today's pin tables and a catalog file with no row, since rule 0 makes a part orderable and no source of theirs is recorded. A board that uses one needs a project row: `UsbCSink` no longer builds out of the box. `std_next::the_catalogs_keep_todays_rows_and_sources_word_for_word` takes a catalog with no file of today's to have no row. `Coax`'s `.impedance` and `.max_frequency` are columns that every row states.
- **Reading taken: a part nobody fits needs no `.mpn`.** Page 12 4.1.4 asks one of every fitted part; page 06 4.1 rule 0 gives what the board makes no order code. `netsmith-resolve`'s check (`search/domains.rs`) passes a part whose `.assembly` is known `AssemblyMode::None`: the holes, the fiducial, the test point, the label, the logo and the programming pads.
- **A hole's drill is its package**, `"M3"` by default, `"2.375mm drill"` for a drill of any size; `.diameter` is cut (GAPS.md). A test point's package is `"D1.5mm"` by default, a fiducial's `"1mm"`. The programming pads state `"TC2030-NL"` with `&=`, since a part with no order codes states its package (page 07 4.1.2).
- **`parts.nsm` of the ports is gone.** The three ports, realize's `notes`, `features` and `currents` tests and the pipeline's guideline test import `std::parts::connector::Header1x2`.
- **The tests are `crates/netsmith-realize/tests/std_next_connector.rs`:** a board for every definition, and systems of two and three boards for the mates.
- **Open: the DC analysis reaches no net through a mate.** A card's rail behind a header is held from outside its board, and the contacts' currents are not known across the mate (resolve's `pair.Stack` snapshot reaches none either).
- **Open: `{e}` in a message of a `for e in ends(...)` prints the asker's path**, not the end's; std's messages name the end's values instead.

## Example ports, batch 2 (2026-12-24)

Four more examples ported to `crates/netsmith-realize/tests/fixtures/ports/` on std-next: `buck_converter`, `led_panel`, `two_boards` and `carrier_and_cards`, in realize's `parity` and `ports` tests. The first three have their lock and design file beside them and are in the pipeline's `reset::` tests. `carrier_and_cards`' invented parts have no KiCad symbol, so, as its example, it is checked, solved and realized but never built, and has neither. Every pick and every designator is the old lock's. Choices made, and faults fixed:

- **No port states `.process`.** std-next has no `mfg`, and the pipeline's `TwoLayer` fixture is not importable from the ports' folder. `led_panel`'s example narrows `.min_edge_clearance` to 0.4 mm for its V-cuts: the parity test realizes it with the example's process, and the pipeline's `reset::` tests hold the reset road to the default one (`OWN_PROCESS`), until `std-next/mfg` gives `TwoLayer`.
- **The panel waits.** `panel LedPanel` and the board's outline go with the physical file (06), so the port is the board alone; the parity exception `outline` names the missing outline.
- **The parity test compares systems,** board by board by name, and compares the lists of interfaces, modules (their ports by name) and currents by key, not by index, so one missing element no longer shifts the rest. The old `Mating` step is now the general case. `carrier_and_cards` has no old design file, since its parts are invented and the old path never built it, so its parity is its picks and its designators. A new test, `parity::the_designators_are_the_old_locks`, holds every port's designators to its example's lock.
- **The buck's differences are logged ones,** each an exception of the parity test: a group of one keeps its index (`reg.input_cap[0]`, the seam's open question 7), the LMR16006Y's SHDN is `BuckIc.en` (step 7), the switch node is no rail (the seam), the layout block waits (GAPS.md, step 7), the Schottky is `CatalogSchottky` (step 4), and two derived net names follow the declaration order. In that order a part's `support` parts come before its own pins, so SHDN's net is `net-reg.ic.shdn_pullup.b`, as CB's is `net-reg.ic.boost.a` on both paths.
- **Decided: std-next's `FeedbackDivider` keeps no `.supply` rail.** Today's let `Buck` read the divider's current from outside (ADR 0116). Page 04 now reaches inside a module, and the DC analysis gives each resistor its current, so the rail adds nothing. It is the parity exception `divider supply`.
- **The buck's currents differ by a GAPS row.** std-next states no current for the catch diode (GAPS.md, step 7), so GND and the switch node carry the inductor's 0.5 A, not the old sum's 1.08 A and 0.88 A. Their least widths fall from 0.42 mm and 0.32 mm to 0.24 mm and 0.15 mm. The board's real ground carries the diode's share, so these tracks are narrower than the old path's until the gap closes. The input's current is the analysis's at the divider's own output (3.436 V at most), 0.8 % below the old sum's.
- **The draws stay on the header pins** (`buck_converter`), as the linear regulator's port did. Two exceptions: `two_boards` states no draw, because the LED board's draw reaches the regulator board through the mate, and a draw on the header would come on top of it. And `carrier_and_cards` has no rail to state it on.
- **Fixed (realize): a system's derived net names lost their board's first step twice.** Elaborate's `system::rename` already gives the name from the member board (`net-led.anode`). `nets::name_of` then cut the board's path off again, so `two_boards`' LED board, whose board and part are both `.led`, had a net `net-anode`. It now fills in only a tail's index. The test is `nets::a_derived_net_on_a_systems_board_is_named_from_that_board_once`.
- **Fixed (realize): a rail reached through a mate was no rail.** The LED board's 3V3 and GND are linked by the mate's contacts to the regulator board's held output, but nothing on the LED board holds them, so `rail_nets` listed none (the old path listed both). A pair of nets a system's links join to a held pair on the other board is now a rail (`graph::linked_pairs`). The test is `graph::a_rail_a_mate_carries_is_a_rail_on_both_boards`.
- **Open (for the DC analysis): through a mate, current runs in the rails, not in the contacts.** In `two_boards` the LED board's voltage and current do reach the regulator board, so step 8's open question is half answered. But the headers' contacts carry 0 A, and the current runs between the two boards' rails. The regulator board's GND gets only the LDO's ground pin, ±9.5 mA. That figure is the difference of two ranges, the input's 7.3 to 16.8 mA less the output's, not the LED's 16.8 mA return. So GND's copper is sized for less than it carries.
- **Open: a rail behind a fuse.** `carrier_and_cards`' `.cards: Rail` behind the fuse is held from outside, which is step 7's open question again: a rail fed by a part's DC element. With the fuse's output as a plain net (`3V3_CARDS`), the mates link the two cards' rails to it. The sensor card's rail is then held from outside at a voltage nothing states. The DC analysis finds no operating point for the system: the cards' voltages, the fuse's current and every ground current are not evaluated. A card that stated its 3.3 V would be a second supply on the node, with the same result. The example's 500 mA budget to the cards has no rail to be stated on.
- **Open: an invented part with a stated supply current has no DC statement,** so it is a boundary (07 4.2.4), and no current returns through its ground pin: GND's current is not evaluated on any board with one. The carrier's controller and the cards' chips have order tables of one invented code (06 4.1 rule 0), which the old example's had none of. `ports::INVENTED` names them.
- **Not changed:** `std-next/GAPS.md`'s row on mates ("A card states its rail's voltage itself") is half true now. `two_boards` takes the regulator's voltage through the mate's links with no statement of its own. The row should be rewritten when the open question above is settled.

## DC analysis: mates and fuses (2026-12-24)

Two faults the example ports found (batch 2 above), and the reading of a part with no DC statement. The tests are in resolve's `d07_point.rs`: `a_mates_current_runs_through_its_contacts`, `a_mated_contact_is_judged_by_its_current` and `a_rail_behind_a_fuse_is_fed_by_it_not_held_from_outside`.

- **Fixed: a mate's current runs through its contacts.** A system's link was a zero-ohm branch between two nets, and a header's pins kept their `?= 0A` (what the wires carry), so the contacts carried nothing and the current ran between the two boards' rails. A mate's link now runs through the part pins behind its two contacts (`netlist::mated`): its current goes into the one connector's pin and out of the other's, so `.p1.current` is the current through contact 1. The graph names those pins as an element's are (their `.current` is the DC analysis's), and the default on them gives way, as to a narrowing (04 4.1.1): a mate is what states a contact's current. A board that narrows a mated pin's `.current` bounds what the contact carries; it draws nothing. Page 06 4.7.3 now says so. A join of two ports is unchanged. So `two_boards`' regulator GND carries the LED's return, and each header's `abs(p.current) <= .mating.pin_current` is judged against 7.3 to 16.8 mA (holds at 3 A). The exception `the current through the mate` stays, reworded: the port states no 50 mA, so 3V3 is 16.8 mA, not 50 mA, and GND 26.4 mA, not 66.8 mA. resolve's `pair.Stack` snapshot: the two contacts that carry nothing now carry 0 A, where they reached none; the two on the rail still reach none, since `Zsense` states no draw.
- **Open: GND is 26.4 mA, not the LED's 16.8 mA.** The regulator's ground pin is its input's element and its held output, two islands, so its current is bounded as the difference of two ranges, +/-9.5 mA (it reaches 0 A: the quiescent current is none). realize sizes a net for the outer bound, so GND's copper is sized for 9.5 mA more than it carries: safe, but loose. Bounding a pin whose terms are of an island and a held pair it feeds as one function of that island would close it (`dc::range::pin_current`).
- **Decided: two contacts on one net share their current in no known way.** A contact has no resistance, so two links between one pair of nets are parallel zero-ohm branches; the solve puts the whole current on one (`carrier_and_cards`' socket pins 2 and 9). The one that carries it is judged against the whole current, which is conservative. std-next's GAPS row says so.
- **Fixed: a rail behind a fuse is fed, not held from outside.** 07 4.2.7 holds a rail by a source or a regulator, and held a board's rail that nothing in the board holds from outside. A fuse (a `dc resistor`) holds nothing, so `.cards` behind it was a second supply with no value, and the cards behind the mates were too. Read: a rail that states no voltage, whose positive net is joined to a held rail's (by an element, or one held from outside that states its voltage) through elements a current runs through (`resistor`, `diode`, `nmos`, `pmos`, `load_switch`) or a system's links, without crossing a held pair's negative net, is fed by them, and its voltage is the DC analysis's (`alias::fed`). One that states its voltage is held from outside still. Page 07 4.2.7 now says so. This also answers step 7's open question: a board's rail on a load switch's output is fed by the switch. `two_boards`' LED rail, which the netlist already did not hold, is now no stated atom in the graph either, so `.led.input.voltage` has the regulator's 3.135 V to 3.465 V.
- **Fixed with it: a bound of a node by itself is judged on zero.** A fed rail's `.peak ?= max(.voltage)` makes `Rail`'s `.peak >= max(.voltage)` one node on both sides, and over a box a DC quantity's two reads did not cancel, so the search refused every row of the LED board (`no row of resistor fits .led.r1`). `Graph::add_difference` makes `a - a` the constant 0. A fed rail's `.peak` reads its DC voltage, so the search notes it is not evaluated while the parts it waits on are unpicked (`carrier_and_cards`' fuse: `04-picked-unevaluated`, a note).
- **The ports.** `carrier_and_cards` declares the example's `.cards: Rail` behind the fuse again, with no `.cards.voltage == .supply.voltage - .fuse.drop` (the analysis gives it), and its ground joined to the supply's (05 4.5.6). The system now has an operating point: the cards' rails at 3.11 V to 3.46 V, the fuse 15 mA to 90 mA (the chips' sum), every ground current known. The example's 500 mA budget to the cards stays unstated: a board's own rail's `.current` is what enters the board through it (12 4.2.5), none for a rail the fuse feeds.
- **Decided: a part with no DC statement draws only what is stated on its pins.** It is a boundary (07 4.2.4): a pin that nothing states and no element names is not "draws nothing" (only an `input` is, 4.2.9) but unknown, so GND's current is not evaluated, and a note names the pin. That is right: drawing nothing would size a ground for less than it carries, with no word. std-next's `Rail` states only `.pos.current` (a part may return its current by another pin), so a boundary part that states its draw states its return: the port's three invented parts now write `.vdd.neg.current == -.vdd.current`. The other reading, that a part's pins' currents sum to zero so one unstated pin takes the balance, is a rule of the language the spec does not have; left for the owner.

## Example ports, batch 4 (2026-12-24)

Two more examples ported on std-next, in realize's `parity` and `ports` tests: `enclosure_sensor`, a project folder (`tests/fixtures/projects/enclosure_sensor/`: `src/enclosure_sensor.nsm` with its lock and design file beside it, its `catalogs/` and a `kicad.toml`; in the pipeline's `reset::` tests and `scripts/check-example-designs.sh`) and `power_manifold_charger`, a project folder (`tests/fixtures/projects/power_manifold_charger/`, its `src/` and its `catalogs/`). Neither uses std-next's `Charger` or `Cell`: the charger is a USB-PD charger blade with no battery, and the enclosure's `FlatCell` is an invented part of the example's.

- **Fixed (realize): a part pin joined to nothing was a net.** The old path drops a net of one part pin that no source names (`connect.rs`); the seam made it a net (an unused pin, a header's contact only its `.mating` holds). It is now on no net, unless a bundle of the board's own carries it (a board's rail or bus reaches past the board: a member board's bus line, a rail with one pin). The test is `nets::a_pin_joined_to_no_other_is_on_no_net_unless_it_is_named`; `a_tail_net_is_one_net_per_copy_named_by_its_path` lost its two one-pin nets, the TPS54202 buck's open EN is on no net, and four fixture snapshots lose the nets of their unused pins.
- **Fixed (realize): the built-in `Process` gave notes.** A board that states `.process: TwoLayer` got a relation note for each relation of the `<built-in>/process.nsm` prelude. Its file is now std's for the notes (`notes::std_files`). The test is `notes::the_built_in_process_writes_no_note`.
- **Fixed (resolve, realize): a rail behind a fuse was no rail.** The charger's `VIN` (behind its fuse), `EMI_VIN` (behind the input inductor), `VOUT` and `VBUS` (behind the shunts) and the switch's nets are fed by a chain (`alias::fed`, batch "DC analysis: mates and fuses"), so not held, and `rail_nets` listed only held pairs; the old path and `Features::rail_nets`' contract list every rail. The graph keeps the fed pairs (`Graph::fed`, `DcResult::fed`), and a fed rail is a rail (`graph::rail_nets`, rule 4). The tests are `graph::a_rail_behind_a_fuse_is_a_rail` and the assertion added to resolve's `a_rail_behind_a_fuse_is_fed_by_it_not_held_from_outside`.
- **The ports hold the example's picks by path.** `resolve_port` gave the lock's part numbers as one preferred list, which ranks one part number above another for every part: the charger's 100 nF capacitors are two rows, and every one took the first. They are now a lock as well (by path, no manufacturer, since the old lock records none), with the list after it.
- **The harness.** A port of one file stays in `ports/`, which the reset road reads whole as one folder of modules, so a project folder cannot be there: its `src/` would be `ports::<folder>::src` and its `import src::...` fail. A project folder is `tests/fixtures/projects/<folder>/`, checked on its own as the reset road loads it (`common::project_sources`, `port_set`). The enclosure is a project folder too, though its example's source is not in `src/`: `board build --reset` maps the example's four invented parts by the project's `kicad.toml` (a copy of the example's, whose footprint paths lead back to the example's `libs/`), and a file of `ports/` belongs to no project, so has no mapping. `scripts/check-example-designs.sh` builds each `top_level` file of a project folder that has a lock beside it; the charger has none, as the reset road cannot build its `FourLayer` process yet. The parity test drops the old design's holes and fiducials (the physical file's) before comparing, so the parts after them keep their indexes.
- **Invented rows.** A fitted part must have a part number (06 4.1 rule 0), so the enclosure's four invented parts and its switch have order tables of one invented code (`ports::INVENTED`), and std's coaxial jack and USB-C receptacle, whose catalogs have no row, take one invented row each in the project's `catalogs/`.
- **Decided: the enclosure's 100 mA is the plug's draw.** The example's `.supply.current &= 0mA..100mA` is on the regulator's output, which is no board rail (12 4.2.5); the port states it on the plug's supply and ground pins, as the earlier ports state their loads on their headers.
- **The switch.** std-next's `Switch` is a generic with no provider (GAPS.md, batch 4): the port writes `TactSwitch`, which provides it, and is an `Ic` by default. The closed switch is a resistor at DC, so the write-protect pull-up's 0.35 mA reaches 3V3 and GND; the I2C pull-ups' lines carry nothing the analysis evaluates (GAPS.md, step 5). Both are parity exceptions.
- **Decided: the charger's grounds join.** The converter's power ground and the receptacle's are on nets that `Rail`'s default names `GND`; today's language made them one net by name, and two nets of one name are an error (05 4.5). The port joins them to the board's ground.
- **The charger's `defaults {}` block is cut** (04 4.1.4); each capacitor and resistor that states no package writes `.package ?= "0402"`.
- **The charger's process** is `FourLayer { .stackup.thickness &= 1.6mm }`. Its pours and planes wait for the areas (P9 4.8; GAPS.md, step 10), and the reset road refuses a process of more than two layers until then, so the charger is not in the pipeline's `reset::` tests and has no lock or design file of its own; realize's parity test realizes it with the example's process.
- **The TPS55288's input** is `dc switching_regulator` with no quiescent current (GAPS.md, step 6), where the example added the IC's 860 uA.
- **The charger's currents differ by the analysis.** The STM32's `bidirectional` pins may drive (07 4.2.8), so the thermistor dividers, the LED and the protector's enable carry what a driven pin puts through them (up to 6.42 mA through a thermistor at its least resistance), and +3.3V adds the thermistors' pull-ups; the old sum knew only stated draws. A relation's result has six significant digits, the old four. Both are parity exceptions.
- **Open: the charger's resolve takes about two minutes** on a debug build, so `ports::every_port_resolves_with_no_error` and the parity tests are near nextest's SLOW mark. Splitting the ports' tests by port would keep each under it.

## The owner's answers, 2026-12-24

- **Counts from an equation** (page 02 rule 7, reading taken 2026-12-24): kept. A process states `.layers` only.
- **What a net's length measures** (#1824): the drawn centre lines of its tracks, pad to pad, plus the via barrels on its path, as KiCad's length tuner and the board houses measure it. `length()`, the pair and group skew, and `board nets` read that one measure.
- **The switch to the new language:** one breaking release, a clean cut. When every example has a passing port, the new pipeline becomes the default, and the examples, std (`std-next/` becomes `std/`) and the guide move to the new language in one pull request with a `docs/MIGRATING.md` entry. The old checker, solver and `std/` are deleted in the pull request right after it, with no `--legacy` road.

## Example ports, batch 5 (2026-12-24)

The multi-layer examples ported to `crates/netsmith-realize/tests/fixtures/ports/` on std-next, each stating its own process from `std-next/mfg` and its planes and pours as areas on nets (P9 4.8): `four_layer`, `six_layer`, `ten_layer` and `outline_and_pours`. Each is in realize's `parity` and `ports` tests and the pipeline's `reset::` tests, with its lock and design file beside it. Every pick, designator and provider is the old lock's (`JlcFourLayer04161H7628` and `JlcSixLayer06161H3313`, without today's letters, step 10). A new test, `reset::each_port_s_process_and_areas_are_the_old_roads`, holds each port's process, field by field, its inner layers' use and its pours to the old road's design. Choices made, and faults fixed:

- **The ports state `.process` and their areas.** `.inner1.net &= "GND"` is `.ground: Plane { .layer &= Layer::Inner1 }` with `.ground.copper ~ .input.neg`. `.inner2.use &= "signal"` is no statement: an inner layer with no area is a signal layer (P9 4.8 rule 2). `.top.net &= "GND"` with `.top.stitch_pitch &= 0mm..8mm` is `.top: Pour { .layer &= Layer::Top; .stitch_pitch &= ..8mm }`. `ten_layer`'s three ground planes are three areas on GND. The LDO is `LdoIc`, and the output's 50 mA draw is on the header's pins, as in `linear_regulator`.
- **The areas are interfaces of the design.** `Plane` and `Pour` are built-in interfaces with a `.copper` pin, so the design lists each one as an interface on its net, where the old road's planes and pours were members of the process. This is the parity exception `areas`.
- **`outline_and_pours` is the circuit and its areas.** Its `.physical.nsm` and `.pcb.toml` stay as they are. The holes, fiducials, label, cutout, keepout and outline wait for the physical file in the new language. The parity test sets aside the old design's parts of a physical kind (`drop_physical`) so the parts after them compare with their own. The exception `physical file` names what is missing, and `outline` now covers this port too. The designators test leaves those parts out of the old lock.
- **The rails' `.min_track` waits.** std-next's `Rail` has none (GAPS.md, the layout spec), so `outline_and_pours`' 0.4 mm on VIN and GND and 0.3 mm on 3V3 are not stated, and its `net_widths` are empty. This is the exception `the rails' least track`. The port keeps the example's doc comment word for word, with a comment that its width waits.
- **A fictional process says so.** `ten_layer`'s process has `.fictional` true, where the old design leaves the field out and `Process::is_fictional` knows ACME by name. This is the step-10 entry of `physical-decisions-log.md`. The pipeline's tests compare against the old process with `fictional` set from `is_fictional()`, and check that both are fictional.
- **Fixed (realize): the currents read the process before its planes.** `currents` read `Cx::process`, the seam's build-up with every inner layer a signal layer, and `areas` put the planes on it afterwards. So on the reset road, GND and 3V3 got currents and widths although their planes carry them, and every net got an inner width. The parity test realizes with the old process, which already has its planes, so it did not show this; the reset road's design differed from it. `areas` now runs first, and `currents` takes the process with the planes. The test is `currents::a_plane_s_net_has_no_track_and_its_layer_no_inner_width`.
- **The prelude's relations were design notes here too.** A board on a process of more than two layers had a note for each dielectric layer's sums; batch 4's fix (the built-in `Process` gave notes) covers it.
- **Open: a branch on a plane's net is still sized.** The header's pins on GND and 3V3 are listed as `branch_currents` with a width (the exception `the header's branch`), though a plane carries those nets. The old road listed no branch there. A branch on a plane's net could be skipped, as the net's own current is. Left as it is.
- **Not changed:** `crates/netsmith-pipeline/tests/fixtures/process/four_layer.nsm` stays the seam's fixture that the area tests edit. It is the same board as the port.

## The formatter of the new language (2026-12-24)

`netsmith_syntax::format` (and `format_fragment`, `fingerprint`), switch plan D1, behind `netsmith project fmt --reset`. Its house style is page 13, 4.7. It is tested over every example of the spec, every file of `std-next/` and every port, each formatted, parsed again to the same tree and formatted a second time to the same text. Choices made:

- **It keeps the author's line breaks.** The old formatter joined and broke lines at 100 columns. Here a newline ends a statement, and the layout pass reads where a line starts, so moving breaks is where a formatter could change a program. A long line stays long. A rule to break lines can come later, on top of this one.
- **It keeps the imports' order.** The old formatter sorted them. std-next's imports are in no sorted order, and sorting moves items in the tree. If the owner wants the old sorting, it is a rule over the import items with their comments.
- **Table columns are one space apart,** as the old formatter wrote them, so the ports, which came from formatted examples, keep their rows. std-next's hand-written tables are two apart, so these are the most of what it changes. The width is one constant (`COLUMN_GAP`).
- **Spaces inside braces on one line are as written.** Blocks are written `{ .a &= 1V }` and sets `{.p1, .p2}`, and the parser does not tell a set from a block by its braces. One rule for both would change one of them everywhere.
- **Spaces the parser reads are kept.** These are a space before `.` after a name (`except { .gnd .vdd }`), and around `..` (a row's `..250mV` against `3.3V..`).
- **Trailing comments keep the run's first column** when every comment of the run fits there, so hand-aligned comments stay. Otherwise they go two spaces after the longest code.
- **What it would change today** (not committed, for the owner to see the style first): 9 of 17 std-next files and 4 of 23 port files. The changes are table columns two apart becoming one apart, a few rows out of line put in line, and trailing comments moved to the run's column. In the ports, the change is the PCIe connector's comments, two card tables, and the blank line after `status_indicator`'s `//!` lines. In the spec, 11 of 51 examples would change, most of them aligned table rows and comments. A line that begins with `..` continues the line above it (page 01), so page 01's list of ranges (line 49) indents `..5mm` under `0.15mm..`, which it continues.

## Example ports, batch 3 (2026-12-24)

Three more examples ported on std-next, in realize's `parity` and `ports` tests and the pipeline's `reset::` tests, each a project folder of `tests/fixtures/projects/` with its lock and design file beside its source, as batch 4's harness has them: `two_buck` (`src/two_buck.nsm`), `schematic_bench` (`src/schematic_bench.nsm`) and `rp2350_minimal` (`src/main.nsm`, its parts in `src/` and its rows in `catalogs/`). Every pick and every designator is the old lock's but for the ones named below. Choices made, and faults found:

- **Each is a project folder.** `two_buck`'s `BenchBuck provides BuckIc`, and a provider is a candidate for every use of its generic the program can see (spec 13 4.1), so among the ports it would be tried for every other port's buck (it broke `std_next_regulator::a_buck_converter_is_picked_from_stds_ics`). And `board build --reset` maps the examples' own parts by a project's `kicad.toml` (batch 4): each has a copy of its example's, whose library paths lead back to the example's `libs/`, and the bench's adds a row for its `BenchResistor` (std's 0402 resistor's). `rp2350_minimal`'s copy maps its 0806 inductor, which std's mapping lacks; the pipeline's `reset::a_catalog_provider_maps_as_the_family_it_provides` reads std's mapping only, so it names that part (`PROJECT_MAPPED`).
- **The three state `.process: TwoLayer`,** as their examples do (`two_buck` with `.stackup.thickness &= 1.6mm`, `rp2350_minimal` with `.finish &= Finish::Enig`). The reset road's process is the example design file's: `reset::the_reset_road_builds_each_port_to_the_design_the_parity_test_holds` holds it with the rest of the design, and `reset::each_port_s_process_and_areas_are_the_old_roads` holds its process field by field and its pours. `rp2350_minimal`'s bottom pour (`.process.bottom.net &= "GND"`) is a `Pour` on `Layer::Bottom` joined to the ground (P9 4.8, the areas of #1840), and is the old pour.
- **Moved picks: `two_buck`'s `bulk_a`, `bulk_b` and `bulk_c`** go from the 10 V `CL10A106KP8NNNC` to the 25 V `CL10A106MA8NRNC` of the same size. std-next holds a capacitor to its rating (`abs(.bias) <= .max_voltage`, step 1), VIN reaches 15.8 V, and today's `Capacitor` does not check it. `ports::MOVED` lists them.
- **`schematic_bench`'s 1.2 Mohm resistor is the port's own part** (`BenchResistor`, invented, with an order code of its own). The old pick was a generic E24 row that no catalog has, and every pick is a real row (08 4.3.5). It provides no `Resistor`: a provider is a candidate for every use of its generic (06), so it would be tried for every resistor of the program.
- **One ground per board.** Two nets of one board named GND are an error (05 4.5), where the old examples' rails shared theirs by name: the ports join their rails' grounds (`.input.neg ~ .vin.neg`, the bench's four rails).
- **`BenchBuck` keeps its enable divider in `support` and states `AlwaysOn::Float`,** as std-next's LMR16006Y does for its pull-up, so `Buck`'s `Enable::Tied` joins nothing to its `EN`. It states only datasheet numbers: std-next's `BuckIc` carries the DC statement and the power balance the example wrote on the part.
- **The reset's spellings.** `rp2350_minimal`'s `defaults { .package ?= "0402" }` is a `?=` on each member (page 04 cuts `defaults`). The RP2350A's `fn` columns and the board's `.function &=` lines are offers (07b): `offer .gpio: Pin bidirectional on Gpio`, `offer .adc: Pin input on Adc`, and the QSPI bus as `offer .qspi: Qspi`, which the board joins to the flash's. GPIO26 to GPIO29's `.function &= GPIO` has no spelling and is dropped. Invented parts get invented order codes (06 4.1 rule 0; `ports::INVENTED`), and an inline order table replaces each part file's old catalog. The tactile switch provides std-next's `Switch`.
- **A pin joined to nothing is on no net** (batch 4's fix, which these ports needed too: 50 one-pad nets on the bench, `net-mcu.mcu.nc1` and the like).
- **Found, not fixed: a test point's net has no current (#1845).** std-next's `TestPoint` has a `passive` pin and no DC statement, so it is a boundary (07 4.2.4). Every current on its net is not evaluated, and so is every regulator's that feeds one: on `two_buck` that is every rail and GND. Its pin as an `input` draws none (07 4.2.9). But with that change the search stops before its first try on `two_buck`'s 3.3 V stage, and leaves its parts unpicked with only a note. A buck stage with a resistor and an LED on its output stops at 0 tries alone; with one of them it uses 46 M of its 50 M work units, and ten times the budget does not help. So `TestPoint` stays as it is, and `two_buck`'s currents are one parity exception (`the test points' boundary`) until the issue is closed.
- **Decided: the bench's currents are not compared.** `schematic_bench` states each regulator's load as its rail's `.current`, which in the reset is what enters the board through the rail (12 4.2.5), not a load on it. Its invented ICs state no DC element. The old path's sum of the rails' draws has no analysis behind it, and the bench is about the schematic. `rp2350_minimal`'s chips state none either, so +3V3's current is not evaluated (parity exception `the RP2350's boundary`).
- **Differences the reset makes, each a parity exception:** the physical file's parts, places, protrusions and case models (`rp2350_minimal`'s four holes; 06 4.1.3; batch 4's `physical parts` and `physical requirements`). An offered bus is an interface of the design, and a pin's function is the line an offer puts on it (`qspi.io3`, not `QSPI_SD3`). `declared_kind` is `ic` for an invented part that states no kind (the seam's open question 5). A regulator's power flow is its DC element's, and a part with no DC statement has none (the bench's `Ldo8`). std-next's `Buck` has no doc comment on `.ic`. A test point's package is `D1.5mm` (step 8). `Tvs` and `Crystal` join the catalog provider kinds.
- **Decided: the through-hole connectors state `.assembly &= AssemblyMode::Hand`** (the bench's two ten-pin connectors, `rp2350_minimal`'s two headers), which the old path took from a through-hole footprint whose `.assembly` was not stated. The reset's design stage reads no footprint (seam design 1.3), but `board build --reset` does when it reads the project's mapping, and then hand-fits them (`netsmith-pipeline`'s footprint step), while realize's tests and the pipeline's `reset::` road, which read no mapping, do not: stated, the design is the same on every road and the old one. Left open: whether the design stage should know a footprint's mount, so that a port need not state it.

## Example ports, batch 6 (2026-12-24)

`easyduino_esp32s3` is ported on std-next as a project folder of `tests/fixtures/projects/` (`src/main.nsm`, its parts in `src/` and its rows in `catalogs/`), in realize's `parity` and `ports` tests and the pipeline's `reset::` tests, with its lock and design file beside its source. Every pick, designator and provider is the old lock's, the process `JlcFourLayer04161H7628` (step 10). Choices made, and faults fixed:

- **Fixed (resolve): a quantity no point gives a value split the box anyway.** An island that waits (a pin whose current nothing states, 07 4.2.4) gives no value at any point, but the DC analysis said its quantities depend on every atom of the island. The evaluator split each one on them until its budget was spent: every driven pin of the ESP32-S3 module is two states, and each relation that read the island split on 46 of them. The resolve of the board did not end in 15 minutes. Now `Ranges::depends` names no atom for a quantity of an island that waits, or that is fed by one (`dc/range.rs`, `dead`), so nothing is split for it; the board resolves in about 2 s. The outer bound is the same, so no verdict changes; a part picked while a relation is not evaluated now names one that reads the part (`.r_led.drop * .r_led.current <= .r_led.max_power`), not a quantity of the waiting island (`what the board states of .reg.divider.current`), in resolve's `pair` and `sensor_node` snapshots. The test is `d07_ranges::a_pin_current_no_point_reaches_is_not_split_for`, which counts the splits for 4 and 8 driven pins on a header and finds them equal.
- **The `defaults` block is `&=` on each member, not `?=`.** A catalog cell is a narrowing and replaces a default (08 4.1.4), so `.package ?= "0402"` does not hold a pick: without the lock the search took 0603 resistors and LEDs and an SOD-323 Schottky. Today's `defaults` held the search, so the port narrows each capacitor, LED, resistor and Schottky with `.package &= "0402"` (`"SMD1006"`), the ones inside modules from the board (04 4.6.1). `rp2350_minimal` and `power_manifold_charger` write `?=`, and are held by their locks and the example's picks only. Open: whether a `?=` on an order column should narrow the search, as a preference, when a cell would replace it.
- **The module's UART is an offer** (`offer .uart0: Uart { .role &= UartRole::Dte } { .tx on .txd0  .rx on .rxd0 }`, 07b), and the board joins its lines to the bridge's, crossed by hand, since a join pairs by name (05 4.2). A pin joined directly carries no line (07b 4.2.3), so the header's contacts for GPIO43 and GPIO44 join the lines (`.headers.gpio43 ~ .mcu.uart0.tx`), and the whole-header join leaves the four pins out. The lock records the assignment (`[EasyduinoEsp32s3.pins]`). Parity exceptions `the offered bus` and `pin functions`.
- **The receptacle provides `UsbCSinkReceptacle`,** whose shell is its pin `.shell`: the example's `.shield` row is that pin, with no join in the part (exception `the receptacle's shell`). The two receptacles' grounds are joined to VBUS's ground, since one board has one GND (05 4.5).
- **The buttons provide `Switch`,** as `rp2350_minimal`'s does (exception `the port's switch`), and the headers state `.assembly ?= AssemblyMode::Hand` and an invented order row, `DEVKITC-HEADERS-1` (12-no-mpn; `ports::INVENTED`).
- **The pours are areas** (`Pour` on Top and Bottom, `Plane` on Inner1 and Inner2; exception `areas`), and the regulator is `LdoIc` (exception `provider kind`).
- **A group's tail gets its own doc note** (`en_100n[1]`, `notes.rs`), where the old path's bank had one (exception `a tail's own doc`).
- **The LED's KVL relation is no note** (exception `derived relation`): a chain writes none, and the DC analysis does its work (design 4.6).
- **No current is evaluated.** The ESP32-S3 module, the CP2102N, the SS8050s and the headers are the example's own parts and state no DC element (std-next has no bipolar transistor, GAPS.md), so each is a boundary (07 4.2.4). The old path gave VBUS and EN lower bounds from the parts it knew (exception `the Easyduino's boundary`).

`orbit` is ported the same way (`tests/fixtures/projects/orbit/`, `src/main.nsm`). Every pick, designator and provider is the old lock's (`JlcTwoLayer1oz`). Choices made, and faults fixed:

- **Fixed (semantics): two spellings of one value were two numbers.** A quantity's prefix was a product with `1e-6` or `1e-9`, which rounds twice, so `0.47uH` and `470nH` had different last bits. The catalog's `470nH +/- 20%` was then not inside the board's `0.47uH +/- 20%`, and no row fit the inductor. `units::to_si` now scales by the prefix's power of ten in one decimal parse, as the old road's `netsmith-quantity` does. The test is `p01_values::two_spellings_of_one_value_are_one_number`. No lock moved, and `rp2350_minimal`'s inductor value is now `3.3uH`, not `3.3uH..3.3uH`. Not changed: `-40degC` is still 233.14999999999998, where the old road rounds the sum to a nanokelvin.
- **Fixed (realize): an interface's doc missed the part whose offer's line is on its net.** The anchors read the nets' pins, and a physical pin that carries a line joins its net only in `nets.rs`. So `usb_uart.uart`'s doc named the bridge and not the MCU. `notes.rs` now counts the pins that lines are put on. The test is `notes::an_interface_on_an_offers_lines_is_anchored_to_the_part_that_offers_them`. The net names still skip that pin (`derived net names`): the UART's nets are named after the bridge's pins.
- **The STM32F030C8's `fn` columns and peripherals are offers:** every I/O is in the pool `Gpio` (`offer .gpio`), and USART1 and I2C1 are offers with each line on its own pin (`.tx on .pa9`). The oscillator and debug functions have no offer: the crystal and the headers join their pins directly. USART1 is joined to the bridge's UART line by line, crossed by hand. Parity exceptions `the offered bus` and `pin functions`.
- **`HroK3_1270` is `HroK31270`:** a type name is UpperCamelCase (02). The project's `kicad.toml` maps the new name (exception `the slide switch's name`). Its contact is a DC statement (`dc resistor` from `.a` to `.com` over a 0 ohm `.contact_resistance`, as std-next's `Switch`), where today's wrote `bridge` and `#[role(current)]`. The push button provides `Switch`.
- **The parts' catalogs are order tables,** as `rp2350_minimal`'s are, and the family rows (the 0806 inductor and the 560 kohm resistor) are in `catalogs/`. The board's `defaults` become `.package &= "0603"` on each member (see above). The ground pour is a `Pour` on the bottom.
- **+3.3V is no rail net.** The TPS63802 states no DC element (std-next has no buck-boost IC), and the board works its voltage out from the divider (`.vout.voltage == .divider.vout`). An equated voltage is not held from outside (`graph/alias.rs`), so nothing holds +3.3V (exception `the buck-boost's rail`), and no current on it is evaluated (exception `ORBIT's boundary`). Open: whether a board rail that both states a voltage and works it out should be held, when no element holds it.
- **A part's own `==` is a relation note** (the MCP73831's `.charge_current == 1000V / .rprog`), which the old path left out (exception `a part's own relation`).

## A net's derived name (2026-12-25)

Taken for the owner's review (#1869): **a net nobody names is called after its part pin whose path sorts first**, segment by segment, names by byte order and indexes by number (`.caps[2]` before `.caps[10]`), still leaving out the pins of bundles. Page 05 4.5.4 said its first part pin in the board's order of declaration, which broke the design rule that statement order never matters (`docs/DESIGN-RULES.md`): reversing the statements of `status_indicator` renamed `net-status_indicator.bypass.a` to `net-power_in.mating.contacts[0]`, and the schematic and the board changed with it. The design rule wins.

- **Where.** Elaborate's `naming_pin` (`nets.rs`) takes the part pin first by `messages::path_order`, and failing one the pin of an open generic, of a line, or any pin, each first by path, as before. Realize's design net made of a line's net and its pin's takes the name of the one whose pin ranks lowest and sorts first, not the first by net id, which also followed the order of declaration. A system's board's name is cut to the board's path from whichever pin the name came from.
- **What moved.** Only net names, and the order of the lists sorted by them, in the ports' and the projects' design files and in elaborate's, resolve's and realize's snapshots. Five of the nine ports that differed from the old road in realize's parity exception `derived net names` now match it. The other four differ only by std-next's pin paths (a header's `.mating.contacts[0]`, the LMR16006Y's `.en`).
- **Settled by the owner's answer of 2026-12-27 (was left open).** An alias (a part's pin with no row, joined inside the part to one with a row, 07 4.1.4) is a part pin, so it could name a net: `net-t.i2c.levels.reference.pos` sorted before `net-t.vdd.pos`, and `net-mcu.twim0.levels.reference.pos` before `net-mcu.vdd.pos`. Now a pin with a row ranks before an alias (`naming_pin`, page 05 4.5.4), so the names are `net-t.vdd.pos` and `net-mcu.vdd.pos`, and a header's nets are named by its pins again (`net-header_east.p2`, not `net-header_east.mating.contacts[1]`), as on the old road.

## DC analysis: the buck's catch diode (2026-12-25)

The release blocker of the switch plan's R5 (owner question 3): the LMR16006Y's catch diode carried no current on the reset road, so the `buck_converter` port's switch node and GND were 0.15 mm and 0.24 mm wide where the old road gave 0.32 mm and 0.42 mm. The tests are resolve's `d07_point::a_switching_regulators_catch_diode_carries_the_off_share_of_its_output`, `d07_point::a_diode_across_the_output_the_other_way_round_is_no_catch_diode` and `d07_ranges::a_catch_diodes_share_is_its_hull_over_the_input`, and realize's `currents::the_bucks_switch_node_carries_the_switch_and_the_catch_diodes_share`.

- **Taken for the owner's review: a switching regulator's catch diode carries its share (page 07 4.2.10).** The language had no way to say it. A relation `.catch.current == -.sw.current * (1 - .sw.voltage / .vin.voltage)`, today's, is the quantity's first definition (an equation comes before the DC analysis, `causal.rs`), so the analysis's 0 becomes an agreement check that fails, and the pins' currents, which size the copper, stay the analysis's. No operand of `dc switching_regulator` names a catch path, and `BuckIc`, which states the DC statement, does not know its providers' `support` parts. So the rule is the analysis's, and needs no new syntax: a `dc diode` from the net of a switching regulator's output's negative pin (anode) to that of its positive pin (cathode), the only one, is its catch diode, and the analysis gives it `(1 - Vout / Vin) x` what the output gives, the off fraction held to `0..1`. The share goes into the anode and out of the cathode and is the diode's `current:`, so the LMR16006Y's trial is judged with it, and `std-next/GAPS.md`'s row is closed.
- **The share is on top of the balance, not in it.** The output still gives the inductor's whole current, which the switch pin carries while the switch is on, and the input draws what the output gives, so the power balance is unchanged. A balanced average (the switch pin giving `D x I`, the diode the rest) moves no net's current: the switch node would still carry 0.5 A, 0.15 mm. On top, the switch node carries the switch's 500 mA and the diode's 374 mA, 0.32 mm, as the old sum did. The cost of the choice is that the analysis's currents no longer sum to zero on the switch node and GND, by the share; nothing reads that sum but the copper's sizing, for which it is the conservative reading.
- **GND is 0.32 mm, not the old 0.42 mm.** It carries the IC's ground pin's return (500 mA at most) and the share, 874 mA. The old sum added the input's 203 mA as well. The port's input header states no current, so the input's return leaves the board through its rail and no pad carries it. That is the port's input, not the catch diode, and it is the parity exception `the input's return`; the switch node's own difference (374 mA where the old sum's was 376 mA) is the divider's output, 3.436 V at most where the old sum took 3.465 V.
- **What the share reads is the regulator's input voltage, its output voltage and what its output gives,** and nothing of the regulator's efficiency: its atoms (`dc/range.rs`, `catch_islands` and `catch_params`) are those of the islands that say what the output gives and the held values of the fixed nodes. Taking the regulator's whole island doubled the vertices of every inner bound that read it, and the port's search ran out of work after 5 tries; with the narrower set it takes 16 tries and 33.6 M work units, against 31.5 M with no catch diode. The quantity graph lets the output's network read what the input's reads (`causal.rs`).
- **A diode or a regulator in a tail is no catch path,** and neither is a second diode across the same output: a share per copy, or split between two, is a rule nothing needs yet.
- **Left for the owner:** whether a board should be able to say a catch path the rule cannot find (a diode across the output behind a sense resistor, or a buck whose switching node is not the regulator's output), which needs syntax: an operand of `dc switching_regulator` (`catch:`), or a member of `BuckIc` that a provider's `support` part is joined to. Neither is added.

## P3's part facts, the heights (2026-12-25)

`.height`, `.standoff` and `.pin_protrusion` are built-in members of every part (P3 3.1), read by `netsmith-realize` into the design's `heights`, `standoffs` and `protrusions`, and std-next's catalogs carry today's heights (switch plan section 6, items 59 to 64). Each choice below is one P3 leaves open, taken for the owner's review:

- **A range is read at its worst case.** P3 types each fact as a `Length` and says nothing of a range (`.height &= 2mm..2.5mm`). The design takes a height and a protrusion at their most and a standoff at its least, the values a height limit and the gap under a body must hold for. The old road refused a range.
- **A standoff of `0mm` is not listed in the design.** It is the default, and the design file leaves it out, as the old road did, so the committed design files do not grow a line for every part.
- **"A strict run" is strict constraints** (`--constraints error`, `constraints = "error"`): what already makes `height_unchecked` and `case_unchecked` errors. `--strict`, which makes the guidelines errors, does not. One flag for both would be a change to the command line, for the owner.
- **Declaring a part fact** gives page 12's rule, `12-builtin-declared`, with P3's message: `` every part has `.height`; narrow it, do not declare it ``. The other built-ins keep page 12's "narrow it or give it a default".
- **A project file of a family must carry the `height` column** once std's order header lists `.height`: page 08's header rule (a file with no column of the header is an error) is kept, though `.height` is optional and its cells may be empty. The ports' project files gained the column. Letting a file leave out an optional column would be a change to page 08.
- **`.turn_step` is not built.** P3 lists it with the three, but the placer reads the old road's turn step, and no port states one. It joins them when the placer reads the reset road's design.
- **The unchecked height's message** is the old road's, which says `.spare.height &= 8mm`, a narrowing in the circuit, as P3 3.1.1 allows. It does not name the row or the part's definition as the places a height may also be stated.

## A system's board: its rail's current and its layout file (2026-12-25)

Found by moving `netsmith-cli`'s `system_layout.rs` to the reset road. A board that states `.output.current &= 0mA..50mA` built alone and failed in its system with `there is no KiCad symbol for a CatalogLdo`; and a member's layout file was read beside the system's source. The tests are realize's `std_next_connector::a_member_whose_rail_states_its_current_builds_in_its_system`, resolve's `s_search::a_search_with_no_end_in_sight_stops_at_its_budget`, and the moved `system_layout.rs`.

- **Fixed (resolve): a bundle's current is summed at each of the DC analysis's solutions.** 12 4.2.5 makes a board's bundle pin's `.current` the sum of its part pins'. The quantity graph summed their ranges, each the hull of its own island. In the system the regulator's output gives what the LED board draws, and the header's contact carries it away: two currents that cancel at every point, whose ranges, -16.8..-7.3 mA and 7.3..16.8 mA, summed to -9.5..9.5 mA. Over that range `&= 0mA..50mA` is a widening, so every row was refused (alone, nothing draws, and the sum is 0). Where the analysis gives every term, the port's current is now the analysis's (`graph/nodes.rs`, `port_sum`), which sums the terms of one island inside its hull (`dc/range.rs`, `pin_current`), and the rail's current is 0 A. Not taken: a port of one pin (its sum is the pin), a term with a multiplicity, and a net a system's join of ports links, whose board pin the analysis gives as the link's current. The resolve snapshots moved only by tighter bounds of bundle currents (the buck's feedback port from ±1.9 uA to 0), apart from two divider pins of the buck whose outer bound is 0.14 uA wider, with what they reach unchanged.
- **Taken for the owner's review: a search that stops at its budget is an error (`08-search-stopped`).** It was a note, and left its group's parts with no row, so a later stage failed on what was missing: the export, for want of a package, said there was no KiCad symbol. 12 4.1.4 asks every fitted part for an `.mpn` when the design is solved, and the old road's give-up is an error too. The message names the parts left with no row, four and a count of the rest: `` the search stopped after N tries, and left `.a`, `.b`, `.c`, `.d` and 2 more with no row ``. Its words still await review.
- **Fixed (fabricate): a member reads the layout file beside its own file** (issue #1327), as on the old road. `netsmith_fabricate::layout::defined_in` answered no file for a board the reset road built, so every member read the system's. It now takes the file of the member's board definition from the reset road's sources, named from the project's root as the project's loader names it, so a dependency's board still keeps the system's file.

## DC analysis: a pin current that reads the analysis (2026-12-25)

Issue #1885. Page 07 4.2.7 says the DC analysis and the relations are one system, solved together. The resolver ordered every relation before the analysis: a pin current that no element names and that a relation states was an input of the analysis, worked out with no DC (`dc/netlist.rs`, `has_value`). So `.power_in.p1.current &= -.reg.vin.current` was never evaluated (its bounds were the whole line, with no message), and the `buck_converter` port's GND was 0.32 mm where the old road gave 0.42 mm. The tests are resolve's `d07_reads::a_pin_current_stated_from_what_the_analysis_gives_is_worked_out_from_it` and `d07_reads::a_pin_current_the_analysis_reads_back_is_a_cycle`, and realize's `currents::the_bucks_switch_node_and_ground_carry_the_catch_diodes_share_and_the_inputs_return`.

- **Taken for the owner's review: such a value is ordered after what it reads (page 07 4.2.7).** A parameter of the analysis whose quantity reads a DC quantity is a late one (`Param::Late`). At a point the board is solved, each late parameter worked out from the solve, and the islands that read one solved again, until none changes; over a box, its range is its value over the outer bounds of what it reads. No syntax changes: `&=` and `==` read the analysis as any relation does.
- **Taken for the owner's review: a value the analysis reads back is an error, `07-dc-cycle`.** The netlist follows what each late parameter reads (the islands whose solutions give it, the held pairs whose currents it sums, the other late parameters) and refuses one that reaches itself: `` `.hdr.p1.current` reads `.cell.rail.pos.current` of the DC analysis, which reads it back `` (a header across a coin cell, stated as what the cell gives). It is unknown, and what reads it is not evaluated. Not iterated to a fixed point instead: such a statement says nothing the analysis does not (the cell gives what the board draws), and a fixed point of an arbitrary relation may not exist or be one. A read through an island that waits (a pin whose current nothing gives) is no cycle: it has no value either way, as std's `Rail` writes `.neg.current == -.current` on a part with no DC statement.
- **The quantity graph no longer orders these currents before the analysis** (`graph/causal.rs`): a current stated for a pin that no element names is not among what a network reads, so the netlist orders it, and a stated current that reads its own network is the error above, not a circle of equations (04 4.5.3).
- **The search's sound refusal reads outer bounds only** (`Ranges::outer_only`, `search/dfs.rs`). The header's rating check (`abs(.p1.current) <= .mating.pin_current`) now reads the regulator's input current, and each refusal over a box asked for its inner bound too: 4,096 point solves for each, which the refusal never reads. With them the port's search stopped after 3 tries at 54 M work units; without them it takes 16 tries and 4.2 M, against 16 and 33.6 M before this change (every other port's picks, locks and design files are unchanged, and their work falls with the buck's). The judge's exact verdict still reads both bounds.
- **What moved** is the `buck_converter` port only: GND carries 1.075 A, 0.42 mm, as the old road's 1.078 A, 0.42 mm; the input header's two pins are branches of 201 mA; the parity exception `the input's return` is gone, and `the divider's output` names GND too (the input's 201 mA where the old sum's was 203 mA). R5 of the switch plan is updated.
- **Left open:** a boundary pin's current sums a late injection and the island it reads as two ranges, so the 12 V rail's own current is -0.2..0.2 A over the box where it is 0 at every point; nothing reads it but the copper's sizing, which reads the parts' pins.

## The swap to a nearby row on the reset road (2026-12-25)

Issue #1864. On the old road the swap is for a generic part no row stands for, and writes a row's value into the source. On the reset road such a part does not build, so the swap is offered for a part the resolve did pick a row of (`netsmith_resolve::nearby`, `crates/netsmith-workspace/src/swap_reset.rs`).

- **Taken for the owner's review: the rows offered are the order's rows its filters leave, nearest the pick.** Near is the sum over the columns of `|ln(a / b)|` of two range cells' middles and `1` for any other cell that differs, `.mpn` and `.manufacturer` left out; ties keep the order of preference. Three are offered, as the old road's nearest rows.
- **Each row is judged by resolving the board again** with the build's lock, the order's pick changed to the row, and `locked: true`: every other choice stays, and a row that breaks a relation fails with the resolve's error. A row that fails is not written.
- **Taken for the owner's review: the swap writes the lock, held.** The part's entry of `[Board.picks]` gets the row's manufacturer and `.mpn` and `held = "chosen with the swap"`, so the next build picks it first and `project lock --update` keeps it. The source is not touched. With no lock beside the source, the lock the build records is written with the entry changed.

## The ports' routes after the switch (2026-12-25)

PR 1 step 3 (a). The new road names a header's nets by the contacts of its mating (`header_east.mating.contacts[0]`), where the old road named them by pin (`header_east.p1`). The orbit reproduction's committed routes are keyed by net name, so `reproduce::the_orbit_reproduction_has_the_originals_copper` found no copper for 13 nets.

- **Taken for the owner's review: the reproduction's routes are re-keyed by the new derived names; the copper is the original's.** `examples/orbit/reference/agent/main.routes.toml` is the file `routes import` writes now. Mapping the old file's 13 net headers by `net-header_{east,west}.pN` to `net-header_{east,west}.mating.contacts[N-1]` gives the new file byte for byte, so no track, via or zone moved. The rp2350 and easyduino imports are byte-identical to the committed files.
- **A test holds it:** every net that a port's `reference/agent/*.routes.toml` names is a net of the new design, so a rename on the new road cannot leave copper behind.

## DC analysis and checks: four faults the guide found (2026-12-25)

Issue #1901, found while rewriting the guide's standard parts chapter. The tests are resolve's `d07_ranges::a_rail_behind_a_chain_whose_load_is_a_stated_pin_current_has_both_ends`, `d07_ranges::a_mos_switch_whose_gate_is_on_a_held_rail_keeps_the_state_its_drive_gives`, `d07_ranges::an_input_that_only_a_pull_up_holds_reads_its_supply` and `j09_checks::a_check_whose_outer_bounds_break_it_everywhere_fails_with_no_point_reached`. No pick, lock, design file or snapshot moved; the buck's search does 40 more point solves (4,220,401 to 4,221,805 work units), and no other port's work changed.

- **Fixed (DC over ranges): a voltage to a fixed node an island does not touch.** A rail fed through a chain whose load is a header's pins, stated, reaches its ground only through those stated currents. The island's solves set only the held values on the paths to the fixed nodes it touches (the supply's `pos`, the reference), so the ground's potential was in none of them, and the rail's voltage had no outer bound; a resistor as the load touched the ground and gave one. The voltage is now the island's to a fixed node it touches, plus the held values from there (`dc/range.rs`, `across_to_held`). The sum only widens, and is exact where the held values on the second path are ones the island does not read, as here. The same fault made faults 3 and 4 below.
- **Fixed (DC over ranges): a MOS switch's state is ruled out as a diode's is.** The outer bound kept both states of every MOS switch, so an LED under a switch whose gate is on a logic rail of its own reached 0 A, and `.led.current &= 5mA..15mA` failed. The point solve was right (the gate is on a fixed node, so `joined(gate)` holds); the outer bound never read the gate. A state is now dropped when the gate drive is on the wrong side of the threshold at every vertex (`Solution::agrees`, the point solve's own judgement): a quantity of the state's network less a parameter, monotone in each, as a diode's condition is. A gate nothing sets still keeps both.
- **Taken for the owner's review: a comparison whose outer bounds break it everywhere fails, with no point reached (page 09 4.1).** `check min(.output.voltage) >= 5V` on a load switch's output, 4.72 V at its lowest, was not evaluated and passed silently: `min(x)` is a value no point is known to reach, so it has an outer bound alone, and a comparison of a side with no inner bound was not evaluated (`judge_rel.rs`, `unreached`). Page 09 keeps "not evaluated" for a member with no value; this one has a value, and every value the outer bound holds breaks it, so it fails, as `==` of two outer bounds that share nothing already did. **Left open:** a comparison the outer bounds break only in part, with no inner bound, is still not evaluated and listed, not reported: `min(.output.voltage) >= 4.72V` at that exact end (the outer bound is 1e-12 wider for rounding). Its reason, "the operating point gives no value it reads", is not what happened; the wording is for the messages' review.
- **Taken for the owner's review: an input that only a pull-up holds reads the supply, not "not evaluated".** The issue asked for "not evaluated", as `std-next/GAPS.md`'s `PullUp` row said the analysis gives such a line no voltage. But page 07's input draws nothing (open question 4b), so the pull-up carries nothing and the line sits at its supply: the SN74LVC1G04's input reads high, and `Logic`'s check holds. It failed only through the first fault (the line's voltage had no outer bound, and a widening fails). The GAPS row and `PullUp`'s gap comment now say so: a line with a pin whose current nothing states still has no voltage.

## The pick lock's messages on the reset road (2026-12-25)

Issue #1908, PR 1 step 3 (a). Moving `netsmith-cli`'s lock tests to the new road kept ten of them failing on purpose; none stays red. The fixes are in `netsmith-pipeline` (`reset.rs`, `reset/lock.rs`) and `netsmith-cli`'s `build.rs`.

- **Fixed: a held row that no longer passes is an error** (items 1 and 2). `project lock --update` and `--check` first resolve with the lock held (`locked: true`); when that fails, the run stops with the resolve's errors and says to name the part with `--update --part` or remove its `held` line. A partial update says "name them to take a new pick".
- **Fixed: `--part` on a held row says `(no longer held: <reason>)`** in its diff line (item 3).
- **Fixed: the note on a lock that differs names the parts** (item 5): "`r2` is not in the lock", "`r2` is in the lock as `X`, and is no longer a part of the board", "`hole` has no designator in the lock (it is numbered H1)", and it points to `netsmith project lock --update`. `--locked` lists the same lines.
- **Fixed: a dropped part's designator leaves the lock** on `--update` (item 6), and the moved picks of the file are listed with the rest.
- **Fixed: a designator that is not one is refused** (item 7), naming the file, the part and the form ("R1", "TP12").
- **Fixed: a source the manifest leaves out of the locks reads no lock** (item 8, `Settings::unlocked`), and a file beside the source that is not a lock stops `board build` with exit 2 (item 9).
- **Fixed: a project row that repeats a built-in part names `std/catalogs/<family>.csv`** (item 10). Std's catalog files are named so in the messages. One family in two of the manifest's `catalog_dirs` folders is now an error naming both files (13 4.6); it was merged without a word.
- **Taken for the owner's review: `13-lock-moved` does not say why** (item 4). The tests now assert "the lock's X for `.r1` no longer fits", not the relation and its numbers. The resolve knows only that the row fails with the rest held; naming the relation means judging the row alone, which is the explain command's work (#1909).
- **Taken for the owner's review: the lock diff of a hand pick no longer says the row was taken for the hand pick, nor where the source states it.** The diff lists the pick like any other (`hand_picks::the_lock_diff_takes_the_hand_picked_row_and_the_solvers_when_it_goes`). `the_note_of_a_hand_pick_names_the_manufacturer_and_its_own_place` is deleted, with a row in the switch plan's §3.9. A failing hand pick's error no longer names the narrowing to write.
- **Taken for the owner's review: a built-in row repeated by the project says no "what differs".** The error names both files and lines, and the rule (08) refuses a repeat whether or not its cells differ.

## The memory of a build on the reset road (2026-12-25)

Issue #1931, PR 1's fix-ups. `scale::memory_grows_about_linearly_with_the_board` measured the peak memory of the 4-, 8- and 16-channel scale boards at 159, 413 and 1,348 MB, a ratio of the increments of 3.68 against a limit of 2.6 (about 4 is the square of the board). The board builds with no KiCad library, so neither the placer nor the router runs; the check takes 52 MB at every size, and the realize and the export under 3 MB.

- **The stage is the resolve's DC over ranges** (`netsmith-resolve`, `dc/range.rs`, `Ranges` in `operating_point`): 78, 296 and 1,155 MB of the totals. The line assignment before it grows linearly (21, 47, 99 MB).
- **Two caches of `Ranges` hold a copy of the whole board per entry, and the entries grow with the board.** `points`, a solve of the whole board for each point the inner bounds reach (8,707 at 16 channels, about half of them read again), is bounded by its entries (`CACHE_BOUND`, 20,000), not by what they hold. `prepared` clones the whole netlist for each island (`Prepared::new`, 236 islands at 16 channels), and each `Sample` of a run keeps the potentials of every node.
- **Tried and not taken:** a budget of numbers on `points` and a bound on `prepared` bring the peaks to 123, 153 and 217 MB (a ratio of 2.14), but the 16-channel build takes 86 s against 71 s, as the dropped points and islands are solved and cloned again. The fix that keeps the speed is a `Prepared` that keeps only its island's parameters and elements beside a shared netlist, which changes the island solver's interface; that is #1931's work.
- **Taken for the owner's review: the test is `#[ignore]`d with the issue named**, and its limit is unchanged, so it passes again when #1931 is fixed.


## `catalog check` after the old road (2026-12-26)

Switch PR 2, step 3a. With no `--reset`, `catalog check` measured the rows of the old road's built-in catalogs, against the definitions of the old std. Those go with the old road.

- **Taken for the owner's review: `catalog check` measures the standard library's catalogs (`std/catalogs`) always, against the kinds of the new std**, what `--reset` did. A project's own catalogs are measured as before. The hidden `--reset` flag stays, accepted and doing nothing, so no command line of 0.13.0 breaks.

## Fab, the workspace and the tools off the old road (2026-12-26)

Switch PR 2, step 3b. `netsmith-fabricate`, `netsmith-workspace`, `netsmith-tools` and `netsmith-3d` no longer depend on the old checker, solver, design stage or quantity crate.

- **Taken for the owner's review: `catalog add --to` checks a row's package against the new std's parts, with or without `--reset`.** `package_check::Context::of`, which it reads when it is given no `--reset`, took the kinds of the old std (`std-old`'s catalog-backed parts) and their footprints. It now takes the new std's and the project's, as `--reset` did. A project row of a kind only the old std had is no longer matched to a footprint, and a row the old std's mapping refused may now pass, or the other way round. There is no old std left to read once the old road is gone.

## The catalog commands after the old road (2026-12-26)

Switch PR 2, step 3c. The old road's catalogs (`data/jlcpcb/catalog/`, `data/offers/`) and the code that read and wrote that format are deleted.

- **Taken for the owner's review: `catalog refresh`, `catalog add` and `catalog age` work on catalogs of page 08's format always**, what `--reset` did: a row carries its supplier codes, there is no offers file, and a refresh writes nothing (there is no `checked` cell). The hidden `--reset` flags stay, accepted and doing nothing. A catalog of the old format (a member column after `source`) is refused with the message `--reset` gave, which names `std/catalogs/` as the format to follow. `--dry-run` is kept and changes nothing, since no refresh writes.
- **Taken for the owner's review: the editor's "Check parts against LCSC" checks the project's catalogs in page 08's format**, as `catalog refresh` does; it wrote the `checked` cell of the old offers files before.
- **Taken for the owner's review: `data/jlcpcb/considered.csv` is kept.** The brief listed it to delete, but nothing builds from it and it is not a file of the old road: it is the record of the parts looked at and not offered, which `data/jlcpcb/README.md` and the `netsmith-dev-add-part` skill name as where a rejected part goes. Deleting it is one `git rm` if the owner wants it gone.

## The names after the switch (2026-12-26)

Switch PR 3. The names that said "reset", meaning the road the new language was built on during the switch, now say what the thing is; an electronic reset (a pin, a button, a net) and a reset of the view keep the word.

- **Taken for the owner's review: the pipeline's modules.** `netsmith_pipeline::reset` is gone: `stages` (the build of a source, `Settings`, `Road`, `outcome_at`, `add_packages`), `std_lib` (std embedded and read), `sources` (the files a source is built with), `physical` (the physical file's bridge), `process` (the process seam), and the lock in `pick_lock` (`read_lock_beside`, `settle_lock`), with `pick_lock::refresh` (what `project lock` does) and `pick_lock::old_files` (the 0.12 lock and pin file). The power tree from the resolve is `power::tree`.
- **Taken for the owner's review: the other crates' modules.** `netsmith_catalog::reset` is `netsmith_catalog::rows`; `netsmith_lint::reset` is folded into the crate's root (`netsmith_lint::lint`); the workspace's `reset_source`, `reset_system` and `swap_reset` are `source_names`, `system_view` and `swap_rows`.
- **Taken for the owner's review: `Trace` is a struct and `Language` is gone.** `Trace` had one variant (`Reset(ResetTrace)`), so it is now what `ResetTrace` was, and the branches for a board with no trace are gone. `Language` had one variant too: the workspace holds the `Settings` (`Workspace::with_settings`, which took the place of `with_language`). `Outcome::reset_lock` is `Outcome::lock`.
- **Taken for the owner's review: `NETSMITH_STD` names a checkout to read std from, and `NETSMITH_RESET_STD` is still read when it is not set**, silently, so a setting that worked keeps working.
- **Taken for the owner's review: the hidden `--reset` flags stay** (`catalog`, `catalog check`, `project init`, `part from-symbol`, `import port skeleton`), accepted and doing nothing; their fields keep the name. `catalog add`'s refusal of a row the catalog has names `catalog refresh --lcsc` without `--reset`.
- **Taken for the owner's review: a few messages lost the words "the reset road"** (the bridge's refusals, "a build needs a file in a folder", "is not a module of the sources it is built with"); none is an error that was not one before.
- **Taken for the owner's review: the test files, the template and the recipes were renamed** (`tests/reset*.rs` by what they test, `templates/main.nsm`, the recipes `bom-swap`, `part-card-solved` and `source-definitions`, the fixtures `two_boards_source`, `carrier_and_cards_mates` and `led_swap`, kept apart from `two_boards` and `carrier_and_cards` so the recipes' sessions stay as they were).

## netsmith-lang after the old road (2026-12-26)

Switch PR 4. `netsmith-lang` keeps the physical file's grammar alone (imports, `enclosure` and `physical for` with declarations, relations, `case`, `row`, `within`, `route`, `polygon`, `anchor`, `soft margin` and `keep ... between`) and its formatter; the circuit grammar, `code_fingerprint`, `bare_names`, `expand_groups` and `parse_expr` are deleted. Every committed physical file and every physical text of the guide, the skills and the tests parses to the same tree and formats to the same bytes.

- **Taken for the owner's review: the note `this file is in the language of netsmith 0.12 and before; see docs/MIGRATING.md` is dropped** (switch plan A6). It was added when the new parser refused a file that the old parser read cleanly, so it was the one thing that kept the old circuit grammar. There are no users of 0.12 to tell. `docs/MIGRATING.md` no longer promises it; an old source stops at its first error as before.
- **Taken for the owner's review: a circuit statement in a physical file is now a parse error.** A join (`~`, `~>`, `?~`), `alternate`, a module's `physical "..."` line, an `at` after a value, a group (`4 x Kind`), an attribute, a call, an enum variant or steps were read by the parser and refused later by the bridge ("does not read this statement", "a physical file's statement has no `at`"); they now stop the parse at their line. The bridge's messages for `within`, `route`, `polygon`, `anchor`, `soft margin` and `keep` are unchanged. No committed file holds one.
- **An option, not taken: rename `netsmith-lang` to a name that says what it reads now** (`netsmith-physical`, say), or fold it into the physical spec's crate when that is built.

## The owner's answers, 2026-12-27

- **A switching regulator's catch path is stated, not found by its nets.** `BuckIc` gains an optional member `.catch: Diode optional`; `dc switching_regulator` gains an operand, `catch: .catch`; an asynchronous IC's `support` section fills it (the LMR16006Y's `.catch: Schottky`). Page 07 rule 10, which took a diode from the output's negative net to its positive one as the catch path, is removed, so there is one way to say it, and a diode behind a sense resistor or off a switch node that is not the output works. Page 07 and the resolve change with it.
- **A net's derived name prefers a pin with a row to an alias** (the open point of "A net's derived name"): `net-t.vdd.pos`, not `net-t.i2c.levels.reference.pos`. The examples' routes and design files are re-keyed with it; no copper moves.
- **Kept as taken:** a search that stops at its budget is an error (`08-search-stopped`); a value the DC analysis reads back is an error (`07-dc-cycle`); the 0.12 note is dropped.
- **One flag for a strict run.** `--strict` makes every warning an error, `height_unchecked` and `case_unchecked` among them. `--constraints` goes, with no hidden alias and no help text that points to `--strict` (the owner wants no two flags for one thing): a breaking change, with its `docs/MIGRATING.md` entry. Relaxing requirements to warnings stays in the manifest (`constraints = "warn"`).
- **Not to be argued:** "nothing needs it yet" is no reason to leave a known gap open.
- **P2 and P3 are accepted** (`docs/spec/physical/02-the-physical-file.md`, `03-part-and-net-facts.md`): their grammar goes into `netsmith-syntax`, and #1906 (a part's own keepout), #1910 (the physical file's statements the bridge refuses) and #1911 (a part's layout guidelines and a net's routing requirements) are ready.
- **Second sources are derived, with no syntax** (#1915): the search knows which rows meet every requirement of a part; fab lists the next best of them as second sources in the BOM, and the lock records them so they do not drift. Nothing is written for them.
- **#1926 needs no answer:** page 14 (accepted) says a burst and a hold-up are std rules over ranges (a peak current, a charge, a capacitance) and a supply taken away is a `case`; a charge time is a std rule of the same kind.

## Decided: how a provider names its catch diode (2026-12-27)

**Decided on 2026-12-27: option A, with A1.** The owner's words: "whatever option is the flexible long-term option for best support". A generic may hold a part member, which its part providers fill in their `support` sections; it may be `optional` or required (a required one every provider fills, `06-member-not-filled`), which settles the point left open at the end of this section. `BuckIc` declares `.catch: Diode optional`, and std states `generic Schottky provides Diode`, since every member and rule of `Diode` holds for a Schottky (std's `Schottky` was a copy of them). A `Diode` member is then picked from `CatalogDiode` first and from `CatalogSchottky` only when no row of the first holds. Pages 04, 06 and 07 say it; the section below is the question as it was put.

The 2026-12-27 answer says a switching regulator's catch path is stated: `BuckIc` gains `.catch: Diode optional`, `dc switching_regulator` gains an operand `catch: .catch`, and an asynchronous IC's `support` section fills the member (the LMR16006Y's `.catch: Schottky`). Page 07 rule 10, the guess from the output's nets, goes.

The operand is fine. The way a provider fills the member is not something today's language can say. Both designs below give the same page 07 change; they differ in how a provider's diode reaches the operand.

### Why the answer's form fails today

A minimal `generic BuckIc { .catch: Diode optional }` with a provider whose `support` section declares `.catch: Schottky` gives four faults in the checker:

1. **`06-generic-holds-part`, page 06 4.3.1.** A generic holds "a member of a generic of values only ... and no member of a generic with pins". `Diode` has pins: `` a generic holds pins, values, interfaces and relations, and `.catch` is a Diode (generic); each provider holds its own circuit ``.
2. **`04-optional-not-value`, page 04 4.5.2.** `optional` is for values, and for a pin of a generic or an interface. A part member may not be optional, and "not given" means nothing for one: `only a value may be optional; a pin that may float says so in its pin table`.
3. **`06-provider-redeclares`, page 06 4.4.1.** A provider narrows and joins its generic's members, and does not declare them again: `` `.catch` is declared by BuckIc, which this part provides; do not declare it again ``. No rule lets a `support` part stand for a generic's member.
4. **The types, page 06 4.4.2.** std's `Schottky` is a generic of its own, not a provider of `Diode`, so `.catch: Schottky` is not a `Diode`. Writing `generic Schottky provides Diode` would fix the type, but a generic that provides a generic "stands for it with all its own providers": every `.d: Diode` on every board would then be offered the Schottky catalog's rows too.

### What both designs share: page 07

The elements' operands table gains an optional operand:

| Element | Operands |
|---|---|
| `switching_regulator` | `input`, `output`, `efficiency`, `catch?` |

Rule 4.2.3 says how `catch:` differs from the other operands: it names a part, not a pin, a rail or a value.

> `catch:` names a member of the part that is itself a part with a `dc diode` statement: a part of the `support` section, the catch diode of an asynchronous buck. A synchronous regulator gives no `catch:`.

Rule 4.2.10 is rewritten:

> **10. A switching regulator's catch diode carries its share of the period.** The diode its `catch:` operand names is the catch path of an asynchronous buck (the LMR16006Y's Schottky from ground to SW). The analysis holds the output at its average, where such a diode blocks, but it conducts the inductor's current while the switch is off. So the analysis gives it `(1 - D) x I`, with `I` what the output gives and `D = Vout / Vin`, the output's voltage over the input's, held to `0..1`. The share enters the anode, leaves the cathode and is the diode's `current:`, on top of what the network's solve gives it. It is in no balance: the output still gives the inductor's whole current, which the switch pin carries while the switch is on, and the input draws what the output gives. So a net the diode is on carries the switch's current and the diode's together. Where the diode sits is the board's: behind a sense resistor, or on a switch node that is not the regulator's output, it carries the same share. A diode that no `catch:` names gets no share, wherever it is.

The errors table gains three rows:

| Error | Example | Message |
|---|---|---|
| A `catch:` that names no diode | `catch: .boost`, a capacitor | `` `catch:` names `.boost`, a Capacitor; a catch diode is a part with a `dc diode` statement `` |
| A catch diode that is a tail | `.catch: 1..2 x Schottky` | `` `catch:` names `.catch`, a tail of 1..2 parts; a regulator has one catch diode `` |
| One diode named by two regulators | two `dc switching_regulator` (one per rail) with `catch: .catch` | `` `.catch` is the catch diode of two switching regulators (lines 12 and 15); give each its own `` |

The codes are `07-dc-catch-not-diode`, `07-dc-catch-tail` and `07-dc-catch-twice`. The third can happen only inside one part, since every operand is a member of its own part: a dual buck IC with two DC statements, one per rail. In the resolve, `catch_islands` and `catch_params` read the operand, and the search through the nets goes. A 0.13.0 board whose diode the guess found, and that does not name it, still builds, with no share on that diode.

### Option A: the generic declares the member, and a provider's support part fills it

This is the answer as given. It changes three rules on pages 04 and 06, and settles the type with a fourth.

**Page 06 4.3.1** gains a sentence:

> It may hold a member whose type is a generic that parts provide (`.catch: Schottky optional`), when the generic's own providers are parts. Each provider fills it in its `support` section (4.4.1). A path through the generic reaches that member's generic members, as for any picked member (4.3.2).

**Page 04 4.5.2** gains a bullet:

> **A generic's part member may be `optional`** (`.catch: Schottky optional`): a provider may have no such part, and then the member is not given. A rule reads it inside `if given(.catch) { ... }`, or bare into an optional operand of a DC statement (`catch: .catch`). `optional` on a part member anywhere else is an error.

**Page 06 4.4.1** gains a sentence:

> A part fills a generic's part member by declaring it in its `support` section, with the generic's type or a type that provides it: `.catch: Schottky`. That declaration is the one place a provider declares a generic's member. A member that is not `optional` must be filled by every provider.

**The type (page 06 4.4.2),** one of two:

- **A1:** `BuckIc` says `.catch: Diode optional`, and std writes `generic Schottky provides Diode`. Every `Diode` member in every board is then offered Schottky rows (the spread of 4.4.2). The picks of boards with a `Diode` may move, and a design that says `Diode` for a part where leakage matters could get a Schottky.
- **A2:** `BuckIc` says `.catch: Schottky optional`. Every asynchronous buck datasheet in std asks for a Schottky (the LMR16006Y, SNVSA24 p.13), and no pick moves. An IC that asks for an ultrafast diode would need `BuckIc`'s type widened later.

The new errors:

| Error | Example | Message | Code |
|---|---|---|---|
| A provider that leaves a required part member empty | `.catch: Schottky` in `BuckIc`, and a provider with no `.catch` | `` BuckIc's `.catch` is a part every provider carries; declare it in the support section `` | `06-member-not-filled` |
| A provider that fills it outside `support` | `.catch: Schottky` beside the pin table | the existing `06-part-holds-part` | |
| A filling type that does not provide the member's | `.catch: Zener` for `.catch: Schottky` | `` BuckIc's `.catch` is a Schottky, and Zener does not provide it `` | `06-fill-not-provider` |
| `optional` on a part member outside a generic | `.d: Diode optional` in a module | `` only a value, or a generic's part member, may be optional `` (new words for `04-optional-not-value`) | |

The example, with A2:

```
generic BuckIc {
    .kind ?= PartKind::BuckIc
    .vin: Rail
    .sw: Rail
    .fb: Pin input
    .sw.neg ~ .vin.neg
    .efficiency: Number
    .max_output_current: Current
    /// The catch diode of an asynchronous IC, from its support section; none in a
    /// synchronous one.
    .catch: Schottky optional

    dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency,
                           catch: .catch)
    -.sw.current <= .max_output_current

    // What every asynchronous buck's datasheet asks of its catch diode, stated once.
    if given(.catch) {
        .catch.max_reverse_voltage >= max(.vin.voltage)
        .catch.max_forward_current >= -.sw.current
    }
}

part Lmr16006y provides BuckIc {
    .max_output_current &= 0.6A
    pins {
        .cb      passive "CB"   "1" must_join
        .vin.neg power   "GND"  "2"
        .fb      input   "FB"   "3"
        .vin.pos power   "VIN"  "5"
        .sw.pos  power   "SW"   "6"
    }
    support {
        .boost: Capacitor { .capacitance &= 100nF +/- 20% }
        .cb ~> .boost ~> .sw.pos
        .catch: Schottky                    // fills BuckIc's `.catch`
        .catch.anode ~ .vin.neg
        .catch.cathode ~ .sw.pos
        .catch.max_reverse_voltage >= max(.vin.voltage) * 1.25   // SNVSA24 p.13
    }
    order (.mpn, .manufacturer, .package, .efficiency) {
        "LMR16006YDDCR" "Texas Instruments" "SOT-23-6" 0.75..0.90 source "..."
    }
}

part Tps54202 provides BuckIc {             // synchronous: no `.catch`
    .max_output_current &= 2A
    pins {
        .vin.neg power   "GND"  "1"
        .sw.pos  power   "SW"   "2"
        .vin.pos power   "VIN"  "3"
        .fb      input   "FB"   "4"
        .boot    passive "BOOT" "6" must_join
    }
    support {
        .boost: Capacitor { .capacitance &= 100nF +/- 20% }
        .boot ~> .boost ~> .sw.pos
    }
    order (.mpn, .manufacturer, .package, .efficiency) from "tps54202"
}

board BuckBench {
    .v12: Rail { .voltage &= 12V +/- 5%; .pos.net &= "12V" }
    .v3v3: Rail { .pos.net &= "3V3" }
    .reg: Buck<Lmr16006y> { .vout.voltage &= 3.3V +/- 5% }
    .v12 ~ .reg.vin
    .reg.vout ~ .v3v3
    .reg.ic.catch.max_forward_current >= 1A    // reaches the support part
}
```

**What it costs.** Pages 04 and 06 (three rules, two error rows and one changed message), page 07 as above. In the crates: `netsmith-semantics` (`kinds.rs`, `optional.rs`, `provides.rs`, `dc.rs`), `netsmith-elaborate` (a generic's part member that a provider fills is the support part; one it leaves empty is no instance), `netsmith-resolve` (the operand). In std: `regulator.nsm` only. The LMR16006Y's support section keeps its lines, and the ratings every catch diode needs can move up into `BuckIc`. With A1, `diode.nsm` too, and the locks of every example with a `Diode` are checked again.

**What it makes possible beyond the catch diode.** A generic can name any part of its providers' application circuits that some have and others lack, and state once what every such part must meet: an LDO's output capacitor where its datasheet requires one, a crystal oscillator IC's load capacitors, a PHY's magnetics. A board or a module that leaves the IC open (`Buck<Ic>`, `BuckConverter`) reaches those parts through the generic (`.reg.ic.catch`), which it cannot do today, where a path through a picked member reaches the generic's members only (06 4.3.2).

**Its risks.** A1 spreads Schottky rows into every `Diode` pick. Both A1 and A2 add a second way for a member to come into being in a part (declared in its body, or filled from its generic). That is the exception to 4.4.1's "does not declare `G`'s members again", and every stage that walks a provider's members must know it.

### Option B: each provider states its own DC statement

The language changes on page 07 only. `BuckIc` states no DC statement. Each provider writes its own, which page 07 4.2.1 already allows ("A generic may state it for its providers, who then do not"). An asynchronous one adds `catch: .catch`, naming its own support part, which is already a member of the part (06 4.1.2).

```
generic BuckIc {
    .kind ?= PartKind::BuckIc
    .vin: Rail
    .sw: Rail
    .fb: Pin input
    .sw.neg ~ .vin.neg
    .efficiency: Number
    .max_output_current: Current
    // No DC statement: each provider states its own power balance.
    -.sw.current <= .max_output_current
}

part Lmr16006y provides BuckIc {
    .max_output_current &= 0.6A
    pins {
        .cb      passive "CB"   "1" must_join
        .vin.neg power   "GND"  "2"
        .fb      input   "FB"   "3"
        .vin.pos power   "VIN"  "5"
        .sw.pos  power   "SW"   "6"
    }
    support {
        .boost: Capacitor { .capacitance &= 100nF +/- 20% }
        .cb ~> .boost ~> .sw.pos
        .catch: Schottky
        .catch.anode ~ .vin.neg
        .catch.cathode ~ .sw.pos
        .catch.max_reverse_voltage >= max(.vin.voltage) * 1.25   // SNVSA24 p.13
        .catch.max_forward_current >= -.sw.current
    }
    dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency,
                           catch: .catch)
    order (.mpn, .manufacturer, .package, .efficiency) {
        "LMR16006YDDCR" "Texas Instruments" "SOT-23-6" 0.75..0.90 source "..."
    }
}

part Tps54202 provides BuckIc {             // synchronous: no `catch:`
    .max_output_current &= 2A
    pins {
        .vin.neg power   "GND"  "1"
        .sw.pos  power   "SW"   "2"
        .vin.pos power   "VIN"  "3"
        .fb      input   "FB"   "4"
        .boot    passive "BOOT" "6" must_join
    }
    support {
        .boost: Capacitor { .capacitance &= 100nF +/- 20% }
        .boot ~> .boost ~> .sw.pos
    }
    dc switching_regulator(input: .vin, output: .sw, efficiency: .efficiency)
    order (.mpn, .manufacturer, .package, .efficiency) from "tps54202"
}

board BuckBench {
    .v12: Rail { .voltage &= 12V +/- 5%; .pos.net &= "12V" }
    .v3v3: Rail { .pos.net &= "3V3" }
    .reg: Buck<Lmr16006y> { .vout.voltage &= 3.3V +/- 5% }
    .v12 ~ .reg.vin
    .reg.vout ~ .v3v3
    .reg.ic.catch.max_forward_current >= 1A    // reaches it: the board names the IC
}
```

std's real statement also carries page 14's operands (`enable:`, `enable_threshold:`, `enable_delay:`, `soft_start:`, `reverse_drop:`), so each provider repeats four lines, not two.

**What it costs.** Page 07 as above, nothing on 04 or 06. In the crates: `netsmith-semantics` (`dc.rs`, the operand and its three errors) and `netsmith-resolve`. In std: `regulator.nsm`, where the statement moves from `BuckIc` into the LMR16006Y, the LT8641, the RT8059 and the TPS54202. Outside std: `examples/two_buck`'s `BenchBuck`, the buck parts of the test fixtures (elaborate's `Zbuck` and `Zbuck2`, resolve's `Tps54202`), and every place in the guide and the skills that shows a project's own `BuckIc` provider.

**Breaking.** A project's own `part X provides BuckIc` written for 0.13.0 has no DC statement of its own, since `BuckIc` gave it one. After B it is a boundary (07 4.2.4): it builds, but holds no output and draws nothing, and the relations that read its currents are listed as not evaluated. Nothing in Rust may name `BuckIc` to turn that into an error (spec page 12), so it needs `!`, a `docs/MIGRATING.md` entry, and, so that the silence is caught, a question on page 10 that a std `check` could ask of a provider (whether it states a DC statement), which the language does not have today.

**What it makes possible beyond the catch diode.** Nothing new. It uses rules the language already has.

**Its risks.** The power balance, which is true of every buck IC, is written once per IC instead of once in the generic, so two providers can drift (one leaves out `reverse_drop:`, one names the wrong rail). The ratings every catch diode needs stay in each provider. A board that leaves the IC open (`BuckConverter`) cannot reach the catch diode.

### Recommendation

**A, with A2 (`.catch: Schottky optional`).** I first leaned to B as the smaller change, and on the design rules it loses:

- **"Libraries state only what is always true."** The power balance is always true of a buck IC, and that is why `BuckIc` states it. B moves an always-true statement down into every provider. A keeps it in the generic, and lets the generic state once what every catch diode must meet.
- **"One correct way."** B leaves two places a buck's DC physics can live, the generic or the part, and std would use the part while a reader of 07 4.2.1 expects the generic. A's new form, filling a generic's part member, is a single rule with no second spelling. A2 adds no second way to pick a diode, where A1 would quietly widen every `Diode`.
- **"The user chooses the level of abstraction, and each level is complete."** Under B, a board that asks for `BuckConverter` can say nothing about the catch diode its pick carries. Under A it reaches `.reg.ic.catch` through the generic, as it reaches `.reg.ic.fb`.
- **"A part states its own requirements."** Both keep the datasheet's ratings in the part. A also lets the shared ones live in the generic, with the part's citation kept where it tightens them.

What A costs is three rules on two pages and changes in three crates, against one page and two crates for B. B also breaks every project's own `BuckIc` provider without a word. The same need will come back for the next generic with an optional application part, so the language change is worth making now.

Not settled by either: whether a required (not `optional`) part member of a generic is allowed. A allows it as worded above. A narrower A would allow only `optional` ones.
