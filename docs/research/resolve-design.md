# Design: the solver and the judge of netsmith's reset language

> Status: the working plan, written 2026-12-22. Its method is ADR 0150 (proposed). Until the owner answers the open questions of section 8, each package implements the recommended answer and lists it as awaiting review.

This plan builds on `docs/research/elaborate-design.md` and starts where it ends: an `Elaborated` board, with every count held as a variable, every line left open and generic members chosen or shown as contracts. Spec references are written `PP s.r` (`04 4.1.3` is page 04, section 4.1, rule 3). Nothing here is built. The language choices it runs into are listed in section 8 for the owner, each with a recommendation.

---

## 1. Scope

### 1.1 What goes in and what comes out

**Input:**
- `&Checked`, which holds the `Program` and `Sources`.
- One board or system `DefId`.
- The source's lock: `SourceLock`, one `BoardLock` per board name.
- `Preferences`:
  - the preferred parts;
  - the supply channels in the manifest's order;
  - `warnings`: `Report`, `Prefer` or `Error` (09 4.3.2).
- Catalog rows, which the solver loads itself with `netsmith_semantics::load_rows(checked, family)`. It does this once for each family an `IOrder::rows` names. The inline rows come from the `OrderTable` of the `Def` in `IOrder::table_of`.

**Output:** a `Resolved`, a solved board:
- the `Choices` and their final `Elaborated`;
- one `Pick` per `IOrder` (a row, and a count for a group);
- the pin of each line;
- the `Bounds` of every slot;
- the DC operating points of the base state and of each case;
- the power-up times;
- the rendered `.label` of every part;
- the judge's `Judged`;
- the `BoardLock` to write;
- `Work` counters.

The lock file and the manifest are read and written by `netsmith-pipeline`, as the old `pick_lock` does. The solver only takes their contents in and hands a lock back.

### 1.2 What it decides

| Decision | Domain | Order of preference |
|---|---|---|
| **Providers** (06 4.3.2, 13 4.4) | The `ChoicePoint::candidates` of each `Elaborated::open` key, including `Arg(p)` keys (elaborate Q12) | Lock, then the preferred list, then std's and the project's order (13 4.4.3) |
| **Pin assignment** (07b 4.2) | Each `ILine::candidates`, after `ILine::narrowed` | Lock, then a deterministic least-first matching (4.3) |
| **Group counts** (02 table) | `CountVar::lo..hi` | The fewest that holds every check (02); open questions 6 and 13 |
| **Rows** (07 4.3.4, 08 4.3–4.4) | Inline order codes or catalog rows, filtered by the column narrowings | Lock, then the preferred list, then the channel class (basic, preferred, extended), then file order (08 4.4.1) |

The solver drives the elaborator: it runs `Elaborator::run(&choices)` once per provider assignment and keeps one `Elaborator` per unit, so the layout cache and the run cache work.

### 1.3 What it computes

- **Every slot's range,** as `Bounds { outer, inner }` over the stated ranges it comes from (section 2). The range is exact when the two bounds meet.
- **The DC operating point(s)** (section 3):
  - the base state, with every source on;
  - each driven pin's states, as discrete atoms;
  - each case again.
- **`voltage(a, b)`:** the `IExpr::Voltage(NetId, NetId)` nodes, read from the operating point of their galvanic network. Two nets in different networks have no voltage, and what reads it is not evaluated (10 4.3.3).
- **Pin `.current`:** one value per physical pin (a `PinSource::Row` pin, or a line put on its pin). Aliases and ports get theirs from relations, and a port's is a sum (elaborate Q14).
- **`up_at` and `time_at`** (14 4.2): ranges of time over the power tree, or not given, with the reason.

### 1.4 What the judge gets and what it gives

**The judge gets:**
- the evaluator over the final picks: an `Eval` handle that judges any `IExpr` over the base box;
- the base DC results and each case's;
- the time results;
- `Board::checks`, `accepts` and `cases`;
- the warnings level.

**What it does:**
1. Judges every `ICheck` in the base state (09 4.1).
2. Judges every check again in each case. In a case, only `IExpr::Voltage` nodes and the pins' `.current` slots take the case's DC values; every other value stays the base state's (14 4.1.4). A check that reads a net that is off in that case is not judged there (14 4.1.5).
3. Applies `accept` (09 4.6). It reports a stale accept, one whose checks all hold: `nothing to accept`. This message has no table row and awaits wording.
4. Applies the warnings level and gives the verdict.
5. Judges the absolute limits of pins (07 4.1.6, 07b 4.1.4) and renders `.label` (12 4.1.5).

**What the judge gives:**

```rust
pub struct Judged { pub findings: Vec<Finding>, pub ok: bool }
pub struct Finding {
    pub origin: Origin,            // Check(CheckId) | Relation(RelId) | Tool(ToolFinding)
    pub case: Option<CaseId>,      // its message starts "in the case backup: " (14 4.1.6)
    pub severity: Severity,
    pub outcome: Outcome,          // Fails | NotEvaluated { waits: Vec<SlotId>, why } | Accepted { reason, at } | NothingToAccept
    pub message: String,           // {expr} and {self} filled in (09 4.5)
    pub values: Vec<(String, String)>, // what COND reads, path and range (09 4.5.3)
    pub widened: Option<Widening>, // 01 4.1: the gap when it decides
    pub at: At,
    pub inst: InstPath,
}
```

The search uses the same evaluator for error checks (09 4.3.1). Under `prefer` or `error` it uses it for warnings too. So the judge's `check_truth(check, box)` is a shared function, and the Judge stage is the final pass over the finished design.

### 1.5 The rules-table rows

There are seven `Solve` rows and one `Judge` row in `crates/netsmith-semantics/tests/rows.rs`. The new crate's `tests/rows.rs` meta-test copies the elaborator's: it `include_str!`s the semantics list, picks out the `Solve),` and `Judge),` lines, and checks that each row has an owner and that the owning file holds the row's text verbatim. For a row ending in `...`, the test checks the message's exact prefix up to the `...`, and the file holds the whole row text as a constant.

| # | Page | Message | How it is detected | Owner |
|---|---|---|---|---|
| S1 | 04 | `.out works out to 3.0V..3.6V, which is not inside 3.135V..3.465V` | A quantity with a definition (an equation, a DC output, or an alias whose right side is defined) has a narrowing, which is then a requirement (04 4.1.3). Its outer bound is not inside the narrowing. The path is the narrowed member's. Between the inner and outer bounds, `; the range was widened by …` is added (wording awaits review). | P3 `s04_relations` |
| S2 | 04 | `.r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW` | A bound `a <= b` whose outer high of `a` is above the outer low of `b` (04 4.3.1). The text is the `IExpr` printed with board paths. For `>=` the message is `must be at least …, but X can be below Y`. | P3 `s04_relations` |
| S3 | 06 | `no provider of BuckConverter works for .reg: ...` | The provider search runs out (4.2). The message lists each provider spelled with its arguments (`Buck<Zbuck>`) and its first failure, nearest first. | P10 `s06_providers` |
| S4 | 07 | `no order code of Ldo9 fits: ...` | An order with an inline table that has no row left, after the column filters (4.4.2) or by search starvation (4.4.5). It lists the nearest rows and why each fails. | P8 `s07_orders` |
| S5 | 07b | ``the pool App has 4 pins, and the board takes 5: `.a`, `.b`, ...`` | The pin matching is short (Hopcroft–Karp). A Hall-deficient set of lines comes from alternating paths from an unmatched line (König). If its pins are exactly one pool's, the message names that pool and lists the takers and lines of the set by path. | P5 `s07b_lines` |
| S6 | 08 | `no row of led fits .led: the nearest, KT-0603R, fails because .led.current ...` | As S4, for a catalog order. The text after `because` is the failing relation's own message (S1 or S2 form). | P8 `s08_catalogs` |
| S7 | 12 | ``.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn`` | A part instance with `.fitted` not known `false` (default `true`, 12 2.1), no `IOrder`, and no known text in its `.mpn` slot's class (12 4.1.4). It is static and judged before the search. | P5 `s12_mpn` |
| J1 | 07b | `SERIAL0 runs as a UART or an I2C master, not both` | An error `ICheck` whose condition is false. `used(o)` is a constant from elaboration, so this check reads no atom: it is static, judged once and never used to refuse rows (4.4.1). The part's message is printed, then the joins that use each offer (07b table). | P9 `j07b_shared` |

**Duties with no table row** (messages await the owner's review; each package lists its own):
- **01:** a divisor whose range, worked out from members, includes zero. It reuses `the divisor 0A..1A includes zero` with the worked-out range. Also a widening that decides a result (4.1).
- **04:**
  - equations that share no value (4.2.2);
  - a default that disagrees with an equation, using the S1 form (4.4.2);
  - circles with no narrowing (4.5.3);
  - the not-evaluated list (4.5.1);
  - "a part picked while a relation that reads it is not evaluated" (4.5.1);
  - "a pick that nothing limits" (4.5.4).
- **05 4.2.3 and 12 4.2.2:** the current balance at a net with no DC element, where the stated pin currents cannot sum to zero.
- **07:** absolute limits against the operating point (07 4.1, 07b 4.1.4).
- **DC:** a source that cannot give what its load asks (a collapse), and an island over its budget.
- **14:** a check not evaluated because a time is not known, with the reason (14 4.2.3).

### 1.6 What the solver needs that the elaborator does not give

1. **`open` has no capacitance operand.** The RC time of 14 4.2.2 needs one (open question 9).
2. **Which voltages are held.** No change is needed: a held pair is the `output` (or `rail`) operand of an element. The quantity held there is found from the `==` that equates a slot with `voltage(pos, neg)`. That is generic, not std's `.voltage` by name (gap 11).
3. **A board rail with no source in the board** (04 3's `Panel`) needs a rule for holding it from outside (open question 5).
4. **Printing an `IExpr` with board paths for messages.** The solver owns this (`messages.rs`); `Slot` plus `InstPath` is enough.
5. **The pool of a line** comes from `IOffer` → `Program` offer → `on Pool`. No change is needed.
6. **`netsmith-semantics` already gives** absolute limits, kinds and pools in `PinRow` through `PinSource::Row { table, row }`.

---

## 2. The method

### 2.1 Atoms and the quantity graph

01 4.1 fixes the meaning. "Every range a design states … and every pick is one quantity, the same wherever it is read," and a worked-out member "keeps its link to the ranges it comes from." So the solver never stores a derived slot as an interval. It stores it as a function of **atoms**, which are:

- the stated range of a class that nothing works out: its narrowings intersected (04 4.1.2), or its default in force;
- the cell of a picked row in a column (07 4.3.2): one atom per column, per pick;
- each point's y-range of a curve read from a row or a literal (11 4.4);
- a count variable;
- each `Bool` or enum class that is still `Either` (the environment's `.life`);
- each driven pin's state (07 4.2.8).

Each atom is ranged (an interval), discrete (a finite set), or a choice (during the search, a row not yet picked). Building the graph (P2, `graph/`) takes three steps:

1. **Aliases.** An `IRelation` with `op == Eq` whose right side is a bare `Slot`, or an `IExpr::Voltage(a, b)`, unions the two into one **quantity** (`QId`). Examples: `.divider.vout == .vout.voltage`, `.ic.sw.voltage == .vout.voltage`, Rail's `.voltage == voltage(.pos, .neg)` and `.pos.current == .current`. The left side's slots are marked *worked out*. There is one exception: the left side of `x == voltage(pos, neg)` on a held pair is not worked out, because the rail is held at its own value (07 4.2.7, gap 11). So a source rail's `&= 12V +/- 10%` stays its value.
2. **Definitions.** A quantity can have three kinds of definition:
   - an `==` whose right side is not bare;
   - a DC output: a free node's voltage across a pair, an element's current or drop, a physical pin's `.current`, or a port's current sum (elaborate Q14);
   - a row cell.

   Each quantity takes one definition, chosen by a matching that keeps the dependency graph acyclic where possible: a Tarjan SCC over the definitions, then a block-lower-triangular order, as equation-based modelling tools do. Ties go by `RelId` order. The other definitions become **agreement checks**: their ranges must share a value (04 4.2.1–4.2.2). In the buck, the divider's `.vout == .vref * (1 + …)` defines the quantity of `.vout.voltage`. The free `vout.pos` node, which DC holds at the switch node through the inductor, is checked against it.
3. **Requirements.** A quantity that has a definition, or a slot marked worked out, turns its narrowings and its default into requirements (04 4.1.3, 4.4.2). A quantity with neither is an atom whose range is its narrowings (04 4.1.2). A quantity with nothing at all is unknown: what reads it is not evaluated, and the list names it (04 4.5.1).

The result is a hash-consed DAG of nodes, `Node { Atom, Const, Neg, Bin, Math, Curve, If, Match, Agg, Dc(DcQ), Clip }`, with every `IExpr::Slot` replaced by its quantity's defining node.

### 2.2 Two bounds: outer and inner

The evaluator (P1 and P3, `eval/`) works over a box of atoms and returns `Bounds`:

- **`outer`:** an interval that is sure to contain every value. It comes from interval arithmetic rounded outward, so it is sound.
- **`inner`:** the hull of values the design actually takes at points of the box, vertices first. It is reached by real points.

Where `outer == inner`, to within the outward rounding, the range is **exact**. The gap is the widening that 01 4.1 asks to report.

### 2.3 Interval arithmetic, and where it is too wide

Natural interval extension is exact when every atom appears once in the formula (Moore's single-use theorem). It is too wide whenever one atom appears twice:

- `.x - .x` gives the range's width times two, not `0` (01 4.1).
- A divider `10 * R2 / (R1 + R2)` with 1 % parts gives 4.90 V..5.10 V instead of 4.95 V..5.05 V (ADR 0076's example).
- Buck's `.ripple`, `.on_time` and `.off_time` read `.vin.voltage` two or three times (gap 12).
- `.output_ripple` reads the count in two terms.
- A power `.drop * .current` reads two DC quantities that share their atoms.

So interval arithmetic alone is the outer bound, never the answer.

### 2.4 Monotonicity

Forward-mode differentiation in interval arithmetic gives, for each atom, an interval that holds ∂f/∂atom over the box. If it keeps one sign, f is monotone in that atom over the box. The atom is then taken at its low end for one extreme and its high end for the other (the monotonicity extension). If every atom is sign-definite, two point evaluations give the exact range.

This covers most of std:
- **The divider:** exact.
- **The ripple:** ∂/∂Vin = Vout²/(Vin²·L·f) > 0, and ∂/∂Vout = (Vin − 2·Vout)/(Vin·L·f) > 0 while Vin > 2·Vout. Both hold on a 12 V to 3.3 V buck, so it is exact.
- **The I2C rise time:** monotone.

Through a `Dc` node, derivatives are not known. A DC node counts as "monotone, sign unknown" and is handled by the vertex rule of 3.6 and the splitting below.

### 2.5 Affine forms or splitting

**Recommendation: splitting (branch and bound). Affine arithmetic is left for later.**

- **Splitting:** bisect the atom that the value reads more than once and whose derivative bound contains zero. Choose the widest of those, weighted by its derivative bound times its width. Each half gets its own outer bound, the halves' hull is taken, and the inner bound is updated from the halves' vertex values. Stop when `outer` and `inner` meet within 1e-9 relative, or when the budget in work units runs out. The result is sound at every step and deterministic: fixed order, no randomness.
- **Affine arithmetic:** it keeps linear correlations and is tighter on nearly linear formulas. But every product and quotient adds a noise term, so it never certifies a range exact, and 01 4.1's "say when widened" would fire everywhere. It is more code (a noise-symbol table carried through DC and curves), and it does not handle the `Bool`/`If` splitting that 11 needs anyway.
- **Discrete atoms are always split first,** by enumerating them in the order of their ids: an either `.life`, a driven pin's low or high, a `Bool` either. This makes `match` and `if` exact. It is also what lets 14's `Logic` check, `voltage(.line, …) <= .vil or … >= .vih`, hold per state when the hull over states would fail it.

### 2.6 The fixed point over relations whose sides read each other

The SCC blocks of 2.1 are the only places values lose their link to atoms.

- **A block with a narrowing on one of its members:** iterate interval Gauss–Seidel over the block's equations. Each member's interval is intersected with what each equation gives (an HC4-style forward and backward revision). Start from the narrowing, and stop at a fixed point (no end moves by more than 1e-12 relative) or at the budget. The block's outputs then enter the DAG as `Clip` constants. A widening against the inner bound (point fixed points at vertices) is reported when it decides.
- **A block with no narrowing:** no value. The circle is named, together with the member to state (04 4.5.3). Proposed wording: ``these equations wait on each other: `.a` (line 3) and `.b` (line 4); state one of them with &=``.
- **DC loops** (a regulator's input current through its own input voltage) are not relation SCCs. They belong to the DC block (3.7).

### 2.7 Curves

A curve value is `Value::Curve(kind, points)` or `IExpr::Curve` with points that are expressions. **Each point's y-range is its own atom,** so two reads of one curve share those atoms (14 4.3.3).

- **Reading a curve at an x-range:**
  - `linear` is monotone on each segment. Clip x to each segment, take the range at the clipped ends from the point atoms, and take the hull over segments. The derivative is piecewise constant, so the monotonicity test applies to each segment.
  - `steps` takes the union of the y's of the steps the x-range touches (11 4.4.2).
- **Past the ends,** the value is not given (11 4.4.3–4.4.4). The evaluator returns `Partial { given: Bounds, absent: true }`. `Else(a, b)` takes `a` where it is given and `b` where it is not. A bare read is a checker error, so it cannot reach the solver.
- **Splitting a curve read** splits the x atom at the curve's breakpoints first.

### 2.8 `if`/`match` with "either" conditions, and the other functions

- **`Bool`** is three-valued over the outer bounds (11 4.1). A comparison is `true` when the outer bounds satisfy it for every value, `false` when they satisfy it for none, and `either` otherwise.
- **`if c then a else b` and `match`:**
  - known: take the arm;
  - either: split on the atoms `c` reads until each sub-box decides it, then take the hull of the arms over the sub-boxes;
  - budget spent: the hull of both arms, which is the spec's coarse reading of 11 4.3.1. It is a widening and is reported as one.
- **A guarded relation** (`IRelation::guard`, `ICheck::guard`, 11 4.1.4) is judged on each sub-box where its guard may be true. When splitting cannot decide the guard, it is judged over the whole sub-box. Open question 3 asks the owner to confirm this pointwise reading.
- **`min(x)`, `max(x)` and `nominal(x)`** cut the link to atoms. They are constants computed from x over the whole box, as an interval of uncertainty for the end: `min(x) ∈ [outer.lo, inner.lo]`. A widened x makes `min(x)` a range, so a relation over it stays sound (`.vin.voltage >= min(.vout.voltage_floor else .vout.voltage) + …`).
- **`given`** is structural, from the elaborator's `Design` and `Absent`. `abs`, `sqrt`, `ln` and `exp` are monotone, or monotone on each half for `abs`.
- **Aggregates** add up their explicit terms. The tail term is scaled by the count atom, `n − lo` (`Agg::tail`), and `count` adds `n − lo`.

### 2.9 Judging a relation

Over the final box, a relation has one of three outcomes:

- **Holds:** the outer bounds satisfy it.
- **Fails:** the inner bounds already break it.
- **Widened:** the outer bounds break it and the inner bounds do not. It **fails**, since a widening never passes a check (01 4.1). The message adds the gap; proposed clause: `; the range was widened by 12mW (it reaches at least 108mW)`.

The search uses the same three outcomes for its constraints.

### 2.10 Recommendation for a first version

The first version uses atoms, outer bounds by outward-rounded interval arithmetic, inner bounds from vertices, monotonicity by interval forward-mode derivatives, bisection under a counted budget with discrete atoms split first, and DC by vertex enumeration of exact operating points (3.6).

**Why:**
- It is sound at every step and deterministic.
- It is exact on the formulas std writes: the divider, ripple, on and off time, rise time and bus capacitance, all monotone.
- It can say when a result is exact, so a widening message shows only where one is real.
- Every piece is small and testable alone.

**The ADR must record:**
- the atom semantics (01 4.1, gap 12);
- the two bounds, and the rule that a widening never passes;
- monotonicity, then splitting, with discrete atoms first;
- the vertex theorem for linear networks and the union-of-states rule;
- what was rejected and why (corners alone, plain intervals, affine, sampling, SMT, a simulator);
- outward rounding and how it bears on platform determinism;
- budgets counted in work, never in time;
- what is left open.

### 2.11 Draft ADR (status proposed)

`docs/adr/0150-a-range-is-bounded-by-interval-arithmetic-over-the-stated-ranges-and-split-until-a-point-of-the-design-reaches-each-end.md`. It is about 5 KB and 25 lines, inside `scripts/adr-check`'s limits. It meets two tests of `docs/adr/README.md`: it would surprise a newcomer, and it rejects an obvious alternative.

```markdown
---
status: proposed
---

# A range is bounded by interval arithmetic over the stated ranges, and split until a point of the design reaches each end

Page 01 (4.1) fixes what a range means. Every range a design states (a value, a tolerance, the environment) and every cell of a picked row is one quantity, the same wherever it is read, and a member an equation works out keeps its link to the ranges it comes from. A tool may give a range wider than the exact one, never narrower, and a widening that decides a result is reported with its size. Gap 12 of the std proof leaves the method to the engine. This is the method of the reset's solver.

**Values are functions of the stated ranges.** The solver calls each stated range an atom. It substitutes equations into the relations that read them, so `.ripple` is a formula over `.vin.voltage`, the divider's resistors and the inductor's row, never an interval worked out on the way. Only a circle of equations is solved as intervals: from a narrowing on one of its members, by iteration that intersects each round, to a fixed point or its budget.

**Two bounds, exact where they meet.** Over a box of atoms a value has an outer bound, from interval arithmetic rounded outward, which is sound, and an inner bound, the hull of the values the design takes at points of the box (its vertices first), which it reaches. The range is exact when they meet. To close the gap the solver first tests monotonicity: interval derivatives over the box, by forward-mode differentiation; an atom whose derivative keeps one sign is taken at one end, so a formula monotone in every atom is exact from two points. Then it splits: it halves an atom the value reads more than once and whose derivative changes sign, takes the hull of the halves, and stops when the bounds meet or a counted budget is spent. A `Bool` or enum that is either (`.life`) and a pin's low or high state are finite and always split first, so `if`, `match` and a relation inside `if c { ... }` are judged where `c` holds.

**DC operating points.** With its diodes and switches in fixed states, a node voltage or branch current of a network of resistors and independent sources is, in each resistance or source alone, a ratio of two affine functions whose pole lies outside the range. It is monotone in each one, so its range over a box is the hull over the box's vertices, each an operating point solved exactly. A state is kept unless the same vertex test rules it out over the whole box, and the hull over the kept states is sound. A product of two such quantities (a power) is not monotone and goes through the splitting.

**Judging.** A relation holds when its outer bounds meet it, and fails when its inner bounds already break it. Between the two it fails, and the message says the range was widened and by how much: the gap between the bounds.

**Rejected.** Corners alone (ADR 0076): exact only where a value is monotone, so a power that peaks inside its box is judged narrower than it is, which page 01 forbids. Plain interval arithmetic: the buck's ripple reads `.vin.voltage` three times and a divider reads its top resistor twice, so every buck would fail on a widening. Affine arithmetic: sound, and tighter than intervals on nearly linear formulas, but it never shows a range exact, so every result would carry a widening, and each product and quotient needs an approximation of its own; it stays a candidate for networks past the vertex budget. Sampling: not sound. A solver of real constraints (SMT): slow on products and quotients, without `ln` and `exp`, and its answers move with its version. A circuit simulator: ADR 0076's reasons.

**Cost.** The work is exponential in the atoms one value reads more than once with a changing sign, and in the states of one network. Each is held by a budget counted in units of work (an interval operation, an operating point), never in time; past it the outer bound stands and its widening is reported. Bounds are rounded outward by one unit in the last place per operation and by four for `ln` and `exp`, whose libraries are accurate to an ulp or two, so they are sound on every platform, and a pick can differ between platforms only at a margin of a few ulps.

**Left open.** Affine arithmetic for networks past the vertex budget. Bounds on the derivatives of an operating point (interval sensitivities), which would let the monotonicity test see through DC without splitting. Whether the budget is a project setting.
```

---

## 3. DC analysis (P4 point solves; P6 ranges, the power tree and cases)

### 3.1 The netlist

- **Nodes** are the board's `Net`s. In a system, each `SystemLink` is a zero-ohm branch between its two pins' nets: the boards keep their own nets (06 4.7.2) but are joined galvanically.
- **Elements** come from `Board::dc`, one `IDc` per part, or per group representative. A tail representative's element is scaled by its count `n − lo`: n resistors in parallel, an `open` scaled to nothing, a diode's current summed.
- **The current balance:** at every net, the `.current`s of the physical part pins sum to zero (05 4.2.3, 12 4.2.2). Physical pins are `PinSource::Row` pins and lines placed on their pins; aliases and ports are not terms.
  - A pin of a part with no DC statement (a boundary, 07 4.2.4) injects its `.current` when its quantity has a value from relations: an MCU's `.vdd.current &= 5mA..20mA` through Rail's `.pos.current == .current`.
  - An `input` pin with no value draws nothing (open question 4b).
  - Any other unknown pin current makes the quantities that depend on that net not evaluated, and the list names the pin.
- **The pin currents the solver writes as definitions:**
  - each physical pin's `.current`, from DC;
  - each module port pin's `.current`: the sum of the part pins on its net inside the port's owner (elaborate Q14);
  - each board boundary pin's `.current`: minus the sum of the part pins on its net, so a board's input rail's `.current` comes out negative, since it gives current (12 2.2 sign).

### 3.2 The nine elements of page 07

Every operand is a quantity of 2.1. The elements write their own equations (07 4.2.2); a part does not write them again.

| Element | Model at one point | What it writes | States |
|---|---|---|---|
| `resistor(from, to, resistance, current?, drop?)` | A branch of resistance R. Under 1 mohm, including 0 (a ferrite bead), it is a branch with a voltage-defined resistance (ADR 0076's `MIN_RESISTANCE`). | `current = (v_from − v_to)/R`, `drop = v_from − v_to`, `from.current = current`, `to.current = −current` | none |
| `diode(anode, cathode, forward_voltage, current?)` | Ideal piecewise linear. On: `v_a − v_k = Vf`, `i ≥ 0`. Off: `i = 0`, `v_a − v_k ≤ Vf`. `Vf` is a range atom. | `current >= 0` (a requirement), pin currents | implicit, on or off |
| `nmos` / `pmos(gate, drain, source, threshold, on_resistance)` | A switch: `on_resistance` between drain and source when on, open when off. The gate draws nothing. | `drain.current = −source.current`, `gate.current = 0` | implicit: on when `Vgs ≥ max(threshold)` (`Vsg` for pmos), off when `≤ min`, both between |
| `linear_regulator(input, output, quiescent?, enable…, reverse_drop?, reverse_max_current?)` | The output pair is held at its quantity (3.3). The input draws the output current plus `quiescent` (0 when not given). Each rail closes its loop on its own `neg`. With `reverse_drop`, a reverse diode runs from `output.pos` to `input.pos` with `Vf = reverse_drop`; `reverse_max_current` is a requirement on its current. | `input.pos.current = −output.pos.current + quiescent`, `input.neg.current = −input.pos.current`, `output.neg.current = −output.pos.current` | base: regulating; cases: regulating, tracking or off (3.8) |
| `switching_regulator(input, output, efficiency, …)` | Output held. The input draws `Pout/(eff·Vin)` with `Pout = Vout·Iout`. | `input.pos.current = Vout·(−output.pos.current)/(eff·Vin)`, loops as above | as above; a fixed point on Vin (3.7) |
| `load_switch(input, output, enable, on_resistance, …)` | On: `on_resistance` from `input.pos` to `output.pos`, with the output not held (it follows). Off: open. The reverse diode as above. | pin currents | the enable state, by its net's voltage against `enable_threshold` |
| `source(rail, on?, rise?)` | Holds `rail.pos`/`rail.neg` at its quantity while `on` is true. Holds nothing while it is false. `on` is an atom: true by default, narrowed in a case. | `rail.pos.current = −delivered` | on or off |
| `open(a, b)` | No branch. | `a.current = 0`, `b.current = 0`; the voltage across it is read (07 4.2.6) | none |

### 3.3 The regulator holding its rail: one system (07 4.2.7, gap 11)

- A source's `rail` pair and a regulator's `output` pair are **held pairs**. The voltage across a held pair is an input to the network, not an output.
- The value it is held at is the quantity that the aliases of 2.1 equate with that pair's `IExpr::Voltage(pos, neg)`, through Rail's `.voltage == voltage(.pos, .neg)`. The solver reads that equation; it never names `.voltage`.
- For a source, the quantity is the board's stated range: an atom.
- For a buck, it is the divider's equation, so the held value is a function of `vref`, `rtop` and `rbottom`. The DC network of the same resistors then reads it.

This is "one system": `voltage(.pos, .neg)` and `.voltage` are one quantity by construction. The causal order of 2.1 puts the relation-defined held values before the islands that read them, and the islands' outputs before the relations that read those.

### 3.4 Pins that drive, low or high (07 4.2.8, gap 8)

A pin whose effective `.kind` is `Output`, `Bidirectional` or `TriState` is low or high. An `OpenDrain` pin is low or released. The kind is the language's (12 2.2), so no std name is read. Each such pin is a **discrete atom** of two states:

- **Low:** an ideal source to the net of the part's lowest-voltage `power` pin.
- **High:** an ideal source to the net of its highest-voltage `power` pin.
- **Released:** open.

This reference is open question 4. A pull-up's current is then the hull over the states, and each state is judged on its own (2.5).

### 3.5 Point solve

Modified nodal analysis over each galvanic network:
- one reference node: the first net, by `NetId`;
- one current unknown per held pair and per zero-ohm branch;
- Gaussian elimination with partial pivoting, in a fixed order;
- GMIN of 1e-15 S added only when a matrix is singular, as the old `net.rs` did.

Every operation is `+ − × ÷` and comparison, with no fused multiply-add, so a point solve gives the same bits on every target, as ADR 0076 required. The implicit states (diodes, MOS switches) are found by trying the state combinations of the network in a fixed mixed-radix order, keeping the self-consistent ones within `CURRENT_SLACK` and `VOLTAGE_SLACK`, as the old code did.

### 3.6 The worst case over ranges

- **The vertex theorem.** Take a fixed state. Each node voltage and branch current is a ratio of determinants that is affine in any one conductance (a rank-one update) or source, with its pole at a non-positive conductance. So it is monotone in each parameter alone, whatever the others are, and its extremes over a box lie at vertices. With every parameter coordinate-wise monotone, a vertex is optimal for each. Per quantity, the hull over the vertices of the atoms it depends on is therefore **exact**, not assumed. That is the gap ADR 0076 left open.
- **States.**
  - Free states (driven pins) are discrete atoms, enumerated.
  - Implicit states (diodes, switches) are not atoms. For each implicit combination S, compute S's linear solution at every vertex. Drop S only if, at every vertex, one of its validity conditions fails with the same sign: a conducting diode's current `< 0`, or a blocking diode's `v_a − v_k > Vf`. Each condition is itself a monotone quantity of S's linear network, so this test is exact.
  - The **union of S's vertex hulls** over the kept states is a sound outer bound. The inner bound comes from the vertices where S is valid. The gap is splitting's to close.
- **Islands.** The netlist is cut at held pairs, as in ADR 0076: each island sees a held value as a source, and the current its downstream islands draw as a ranged current source. This loses the link between a held node's voltage and its current, so results are wider but never narrower, and a widening is reported if it decides. Islands are solved downstream first, in power-tree order.
- **Budgets.**
  - At most 2^16 vertices × kept states per island. Past it, the island is not evaluated, with a note that names the island and its ranged atoms (proposed: ``the DC network of `.reg` has 19 values with ranges, more than 16; state some of them, or the checks that read it are not evaluated``).
  - Every point solve adds to `Work::dc_solves`.
- **Composition.** A relation over two DC quantities (`.drop * .current <= .max_power`) gets an outer bound from the product of their exact hulls, and an inner bound from the product evaluated at shared vertices. When these differ, the shared atoms are split (2.5), and each half's hulls are recomputed.

### 3.7 Regulators in series: power tree, fixed point, collapse

- The islands form a tree: each regulator's output island lies downstream of its input island.
- A regulator's input current depends on its output load, which comes from the downstream island's hull of `−output.pos.current`.
- **Switching:** `Iin = Vout·Iout/(eff·Vin)` depends on its own `Vin`.
  - **At a point** (inner bound): a scalar fixed point from `Iin = 0`, as the old `net.rs` did (rising iterates, half steps after 60 rounds, at most 400 rounds).
  - **Over the box** (outer bound): an interval fixed point. `Vin ∈ [0, Vsrc_max]`, then `Iin ∈ [Pmin/(eff_max·Vin_hi), Pmax/(eff_min·Vin_lo)]`, then the island again with `Iin` as a ranged source, intersected each round.
- **Collapse:** no fixed point with `Vin > 1 mV` at some vertex means the source cannot give what the load asks. That is an error (proposed: ``the supply of `.reg` cannot give what it asks: at 10.8V in and 2A out its input falls to nothing``).

### 3.8 Cases (14 4.1) and the off state

- **The base state** leaves out every case narrowing (14 4.1.2). Every `source` with no `on:` operand, or with `on` true, holds its pair. Every regulator and load switch whose enable is joined or left open (14 4.2.4) is on. A regulator enable that an output pin drives is taken as on in the base state (open question 8).
- **For each `ICase`:**
  1. Copy the quantity box.
  2. Apply the case's narrowings. A narrowing states its class, so it replaces a default (04 4.4.1): `.usb.on &= false`.
  3. Rebuild the netlist with each element's case behaviour:
     - a source with `on` false holds nothing;
     - a linear or switching regulator is **regulating** (held, needs `Vin ≥ Vset`), **tracking** (output between 0 V and its input, open question 15), or **off** (input not on: output open);
     - the reverse path runs from output to input, through `reverse_drop` up to `reverse_max_current`.
  4. Solve as in 3.6.
- **Off nets:** a net is off in a case when no source that is on reaches it through conducting elements. Reverse diodes count, so a net reached backwards is on (14 4.1.5).
- **What the judge reads:** `CaseResult { voltages, pin_currents, off_nets }`.

### 3.9 Time: `up_at` and `time_at` (P7)

A DAG over the power tree, computed once in the base state:

| Net | `up_at` / `time_at` |
|---|---|
| A source's pair | Up after its `rise`. With no `rise`, it is up at 0 (14 4.2.1). `time_at(v)` assumes a linear ramp, `rise · v/V`, over the range. |
| A regulator's or load switch's output | `start = max(up_at(input), time_at(enable, enable_threshold)) + enable_delay`, then a linear ramp over `soft_start`. A missing `soft_start` is not given (14 4.2.3). An unjoined enable follows the input (14 4.2.4). An enable an `output` pin drives is the firmware's time: not given. |
| A node pulled up through one resistor from an up net, with capacitors on it | `t = R·C·ln(Vs/(Vs − v))` over the ranges. Monotone in each, so exact by 2.4. This needs `open`'s capacitance (open question 9); until then it is not given. Two pull-up nets are not given (14 4.2.3). |

`IExpr::UpAt` and `IExpr::TimeAt` read this as `Bounds`, or as not given with a reason that the judge prints when a check is not evaluated.

---

## 4. The search (P5 domains and lines, P8 values, P10 providers and the lock)

### 4.1 Order of decisions

For each provider assignment, in DFS order (4.2):
1. Elaborate.
2. Assign pins (4.3).
3. Build the quantity graph.
4. Judge the static constraints.
5. Search rows and counts per coupled group (4.4).
6. Verify at the leaf, including the cases.
7. Judge.

The first success in preference order wins. Every loop iterates `Vec` or `BTreeMap` in id or path order, so the result is deterministic (4.6).

### 4.2 Providers

1. **The contract view:** `run(&Choices::none())`. If the board's static constraints already fail against the generic's own relations, every provider fails, and S3 says so with no provider tried.
2. **Prune each candidate.** Take each candidate of the first open key in `InstPath` order, ordered by lock, then preferred list, then the candidate order. Run `choices.with(key, P)`, leaving the other keys open. Prune P when:
   - its `Elaborated` is not `is_ok()`;
   - one of its orders has no row left after the filters of 4.4.2;
   - one of its static relations fails.

   Its first failure is kept for S3.
3. **Recurse into nested keys** (`Arg(Ic)`, and a provider's own generic members) in the order `Elaborated::open` reports them.
4. **At the leaf, run the value search.** Its failure is the provider's failure, with its nearest message.
5. **Nearest first:** providers are ranked by the normalised violation of their first failure (4.4.6).

### 4.3 Pin assignment of lines

- **Domains:** each `ILine::candidates`, intersected with `narrowed` (07b 4.2.2–4.2.3). Lines of an offer nobody uses take no pin (07b 4.2.1).
- **Constraints:**
  - one line per pin (07b 4.2.2);
  - the `LineOn` atoms read by static error checks: a `connected(line, pin)` that a check requires narrows the domain;
  - the physical pin's absolute limits and kind, judged after DC (07b 4.1.4).
- **Algorithm:**
  1. Hopcroft–Karp gives the maximum matching. If it is short, report S5 through König's deficient set.
  2. Find the **lexicographically least** complete matching: for each line in `LineId` order, try its candidates in lock-first, then pool-row order, and keep the first that still leaves a complete matching (one augmenting check each).
  3. If a later stage fails because of a pin (a limit, a `LineOn` check), the search asks the matcher for the next matching in that order, and counts it as a trial.

### 4.4 Rows and counts

**4.4.1 Static constraints.** A constraint is an error relation, a requirement, an agreement check, or an error check (plus warnings under `prefer` or `error`). A constraint whose dependency set holds no choice atom (no row cell, count or line) is **static**. It is judged once, before the search, with its own message (S2, J1), and never refuses a row. This is why S2's test with a stated `.mpn` reports the bound and not "no row fits", and why a constant-false shared-hardware check reports SERIAL0.

**4.4.2 Domains** (P5).
- Rows come from `load_rows` or the inline table. A board's column narrowings filter them (08 4.3.2):
  - a text, enum or `Bool` cell must equal the narrowing (`.package &= "0603"`, `.mpn &= …`);
  - a range cell must lie inside it (open question 2).
- A pin that exists only in some packages and is joined requires a package that has it (07 4.1.3, `IOrder::pin_packages`).
- Each row's cells become the order's atoms. A curve cell becomes its point atoms, and an empty optional cell is absent.
- A cell replaces a default only where it is not empty (elaborate Q10).

**4.4.3 Preference** (08 4.4.1): the lock's row, then the project's preferred list, then the first channel's class (LCSC `basic`, then `preferred`, then `extended`, from `CatalogRow::suppliers`), then file order. Price and stock are not in the source (08 4.5.3), so the solver ranks without them (open question 10).

**4.4.4 Coupling.** Two orders are coupled when one constraint depends on atoms of both; a DC island counts as one constraint over its atoms. Union-find over the orders gives groups. Groups are solved alone, in the order of their first instance path. The old solver's lesson applies: choices in two groups never multiply, so a test can show that `trials` adds across groups.

**4.4.5 DFS within a group:**
- **Count variables:** iterate each count of the group upward, in path order, outermost, so the first success has the fewest counts (02's "the fewest"; open question 6). An open `hi` stops at 64, with a note (open question 13).
- **Order variables:** fewest remaining rows first, ties by path.
- **At each node, forward checking:**
  - a constraint whose atoms are all assigned is judged exactly (2.9);
  - a constraint with unassigned choice atoms is used only to **refute**, soundly. Unassigned choice atoms take the hull of their remaining rows' cells (the envelope); for DC, the vertex hull over the envelope (3.6). Fix the stated atoms at one vertex p\*, the one that maximises the violation at the envelope's centre. If the violation's outer *low* over the envelope at p\* is still positive, every completion fails, and the row is refused.
- **A starved order** is one with no row left that fits whatever the others pick. It is reported first, with its nearest rows: the old `starved` and `hopeless` lessons, ADR 0057.
- **Conflict-directed backjumping:** a failure's conflict set is the orders whose atoms the failing constraint read. Jump to the latest of them.
- **Leaf verification:**
  - every constraint, exactly;
  - DC per state;
  - the cases' error checks (open question 7);
  - under `prefer`, warnings as constraints, then a second search as `report` if the first finds nothing (09 4.3.2).

**4.4.6 Nearest rows** (S4, S6). Each refused row's worst constraint gets a normalised violation, `(outer.hi(lhs) − outer.lo(rhs)) / max(|rhs|, width(rhs), ε)`, or for a requirement its distance outside the narrowing over the narrowing's width. Rank ascending, ties by row order, and list up to three. S6's message comes out as:

> `no row of led fits .led: the nearest, KT-0603R, fails because .led.current works out to 0A..…, which is not inside 5mA..15mA; …`

### 4.5 The lock (13 4.6, 07b 4.2.4, 08 4.4.2)

There is one `SourceLock` per source file, with one `BoardLock` per board or system name:

```rust
pub struct BoardLock {
    pub providers: BTreeMap<String, String>,     // "reg" -> "proof::regulator::Buck", "reg<Ic>" -> "src::parts::Zbuck"
    pub picks: BTreeMap<String, LockedPick>,     // inst path ("reg.output_cap" for a group) -> pick
    pub pins: BTreeMap<String, String>,          // line path ("status", "mcu.twim0.sda") -> pin path ("mcu.p00")
}
pub struct LockedPick { pub manufacturer: Option<String>, pub mpn: String, pub count: Option<u32>, pub held: Option<String> }
```

- **Identity** is manufacturer plus `.mpn`, as in ADR 0143 and the old `LockedRow`, never a line number.
- **The lock records; it does not decide** (13 4.6.3). Each locked choice is the first value tried in its domain. A locked value is kept while the whole design holds with it. If it no longer works, or is gone from the catalog, the variable is searched again and a note says so (proposed: ``the lock's KT-0603R for `.led` no longer fits; picked XL-1608SURC-06``). Under `locked: true` that note is an error.
- **`held`** is a person's reason, kept by `--update` (#1197). The solver ignores it.
- **Format:** TOML through the `toml` crate the semantics crate already uses. Writing it sorts keys, so diffs are stable. The format is the tool's (07b 5, 13 5).

### 4.6 Determinism

- No `HashMap` iteration, and no time or randomness in a decision.
- Floating point: IEEE `+ − × ÷ sqrt`, rounded outward by `next_up` and `next_down` per operation, with a 4-ulp margin for `ln` and `exp` (2.11).
- The search order is fixed by ids, paths and the preference keys.
- The same input gives the same `Resolved` bytes and the same lock.

### 4.7 Counting the work, never timing it (AGENTS.md)

```rust
pub struct Work {
    pub trials: u64,        // rows, counts, pins and providers tried (each also job::spend())
    pub work: u64,          // evaluator units: one per interval op, 16 per point DC solve, ...
    pub elaborations: u64,  // Elaborator::run calls that did work (its own Work, summed)
    pub dc_solves: u64,     // point operating points
    pub splits: u64,        // box bisections
    pub matchings: u64,     // complete pin matchings tried
}
```

- **Checkpoints:** `netsmith_core::job::checkpoint()` at each trial and every 256 point solves. A run stops when `job::spent()`, with a "the search stopped after N tries" error that names the parts it left with no row.
- **What tests may assert:**
  - a cancel test asserts that the run reports cancelled and that no trials follow the cancel (`Cancel::at_checkpoint(n)`);
  - a scaling test compares `trials` and `work` between one lamp and two independent lamps (they add);
  - an `#[ignore]`d `measured` test prints durations and asserts none.
- **Budgets:** the splitting budget and the vertex budget are counts in `work` units, never in time.

---

## 5. The model and crate layout

The new crate is **`crates/netsmith-resolve`** (the name is open question 12). It sits beside `netsmith-solve`, which is left alone.

- **Dependencies:** `netsmith-semantics`, `netsmith-elaborate`, `netsmith-syntax` (for `Span`), `netsmith-core` (for `job`), `toml`.
- **Dev-dependencies:** `automod`, `netsmith-testkit`.
- **Tests:** `autotests = false` with one `[[test]] main`.
- **Root manifest:** add `[profile.dev.package.netsmith-resolve] opt-level = 3`, as the old solver has.

```
src/lib.rs            resolve(), Resolver, Project, Preferences, WarningLevel, Resolved, Work
src/messages.rs       IExpr printed with board paths; the Solve messages (S1-S7) and their rule codes
src/model/mod.rs      ids (QId, AtomId, NodeId, IslandId); Bounds, Iv; Pick, RowRef
src/model/quantity.rs Quantity { slots, worked_out, def: Def, requirements: Vec<Req>, atoms }
src/model/solved.rs   Resolved, CaseResult, Times
src/model/judged.rs   Judged, Finding, Origin, Outcome, Widening
src/model/lock.rs     SourceLock, BoardLock, LockedPick
src/num/interval.rs   Iv { lo, hi } with outward rounding; Iv ops; division by a range with zero
src/num/ad.rs         Dual<Iv>: interval value plus an interval gradient over the box's atoms
src/graph/alias.rs    union of `==` identities, worked-out marks, held pairs
src/graph/causal.rs   definitions, matching, SCC/BLT, agreement checks, circles
src/graph/nodes.rs    the hash-consed DAG built from IExpr
src/eval/expr.rs      outer/inner evaluation of a node over a box
src/eval/bool3.rs     three-valued truth, guards
src/eval/curves.rs    linear/steps reads, breakpoints
src/eval/agg.rs       aggregates with counted tails
src/eval/exact.rs     monotonicity, splitting, budgets, widenings
src/eval/judge_rel.rs relations and requirements: Holds / Fails / Widened
src/dc/netlist.rs     elements from IDc, pin currents, held pairs, driven pins, islands
src/dc/point.rs       MNA point solve, implicit states
src/dc/range.rs       vertex hulls, the union of states, budgets; DcOracle for eval
src/dc/power.rs       power-tree order, switching fixed point, collapse
src/dc/cases.rs       case boxes, regulator case states, off nets
src/time/mod.rs       up_at / time_at
src/search/domains.rs rows (load_rows, inline), filters, packages, preference
src/search/lines.rs   matching, lex-least, König deficient set
src/search/coupling.rs groups
src/search/dfs.rs     counts and rows, forward checking, backjumping, leaf verification
src/search/nearest.rs nearest rows and providers, the S3/S4/S6 messages
src/search/providers.rs the provider DFS over Elaborator
src/judge/checks.rs   checks per base and case, values listed, guards
src/judge/render.rs   {expr}, {self}, .label
src/judge/accept.rs   accept, nothing to accept, warning levels, verdict
src/judge/limits.rs   absolute limits of pins against the operating point
src/lock.rs           lock TOML read/write, lock-first preference
```

**Key signatures:**

```rust
pub fn resolve(project: &Project<'_>, unit: DefId) -> Resolved;
pub struct Project<'a> { pub checked: &'a Checked, pub prefs: Preferences, pub lock: Option<&'a BoardLock>, pub locked: bool }
pub struct Preferences { pub preferred: Vec<(Option<String>, String)>, pub channels: Vec<String>, pub warnings: WarningLevel }
pub struct Bounds { pub outer: Iv, pub inner: Option<Iv> }  // inner None: no point evaluated (not evaluated)
pub trait DcOracle { fn bounds(&mut self, q: DcQ, sub: &AtomBox) -> Bounds; fn at(&mut self, q: DcQ, point: &AtomPoint) -> f64; }
pub struct Resolved {
    pub unit: DefId, pub choices: Choices, pub elaborated: Elaborated,
    pub picks: Vec<Pick>, pub counts: BTreeMap<CountId, u32>, pub pins: BTreeMap<LineId, PinId>,
    pub values: Vec<Bounds>,                 // by SlotId, base state
    pub dc: DcResult, pub cases: Vec<CaseResult>, pub times: BTreeMap<NetId, TimeAnswer>,
    pub labels: BTreeMap<InstId, String>,
    pub judged: Judged, pub diagnostics: Vec<Diagnostic>, pub lock: BoardLock, pub work: Work,
}
```

`DcOracle` is defined in P0, so the evaluator (P3) and DC (P6) can be built side by side.

---

## 6. Work packages

Every package follows the elaborator's rules:
- It owns only its files, and adds fields only to its own `model/` file.
- It adds an `its_rules_are_quiet_on_the_fixtures` test.
- It passes `cargo test -p netsmith-resolve`, clippy and fmt (with `CARGO_BUILD_JOBS=3` and `flock /tmp/netsmith-heavy.lock` when several run at once).
- Messages are exact, and rule codes are `"<page>-<name>"`.
- Its test file's header lists the messages of its own that await review.

**Waves (at most 3 at once):** A: P0 · B: P1, P2, P4 · C: P3, P5, P6 · D: P7, P8, P9 · E: P10 · F: P11.

### P0 Skeleton (wave A)

- **Owns:**
  - `Cargo.toml`, the workspace member, `Cargo.lock`, the root profile line;
  - `lib.rs` (`resolve` calling stubs), `messages.rs` (path printing, `(line N)` through `netsmith_semantics::diag`), `model/*.rs` with the types of section 5, the `DcOracle` trait;
  - a stub with its final signature in every file the later packages own;
  - `tests/main.rs`, `tests/common/mod.rs`, `tests/rows.rs`, and `tests/fixtures/**` (section 7).
- **`tests/common/mod.rs`** loads the proof as `proof`, the elaborator's fixtures by path as `src`, this crate's as `fx`, and the semantics catalogs as `Std` plus this crate's as `Project`. It provides `with(src)` and `resolve_board(module, name)`.
- **Tests:**
  - every fixture checks clean;
  - every fixture board elaborates clean;
  - the rows meta-test lists all 8 rows with owners (`EVERY_FILE = false` until P11);
  - `resolve` of `indicator` returns a `Resolved` with `Work` all zero.
- **Depends on:** nothing.

### P1 Interval numbers and the expression evaluator (wave B)

- **Owns:** `num/interval.rs`, `num/ad.rs`, `eval/expr.rs`, `eval/bool3.rs`, `eval/curves.rs`, `eval/agg.rs`; `tests/e01_numbers.rs`, `tests/e11_eval.rs`.
- **Spec:** 01 4.1–4.4, 11 4.1–4.4, 10 4.2.
- **Tests:**
  - outward rounding: an interval always contains the exact value (`0.1 + 0.2`);
  - open ends: `(1V..) + 2V` is `3V..`, and zero times an open end is zero (01 4.2);
  - a member divisor that contains zero reports `the divisor 0A..1A includes zero`;
  - three-valued `and`, `or`, `not`;
  - `steps` and `linear` reads, and reads past the end with `else`;
  - aggregates with a tail scaled by its count, and over an empty set (10 4.2.5);
  - temperature arithmetic (01 4.4).
- **Depends on:** P0.

### P2 Quantities: aliases, definitions, requirements, circles (wave B)

- **Owns:** `graph/*.rs`, `model/quantity.rs`; `tests/e04_quantities.rs`.
- **Spec:** 04 4.1–4.5, 07 4.2.7, 05 4.2.2, 12 4.2.
- **Tests:**
  - in `buck`, `.vout.voltage`, `.reg.divider.vout`, `.reg.ic.sw.voltage` and `voltage(sw.pos, sw.neg)` are one quantity, defined by the divider's equation;
  - `.input.voltage` stays an atom: the held-pair exception;
  - `.out == .a` makes `.out`'s narrowing a requirement;
  - 04 3's `Lamp`: `.current ?= 2mA..3mA` becomes a requirement on the DC-defined current;
  - a circle with no narrowing is named;
  - two definitions that share no value give an agreement error.
- **Depends on:** P0.

### P3 Exactness and judging relations (wave C)

- **Owns:** `eval/exact.rs`, `eval/judge_rel.rs`; `tests/s04_relations.rs`.
- **Spec:** 01 4.1, 04 4.2–4.3, 11 4.1.4, 11 4.3.1.
- **Rows S1 and S2,** with inline sources:
  - **S1:**
    ```
    board T {
        .a: Voltage
        .out: Voltage
        .a &= 3V..3.6V
        .out == .a
        .out &= 3.3V +/- 5%
    }
    ```
    The test asserts the message as `display` prints it, `.out works out to 3V..3.6V, which is not inside 3.135V..3.465V`, and holds the row's spelling `3.0V` in a constant (open question 1).
  - **S2:** an `fx::parts::Zres` with no order (a resistor element and `.drop * .current <= .max_power`). The board has `.s: Rail { .voltage &= 12V }` and `.r: Zres { .resistance &= 1.2kohm; .max_power &= 100mW; .mpn &= "ZRES-1"; .manufacturer &= "invented" }`, with `.s.pos ~> .r ~> .s.neg`. Expected: `.r.drop * .r.current must be at most .r.max_power, but 120mW can be above 100mW`.
- **Also tests:**
  - `.x - .x` is exactly `0`;
  - ADR 0076's divider is 4.95 V..5.05 V and exact;
  - the buck ripple is exact by monotonicity with zero splits;
  - the non-monotone `p(r1)`, with R1 from 500 to 1500 ohm against R2 = 1 kohm, reaches 25 mW by splitting;
  - with a budget of 0, the result is widened and the widening clause is printed;
  - a guarded relation is judged only where its guard holds.
- **Depends on:** P1, P2 (DC through the `DcOracle` stub).

### P4 The DC netlist and point solves (wave B)

- **Owns:** `dc/netlist.rs`, `dc/point.rs`; `tests/d07_point.rs`.
- **Spec:** 07 4.2, 05 4.2.3, 12 4.2, 14 2 (the operands).
- **Tests, at single values:**
  - `indicator` with `Vf = 2V`: the LED current is `(3.3 − 2)/R`;
  - the buck divider current;
  - held pairs (source, regulator);
  - pin currents and their signs (12 4.2.1), port sums;
  - a pull-up into an open-drain pin, low and released;
  - a diode that blocks;
  - a NMOS switch on and off;
  - a ferrite bead of 0 ohm;
  - GMIN only on a singular matrix;
  - the same bits from a solve run twice in a fixed order.
- **Depends on:** P0 (it takes parameters as `AtomId` and `QId` through P0's types).

### P5 Finite domains: rows, preference, pins, `.mpn` (wave C)

- **Owns:** `search/domains.rs`, `search/lines.rs`; `tests/s07b_lines.rs`, `tests/s12_mpn.rs`, `tests/r08_domains.rs`.
- **Spec:** 07 4.3, 07b 4.1–4.3, 08 4.1–4.4, 12 4.1.4.
- **Row S5:** an inline part `Zfour` with four `in App` pins and `offer .gpio: Pin bidirectional on App`, and a board with `.a` to `.e: .u.gpio`. Expected: ``the pool App has 4 pins, and the board takes 5: `.a`, `.b`, `.c`, `.d`, `.e` `` (the prefix up to `...` is exact).
- **Row S7:** `part Sensor` with a pin table and no order, and `board T { .u3: Sensor … }`. Expected: ``.u3` (Sensor) has no .mpn: give it an order table (page 07) or state .mpn``. With `.u3.fitted &= false` it is quiet.
- **Also tests:**
  - `.r1.package &= "0603"` filters the resistor rows;
  - preference order: the preferred list beats `basic`, which beats `extended`, which beats file order;
  - the locked row comes first;
  - a pin that only one package has, when joined, keeps only that package's rows;
  - `sensor_node`'s `.status` takes `.mcu.p00`, the least free App pin, and its lines take the next;
  - `.pin &= {.p02, .p03}` is honoured;
  - the matching is stable when run twice.
- **Depends on:** P2.

### P6 DC over ranges, the power tree and cases (wave C)

- **Owns:** `dc/range.rs`, `dc/power.rs`, `dc/cases.rs`; `tests/d07_ranges.rs`, `tests/d14_cases.rs`.
- **Spec:** 07 4.2.7–4.2.8, 14 4.1, gap 8, gap 11.
- **Tests:**
  - the vertex hull of ADR 0076's divider is exact;
  - an LED chain: the current over supply × R × Vf;
  - an I2C pull-up's current is the hull over low and released, and each state is judged apart;
  - two chained regulators;
  - a switching regulator's input current by the interval fixed point, with its inner bound;
  - a collapse (a 10 ohm source feeding a 2 A buck);
  - past the vertex budget, a note;
  - `sensor_node`'s `case unplugged`: with `.jack.on` false, the nets off;
  - a 14-style backup case: the cell feeds 3V3 through a diode, the regulator's `reverse_drop` path feeds `vin`, and the monitor's divider reads it;
  - every point solve is counted in `Work::dc_solves`.
- **Depends on:** P1, P2, P4. It implements `DcOracle`.

### P7 Time (wave D)

- **Owns:** `time/mod.rs`; `tests/t14_time.rs`.
- **Spec:** 14 4.2.
- **Tests:**
  - a source with `rise: 1ms` is up from 0 to 1 ms;
  - CORE then IO with `enable_delay` and `soft_start`: 14 2's check `min(up_at(.io.vout.pos)) >= max(up_at(.core.vout.pos)) + 2ms` passes with 3 ms of delay and fails with 1 ms;
  - a regulator with no `soft_start` is not given, and the check is not evaluated with that reason;
  - an enable driven by an output pin is not given;
  - RC is not given until open question 9 is decided (with a pending test behind it).
- **Depends on:** P4, P6.

### P8 The value search (wave D)

- **Owns:** `search/coupling.rs`, `search/dfs.rs`, `search/nearest.rs`; `tests/s07_orders.rs`, `tests/s08_catalogs.rs`, `tests/s_search.rs`.
- **Spec:** 02 (counts), 04 4.3.2, 04 4.5.1, 04 4.5.4, 07 4.3.4, 08 4.3–4.4, 09 4.3.
- **Row S4:** page 07's `Probe` with `.u: Ldo9 { .vout.voltage &= 2.5V }` and `.out: Rail` joined. The prefix `no order code of Ldo9 fits: ` is exact; the rest awaits review, for example `LDO9-33-DFN: .u.vout.voltage is 3.234V..3.366V in this row, and the board states 2.5V`.
- **Row S6:** 08 3's `Indicator` on `fx::parts::Led` with `.supply.voltage &= 1.8V +/- 5%` and `.color &= Color::Red`. The prefix `no row of led fits .led: the nearest, KT-0603R, fails because .led.current ` is exact.
- **Also tests:**
  - the 3.3 V `Indicator` picks `0603WAF1200T5E` (120 ohm) by preference;
  - `buck` picks a divider pair that holds 3.3 V ± 3 % (for example 68k and 22k) and the fewest output caps;
  - two independent lamps take twice the trials of one;
  - backjumping skips an uncoupled order;
  - a static error check never refuses rows;
  - `prefer` avoids a warning when it can;
  - a cancel at checkpoint *n* does no trial after it;
  - "a pick nothing limits" is a note.
- **Depends on:** P3, P5, P6.

### P9 The judge (wave D)

- **Owns:** `judge/*.rs`, `model/judged.rs`; `tests/j09_checks.rs`, `tests/j07b_shared.rs`, `tests/j14_cases.rs`.
- **Spec:** 09, 07b 4.3, 12 4.1.5, 14 4.1.4–4.1.6.
- **Row J1:** 07b 3's `Zmcu` (inline, with `fx::bus::Uart`), and a board that joins `.u.uart0` and `.u.twim0`. Expected: `SERIAL0 runs as a UART or an I2C master, not both`, with the two joins listed after it.
- **Also tests:**
  - `{self}` prints `BuckSupply.reg.inductor`;
  - `{expr}` prints ranges with units, and `(not known)` for a value with none;
  - the values COND reads are listed;
  - a check not evaluated on a board with no environment (env.nsm's `Part` checks);
  - `accept` of a note, and `nothing to accept`;
  - the three warning levels;
  - in a case, a message starts `in the case unplugged: `, a check on an off net is skipped, and a member reads its base value while `voltage(...)` reads the case's;
  - an absolute maximum (`abs_max 6V from .vin.neg`) is exceeded;
  - `.label` renders the picked row (`{.capacitance} {.max_voltage}`).
- **Depends on:** P3, P6 (time through a stub until P7).

### P10 Providers and the lock (wave E)

- **Owns:** `search/providers.rs`, `lock.rs`, `model/lock.rs`; `tests/s06_providers.rs`, `tests/s13_lock.rs`.
- **Spec:** 06 4.3.2, 13 4.4, 13 4.6.3, 07b 4.2.4, 08 4.4.2.
- **Row S3:** `buck_open` with `.input.voltage &= 30V`. The prefix `no provider of BuckConverter works for .reg: ` is exact. The rest is `Buck<Zbuck>` first (28 V) and then `Buck<Zbuck2>` (17 V), each with its S2-form failure.
- **Also tests:**
  - `buck_open` at 12 V picks `Buck<Zbuck>` and records `reg` and `reg<Ic>` in the lock;
  - the lock round-trips through TOML byte for byte;
  - a locked row is kept, and a lock that names a row that is gone repicks with a note (an error with `locked`);
  - a locked pin is kept;
  - the contract-view prune counts fewer elaborations than a full search (`Work::elaborations`).
- **Depends on:** P8, P5.

### P11 The gate (wave F)

- **Owns:** `tests/fixtures_gate.rs`, `tests/spec_boards.rs`, `tests/snapshots/**`. It runs alone, so it may fix any file.
- **Tests:**
  - every fixture board resolves with no error: the elaborator's `indicator`, `buck`, `buck_open`, `sensor_node`, `Pair` and `Stack`, and this crate's boards;
  - each `Resolved` is snapshotted through a printer;
  - the spec's boards: 04 `Panel`, 05 `Indicator`, 07 `Probe` (with `.out` joined, elaborate's finding), 08 `Indicator`, 14 `Logger`'s case;
  - a `measured` `#[ignore]` test that prints durations;
  - `EVERY_FILE = true` in the rows meta-test.
- **Depends on:** all.

---

## 7. Test inputs

**The elaborator's fixtures, read by path** (`crates/netsmith-elaborate/tests/fixtures/src`):
- **Parts** in `parts.nsm` and `ldo.nsm`: `Zbuck`, `Zbuck2`, `Zsense`, `Zmcu`, `Zled`, `Zjack`, `Ldo9`, `Zopen`. All are invented and marked so.
- **Boards:** `indicator`, `buck`, `buck_open`, `sensor_node` and `mating.nsm`'s `Pair` and `Stack`. Together they cover type arguments, range groups, `for`, `ends`, a taker, a case and systems.

**The semantics catalogs, read by path, as `Std`** (`crates/netsmith-semantics/tests/fixtures/proof/catalogs`): one row each of capacitor, inductor and resistor. These are too few to search.

**New fixtures** in `crates/netsmith-resolve/tests/fixtures/`, loaded as the module tree `fx::`:

- **`fx/parts.nsm`:**
  - `enum Color`;
  - `part Led`, with `dc diode`, `.current <= .max_forward_current`, and `order (.mpn, .manufacturer, .color, .forward_voltage, .max_forward_current, .package) from "led"`;
  - `Zres` (no order: S2), `Zload` (`.vdd: Rail` with `.vdd.current &= 100mA..500mA`, no DC statement), `Zfour` (S5), `Sensor` (S7), and 07b's `Zmcu` with `uart0` and `twim0` (J1). These five are invented and marked `source "invented for netsmith's solver tests"`;
  - `Tps54202 provides BuckIc`, ported from `std/parts/regulator.nsm` lines 1305–1336 with the sources its doc comment cites (TI SLVSD26A pp. 3–18), and its row from `data/jlcpcb/catalog/tps54202.csv` (LCSC C191884, its recorded source).
- **`fx/bus.nsm`:** an `interface Uart` with `UartRole` (an interface, so no part number).
- **`fx/boards/*.nsm`:**
  - `indicator_led` (08 3, on `Led`);
  - `panel` (04 3);
  - `logger` (14 3, with an invented `CoinCell`, `UsbPower` and a supply monitor);
  - `buck_load` (`buck` plus `Zload`);
  - `buck_tps` (`Buck<Tps54202>`).
- **`catalogs/` as `Project`, one file per family** (13 4.6). Every row is copied from `data/jlcpcb/catalog/<family>.csv`. Its `source` is that row's source plus ` (as data/jlcpcb/catalog/<family>.csv)`, as the semantics fixtures do, and its `lcsc` and class come from the recorded record.
  - **`resistor.csv`:** `0603WAF1200T5E` (120 ohm), `0603WAF1500T5E` (150 ohm), `0402WGF1000TCE` (100 ohm), `0603WAF6802T5E` (68 kohm), `0402WGF2202TCE` (22 kohm), `0402WGF4702TCE` (47 kohm), `0402WGF1502TCE` (15 kohm), `0402WGF1202TCE` (12 kohm). These cover the LED windows and three divider pairs inside 3.3 V ± 3 %.
  - **`capacitor.csv`:** `CL10A226MQ8NRNC` (22 uF 6.3 V) and `CL21A476MQYNNNE` (47 uF 6.3 V) for output; `CL32B225KCJSNNE` and `CL31B225KCHSNNE` (2.2 uF 100 V) for input. All have published bias curves, rewritten as `linear { 0V: 1, … }`, so the fewest count is searched for real.
  - **`inductor.csv`:** `MTQH322512S4R7MBT` (4.7 uH 2.6 A), `MTQH322512S100MBT` (10 uH 1.9 A), `FNR8040S100MT` (10 uH 3.6 A).
  - **`led.csv` (`Std`, since the proof has no `Led`):** `KT-0603R`, `XL-1608SURC-06`, `XL-1005SURC` (red), `LTST-C190KGKT` (green). The manufacturer comes from each row's recorded notes: Hubei KENTO Elec, XINGLIGHT, Lite-On.

**Where the data is short:**
- A real LDO, `XC6206P332MR-G` (LCSC C5446, with the Torex source recorded in `data/jlcpcb/catalog/ldo.csv`), can be an inline-order part for the linear-regulator tests.
- Every number above has a recorded source in `data/jlcpcb`, so no new part needs one. If a package finds it needs a part `data/jlcpcb` lacks, it adds it with `netsmith-dev-add-part`'s evidence, or marks it invented.

---

## 8. Open questions, each with a recommendation

1. **S1's `3.0V`.** `display::number` prints `3V..3.6V`. *Recommend:* change page 04's example to `3V..3.6V`. The display rule of one spelling per value is the right one.
2. **A narrowing of a picked column:** must the cell lie inside it, or intersect it? *Recommend:* inside. A row is a real part, so `.r.resistance &= 1kohm..1.1kohm` must not make a 1 % part tighter. 04 4.1.3 then reads as "a row works out its columns". This is a language choice.
3. **`if c { rel }` with `c` either:** where `c` holds (pointwise), or over the whole range? *Recommend:* pointwise. It is 01 4.1's exact reading, and the whole-range reading is its widening.
4. **(a) A driven pin's low and high:** at what voltage? *Recommend:* at the nets of the part's lowest and highest `power` pins, rail to rail, with no output resistance; std's checks judge `voh` and `vol`. **(b) An undriven `input` pin with no `.current`:** *recommend* it draws 0 A.
5. **A board's own stated rail with no source in it** (04 3's `Panel`): is it held? *Recommend:* yes. A `voltage(a, b)` between two boundary nets, equated with a stated value and held by nothing in the board, is held from outside.
6. **The fewest count against the project's row preference.** *Recommend:* the count first (02's "the fewest"), then preference. With several counts in one group, fewest in path order.
7. **Do error checks in cases refuse picks** (09 4.3.1 against 14 4.1.2)? *Recommend:* yes, at the leaf only, so a case never prunes inside the search.
8. **A regulator whose enable an `output` pin drives:** on in the base state? *Recommend:* yes, since pages 01–13 judge every supply on. Its time is not given (14 4.2.3).
9. **`open` has no capacitance**, so 14 4.2.2's RC time cannot be computed. *Recommend:* an optional `capacitance:` operand on `open`, which std's `Capacitor` gives `.capacitance` (or `.effective_capacitance`).
10. **Stock and price in the ranking** (08 4.4.1). *Recommend:* the solver ranks by class and file order only, so builds stay reproducible. Live stock is read only by `project lock --update`, through an injected ranker.
11. **Wording:** the widening clause, the circle, agreement, collapse, the island budget, the stale lock, and S4's and S3's continuations. *Recommend:* the drafts above, each listed in its package's header.
12. **The crate's name.** *Recommend:* `netsmith-resolve`, so it is not confused with `netsmith-solve`. `netsmith-solver` is the other choice.
13. **An open count (`1.. x`).** *Recommend:* search up to 64, with a note past it.
14. **An empty cell of a member with a default** (`bias_ratio`; checker and elaborate Q10). *Recommend:* allow it, with the default standing for that row. The solver implements it either way.
15. **A tracking regulator's output in a case:** with no `dropout:` operand, the output is anywhere from 0 V to its input, which is sound and wide. *Recommend:* an optional `dropout:` operand on `linear_regulator`.
16. **DC across a system's boards.** *Recommend:* each `SystemLink` is a zero-ohm branch, and `voltage()` across two boards is evaluated when they are joined galvanically.

---

### Critical Files for Implementation
- /home/noah/repos/netsmith/crates/netsmith-elaborate/src/model/stmts.rs
- /home/noah/repos/netsmith/crates/netsmith-elaborate/src/model/mod.rs
- /home/noah/repos/netsmith/crates/netsmith-semantics/src/rows.rs
- /home/noah/repos/netsmith/crates/netsmith-semantics/tests/rows.rs
- /home/noah/repos/netsmith/docs/spec/proof/regulator.nsm
