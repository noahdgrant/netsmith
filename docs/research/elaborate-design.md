# Design: `netsmith-elaborate`, the elaboration stage of the reset language

> Status: the working plan, written 2026-12-22. Until the owner answers the open questions of section 6, each package implements the recommended answer and lists it as awaiting review.

This plan assumes the checker is done, as it is on main (`171f6181`). It builds on `docs/research/checker-design.md`, sections 1 and 3, and on its open questions. Spec references are written `PP s.r`; for example `05 4.5.3` is page 05, section 4.5, rule 3.

## 1. Scope

### 1.1 What goes in and what comes out

The input is the checker's `Checked` (which holds the `Program`), one board or system `DefId`, and a `Choices`. A `Choices` may be partial. The output is an `Elaborated`: one board's instance tree, its nets, its value slots and their classes, the instantiated statements, the open choice points, and diagnostics. Elaboration reads no catalog rows, no lock and no manifest. It never picks a row, a count or a line's pin.

Elaboration computes, in order (the driver loops over steps 1–4 until nothing changes, section 3.4):

1. **The instance tree** (06 4, 02). One instance per part, module, interface bundle, offer instance, taker of an offer, and `support` part. It also covers every board member and every member at any depth. Type arguments are substituted (06 4.5.4). An inherited member is mapped through `Def::inherited` (06 4.4.1). A generic member becomes its chosen provider, or else its contract (1.3). A fixed-count group is expanded. A group whose count is a range becomes explicit members plus a symmetric tail (3.5). A group whose count is a member waits for that member (02 rule 7).
2. **Pin nodes and nets** (05 4.1–4.4). Union-find runs over pin nodes, using the checker's `Join::pairs`, the chains' terminals, and the joins a generic or interface makes inside itself (06 4.3.1). Each net is named (05 4.5).
3. **Value slots and classes.** There is one slot per value member of every instance. A class is the set of slots that joins hold equal (05 4.2.2): the shared, non-`own` value members of interfaces joined whole.
4. **The design-stated value flow** (04 4.1, 4.4). Per class this means the constant narrowings and their intersection, contradictions, and which default applies. From these it gets the three-valued truth of branch conditions (11 4.1). It decides each statement `if` and `match` it can, and checks that every branch holding joins or declarations is decided (11 4.3.6).
5. **Instantiated statements.** Relations, checks, accepts, cases, DC elements, order tables, chains and offers. Places are resolved to slots, pins, nets and instances. Aggregates and `for` are expanded over known sets. User functions are inlined (11 4.5.2 makes them pure).
6. **The graph questions** (10 4.3): `connected`, `parts_on`, `ends`, `chain_start`, `upstream`, `board`, `used`. `voltage`, `up_at` and `time_at` become nodes over nets for the DC and time engines.

### 1.2 The rules-table rows it reports

There are 8 `Elaborate` rows in `crates/netsmith-semantics/tests/rows.rs`. The messages below are exact, as `rows.rs` holds them. Every path in a message is relative to the board and starts with a dot (`.reg.ic.en`), as the spec's examples write them (open question 4).

| # | Page | Message | How it is detected |
|---|---|---|---|
| 1 | 03 | ``contradiction on `.classes`: it is already {B, C}; a set member is stated once`` | Flow (3.3). A class of type `EnumSet` has two `&=` with different constant sets, even overlapping ones (03 "Sets of variants"). It names the first set as `{B, C}`, as written. |
| 2 | 04 | ``contradiction on `.v`: 3.3V (line 4) and 5V (line 9) do not overlap`` | Flow. The constant narrowings of one class, in taken or unconditional arms, have an empty intersection (04 4.1.1). The class spans every member joined equal. It reports the first pair that empties the intersection, in source order, with `display::value` and `diag::line_of`. |
| 3 | 05 | ``these pins are one net but name it differently: `A` on `.supply.pos`, `B` on `.r.a` `` | Nets (3.2). After the union-find, each net collects the `&=` narrowings of `.net` on its pins. Two different texts give this error, listed in source order (05 4.5.3). |
| 4 | 05 | ``.u.en` is joined to nothing; join it, mark it unused, or its pin table says whether it may float`` | Nets. A pin of a generic instance whose provider is not chosen. Its effective kind must be joined (07 table, 12 2.2), and every candidate provider is a part whose row for it lacks `may_float` (open question 3). It is not "joined" (open question 2) and not under `unused` (05 4.6.3). |
| 5 | 07 | ``.u.en` (EN, input) is joined to nothing; join it, or mark it unused`` | The same test, for a pin with a row in the part's pin table. The datasheet name and kind come from `PinRow`. The effective kind is the pin's `.kind` once the flow gives it one variant, otherwise the row's (12 2.2, gap 5). A pin that exists only in some packages is not reported; it becomes a constraint on the row (1.4). |
| 6 | 07 | ``.u.nc` is a no-connect pin and must stay open`` | Nets. A pin of kind `no_connect` is "joined" by the same test as rows 4 and 5. |
| 7 | 07b | ``.pa5 carries `.spi1.sclk` (line 12) and `.uart0.tx` (line 14); a pin carries one line`` | Offers (3.6). Each line's `.pin` narrowings are taken as constants. Two lines whose narrowing leaves one same physical pin give this error. The pin and the lines are relative to the part; the lines are the narrowings' lines. |
| 8 | 11 | ``.reg.control` exists only when `.reg.enable` is `Enable::External`, and it is `Tied` `` | Tree and flow (3.4). A place resolves through a member whose `Member::arms` are all decided not taken. The message gives the absent member's path, the branch's scrutinee path, the variants of the arm that declares it (`Enum::{A, B}` for several), and the decided variant's bare name, as the spec's message does. An `if` branch uses wording awaiting review (open question 9). |

Elaboration also gives the rest of its checker-design duties (section 1, "Elaboration"). Their messages already exist in tables owned by checker tests:

- **Two defaults across depth or joins** (04 4.4.3). It uses the message of `p04_relations`: ``{path} has two defaults, at line N and line M; keep one, and state the other with &=``. The same applies to `.net` defaults on one net (`"GND"` and `"AGND"`).
- **A count or an index whose count is a member** (02 rules 6 and 7). It uses the messages of `p02_members`: `` `.lanes` is a group of 4, `[0]` to `[3]` `` and ``a group's count is a whole number of at least 1``.
- **An enum contradiction** (03 rule 1, which has no table row): ``contradiction on `.color`: it is already Color::Red, which is not Color::Green``.
- **The board half of 11 4.3.6.** A branch that holds joins or declarations, whose condition is still "either" after the flow, is an error (message awaiting review; open question 9).

### 1.3 How a choice is represented: per provider choice, once for everything else

```rust
pub struct Choices { pub picks: BTreeMap<ChoiceKey, DefId> }
pub struct ChoiceKey { pub inst: InstPath, pub slot: ChoiceSlot }   // InstPath: "reg", "reg.ic"
pub enum ChoiceSlot { Provider, Arg(ParamId) }                       // Arg: Buck<?>'s Ic
```

**Decision.**

- **Counts, rows and lines are never inputs to elaboration.** One elaboration holds every count as a variable and every line as an open node.
- **Providers are inputs.** Elaboration runs once per provider assignment, and a generic member left out of `Choices` is elaborated as its contract.

**Why.**

- **A count changes multiplicity, not topology.** A group's members are one row (02 rule 5). In a chain they all stand in parallel between the same two nets (05 4.4.3). Only `[0]` to `[lo-1]` can be named (02 rule 6). So the members past `lo` are identical and on the same nets. One representative, with a multiplicity of `n - lo`, stands for all of them. Its KCL term, DC element and the terms of `sum` and `count` scale with `n`. The netlist is the same for every count.
- **A line changes only which physical pin its node merges with** (07b 4.2.2). A physical pin that carries a line is not joined directly (07b 4.2.3). So the merge adds only the offering part's own pin to the line's net. `parts_on` and `ends` never change with the assignment, and `connected(line, pin)` is the one answer that waits for it.
- **A row changes values only.** There is one exception: the pins a package lacks (07 4.1.3). These become constraints on the row (1.4), not new trees.
- **A provider changes structure.** It brings its own parts, nets, branches and DC elements, and a module provider may hold further generic members. Representing every alternative at once would force the DC analysis, KCL and every question to work over disjunctive netlists. Running per assignment keeps every later stage on one fixed netlist, as 11 7.1 asks.
- **Running per assignment is cheap.** A run is linear in the board: a few thousand pins and statements. The old cost was re-parsing and re-typing for every provider (`check_with`, `crates/netsmith-check/src/lib.rs`), and that is gone. An `Elaborator` caches the per-`(DefId, args)` member layouts (substituted types, port lists, DC terminals), and the finished `Elaborated` per complete `Choices`.
- **The contract view.** With no provider chosen, a generic member is an instance of the generic itself: its members, relations, checks, DC statement and joins (06 4.3.1; open question 11 of the checker). Nothing outside a generic member can reach past the generic's members (checker Q12). So the contract view is exactly what the rest of the board sees. The solver can elaborate once with everything open, prune providers against the contract, and then elaborate per candidate. Answers that would need the inside of an open generic are `Pending(keys)`.
- **Nested choices.** Choices are found as elaboration goes:
  - `Elaborated::open` lists the choice points reached.
  - Choosing a module provider with type parameters, such as `Buck<Ic>` for `.reg: BuckConverter`, opens `(reg, Arg(Ic))`. That choice is among the providers of the bound (open question 12).
  - A provider's generic members open further keys.
- **Keys are instance paths,** so they are stable from build to build and serve the pick lock directly (13 4.6, 07b 4.2.4).

### 1.4 What it hands the solver

Each item is one table of `Board` (section 2):

- **The instance tree.** Each instance has its path, its `DefId` and arguments, its kind (board, module, part, interface, contract, offer, taker), its parent, where it was declared, its `support` flag (06 4.1.2), and the generic it stands for.
- **Nets.** Each holds its pin nodes, its name (given, defaulted or derived), and whether it is a boundary. A boundary is a net that carries a pin of a bundle the board declares itself, which is where current enters (open question 14).
  - Each pin node holds its owner, its kind source (a part row, a port, or a line), its `.current` slot, its `.kind` slot, its multiplicity, and the packages it exists in.
- **Value slots and classes.** Each class holds:
  - its slots;
  - its constant narrowings and their intersection;
  - the default in force (constant, or reading members);
  - whether an order column feeds it (open question 10);
  - its guarded narrowings and defaults.
- **Relations.** Each relation instance holds its operator, its two sides as `IExpr` over slots and nets, a guard when its arm's condition is the solver's (11 4.1.4), and `Written` (text, `At`, scope instance) for messages. A case's narrowings are kept apart (14 4.1.2).
- **DC elements**, one per part instance, or per group representative with its multiplicity. Operands are resolved to pin nodes, to rails as `(pos, neg)` pin nodes by declaration order (checker Q4), to value slots, or to `Absent` for an optional operand that is not given (an IC with no `.en`).
- **Checks.** Each holds its instance (for `{self}`), severity, name, condition, guard and message pieces. Each `accept` is resolved to the check instances it names. Cases hold narrowings over slots.
- **Orders**, one per part instance or group. Each holds the order table's `DefId`, the column slots, the row source (inline or the catalog family), and a pin-to-packages map.
- **Chains, offers and lines.**
  - A chain holds its ordered links (start node, parts, end node) and its parts' group multiplicities.
  - An offer holds whether it is used and its lines.
  - A line holds its pin node, its `.pin` slot, its candidate physical pins (less those joined directly), and its constant narrowing.
- **Count variables**, as `(group instance, lo, hi)`. **The not-evaluated list:** groups waiting on a member, and questions with no answer.

### 1.5 What the solver needs that the IR lacks

1. **The interface pairs of a join.** `Join::pairs` holds pin pairs only, and a by-name join that recurses into same-kind interfaces drops which interfaces joined whole (`joins.rs`, `pair` then `whole`). Elaboration needs those pairs for shared values (05 4.2.2) and for `ends`. **Add `Join::interfaces: Vec<(Place, Place)>`** in `netsmith-semantics` (EP0), rather than copy the matching logic.
2. **Public helpers.** `paths::subst`, `paths::members_of`, `provides::provides`, `joins::is_port`, `dc::is_rail`, `builtins::dc_element` and `terminal_count`, and `conditions::solver_members` are all `pub(crate)`. **Add `pub mod query`** to re-export them (EP0).
3. **A branch's condition.** `Def::branches[i]` holds only `parent` and `at`. Elaboration recovers the `Stmt::If` or `Stmt::Match` by a walk (`ir::walk`) and keeps an index. No IR change is needed.
4. **The equations a DC element writes** (07 4.2.2). `dc.rs` recognises them in order to refuse a duplicate, and hands none on. Rust writes them in the solver from the element and its operand slots, since "Rust knows electricity". Elaboration only resolves the operands.
5. **The current of a bundle's pin,** and where current enters a board. The IR has no notion of a boundary. Elaboration marks one (open question 14).
6. **A row's pins by package.** `PinTable::packages` plus `PinRow` hold it, and elaboration makes it per-instance constraints.
7. **Stable instance paths** for the lock and the pin map (07b 4.4). Elaboration supplies `InstPath`.

## 2. The model

The crate is `crates/netsmith-elaborate`. It depends on `netsmith-semantics` and `netsmith-syntax` (for `Span`), with `automod` and `netsmith-testkit` as dev-dependencies, and uses `autotests = false` with one `[[test]] main`.

```rust
// lib.rs
pub fn elaborate(checked: &Checked, unit: DefId, choices: &Choices) -> Elaborated;
pub struct Elaborator<'p> { /* program, unit, layout cache, result cache, work */ }
impl<'p> Elaborator<'p> {
    pub fn new(program: &'p Program, sources: &'p Sources, unit: DefId) -> Self;
    pub fn run(&mut self, choices: &Choices) -> Elaborated;
    pub fn work(&self) -> Work;            // counted, never timed (AGENTS.md)
}
pub struct Work { pub instances: u64, pub statements: u64, pub layouts: u64 }
pub struct Elaborated {
    pub board: Board,                      // a system: Unit::System { boards, links }
    pub diagnostics: Vec<Diagnostic>,      // netsmith_semantics::Diagnostic
    pub open: Vec<ChoicePoint>,            // keys reached but not in Choices
}
pub struct ChoicePoint { pub key: ChoiceKey, pub generic: DefId, pub candidates: Vec<DefId>, pub at: At }

// model/mod.rs (EP0, then EP1)
id!(InstId); id!(PinId); id!(NetId); id!(SlotId); id!(ClassId); id!(CountId);
id!(RelId); id!(CheckId); id!(DcId); id!(OrderId); id!(ChainId); id!(LineId); id!(OfferId); id!(CaseId);

pub struct InstPath(pub String);           // "reg.output_cap[0]", "reg.output_cap[1..]" for a tail
pub struct Board {
    pub def: DefId,
    pub insts: Vec<Inst>,                  // insts[0] is the board
    pub pins: Vec<PinNode>, pub nets: Vec<Net>,
    pub slots: Vec<Slot>, pub classes: Vec<ValueClass>, pub counts: Vec<CountVar>,
    pub relations: Vec<IRelation>, pub checks: Vec<ICheck>, pub accepts: Vec<IAccept>,
    pub cases: Vec<ICase>, pub dc: Vec<IDc>, pub orders: Vec<IOrder>,
    pub chains: Vec<IChain>, pub offers: Vec<IOffer>, pub lines: Vec<ILine>,
    pub not_evaluated: Vec<NotEvaluated>,
}
pub struct Inst {
    pub path: InstPath, pub def: DefId, pub args: Vec<Ty>, pub kind: InstKind,
    pub parent: Option<(InstId, MemberId)>, pub declared: At,
    pub stands_for: Option<DefId>,         // the generic, for a provider or a contract
    pub support: bool,
    pub members: Vec<Slotted>,             // by MemberId of `def`
    pub mult: Mult,                        // One | Tail(CountId, lo)
}
pub enum InstKind { Board, Module, Part, Interface, Contract, Offer, Taker }
pub enum Slotted { Inst(InstId), Pin(PinId), Value(SlotId), Group(Group), Absent(Arm), Undecided(Arm), Waiting(Place) }
pub struct Group { pub explicit: Vec<Slotted>, pub tail: Option<(Box<Slotted>, CountId)>, pub count: CountRef }
pub enum CountRef { Fixed(u32), Var(CountId), Member(SlotId) }
pub enum Mult { One, Tail { count: CountId, lo: u32 } }  // members past lo: n - lo of them

// model/nets.rs (EP2)
pub struct PinNode {
    pub owner: InstId, pub member: MemberId, pub source: PinSource,
    pub net: NetId, pub current: SlotId, pub kind: SlotId, pub mult: Mult,
}
pub enum PinSource {
    Row { table: usize, row: usize, packages: Option<BTreeSet<String>> },  // a part's pin
    Alias(PinId),                          // 07 4.1.4
    Port,                                  // a bundle's or a module's pin
    Line(LineId),
    Contract,                              // an open generic's pin
}
pub struct Net { pub pins: Vec<PinId>, pub name: NetName, pub boundary: bool }
pub enum NetName { Given(String, At), Default(String, At), Derived(String) }

// model/values.rs (EP3)
pub struct Slot { pub owner: InstId, pub member: MemberId, pub ty: Ty, pub optional: bool, pub class: ClassId, pub mult: Mult }
pub struct ValueClass {
    pub slots: Vec<SlotId>,
    pub narrowed: Option<Value>,           // the intersection of constant &=
    pub narrowings: Vec<RelId>,            // every &=, constant or reading members
    pub default: Option<RelId>,            // in force: no narrowing states the class
    pub from_order: Option<OrderId>,       // a column: a row's cell may state it
    pub design: Design,                    // what branch conditions read
}
pub enum Design { Known(Value), Either, Pending(Vec<ChoiceKey>) }

// model/stmts.rs (EP4)
pub struct IRelation { pub op: RelOp, pub left: IExpr, pub right: IExpr, pub guard: Option<IExpr>, pub case: Option<CaseId>, pub written: Written }
pub struct Written { pub at: At, pub text: String, pub scope: InstId }
pub enum IExpr {
    Const(Value), Slot(SlotId), Count(CountId), Absent,
    Neg(Box<IExpr>), Not(Box<IExpr>), Bin(BinOp, Box<IExpr>, Box<IExpr>),
    Range(Option<Box<IExpr>>, Option<Box<IExpr>>), Tolerance(Box<IExpr>, Box<IExpr>),
    Else(Box<IExpr>, Box<IExpr>), Given(Box<IExpr>), Math(MathFn, Vec<IExpr>),
    Curve(CurveKind, Vec<(IExpr, IExpr)>), CurveRead(Box<IExpr>, Box<IExpr>),
    If(Box<IExpr>, Box<IExpr>, Box<IExpr>), Match(Box<IExpr>, Vec<(Vec<VariantId>, IExpr)>),
    Agg { kind: AggKind, terms: Vec<IExpr>, tail: Option<(CountId, u32, Box<IExpr>)> },
    Voltage(NetId, NetId), UpAt(NetId), TimeAt(NetId, Box<IExpr>),
    LineOn { line: LineId, pin: PinId },   // connected() that waits for the assignment
    Template(Vec<IPiece>), Pending(Vec<ChoiceKey>),
}
pub struct ICheck { pub inst: InstId, pub def: DefId, pub index: usize, pub name: Option<String>, pub severity: Severity, pub cond: IExpr, pub guard: Option<IExpr>, pub message: Vec<IPiece>, pub at: At }
pub enum IPiece { Text(String), Expr(IExpr), SelfPath(InstPath) }
pub struct IAccept { pub checks: Vec<CheckId>, pub reason: String, pub at: At }
pub struct ICase { pub name: String, pub narrowings: Vec<RelId>, pub at: At }
pub struct IDc { pub inst: InstId, pub element: DcElement, pub operands: BTreeMap<&'static str, Operand>, pub mult: Mult, pub at: At }
pub enum Operand { Pin(PinId), Rail { pos: PinId, neg: PinId }, Value(SlotId), Absent }
pub struct IOrder { pub insts: Vec<InstId>, pub table_of: DefId, pub columns: Vec<SlotId>, pub rows: OrderRowsRef, pub pin_packages: Vec<(PinId, BTreeSet<String>)> }

// model/questions.rs (EP5)
pub struct IChain { pub links: Vec<ChainLink>, pub at: At, pub scope: InstId }
pub enum ChainLink { Node(PinId), Part { inst: InstId, enter: PinId, leave: PinId }, Parallel(Vec<InstId>) }
pub struct IOffer { pub part: InstId, pub member: MemberId, pub used: bool, pub lines: Vec<LineId> }
pub struct ILine { pub offer: OfferId, pub node: PinId, pub pin_slot: SlotId, pub candidates: Vec<PinId>, pub narrowed: Option<(Vec<PinId>, At)> }
```

The tree's cross-cutting views (`questions::answer`, `places::resolve`) are functions over `&Board` plus the `Program`. They are not stored.

## 3. Algorithms

### 3.1 Instantiating definitions with type arguments

- **Layouts.** `layout(def, args)` is memoised. It gives each member's substituted type (`query::subst`), its shape (`joins::shape`), its ports, its DC terminals (`Def::dc_terminals`, mapped through `inherited` when they come from a generic), and the arms of each member. Its cost counts as `Work::layouts`.
- **Instantiation.** `instantiate(parent, member)` creates the instance. It then gives a slot, pin node, sub-instance or group to each member whose arms are taken or that has none (an undecided arm gives `Slotted::Undecided`). Recursion stops at value members. A part's `support` members are children with `support = true` (checker Q20).
- **Kinds.**
  - `Ty::Inst` is a definition with its args.
  - `Ty::Param(p)` is the instance's `args[p]`, or for an open argument `Contract` of the bound (key `Arg(p)`).
  - A `DefKind::Generic` type becomes the chosen provider, a `Ty::Inst` with the arguments chosen for its parameters, or else `Contract`.
  - An offer becomes an `Offer` instance, whose lines are `PinSource::Line` nodes.
  - A member with `Member::takes` becomes a `Taker`: one instance taken from the offer, with its own lines (07b 2).
- **Resolving places.** `resolve(scope, place) -> Resolved` (`Slot`, `Pin`, `Inst`, `Group`, `Absent`, `Waiting` or `Pending`).
  - It starts at `Base::Block` (the scope), `Base::Outer(k)` (k blocks out: the enclosing declaration's instance), `Base::Binder` (bound by an expansion), or `Base::Value` (a question's answer, 3.5).
  - At each `Step::Member(d, m)`, when `d` is not the instance's own definition, it looks up `(d, m)` in the instance's `Def::inherited`. This covers a generic's member in a provider, and a bound's member through a parameter. That is how `Part`'s checks reach a `Capacitor`'s `.temp_min`, and how `BuckConverter`'s check reaches `Buck`'s `.vin`.
  - `Step::Index(e)` evaluates `e` from the flow. An index too large for a member count is reported with 02's message.
  - `Step::Field` reads variant data (03).
- **Declaration blocks.** A block's statements are instantiated against the new member's instance, with `Outer(1)` as the enclosing instance. A group's block applies to each explicit member and to the tail (02 rule 4).

### 3.2 Joins become nets

- **Union-find over `PinId`.** For each instantiated `Stmt::Join`:
  - each `(l, r)` of `pairs` resolves to two pins, or to two pin groups joined member by member (same count, else the checker's `05-join-group`), and is unioned;
  - each `(l, r)` of `interfaces` (1.5, item 1) resolves to two interface instances, which go to the value classes (3.3) and the interface graph for `ends` (3.5).
- **Whole joins.** The checker has already expanded them: every pin at every depth, less `own` members and all in them (05 4.2.2). So elaboration does no matching. A system's joins (06 4.7) and a mate (12 4.3.2) are EP7's.
- **Joins inside a definition.** A generic's or interface's own joins (`.sw.neg ~ .vin.neg`, 06 4.3.1) are statements of its body and are instantiated with every provider: the provider's instance runs the generic's body as well as its own (06 4.4.1). An alias's row-less pin unions with its target (07 4.1.4).
- **Chains** (05 4.4).
  - A `Link::Pin` is a node.
  - A `Link::Part` enters by the first DC terminal and leaves by the second, through `inherited`.
  - A `Link::Group` or `Link::Inline` is every explicit member, plus the tail, each between the same two nodes.
  - Consecutive terminals are unioned, and the `IChain` keeps the order for `chain_start` and `upstream`.
- **"Joined"** (07 4.1.5, open question 2). The net of a pin holds a pin of another part instance, or a line, or a `Port` pin of a bundle the board declares itself.
  - **Unjoined pins (rows 4 and 5).** For every part or contract pin whose effective kind is `power` or `input`, or that has `must_join`, and not `may_float`, not under an `unused` prefix, and not "joined", report. Each pin with a row is reported once per board. One that exists only in some packages adds `pin_packages` and is not reported.
  - **`no_connect` (row 6).** Reported when it is "joined".
- **Net names** (05 4.5).
  - Per net, the `&=` on `.net` of its pins go through the flow of 3.3, with the net as the class. Two texts give row 3, and two defaults give 04's message.
  - The name is a narrowing, or else the default in force (`.neg.net ?= "GND"` gives way to a board's name on any pin of the net, 04 4.4.2), or else `net-` and the first part pin's path (open question 6).
- **Boundaries.** A net that carries a `Port` pin of a board-level bundle is a boundary (open question 14).

### 3.3 Default and narrowing flow

- **Classes.**
  - A slot of an interface instance's shared value member unions with the same member of each instance its interface is joined whole to, at every depth, less `own` (05 4.2.2). Nothing else unions: `==` does not state (04 4.4.2).
  - `.net` slots use the net as their class.
  - `.pin` slots stay per line.
- **What elaboration resolves**, per class, over the narrowings and defaults of taken or unconditional arms:
  1. **Constant narrowings intersect** (04 4.1.1). Ranges use `ConstRange`, enums use variant sets, and texts and `Bool`s must be equal. Sets must be identical (row 1). An empty intersection is row 2, or the 03 enum message.
  2. **The default stands or gives way.** "A narrowing states `.x`" is structural (04 4.4.2): any `&=` on any slot of the class, constant or reading members (04 4.1.4). With none, the class's single default is in force. Two differing defaults give 04's message (04 4.4.3), and the same value twice counts as one.
  3. **The design value** for conditions is `Known` when the narrowings give a constant, or no narrowing exists and the default is a constant. It is `Pending` when the class belongs to an open contract. It is `Either` otherwise. `given(x)` of an `optional` slot is true when the class has any narrowing, default or equation, and of an optional pin when the instance has it (gap 10).
- **What it leaves to the solve.**
  - Narrowings and defaults whose right side reads members; such a default stays "in force" with its value pending (`.temp_min ?= .dielectric.temp_min`, gap 7).
  - Equations and bounds.
  - Every statement under a guard the flow left `Either`. These keep `guard`, since a relation holds while its condition may be true (11 4.1.4).
  - A class fed by an order column records `from_order`, so the solver keeps the default only for rows whose cell is empty (open question 10).
- **Cases.** A case's narrowings are kept out of the base flow and attached to `ICase` (14 4.1.2).

### 3.4 Branches whose conditions are known before the solve

The driver loop (`elab.rs`) runs these steps:

1. Instantiate the unconditional statements.
2. Run the flow.
3. Evaluate the condition of each undecided `If` or `Match` with three-valued logic (11 4.1) over the `Design` values.
   - `Known(true)`, or a matching variant, takes the arm and instantiates its members and statements. The other arms' members become `Absent(arm)`.
   - `Pending` waits for a choice.
   - `Either` keeps the arm guarded if it holds only relations, checks and defaults. If it holds a join or a declaration, it is an error (11 4.3.6).
4. Repeat from step 2 until no arm changes.
5. **The final pass.** Every decided condition is re-evaluated with the final flow. One that now differs (a later narrowing overrode a default the condition had read) is an error, awaiting wording (open question 9).
6. **Reads of absent members.** Every resolved place that hits `Absent(arm)` from a statement outside that arm is row 8 (11 4.3.7).

### 3.5 Groups, `for`, and the graph questions

**Groups** (02):

- `Fixed(n)` has n explicit members.
- `Range { lo, hi }` has `lo` explicit members (the ones that always exist and may be named, 02 rule 6), plus, when `hi > lo` or `hi` is open, one tail representative with `Mult::Tail { count, lo }` and a `CountVar`.
- `Member(p)` waits until the flow gives `p` a whole number of at least 1. Until then it is `Waiting`, and the statements over it go on the not-evaluated list (02 rule 7).

**Sets and aggregates** (10 4.1–4.2):

- **Expanding a set.** A group expands to its explicit members plus the tail. `{.a, .b}` expands to its elements, and a question's answer to its instances.
- **Aggregates.** An aggregate becomes `IExpr::Agg`:
  - **`terms`:** the body applied to each explicit element, with `where` as a per-term filter wrapped in `If`.
  - **`tail`:** the body applied once to the representative, with its multiplicity. `sum` multiplies by `n - lo`, `count` adds `n - lo`, `min`, `max`, `any` and `all` include the tail only when `n > lo`.
  - **The empty set,** by 10 4.2.5.
- **`for`.** A `for` instantiates its body once per element, and once for the tail, with the binder bound to the element's instance. A user function's body is substituted (11 4.5.2–3).

**Questions** (10 4.3; EP5):

- **`connected(.a, .b)`:** same net, so `Const(Bool)`. When one side is a line that is not assigned, it is `LineOn`. Pins on two boards are never connected (10 4.3.2).
- **`parts_on(.a, T)`:** the part instances (and tails, with multiplicity) other than the asker with a pin on `.a`'s net, whose def is `T` or provides `T` (`query::provides`). A contract on the net that might be `T` makes the answer `Pending`.
- **`ends(.x)`:** the class of `.x`'s interface instance in the graph whose edges are the `interfaces` pairs (plus a system's), less `.x`, and less every forwarding instance (open question 7). An instance is forwarding when a whole-interface join written in its own owner's body pairs it with another instance (a module port, or a board hub such as `.bus: I2c`).
- **`chain_start(T)`:** for an asker in an `IChain`, the first instance of `T` among the start node's owner path prefixes. Failing that, the `T` instances with a pin on the start net, nearest in the tree. With none it is not given (open question 8). A part with no DC statement is the checker's error (10 4.3.6).
- **`upstream(T)`:** the `T` parts between the start and the asker in the same chain.
- **`board(T)`:** the board's direct members whose def (or chosen provider, or contract) is or provides `T`. None gives not given (`Absent`); two give an error awaiting wording (open question 13).
- **`used(.o)`:** a resolved join pair touches the offer or one of its lines, or a `Taker` takes from it (07b 4.2.1). This is always known at elaboration, so `count(o in {...}: used(o)) <= 1` reaches the Judge stage with constants.
- **`voltage`, `up_at`, `time_at`:** nodes over the nets, for the engines.

**Lines** (07b 4.2; EP5):

- **Candidates.** A line's candidates are its offered pins (from the pool, or from the `Lines` placement), less the physical pins joined directly (07b 4.2.3).
- **Narrowings.** A constant `.pin &=` sets `narrowed`. Two lines left on one pin give row 7. An empty candidate set is left to the pin assignment ("more lines than pins" is the Solve stage's).

## 4. Work packages

Every package follows these rules, as the checker's did:

- It owns only its files, and adds fields only in its own `model/` file.
- It adds `its_rules_are_quiet_on_the_fixtures`.
- It passes `cargo test -p netsmith-elaborate`, clippy and fmt.
- Messages are exact. Each rule code is `"<page>-<name>"`.

The rows meta-test is `tests/rows.rs`. It `include_str!`s `crates/netsmith-semantics/tests/rows.rs`, extracts the `Elaborate` rows, and asserts that each is in this crate's `OWNERS` table and that its message is in its owning file. A new Elaborate row with no owner fails it.

### Waves (at most 3 at once)

| Wave | Packages |
|---|---|
| A | EP0 |
| B | EP1 |
| C | EP2, EP3, EP4 |
| D | EP5, EP6 |
| E | EP7 |
| F | EP8 |

### EP0 Skeleton

- **Owns:**
  - `Cargo.toml`, the workspace member and `Cargo.lock`;
  - `lib.rs`, `elab.rs` (the driver loop of 3.4, calling stubs), `choices.rs` (the types only), `print.rs` (an S-expression printer of `Board`), `messages.rs` (path printing, `(line N)`);
  - every `model/*.rs` with the types of section 2;
  - a stub with its final signature in every file the later packages own;
  - `tests/main.rs`, `tests/common/mod.rs` (loads the proof as `proof` plus `tests/fixtures/src` as `src`, with the semantics fixture catalogs by path), `tests/rows.rs`, `tests/fixtures/**` (section 5).
  - **In `netsmith-semantics`:** `Join::interfaces` (filled in `joins.rs`'s `whole` and `by_name`) and `pub mod query` (1.5, items 1 and 2). Its existing tests must stay green, and `print.rs` is unchanged.
- **Tests:**
  - every fixture file checks clean with `netsmith_semantics::check`;
  - `elaborate` of each fixture board returns an `Elaborated` with no diagnostics;
  - the rows meta-test lists all 8 rows with their owners;
  - a semantics test that `Buck`'s `.ic.vin ~ .vin` has one `interfaces` pair.
- **Depends on:** nothing.

### EP1 The instance tree and places

- **Owns:** `tree.rs`, `layout.rs`, `places.rs`, `groups.rs`, `model/mod.rs` (wave B); `tests/e02_tree.rs`.
- **Spec:** 02 (groups, indexes, rules 6–7); 06 4.1.2, 4.4.1, 4.5.4; 07b 2 (offers, takers); 12 2 (built-in members are slots); the contract view (1.3).
- **Tests:**
  - printed trees of `indicator`, `buck` and `buck_open` (with `Elaborated::open` = `reg/Provider`, then `reg/Arg(Ic)` once Buck is chosen);
  - the inherited mapping (`Part`'s `.temp_min` on `reg.inductor`);
  - `.ic: Ic` resolving to `Zbuck`;
  - groups: `reg.output_cap` as 1 explicit member plus a tail with a `CountVar` 1..8;
  - `support` parts;
  - a member-count group whose index is past its end, with 02's message `` `.lanes` is a group of 4, `[0]` to `[3]` ``.
  - The oracle (branch decisions, counts) is injected as a trait, so EP1 tests with a fixed oracle.
- **Depends on:** EP0.

### EP2 Nets, chains, pins left open, net names

- **Owns:** `uf.rs`, `nets.rs`, `chains.rs`, `pins.rs`, `model/nets.rs`; `tests/e05_nets.rs`, `tests/e07_pins.rs`.
- **Spec:** 05 4.1–4.6; 06 4.3.1; 07 4.1.4–4.1.5; 12 2.2.
- **Rows:** 3, 4, 5, 6, with the exact messages of 1.2.
  - Row 3 uses `.supply: Rail { .pos.net &= "A" }`, `.r.a.net &= "B"` and `.supply.pos ~ .r.a`.
  - Row 5 uses page 07's `Probe` without `.u.en ~ ...`.
  - Row 6 uses `Probe` plus `.u.nc ~ .input.neg`.
  - Row 4 uses an open generic `Zopen { .en: Pin input }` with one part provider.
- **Also tests:**
  - `indicator` has 3 nets, named `3V3`, `GND` and `net-r1.b`;
  - `buck` has one GND net, through `BuckIc`'s `.sw.neg ~ .vin.neg`;
  - two `"GND"` defaults on one net are one;
  - `"GND"` and `"AGND"` defaults give 04's two-defaults message;
  - a pin present in one package only is not reported;
  - `unused .u.en` silences row 5;
  - the I2C role narrows `.scl.kind` to `Input`, so the effective kind must be joined.
- **Depends on:** EP1.

### EP3 The value flow and branches

- **Owns:** `flow.rs`, `classes.rs`, `branches.rs`, `model/values.rs`; `tests/e04_flow.rs`, `tests/e11_branches.rs`.
- **Spec:** 03 (rules 1, 2, sets); 04 4.1, 4.4, 4.5.2; 05 4.2.2; 11 4.1, 4.3.5–4.3.7.
- **Rows:**
  - Row 2: the test source puts `.v &= 3.3V` on line 4 and `.v &= 5V` on line 9.
  - Row 1: a board with `.classes: {SimClass}`, narrowed to `{B, C}` and `{A}`, using a fixture `SimClass` enum.
  - Row 8: page 11's `Ldo<Ic: LdoIc>` and `Enable` in fixtures, `.reg: Ldo<Zldo>` and `.reg.control ~ .led.a`.
- **Also tests:**
  - the enum contradiction message;
  - 04's two-defaults message across a join;
  - a default giving way to a narrowing at depth (`Lamp`, 04 3);
  - `.reverse_drop`'s default taken under `if not .reverse_blocks`;
  - the "either" branch with a join (awaiting-review message);
  - the non-monotone recheck;
  - a member-count group that waits, on the not-evaluated list.
- **Depends on:** EP1. It runs beside EP2 because it builds value classes from `Join::interfaces` itself.

### EP4 Statements: relations, checks, cases, DC, orders

- **Owns:** `lower.rs` (TExpr to IExpr, function inlining, aggregate and `for` expansion over sets EP1 resolves), `relations.rs`, `checks.rs`, `dc.rs`, `orders.rs`, `cases.rs`, `model/stmts.rs`; `tests/e09_statements.rs`, `tests/e07_dc.rs`.
- **Spec:** 04; 07 4.2–4.3; 09 4.4–4.6; 10 4.2; 11 4.5; 14 4.1.
- **Rows:** none of its own. Questions go through `questions::answer`, which stays a stub returning `Pending` until EP5.
- **Tests:**
  - `buck` has one `switching_regulator` (with `enable` = the `.en` pin node, and `reverse_drop` as a slot), three `resistor` elements (the divider pair and the inductor), and `open` for the input and output caps with tail multiplicity;
  - `sum(c in .output_cap: ...)` is an `Agg` with a tail;
  - `for c in .input_cap` gives two relations (the explicit member and the tail);
  - `Part`'s checks are instantiated per part, with `{self}` = `BuckSupply.reg.inductor`;
  - `accept` resolves to its check instances;
  - `case unplugged` holds one narrowing outside the base flow;
  - `IOrder` for `reg.output_cap` covers every member;
  - `Zbuck2` with no `.en` gives `Operand::Absent`.
- **Depends on:** EP1. It reads EP3's decided arms through the oracle trait.

### EP5 Graph questions, offers and lines

- **Owns:** `questions.rs`, `offers.rs`, `model/questions.rs`; `tests/e10_questions.rs`, `tests/e07b_lines.rs`.
- **Spec:** 07b 4.1–4.3; 10 4.3–4.4; 14 4.2 (the nodes only).
- **Row 7:** a fixture `Zmcu2` with `offer .spi1: ... { .sclk on .pa5 }` and `offer .uart0: ... { .tx on .pa5, .pa9 }`. The board narrows `.u.spi1.sclk.pin &= .u.pa5` on line 12 and `.u.uart0.tx.pin &= .u.pa5` on line 14.
- **Also tests, on `sensor_node`:**
  - `ends(.pullups.bus)` = `{mcu.twim0, t1.i2c, t2.i2c}` (the hub `.bus` is left out);
  - `used(.mcu.twim0)` is true and `used(.mcu.twim1)` false;
  - `board(Environment)` is `.env`;
  - `parts_on(.a, Capacitor)` from `reg.output_cap[0]` holds the tail;
  - `chain_start(Rail)` of `reg.divider.rtop` is found through the net (open question 8);
  - `connected(.mcu.twim0.sda, .mcu.p00)` is `LineOn` until assigned;
  - `.status: .mcu.gpio` is a taker with a line whose candidates are App less the directly joined pins.
- **Depends on:** EP2, EP4.

### EP6 Choices and caching

- **Owns:** `choices.rs` (beyond EP0's types), `cache.rs`, `model/choices.rs`; `tests/e06_choices.rs`.
- **Spec:** 06 4.3.2, 4.5.4; 13 4.4.
- **Tests:**
  - `buck_open` with no choices: `.reg` is a `Contract` of `BuckConverter`, and `open` lists it with its candidate `Buck`;
  - choosing `Buck` opens `reg/Arg(Ic)`, with candidates `Zbuck` and `Zbuck2`;
  - two runs with one `Choices` do no new work (`Work` counted);
  - a change of provider re-runs only once its layouts are cached (`Work::layouts` unchanged);
  - `Pending` answers in the contract view.
- **Depends on:** EP1, EP3.

### EP7 Systems

- **Owns:** `system.rs`, `model/system.rs`; `tests/e06_systems.rs`, plus the fixtures `src/mating.nsm` and `src/boards/pair.nsm`.
- **Spec:** 06 4.7; 10 4.3.5 (ends across boards); 12 4.3.2.
- **Tests:**
  - two boards, each with its own nets (`GND` twice, 05 4.5.5);
  - a system join gives cross-board value classes and `ends` across boards;
  - a mate pairs `.contacts[i]` with `.contacts[i]` (a fixture `Mating`, with `LangItems { mating: Some(src::mating::Mating) }`);
  - `connected` across boards is false.
- **Depends on:** EP2, EP3, EP5.

### EP8 The gate

- **Owns:** `tests/fixtures_gate.rs`, `tests/spec_boards.rs`. Because it runs alone, it may fix any file.
- **Tests:**
  - every fixture board elaborates with zero diagnostics, and the printed board is snapshotted;
  - the spec's example boards elaborate as expected: 05 `Indicator`, 07 `Probe`, 07b `Logger` (with the fixture `Zflash`/`Tmp117` stand-ins), 11 `Ldo`, 14 `Logger` (the case);
  - the rows meta-test has every owning file present.
- **Depends on:** all.

## 5. Test inputs

The fixtures live in `crates/netsmith-elaborate/tests/fixtures/src/`, as the module tree `src::...`. They are loaded beside the proof (`proof::...`) and the semantics fixture catalogs (`crates/netsmith-semantics/tests/fixtures/proof/catalogs`, read by path so there is one copy).

Elaboration needs only the catalog headers. Every invented part has an inline `order` with `source "invented for netsmith's elaboration tests"`.

**`src/parts.nsm`.** Parts the proof lacks:

- **`Zbuck provides BuckIc`:**
  - a `SOT-23-6` table: `.vin.pos`, `.vin.neg`, `.sw.pos`, `.fb`, `.en`, `.bst`;
  - constant narrowings for every non-optional `BuckIc` value;
  - `support { .cboot: Capacitor { .capacitance &= 100nF +/- 10% }; .bst ~> .cboot ~> .sw.pos }`.
- **`Zbuck2 provides BuckIc`:** no `.en` pin.
- **`Zsense`, an I2C sensor:**
  - `.vdd: Rail`;
  - `.i2c: I2c { .role &= I2cRole::Target }`, with `.i2c.levels.reference ~ .vdd`;
  - an address strap `.addr input`.
- **`Zmcu`:** 07b's part with pools `App` and `Analog`, `offer .gpio: Pin bidirectional on App`, `offer .twim0` and `offer .twim1: I2c { ... } on App`, and `check count(o in {.twim0, .twim1}: used(o)) <= 1 else error "..."`.
- **`Zled`:** with `dc diode(...)`.
- **`Zjack`:** `dc source(rail: .vout, on: .on)`.
- **Others:** `Ldo9` (07 3), `Zopen` (a generic with one part provider), and `SimClass`.

**`src/ldo.nsm`.** Page 11's `Enable`, `LdoIc`, `Ldo<Ic: LdoIc>` and a provider `Zldo`.

**`src/boards/indicator.nsm`.** 05 3's `Indicator`, with `Zled`.

**`src/boards/buck.nsm`:**

```nsm
import proof::sources::Rail
import proof::regulator::Buck
import src::parts::Zbuck

board BuckSupply {
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .reg: Buck<Zbuck> { .vout.voltage &= 3.3V +/- 3% }
    .out: Rail { .pos.net &= "3V3" }
    .input ~ .reg.vin
    .reg.vout ~ .out
    .reg.ic.en ~ .input.pos          // a pin of a part passed as a type argument (05 4.6.1)
}
```

**`src/boards/buck_open.nsm`.** The same board with `.reg: BuckConverter { .vout.voltage &= 3.3V +/- 3% }`.

**`src/boards/sensor_node.nsm`.** The buck plus the I2C bus, the main board:

```nsm
import proof::sources::Rail
import proof::regulator::Buck
import proof::bus::{I2c, I2cPullups}
import proof::env::Industrial
import proof::passive::Resistor
import src::parts::{Zbuck, Zjack, Zmcu, Zsense, Zled}

board SensorNode {
    .env: Industrial
    .jack: Zjack
    .vin: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .reg: Buck<Zbuck> { .vout.voltage &= 3.3V +/- 3% }
    .v3v3: Rail { .pos.net &= "3V3" }
    .jack.vout ~ .vin
    .vin ~ .reg.vin
    .reg.vout ~ .v3v3
    .reg.ic.en ~ .vin.pos

    .mcu: Zmcu
    .t1: Zsense
    .t2: Zsense
    .pullups: I2cPullups
    .bus: I2c { .frequency &= 400kHz }
    .v3v3 ~ .mcu.vdd
    .v3v3 ~ .t1.vdd
    .v3v3 ~ .t2.vdd
    .v3v3 ~ .pullups.supply
    .mcu.twim0 ~ .bus
    .t1.i2c ~ .bus
    .t2.i2c ~ .bus
    .pullups.bus ~ .bus

    .status: .mcu.gpio
    .r_led: Resistor
    .led: Zled
    .status ~> .r_led ~> .led ~> .v3v3.neg

    case unplugged { .jack.on &= false }
}
```

**Row fixtures.** These are inline strings in each test file, added as `src::t` by `common::with(src)`, so each row's line numbers are exact.

## 6. Open questions

Each question has a recommendation. Each answer is one change in elaboration.

1. **Offered interfaces and `own` bundles** (found writing `Zmcu`). An offered `I2c` has `.levels.reference: Rail`, and the checker's reading ("interface lines are the interface's pins, recursively") makes `reference.pos` and `reference.neg` lines that take pool pins. *Recommend:* lines leave out the pins inside `own` members of interface type, and the offering part joins those inside itself (`.twim0.levels.reference ~ .vdd`). EP0 must confirm what the checker does with the fixture.
2. **What "joined" means** (07 4.1.5). *Recommend:* the pin's net holds a pin of another part instance, a line, or a pin of a bundle the board declares. A part's own pins count only through such a net, which is how `Probe`'s `.u.en ~ .u.vin.pos` is joined.
3. **Two messages for an unjoined pin** (05 and 07). *Recommend:* 07's for every pin with a row. 05's for a pin of an open generic when every candidate provider is a part whose row must be joined. Elsewhere, wait for the choice.
4. **Paths in messages.** *Recommend:* relative to the board, with a leading dot (`.reg.ic.en`), as the spec's examples are. `{self}` stays `Board.path` (09 4.5.2). A contradiction across a join names the member of its first narrowing.
5. **`(line N)` across files.** *Recommend:* `(line 9)` when the line is in the file of the first statement, otherwise `(src/power.nsm line 9)`.
6. **The name of an unnamed net** (05 4.5.4, "its first pin"). *Recommend:* the first part pin in the board's depth-first order of declaration, with no tail and no port pins: `net-r1.b`.
7. **Who is an end** (10 4.3.5). The board's hub `.bus: I2c` would otherwise count as an end with 10 pF. *Recommend:* leave out every instance that its own owner joins whole to another instance (a forwarding port or hub). The pull-ups stay an end, as `bus.nsm`'s comment says.
8. **`chain_start` when the start pin belongs to no `T`** (`FeedbackDivider`'s `.top`). *Recommend:* look first at the start pin's owners, then at the `T` instances on the start net, nearest in the tree. With none, it is not given. A chain is one statement.
9. **Wording for the board half of 11 4.3.6.** *Recommend these three, awaiting review:*
   - ``a join's condition must be known before the solve; `.reg.enable` has no value on this board``
   - for an `if`: `` `.x` exists only when `<cond>`, and it is false ``
   - ``the condition at line N changes once `.x` is stated at line M; state it where the condition can see it``
10. **Does an order or catalog cell replace a default** (04 4.4.1 against 07 4.3.2)? *Recommend:* yes, a cell is a narrowing. The default stands only for rows whose cell is empty, which matches `passive.nsm`'s `.bias_ratio ?= 1` and settles the checker's question about empty cells.
11. **The contract view.** *Recommend:* an open generic member is elaborated as its generic, and answers that need its inside are `Pending`. The solver uses this as its first pass.
12. **A module with type parameters as a provider** (`Buck<Ic>` for `BuckConverter`). *Recommend:* every type argument is a choice among the providers of its bound, keyed `(path, Arg(p))`.
13. **Two members found by `board(T)`.** *Recommend:* an error at elaboration: `` `.a` and `.b` are both an Environment; a board has one ``.
14. **The current of a bundle's pin, and KCL at a port.** *Recommend:*
    - a pin of a module's or board's bundle has, as its `.current`, the sum of the `.current` of the part pins on its net inside that owner;
    - a board-level bundle's pin makes its net a boundary, whose current is the board's external draw;
    - the solver holds KCL over the part pins plus that one term.
15. **Joining a pool offer directly** (page 11 writes `.reg.control ~ .u.gpio`). *Recommend:* each join of a `Pin` pool offer takes one instance, as a declaration would. The alternative is to require a taker, `.ctl: .u.gpio`.

## Critical files for implementation

- `/home/noah/repos/netsmith/crates/netsmith-semantics/src/ir/mod.rs` (the `Program` it reads: `Member::arms`, `inherited`, `dc_terminals`, `takes`, `Count`, `Place`/`Step`)
- `/home/noah/repos/netsmith/crates/netsmith-semantics/src/joins.rs` (where `Join::interfaces` must be added: `pair`, `whole`, `by_name`)
- `/home/noah/repos/netsmith/crates/netsmith-semantics/tests/rows.rs` (the 8 `Elaborate` rows; the new crate's meta-test reads it)
- `/home/noah/repos/netsmith/docs/spec/proof/regulator.nsm` and `/home/noah/repos/netsmith/docs/spec/proof/bus.nsm` (the hardest elaboration inputs: type arguments, range groups, `for`, `ends`)
- `/home/noah/repos/netsmith/docs/research/checker-design.md` (section 1's split with elaboration, and the package conventions this plan follows)
