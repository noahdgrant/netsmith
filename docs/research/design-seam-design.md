# Design: the design-stage seam of the reset language

> Status: the working plan, written 2026-12-22. The owner has delegated the open questions of section 8: each package implements the recommended answer, and the answers are logged as taken.

The four new stages are done: `netsmith-syntax`, `netsmith-semantics`, `netsmith-elaborate` and `netsmith-resolve`. Nothing reads them yet. Everything after the solver (placer, router, schematic, KiCad export, fab, editor, and the committed `<stem>.design.json` files) reads one type, `netsmith_core::Design`, which `netsmith-design` makes from the old `netsmith_check::Board` and `netsmith_solve::Solution`.

This plan builds the other road to the same type: from a `Resolved` (`docs/research/resolve-design.md`) to a `Design`, with no old crate on the way. Spec references are written `PP s.r` (`12 2.1` is page 12, section 2.1). Nothing here is built.

---

## 1. Scope

### 1.1 What goes in and what comes out

**Input:**
- `&Checked`, which holds the `Program` and the `Sources`.
- A `&Resolved` with no error (`Resolved::is_ok`). Its `elaborated.board` is the final instance tree, nets and slots. A system is one tree, and a `Resolved` holds one tree.
- `Held`: the designators the lock records for this board, by path (open question 8).
- `Process`: an `Option<netsmith_core::Process>` the caller gives. The language does not define the members of `Process` yet (12 2, "The board's process": "defined with the layout spec"), so the stage cannot read one from the source (open question 2).

**Output:**

```rust
pub struct Realized {
    pub design: Design,            // netsmith_core::Design, as the old path makes it
    pub sourcing: Vec<Sourcing>,   // one per part of `design.parts`, in the same order
    pub origins: Vec<InstId>,      // the elaborated instance each part came from
    pub designators: BTreeMap<String, String>, // path -> designator, for the lock
    pub notes: Vec<String>,        // things worth knowing that did not stop the stage
    pub work: Work,                // counted, never timed
}
pub struct Sourcing {
    pub refdes: String,
    pub manufacturer: Option<String>,
    pub mpn: Option<String>,
    pub suppliers: Vec<Supplier>,  // the picked row's offers, in the row's order (page 08)
    pub assembly: AssemblyMode,    // netsmith_core::Assembly after C0
    pub assembly_stated: bool,
    pub not_fitted: bool,
}
```

`realize(checked, resolved, &held, process) -> Result<Vec<Realized>, Vec<Diagnostic>>` gives one `Realized` per board: one for a board, one per member board for a system. A `Diagnostic` is the semantics crate's, with its `At` and a rule code.

`Sourcing` is not the old `netsmith_design::Sourced`, which carries types of the old solver (`netsmith_solve::Channel`, `Library`, `Generic`) and checker (`ResolvedRow`). The pipeline's adapter, in the next step, makes a `Sourced` from a `Sourcing`. That is the one place that knows both sides (section 5.3).

### 1.2 What is in and what waits

| Area | In this step | Why |
|---|---|---|
| A board | **In** | The seam's purpose |
| A system | **In**: one `Design` per member board, named after the board's definition, numbered on its own (as `design_system_board`) | Elaboration gives a system as one tree with `System::boards` (elaborate model `system.rs`) |
| Mates and their mated heights (`mates.rs`) | Waits | They read `.mating.seat` and other std members, for the system scene: placement |
| A fab panel (`design_panel`, `PanelSpec`) | Waits | The reset language has no panel construct; it comes with the layout spec |
| The process and stackup | **An input**, not read from the source | The members of `Process` come with the layout spec (12 2, "The board's process"); open question 2 |
| The environment (`environment.rs`) | **Gone from the stage** | std's checks over `board(Environment)` judge it, and resolve's judge reports them (12 4.3.1) |
| Soldering against assembly (`soldering.rs`) | **Gone from the stage** | A std check of `Part` over `.assembly` (12 4.3: what only std's checks read stays in std); the new std writes it |
| Track widths from current (IPC-2221, `guidelines.rs`) | **In**, for the DC currents, when a process is given | Electricity and geometry: Rust's |
| The rms and peak currents of a net | Waits, no source | The spec has no rms or peak quantity; page 14's cases give DC only |
| The physical file, layout file, `pcb.toml`, schematic layout | Wait | The owner set the side files aside |
| Pours, keepouts, outline, heights, models, silk, constraints | Wait | Physical file |

### 1.3 Where each field of `Design` comes from

In the table, **R** is `Resolved`, **E** is `R.elaborated.board`, **P** is the checker's `Program`, and "settled" is `Resolved::settled(slot)` (R0, section 4.1).

| Field | Source in the new model | Old path |
|---|---|---|
| `name` | `P.def(unit).name`. For a system's board, the member board's definition name | `board.name` |
| `parts` | Every `E.insts[i]` of `InstKind::Part`, with each group tail expanded to its members by `R.counts` (4.2). Sorted by `natural_path_order` | Parts of the model, banks expanded |
| `nets` | `E.nets`, each tail net expanded (4.3), with the pads of its part pins. Nets with no pad are dropped. Sorted by name | `model.nets()` |
| `process` | The caller's `Process` (open question 2) | `.process` members by name |
| `features` | The next table | |
| `interfaces` | Every inst of `InstKind::Interface` or `InstKind::Offer`, with its own pins that are on nets (4.5) | `interfaces_of` |
| `notes` | Doc comments (`Member::doc`, `Def::doc`) and the `==` relations of the source (`IRelation::written`), with their results from `R.values` (4.6) | `notes_of` |
| `modules` | Every inst of `InstKind::Module`: its own pins and the pins of its own interfaces that are on nets (4.5) | `modules_of` |

**`Part`:**

| Field | Source | Old path |
|---|---|---|
| `refdes` | `.designator` settled, plus a number by path, keeping the lock's (4.4) | `.designator` by name, the same numbering |
| `kind` | `P.def(inst.def).name`, the provider's for a chosen provider (open question 4) | `type_name` |
| `provides` | The generics in `Def::provides` that std defines, by name (open question 3) | `inst.provides ∩ inst.standard` |
| `declared_kind` | `.kind` settled: its `PartKind` variant, mapped by variant name to `netsmith_core::PartKind`. Always `Some` (open question 5) | `#[kind]` |
| `value` | `R.labels[inst]`, the rendered `.label` (12 4.1.5); `DNP ` before it when `.fitted` is `false` | the catalog's label, or `#[value]` |
| `package` | `.package` settled (a row's cell, a narrowing, or none) | `.package` by name |
| `path` | `inst.path`, with a tail's member index put in (4.2) | the same |
| `pins` | The rows of the pin table for the part's package, in table order (4.5) | `pins_of` |

**`PartPin`:** `name` is the row's place below the part (`vin.pos`). `datasheet` is `PinRow::name`, and `pads` is `PinRow::pads` of the table that holds the package. `kind` is the pin node's `.kind` settled, which an interface may narrow by role (12 2.2). `function` is the path of the line in its offer, for a pin that `R.pins` puts a line on (open question 11). `power_flow` comes from the DC elements and the pin's current (4.5).

**`Net`:** `name` is `NetName::text()`, and `pins` are the `PinRef`s of its part pins' pads, sorted by part position and pad (as the old path, #1048).

**`Features`**, field by field:

| Field | Source, or "waits" |
|---|---|
| `net_widths` | IPC-2221 widths of the nets with a known current (4.7); waits for the stated widths (a rail's `.min_track` is std's) |
| `net_clearances` | Waits (a rail's `.min_clearance`, layout spec) |
| `rail_nets` | Both nets of every pair the board holds at a voltage, a buck's output past its inductor included (4.5, open question 10) |
| `impedance_targets`, `pairs`, `length_groups`, `track_paths`, `corner` | Wait (std interfaces of layout intent) |
| `net_currents`, `pin_currents` | `R.dc.pin_currents` and the process (4.7) |
| `branch_currents` | The pins whose `.current` the source narrows (a stated draw), sized as the old path sizes them (4.7) |
| `pad_pours` | Waits (`pour_connection`, physical file) |
| `not_fitted` | The parts whose `.fitted` is settled `false`; `tune` is `None` (no source) |
| `outline`, `cutouts`, `pours`, `keepouts` | Wait (physical file) |
| `heights`, `standoffs`, `pad_contacts`, `height_growths`, `routing_margins`, `soft_margins`, `keep_apart`, `protrusions`, `silks` | Wait (physical file) |
| `models`, `case_models` | Wait (ADR 0108, 0109: physical) |
| `hand_fitted` | The parts whose `.assembly` is settled `Hand` or `None` |
| `labels`, `logos` | Wait. A `Label` part's text is its `.label`, but a label's place and size are physical |
| `constraints`, `offsets`, `pin_distances`, `net_routes` | Wait (physical file) |
| `layout` | Waits (a datasheet's layout guidelines are physical, 07 5) |
| `line_texts` | The caller, as now |

**`Sourcing`** (and the old `Sourced` it becomes):

| Field of `Sourced` | Source |
|---|---|
| `refdes`, `kind`, `value`, `package` | The part's |
| `manufacturer`, `mpn` | The `Pick` of the part's order (`R.picks`), else `.manufacturer` and `.mpn` settled (a part with no order states them, 12 4.1.4) |
| `sku`, `channel`, `library` | The picked row's `Supplier`s (R0 adds them to `Pick`). The adapter picks the first supplier in the project's channel order and maps its `class` to `Library` |
| `assembly`, `assembly_stated` | `.assembly` settled. It is stated when a narrowing or a default (std's `?=`) sets it, not the built-in default alone |
| `catalog_height` | Waits (a `height` column is std's; heights are physical) |
| `generic`, `resolved_row` | `None`: every pick is a real row (08), and there are no generic parts |
| `not_fitted` | `.fitted` settled `false`, with `tune: None` |

**`Designed`'s other fields**, which the adapter fills:

| Field | New source |
|---|---|
| `origins` | The adapter cannot make old `InstId`s. `Built::trace` must become a choice of the two models (5.3) |
| `guidelines` | The judge's warnings (`R.judged`), mapped by the pipeline; the stage judges nothing |
| `environment` | `None`. std's checks report it |
| `notes`, `note_causes` | `Realized::notes` (tracks sized for part of their current), `Cause::Track` |
| `*_sites` | Empty (physical) |

---

## 2. Rust knows electricity and graphs; std knows parts

No Rust of the new crate names a std member or definition by its spelling. It may name:
- page 12's built-ins: `.designator`, `.mpn`, `.manufacturer`, `.package`, `.assembly`, `.fitted`, `.kind`, `.label`, a pin's `.net`, `.current`, `.pin` and `.kind`;
- the built-in enums' variants;
- the DC elements and their operands (07 4.2.3).

A test of the crate greps its `src/` for every member name of the proof's and the fixtures' std files that is not a built-in. A hit fails the test.

| Old design stage reads | By | New path |
|---|---|---|
| A part's letters | `.designator` | Built-in |
| Who assembles | `.assembly`, a catalog row's `assembly` word, `#[assembly]`, the manifest's `assembly` | Built-in `.assembly`. A row may give it as a column. The manifest key is cut (13 4.6.2) |
| The value text | `#[value]`, the catalog's `label` cell, a `Label`'s `.text`, a `Logo`'s `.file` | `.label`, rendered by resolve (12 4.1.5). A logo's file waits |
| A bank | `#[bank]`, `.count` | A group with a range count. `R.counts` gives the number |
| A connector | `PartKind::Connector` from `#[kind]` | `.kind` settled |
| Does not fit | `.fitted`, `.tune` | `.fitted`. `.tune` has no source |
| Power flow | `Rail`'s `.current` and `.pos` (`draw_of`) | DC element operands and the pin's own `.current` (4.5) |
| Supply and ground nets | `Rail`'s `.pos` and `.neg` | The held pairs of the DC analysis (4.5) |
| Track width of a rail | `.min_track`, `.min_clearance` | Waits for the layout spec |
| Track width from current | `current`, `rms_current`, `peak_current`, `discharge_peak_current` of rails and parts | DC pin currents only. rms and peak have no source |
| The process | `process.min_track` and about 80 other names | An input (open question 2) |
| A drilled hole's package | `.diameter` of `MountingHole` | Waits (physical) |
| Outline, cutouts, keepouts, pours, labels, logos, impedance, pairs, length groups, track paths | Their std interfaces' names (`Outline`, `Keepout`, `TrackImpedance`, ...) | Wait (layout spec) |
| The environment and qualification | `.environment.temperature`, `.temp_min`, `.temp_max`, `.qualification` | std's checks over `board(Environment)` (proof `env.nsm`), judged by resolve |
| Soldering | `.soldering` of `Supercap` | A std check of `Part`: `.assembly` against `.soldering` (new std, gap S1 below) |
| Mated heights | `.mating.seat`, `.mating.kind` and five more | Wait (system scene) |
| Layout guidelines | a part's `layout` block | Wait (physical file) |
| Standard generics a part provides | `inst.standard` | `Def::provides` filtered to std's package (open question 3) |

**Gaps the new std must close** (none blocks this step):
- **S1:** `Part`'s soldering check. `.soldering: Soldering optional`, and `check not (.soldering == Soldering::Hand and .assembly == AssemblyMode::Fab)`.
- **S2:** `.label` defaults that give the old values. Std's `Resistor` writes `"{.resistance}"`, which prints `330ohm`, not `330`. A unit-less short form is a printing choice of page 09, not the stage's.

**Downstream crates still read std names.** Examples: `Part::provides` contains `"BuckIc"` (`netsmith_core::regulator`), and `is_artwork("Label" | "Logo")` (`netsmith_core::part`). The seam keeps the fields, so these keep working. Moving them to `declared_kind` is downstream work, listed in issue form by W5 (section 7).

---

## 3. Footprints and pads

**Pads come from the source alone.** A pin table gives each pin's pads for its packages (07 4.1). The stage takes the table whose `packages` holds the part's settled `.package`, or the one table with no package. Then it gives each row's pads. `PinSource::Row { table, row }` names the row of the first table that lists the pin. So the stage finds the pin's row again by place in the package's table. A pin a package lacks does not exist (07 4.1.3), and it is left out.

**No `kicad.toml`.** The spec settles where a footprint comes from (13 4.6.1): from `.package`. A standard package name is generated, and any other name is the project's `footprints/<package>.kicad_mod`, whose pads are named as the pin table's pads. KiCad's names appear only in the exporter. So the `Design` keeps carrying what it carries now: `kind`, `declared_kind` and `package`. The mapping is the exporter's.

**In this step**, the ported boards use the old std's type names and package names (`Resistor`, `Capacitor`, `Led`, `0603`, `SOT-23`). So today's `Mapping` (std's `kicad.toml`) answers the new path's parts unchanged, and the parity test needs no exporter change.

**Proposed for the exporter** (W6, `netsmith-kicad/src/packages.rs`). A table in Rust maps `(PartKind, package)` to a footprint id, falling back to `package` alone. It is made from std's `kicad.toml` rows today. `.kind` and `.package` are built-ins, so the key names nothing of std.

The kind is in the key because KiCad's libraries split one size by kind: a 0603 resistor, capacitor, LED, inductor and fuse are five footprints with different pads. Most ICs need the package alone (`SOT-23-5`). The symbol follows the same rule from `declared_kind` (the glyph `passives.rs` draws), or a box from the pin table for an `Ic`.

**What must stay in the exporter:**
- the table and its KiCad ids;
- the generators (`netsmith-pcb/src/generate`);
- the lookup of `footprints/<package>.kicad_mod`;
- the error ``netsmith cannot generate "ODD-PKG"; add footprints/ODD-PKG.kicad_mod`` (13 errors table);
- the pad names of a KiCad footprint checked against the pin table's pads;
- pin renames (`pin_names`).

A test of W6 holds the table to `kicad.toml`: every row maps to the same footprint and symbol by `(PartKind, package)`. The row's `kind` is turned into a `PartKind` with the old std's `#[kind]`, which the test reads. The pipeline switches to the table when the old path goes, and `kicad.toml` is deleted then.

---

## 4. Algorithms

### 4.1 Settled values (R0, in `netsmith-resolve`)

`Resolved::values` holds numeric `Bounds` only. The stage also needs text, enum and `Bool` values:
- `.package`, `.designator`, `.mpn`, `.manufacturer` (text);
- `.assembly`, `.kind` and a pin's `.kind` (enums);
- `.fitted` (a `Bool`).

R0 adds `Resolved::settled(&self, slot) -> Settled`, an enum of `Num(Bounds)`, `Text(String)`, `Variant(EnumId, VariantId)`, `Bool(bool)`, `Either` and `None`. It is read, in this order:
1. the class's `narrowed` value;
2. the picked row's cell, when the class is `from_order`;
3. the default in force (`Yields::InForce`, or `Unless` with its guard settled);
4. `netsmith_semantics::builtins::default_of`.

The evaluator already does this for `.label` (`judge/render.rs`). R0 moves that code to `settled.rs`, and `render.rs` calls it.

R0 also adds:
- `Pick::suppliers` and `Pick::source`, from the picked `Row`;
- `DcResult::held`, the held pairs of the base state's netlist (`dc/netlist.rs` `Held`), as `(NetId, NetId)`;
- `BoardLock::designators`, read and written in the lock's `[unit.designators]` table, as the old lock does.

### 4.2 Group tails

Resolve fixes each count, but elaboration keeps a tail `.caps[1..]` as one instance whose `Mult` stands for `n - lo` of them. The stage expands it:
- An instance whose `mult` has factors `[(c0, lo0), (c1, lo1), ...]` becomes the product of `lo..n` over the factors, in order.
- Each copy's path has every `[lo..]` replaced by its index: `stages[1..].caps[1..]` with `n0 = 3` and `n1 = 2` gives `stages[1].caps[1]` and `stages[2].caps[1]`.
- `CountVar::same_as` gives tied counts one value.
- An index is a `Vec<u32>`, one per factor. The pins and nets of a copy carry the same index.

A group of one, with count `1..1` or a fixed `1`, is still `caps[0]` (open question 7). That is the elaborated path, which the lock keys.

### 4.3 Nets

A net's `mult` is the factors all its pins share (elaborate's `Mult::shared`). The stage handles it as follows:
1. Each net is one net per index of its own `mult`.
2. Each pin on it whose `mult`, within the net's (`Mult::within`), still has factors is expanded into one `PinRef` per copy. A capacitor group in parallel on a rail is one net with every capacitor's pad.
3. A tail net's `Derived` name takes the copy's path (`net-stages[2].r.a`).
4. A `Given` or `Default` name on a net that stands for more than one net is an error (open question 6).
5. Two nets of one name (`DesignError::DuplicateNet`) are reported with both first pins.

Nets keep the elaborated names: `Given`, then `Default`, then `net-` and the first part pin (elaborate open question 6). For `led` this is `net-r1.b` where the old path wrote `net-led.anode` (an expected difference, 6.2).

### 4.4 Designators

The rule is the old one (owner decisions of #634 and #1653):
- Parts are numbered by path in natural order within their letters, from 1.
- A part the lock records keeps its designator.
- A new part takes the number after the highest its letters have in the lock.
- Letters that are not capital letters are an error.

C0 moves `natural_path_order`, `split_designator`, `held_designators` and the numbering itself into `netsmith-core` (`designators.rs`). They are pure functions over `(path, letters)` and the held map. Then both stages call the same code, and the parity of designators holds by construction.

### 4.5 Pins, power flow, rail nets, interfaces and modules

**Power flow.** A `power` pin's `power_flow` is electricity, not `Rail`:
1. A pin that is the first pin of a DC element's `output` or `rail` operand gives (07 4.2.3, 4.2.7).
2. A pin that is the first pin of an `input` operand takes.
3. Any other power pin: the sign of its `.current` (`R.dc.pin_currents`), when the voltage of its net above the part's lowest power pin is known positive. Into the part it takes, out of it it gives.
4. A pin on the part's lowest power net (a ground) is `None`, and so is a current whose range crosses zero.

This matches the old answers for `linear_regulator`: `vin.pos` takes, `vout.pos` gives, `vin.neg` is `None`.

**Rail nets.** `rail_nets` are both nets of every pair the board holds at a voltage:
- a held pair in `R.dc.held`: a source's `rail`, a regulator's `output`, or a board rail held from outside (resolve open question 5);
- a pair whose voltage an alias makes one value with a held pair's (`R.dc.held_alike`);
- except a switching regulator's `output` when another pair has its value: that output is the switch node, and the other pair, past the inductor, is the rail.

They are sorted and deduplicated. A rail that is joined to passive parts alone, and that nothing holds, is not one. The old field's doc says the same.

**Interfaces.** An inst of `InstKind::Interface`, or an `Offer` whose lines are on nets, is listed by path. Its members are the pins that are directly its own (its `members` of `Slotted::Pin`), in declaration order, that are on a net with a pad. `type_name` is the definition's name with its type arguments printed as the checker prints them (`Buck<Lmr16006y>`).

**Modules.** The same, for an inst of `InstKind::Module`. Its ports are its own pins and the pins of interfaces it declares itself, named by path inside it (`vin.pos`).

### 4.6 Notes

- **A doc note** is the `doc` of a member declared on the board or in a module, or of the definition of a module, part or interface instance. It belongs to the instance's path. Its anchors are the part itself, or an interface's parts. Its `at` is the file and line from `Sources`.
- **A relation note** is each `IRelation` with `op == Eq` whose `written.text` is a `==` line of the source. It excludes the equations the language writes for a DC element (07 4.2.2), which have no source line. Its anchors are the parts that own the slots it reads, in the order of the text. Its `result` is the left slot's `R.values` printed with `messages::range`.
- **No note is `derived`.** The old checker derived a KVL relation from a `~>` chain. In the new language the DC analysis does that work, and it writes no relation (an expected difference).

### 4.7 Currents and track widths

The IPC-2221 arithmetic stays in `netsmith-geom` (`ipc2221.rs`), which both paths call. The stage gives it currents read from `R.dc.pin_currents`:
- **A net's current** is the larger of the outer high ends of its pins' positive and negative sums. By Kirchhoff's law at the net, one balances the other. `from` is `Analysis`, and `source` says "the most the DC analysis finds into it over every value of its ranges".
- **A pin's current** (`pin_currents`) is listed where it is below its net's.
- **A branch current** is a pin whose `.current` the source narrows (`ValueClass::narrowings` not empty). It is sized for that current.

Widths use the process's tolerance and copper (`sizing_of`, moved from `guidelines.rs` to `netsmith-geom` in W4, because it reads only `Process`). With no process there are no widths and no currents, as the old path behaves.

A net with a pin whose current is not evaluated gets a note: the tracks are sized for the part that is known (`Cause::Track`).

---

## 5. Where the code lives

### 5.1 A new crate: `netsmith-realize`

The stage makes a solved board real: parts with designators and pads, nets with names. It is a new crate, `crates/netsmith-realize`. It is not a module of `netsmith-design`, because that crate depends on `netsmith-check`, `netsmith-solve`, `netsmith-lang` and `netsmith-quantity`, and the new path must depend on none of them.

```text
netsmith-syntax <- netsmith-semantics <- netsmith-elaborate <- netsmith-resolve <- netsmith-realize
netsmith-core <------------------------------------------------------------------ netsmith-realize
netsmith-geom (IPC-2221) <------------------------------------------------------- netsmith-realize
```

`netsmith-realize` depends on `netsmith-core`, `netsmith-geom`, `netsmith-semantics`, `netsmith-elaborate` and `netsmith-resolve`. Its dev-dependencies are `netsmith-testkit` and `automod` (plus `serde_json` for the parity test). Nothing depends on it in this step.

| File | Owner | What |
|---|---|---|
| `lib.rs` | Z0 | `realize`, `Realized`, `Sourcing`, `Work`, the driver |
| `model.rs` | Z0 | `Expanded` (inst plus index), `PartTable` (each expanded part's refdes and position), shared by W1 to W4 |
| `expand.rs` | W1 | 4.2 |
| `parts.rs`, `pins.rs`, `sourcing.rs` | W1 | `Part`, `PartPin`, `Sourcing`, designators via core |
| `nets.rs`, `graph.rs` | W2 | 4.3, 4.5 |
| `notes.rs`, `features.rs` | W3 | 4.6, `not_fitted`, `hand_fitted` |
| `currents.rs` | W4 | 4.7 |
| `messages.rs` | Z0 | The stage's message texts, one constant per rule |

### 5.2 The shared code moved to `netsmith-core` (C0)

These move from `netsmith-design` to `netsmith-core`:
- `natural_path_order` and the designator numbering (4.4), as `netsmith_core::designators`;
- `Assembly`, its words and variants, as `netsmith_core::Assembly`.

`netsmith-design` keeps `pub use netsmith_core::Assembly` so that its callers are untouched. The behaviour is the same, which `scripts/check-example-designs.sh` proves.

### 5.3 How the pipeline chooses the new path later (not this step)

1. **A flag.** A hidden `--reset` flag on `board build` and `board fab` (and `NETSMITH_RESET=1` for the editor) picks the new road in `netsmith-pipeline::outcome_with`: syntax, semantics, elaborate, resolve, then realize. The new road reads the lock with `netsmith_resolve::read_lock`. It is a tool setting, not language, and it goes when the old road goes.
2. **An adapter** in the pipeline makes `netsmith_design::Designed` from `Realized`. It maps `Supplier` to `Channel` and `Library` with the old channel table, and leaves `generic`, `resolved_row`, `environment` and every `*_sites` empty.
3. **Two reads of the old model have to go first:**
   - `Built::trace` holds `netsmith_check::Model` and the old `origins`. It becomes `enum Trace { Old(..), Reset(Arc<Resolved>, Vec<InstId>) }`, and the editor's trace reads either.
   - `export` takes `&Model` only to put it in the trace.

   The rest of `export` (the schematic, KiCad project, report) reads the `Design` and the `Mapping`.
4. **Downstream is unchanged** once the adapter is in. The examples' design check runs on both roads until the switch, and the parity test of section 6 is its contract.

---

## 6. The proof

### 6.1 The parity test (W5, `tests/parity.rs`)

A ported example is realized and its `Design` is serialized with `netsmith_core::design_file`. It is then compared, field by field, with the committed `examples/<stem>.design.json`. That file is the old path's design, kept current by the `designs` job. So the test needs no old crate.

The comparison walks the JSON and checks every key. Each expected difference is written in the test as a named exception, with its reason. A new difference fails the test, and so does an exception that no longer differs, so the list cannot rot.

**The boards:**

| Port | Why | Its parts in the new language |
|---|---|---|
| `led` (`examples/led.nsm`) | The smallest board: a supply held from outside, a chain, a catalog pick, a header | proof `Rail`, `Resistor`; fx `Led`; a ported `Header1x2` |
| `linear_regulator` | A regulator, a module with two rails, capacitors with bias, power flow | proof `Capacitor`; a ported `LinearRegulator` generic and its XC6206P332MR-G provider (rows with the old catalog's recorded sources) |
| `status_indicator` | A module with a logic interface (a bus of one line), an interface through two levels, a board-declared signal | proof `Led` and `Capacitor`; a ported `Logic` |

No small example has an I2C bus: the buses are in `orbit` and `enclosure_sensor`, which are too large to port now. The I2C bus is covered by the proof's `bus.nsm`, through resolve's `logger` fixture (6.3).

The ports and their parts live in `crates/netsmith-realize/tests/fixtures/ports/`, beside the proof, as modules `ports::...`. The headers and the regulator are added to `ports/parts.nsm`, each row with the source its old catalog row records (`data/jlcpcb/README.md`).

The ports leave out `.process: TwoLayer` (open question 2). The test passes the committed file's `process` as the `Process` input. So `process` and every width that reads it compare equal by construction.

### 6.2 Expected differences

| Field | Old | New | Why |
|---|---|---|---|
| `parts[].value` | `330`, `10u`, `Conn_01x02` | The `.label` as std renders it (`330ohm`) | 12 4.1.5; gap S2. The ported header and LED state labels that give the old text |
| `parts[].declared_kind` | `null` for a part with no `#[kind]` | Always a kind (`ic` by default) | 12 4.1.3; open question 5 |
| `parts[].package` of a header | `null` (the kind's default row) | The package the port states | 07 4.1.2 |
| `nets[].name` of an unnamed net | `net-led.anode` | `net-r1.b` | Elaborate open question 6: the first part pin in declaration order |
| `notes[]` with `derived: true` | Present | Absent | 4.6: a chain writes no relation |
| `features.heights` | From `.height` and the catalog | Empty | Physical; waits |
| `features.net_currents[].source`, `.from` | `rail \`output\`: 0 mA to 50 mA`, `sum` | The analysis's text, `analysis` | 4.7 |
| `features.net_currents[].current` | The old solver's | Equal within 1e-9 relative | Two analyses of one circuit; the test compares numbers with that tolerance and prints the gap |

**Everything else must be equal:**
- the designators and their order;
- parts' kind, provides, path and pins (names, datasheet names, kinds, pads, power flow);
- the nets' pins;
- interfaces, modules, doc notes, `rail_nets`, `hand_fitted`, `pin_currents`.

### 6.3 The fixture boards (W5, `tests/fixtures_boards.rs`)

Every fixture board of `netsmith-elaborate` (`src::boards::*`) and of `netsmith-resolve` (`fx::boards::*`) that resolves with no error is realized. Its design is checked against a committed snapshot, `tests/snapshots/<board>.design.json`. A `UPDATE_SNAPSHOTS=1` run rewrites the snapshots, and the diff is reviewed.

Each board also passes `Design::validate`, and its counts are asserted:
- `indicator_led`: 2 parts, 3 nets;
- `buck_tps`: the parts of `Buck<Tps54202>`, each with its pads, `vin.pos` taking and `sw` giving;
- `logger`: an I2C bus, its pull-ups and its interfaces, each end's pins on the bus's two nets;
- elaborate's `pair`: a system of two boards, two designs, each numbered from 1.

### 6.4 Tests of each package

Each package tests its rules on small inline boards (a `tests/common` helper checks, elaborates, resolves and realizes a source string), and each test has one fault and one clean case:
- a tail of three capacitors gives `caps[0]`, `caps[1]` and `caps[2]`, and one net with three pads;
- a `Given` net name in a tail of two is an error;
- a lock's designator is kept;
- two lock entries with one designator are an error that names both;
- lower-case letters are an error;
- a not-fitted part is `DNP` and in `not_fitted`;
- a `Hand` part is in `hand_fitted`;
- a pin a package lacks is left out;
- a line's pin carries its function;
- a regulator's output gives and its ground is `None`.

**Work, not time.** `Work { parts, pins, nets, copies }` counts what the stage did. A scaling test realizes a board with a group of 8 and one of 16 and asserts the counts double; it compares no time.

**Memory.** Each test file realizes small boards. A test run is `systemd-run --user --scope -p MemoryMax=6G timeout 20m env CARGO_BUILD_JOBS=3 flock /tmp/netsmith-heavy.lock cargo test -p netsmith-realize`, and the whole suite runs in CI.

---

## 7. Work packages

Every package:
- owns only its files;
- adds its tests;
- passes `cargo test -p <its crate>`, clippy and fmt;
- writes messages exactly and gives each rule code as `"realize-<name>"`;
- lists, in its pull request, the open questions of section 8 it implements as recommended.

**Waves (at most 3 at once):**

| Wave | Packages | Needs |
|---|---|---|
| A | R0, C0, Z0 | Nothing |
| B | W1, W2, W3 | Z0, and R0 for the settled values. C0 is needed by W1 |
| C | W4, W5, W6 | W1 to W3. W6 needs nothing but can wait for the slot |

**R0 Resolve's outputs** (`netsmith-resolve`):
- **Owns:** a new `src/settled.rs`; `judge/render.rs` (it calls `settled`); `model/mod.rs` (`Pick::suppliers`, `Pick::source`); `model/solved.rs` (`DcResult::held`); `model/lock.rs` and `lock.rs` (`designators`); `search/dfs.rs` (it fills `Pick`'s new fields).
- **Tests:** `tests/settled.rs`, which settles every built-in of `indicator_led` and `buck_tps`; `tests/s13_lock.rs`, which reads and writes `designators` both ways; and a held-pair test of `logger`.

**C0 Shared numbering** (`netsmith-core`, `netsmith-design`):
- **Owns:** `netsmith-core/src/designators.rs` and `assembly.rs`, and their `lib.rs` lines; in `netsmith-design/src/lib.rs`, the moved functions replaced by calls.
- **Tests:** the moved unit tests in core. `cargo test -p netsmith-design` and `scripts/check-example-designs.sh` unchanged (run in CI).

**Z0 The crate's skeleton:**
- **Owns:** `crates/netsmith-realize/Cargo.toml`, the workspace member and `Cargo.lock`; `lib.rs`, `model.rs` and `messages.rs`; a stub with its final signature in every file the later packages own.
- **Also owns:**
  - `tests/main.rs` and `tests/common/mod.rs`, which load the proof, both stages' fixtures and `tests/fixtures/ports`;
  - the ported boards and `ports/parts.nsm` (6.1);
  - the std-name test of section 2;
  - the CI rules for a new crate (`scripts/ci-changes`, `scripts/ci-rdeps` and their tests, if they list crates).
- **Tests:** every port checks, elaborates and resolves with no error, and a stub realize does no work.

**W1 Parts:**
- **Owns:** `expand.rs`, `parts.rs`, `pins.rs`, `sourcing.rs`.
- **Does:** 4.2, 4.4 (through core), the `Part` and `PartPin` rows of 1.3, and `Sourcing`.
- **Tests:** `tests/parts.rs` and `tests/expand.rs` (6.4).

**W2 Nets and the graph:**
- **Owns:** `nets.rs`, `graph.rs`.
- **Does:** 4.3 and 4.5 (power flow, `rail_nets`, interfaces, modules), and the net errors.
- **Tests:** `tests/nets.rs` and `tests/graph.rs`.
- **Interface:** W2 reads W1's `PartTable` through Z0's `model.rs`. Until W1 lands, it tests with a table Z0's stub fills from paths alone.

**W3 Notes and the plain features:**
- **Owns:** `notes.rs`, `features.rs`.
- **Does:** 4.6, `not_fitted` and `hand_fitted`.
- **Tests:** `tests/notes.rs`, `tests/features.rs`.

**W4 Currents:**
- **Owns:** `currents.rs`. It also moves `sizing_of` and its types from `netsmith-design/src/guidelines.rs` to `netsmith-geom` (the old file calls it there).
- **Does:** 4.7.
- **Tests:** `tests/currents.rs`, which checks `led`'s and `linear_regulator`'s net and pin currents against the committed files' values within 1e-9.

**W5 The gate:**
- **Owns:** `tests/parity.rs`, `tests/fixtures_boards.rs`, `tests/snapshots/`, and the scaling test.
- **Does:** section 6. It also opens a `status:ready-for-agent` issue that lists the downstream reads of std names (section 2), and one for the pipeline step (5.3).

**W6 The package table** (`netsmith-kicad`):
- **Owns:** `src/packages.rs` and its `lib.rs` line.
- **Does:** section 3's table, which nothing calls yet.
- **Tests:** `tests/packages.rs`, which maps every row of std's `kicad.toml` the same way.

---

## 8. Open questions, each with a recommendation

1. **The crate's name and place.** *Recommended:* a new crate, `netsmith-realize`. A module of `netsmith-design` would carry its old dependencies. When the old path is deleted, `netsmith-design` goes and `netsmith-realize` stays: no rename.

2. **The process.** The members of the built-in `Process` are "defined with the layout spec" (12 2, "The board's process"). *Recommended:* in this step the stage takes an `Option<Process>` from its caller. A design with none can be drawn as a schematic but not laid out (`Design::process`'s doc). The parity test gives the committed file's process. The layout spec then makes `Process`'s members built-in, named as `netsmith_core::Process`'s fields, so that Rust may read them as it reads page 12's. Std's JLCPCB processes are then ported. The other way is to declare those members now, which settles a part of the layout spec ahead of the owner's review of it.

3. **Which generics `provides` lists.** *Recommended:* the generics in `Def::provides` whose module is in std's package. That is the root `LangItems` names as std: `std`, and `proof` in the tests. The built-ins `Part` and `Board` are not listed, since every part and board provides them. This is what the old field held ("only the generics of the standard library"). Downstream's reads of the names (`BuckIc`) are listed for a later move to `declared_kind`.

4. **`Part::kind`.** *Recommended:* the definition's name (the provider's, for a chosen provider; the generic's, for a part picked from a catalog with no provider). This is what the old path writes, what a person reads in a report, and what today's `kicad.toml` is keyed by. Tools read `declared_kind` (ADR 0125).

5. **`declared_kind` when the source states no `.kind`.** *Recommended:* `Some(Ic)`, the built-in default (12 2.1, 4.1.3). The language gives every part a kind, so `None` would claim the source said less than it does. This is an expected difference (6.2).

6. **A net name on a net that a tail makes several.** For example `.caps[1..].a.net &= "X"` where the count is 3. *Recommended:* an error: `` `.caps[1..].a.net` names 2 nets "X"; name it outside the group, or name each member ``. A suffix the user did not write would make a name no file states. Its message has no table row and awaits review.

7. **The path of a group of one.** *Recommended:* `caps[0]`, the elaborated path. It is the key of the lock and of every choice (elaborate's `InstPath`). The old `bulk` for a bank of one came from `#[bank]`, which is cut. Layout files keyed by the old path are moved when the layout files are rebuilt.

8. **Designators in the lock.** *Recommended:* `BoardLock::designators`, by path, written as the old lock's `[unit.designators]`. The stage keeps a recorded designator, as #1653 decided. This is the lock's format, which is the tool's (13 5).

9. **Power flow without `Rail`.** *Recommended:* 4.5. It uses the DC elements' operands first, then the sign of the pin's own `.current` against the part's lowest power pin. It names no std member and gives the old answers on the ported boards.

10. **`rail_nets` without `Rail`.** *Recommended:* both nets of every held pair: an element's rail operand, or a board rail held from outside. A rail that nothing holds, joined only to passive parts, is not a supply. The old field's doc already says so.

11. **A pin's `function`.** *Recommended:* the path of the line that `R.pins` puts on it, inside its offer (`uart0.tx`). This is what the old field held (the function the board chose). A pin with no line has `None`.

12. **The judge's findings.** *Recommended:* the stage judges nothing and reports no guideline. The pipeline maps `R.judged`'s warnings to `Guideline`s, with the check's name as the rule, when it adopts the new path. The old design stage's own judgements (environment, soldering) are std checks now.

13. **The footprint key.** *Recommended:* `(PartKind, package)`, then `package` alone, in the exporter (section 3). The spec's "from `.package`" (13 4.6.1) is met: `.kind` is a built-in, KiCad's names stay in the exporter, and a 0603 resistor and a 0603 LED keep their own pads. The other way, package names that carry the kind (`R0603`), would put a tool's split into std's names.

14. **How the pipeline picks the road.** *Recommended:* a hidden `--reset` flag and `NETSMITH_RESET=1`, for the next step only. Nothing in the source or the manifest says which language a file is (13 4.6.2: the manifest gives the design nothing). The old road is deleted once the new std builds every example, so a lasting switch is not needed.
