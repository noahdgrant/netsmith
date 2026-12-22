# Design: the checker of the reset language

> Status: the working plan for `crates/netsmith-semantics`, written 2026-12-21. Until the owner answers the open questions of section 6, each package implements the recommended answer and lists it in `tests/rows.rs` or its report as awaiting review.

## 1. Scope and boundary

The checker takes the syntax trees of every file the project can see and returns a checked, typed program, plus every error that can be found without building a board. A file the project can see is one in `src`, a dependency or std (13 4.4.1). The checker works one definition at a time, because a provider "is checked where it is written, whether or not anything uses it" (06 4.4.5). It reads no lock, picks nothing, and never builds a board's instance tree.

### What the checker does, by area

| Area | The checker does | Spec |
|---|---|---|
| Files and imports | Derives each file's module path from its file path and checks file names are lower case. Checks item names are unique in a module. Resolves imports: module, names, imported once, not a name the file defines. Resolves each bare type name in a type position. Only the built-ins are known without an import (no prelude). Reads the manifest for its dependency names and for the keys that were cut (`environment`, `assembly`). | 13 4.1–4.3, 4.6.2 |
| Name resolution | A dotted path starts at its block. A bare name is looked up in the enclosing blocks of the same definition. Handles binders (`for`, aggregates), "declared once", the naming case (02 7.2) and "did you mean". Only these blocks start a new dotted scope: a declaration's block, an offer's block, an enum variant's block and an inline chain group's block. `if`, `match`, `for`, `case` and `support` bodies keep their definition as the scope. | 02 2, 4.1–4.3; 10 4.2.2 |
| Kinds of definitions | What each kind may hold. A board is used only in a system. Provider conformance, the provider index, one kind of provider per generic, "nothing provides". Type arguments meet their bounds. Nothing contains itself. What a system may reach. | 06 4.1–4.7 |
| Members and types | Builds each definition's full member table: declared members (with the branch they are declared in), pins declared by pin rows (07 4.1.1), members declared by offers, members inherited from `provides` (type parameters substituted), the `Part` members for every part, the built-in members (12 2) and a parameter's bound members (06 4.5.4). Lowers types: value types, unit expressions, `Pin`+kind+facts, enums, `{Enum}`, groups with their count, curves, offer types. Places `own` and `optional`. Applies the group rules. | 02, 12, 04 4.5.2, 05 4.2.2 |
| Enums | Fields are values. Each variant gives every field once, as a constant. Variants are always written `E::V` and belong to the right enum. Variants have no order. `Bool` is not an enum. | 03 |
| Dimensions and units | Types every expression with a dimension. Keeps `Temperature` and `TemperatureDifference` apart. Unit-expression types, refused when the dimension has a name. Folds constants: literals, open ends, tolerances, `degC`, low end above high end, a constant divisor that includes zero. | 01 2, 4 |
| Relations | Left-side shapes (one member for `&=`, `?=`, `==`). The two sides agree in type. Handling of `optional` (`if given`, `else`, inside a check). `given`/`else` only on optional members. At most one default per member within a definition. | 04 |
| Connections | Pin–pin, whole interfaces of one kind, and ports of different kinds matched by name with map and `except` (strict). The checker computes the pairs. A chain needs DC terminals. A group stands alone in a chain. Join reach (05 4.6). A net is named with `&=` only in a board. | 05 |
| Pin tables, DC, order | Rows declare pins; packages; one kind per pin across packages; aliases. DC: the element table, operands by name, their quantities, one statement per rail, an equation the element already writes. Order tables: header paths, cell types, `.mpn` always a column and unique, a source on every row, never both inline rows and `from`. | 07, 14 2 (DC operands) |
| Pin functions | Pools against offers; every line has pins; `.pin` narrowings to pins that are offered; a line joined to its own part's pin; a declaration that takes a fixed offer. | 07b 4.1–4.2 |
| Catalogs | **Reads the CSV header line:** columns against the order header, `source`, supplier columns. One part per catalog. A project file with no catalog. Two project files for one family. **Rows** are loaded by a separate public function, `catalog::load_rows` (see section 3), which later stages call and a CI test runs over std's catalogs. | 08 4.1, 4.2, 4.5; 13 4.6 |
| Checks | The condition is a `Bool`. Check names are unique. Message templates are typed (`{expr}`, `{self}`, inner text). `accept` names a check of an instance, and only a warning or a note can be accepted. | 09 |
| Circuit questions | Signatures and rules of `connected`, `voltage`, `parts_on`, `ends`, `chain_start`, `upstream`, `board`, `used`, `up_at` and `time_at`. Sets hold one type. Aggregates and `for` bodies. | 10, 14 4.2 |
| Functions and conditionals | Typing of operators and math functions. `if`/`match` as values and as statements, with every variant covered. Curves: their type, their call, points that rise. User functions are pure, not recursive, and not named like a built-in. Conditions on joins and declarations are checked statically for being known before the solve (see open question 18). | 11 |
| Built-ins | The built-in member tables, built-in enums and the `Process` generic. A declared built-in member is refused. `.label` templates are checked. | 12 |
| Cases | A case is written only in a board, holds narrowings only, narrows something, and has a unique name. | 14 4.1 |

### What later stages do

Each rules-table row the checker cannot decide alone goes to one of these stages. WP0 writes this list into a test (section 5), so no row is lost.

- **Parser (already emits these; the checker passes them through):**
  - 01: unknown unit, second spelling, prefix on `degC`/`%`/`ppm`, space before the unit
  - 04: `=`
  - 07: row with no source
  - 07b: a line's kind written twice
  - 09: no severity, unclosed brace, accept with no reason
  - 11: `if` that gives a value with no `else`
  - 12: attributes
  - 13: a module path where a type goes, a doc comment that documents nothing
- **Elaboration** (one board's instance tree, for one choice of providers and counts):
  - 02: a count or index whose count is a member
  - 03: two different sets on one set member, an enum contradiction (4.1)
  - 04: contradiction; two defaults across depth or joins
  - 05: two names on one net; a pin left unjoined
  - 07: an unjoined pin that must be joined; a joined `no_connect`
  - 07b: two lines on one pin
  - 11: a member read where its branch is not taken; the part of "a condition the solver decides" that only shows on a board
  - It also answers the graph questions: `connected`, `parts_on`, `ends`, `chain_start`, `upstream`, `board`, `used`.
- **Solve:**
  - 01: widenings, and ranges or divisors whose ends are members
  - 04: an equation outside its requirement; a bound that fails
  - 06: no provider works
  - 07: no row fits
  - 07b: more lines than pins
  - 08: no row works
  - 12: a fitted part with no `.mpn`
  - It also runs the DC analysis (`voltage`), the pin assignment and the not-evaluated list.
- **Judge** (checks after the solve):
  - 09: outcomes, `warnings` levels, a stale `accept` ("nothing to accept")
  - 07b: a failed shared-hardware check
  - 14: judging every case again; `up_at` and `time_at`
- **Design stage:** 13, a package with no footprint.

### Recommendation: elaboration does not belong in the checker

Put it in its own crate, `netsmith-elaborate`, built next, which reads the checker's `Program`.

1. **The instance tree depends on choices the solver makes.** A module that provides a generic has its own insides. A count like `1..8 x` changes the instances, and so do offers. The old checker ties elaboration to checking: `check_with(name, text, loader, &Assignment)` and `check_one` (`crates/netsmith-check/src/lib.rs`) re-resolve and re-type the whole source for every provider the solver tries. Checking once and elaborating many times removes that cost.
2. **Page 06 4.4.5, and the editor and the linter, want definition-level errors with no board.**
3. **Page 11 4.3.6 draws the line itself.** A condition on a join may read only what the design states. Its value comes from narrowings and defaults that flow through joins and down the instance tree, which is elaboration's work, not typing's.
4. **A typed IR is a stable boundary.** It lets the elaborator and the new solver be built and tested against one input, without knowing source syntax.

## 2. Crate name and module layout

**Name: `crates/netsmith-semantics`.** It pairs with `netsmith-syntax` and cannot be confused with `netsmith-check`, which it will replace. It depends only on `netsmith-syntax` (and on `toml`, already in `Cargo.lock`, for the manifest).

It does not use `netsmith-quantity`, for two reasons. `Dimension`'s exponents are private, and `sqrt` needs them. Its `Display` prints `Ω` and `kg·…`, and the reset needs `ohm` and type names. A small `Dim` type of its own is about 150 lines.

```
crates/netsmith-semantics/
  Cargo.toml                 autotests = false, [[test]] main, as netsmith-syntax does
  src/
    lib.rs                   check(), check_fragment(), Options, re-exports
    check.rs                 the pass driver: the order of the passes below
    source.rs                SourceSet (modules, catalog files, manifest), FileId, Sources, At
    diag.rs                  Diagnostic, Severity, line_of(At), render, stable sort
    suggest.rs               "did you mean" (edit distance), used everywhere
    ids.rs                   DefId, MemberId, EnumId, VariantId, FnId, BinderId, PoolId, ModuleId
    ir/mod.rs                Program, Module, Def, Member, Ty, Place, TExpr, Stmt, Value
    ir/tables.rs             PinTable, PinRow, DcStmt, DcElement, OrderTable, Offer, Pool
    ir/checks.rs             CheckDecl, Template, Accept, Case
    ir/generics.rs           ProviderIndex
    ir/catalog.rs            CatalogDecl, CatalogRow
    print.rs                 IR as S-expressions, for tests (as netsmith-syntax/print.rs)
    project.rs               module paths from file paths, file-name rules, SourceSet::from_dir
    manifest.rs              netsmith.toml: dependencies, catalog folder, cut keys
    items.rs                 collect definitions, enums and functions per module; unique names
    imports.rs               resolve imports; resolve a type name in a module
    naming.rs                lower_snake_case / UpperCamelCase over every declared name
    units.rs                 Dim, QTy, named types, unit expressions, the arithmetic of dimensions and temperatures
    consts.rs                ConstRange; literal to value; constant folding, open ends, tolerances
    display.rs               printing values, ranges, units and type names for messages
    builtins.rs              built-in members, enums and Process; signature table of functions and questions; DC element table
    lang.rs                  the std definitions the language names (Part, Mating; open question 2)
    members.rs               each definition's member table (all sources of members), raw DC terminals
    scope.rs                 the block stack, bare-name lookup, binders
    paths.rs                 ast::Path to Place; group and index rules; reach past a bound
    types.rs                 ast::Type to Ty; own and optional placement; group counts
    body.rs                  the statement dispatcher: each StmtKind to its area's lower_* function
    expr.rs                  typing of expressions, conditional expressions and curves
    enums.rs                 enum definitions and variant lookup
    relations.rs             lowering of relations; type agreement; left-side shape
    optional.rs              pass over the IR: optional handling (04 4.5)
    conditions.rs            pass over the IR: statement if/match coverage, conditions known before the solve
    defaults.rs              pass over the IR: one default per member in a definition
    functions.rs             user functions: signatures, purity, recursion
    kinds.rs                 what each kind of definition may hold
    provides.rs              provider conformance, ProviderIndex, type arguments against bounds
    cycles.rs                contains itself
    system.rs                what a system may reach
    joins.rs                 join lowering and name matching, map, except
    chains.rs                chain lowering, terminals, groups, inline groups
    reach.rs                 how far a join reaches (05 4.6), support joins
    nets.rs                  net naming statically, `unused`
    pins.rs                  pin tables (07 4.1)
    dc.rs                    DC statements (07 4.2, 14 2)
    order.rs                 order tables (07 4.3)
    offers.rs                pools, offers, lines, `.pin` (07b)
    checks.rs                check and accept (09)
    text.rs                  message and label templates
    questions.rs             questions of page 10 and 14 4.2
    aggregates.rs            sets, aggregates, `for`
    cases.rs                 cases (14 4.1)
    catalog.rs               catalog declarations, CSV headers, project catalog files
    csv.rs                   an RFC 4180 reader (quoted cells hold curves)
    rows.rs                  pub fn load_rows: typed catalog rows (08 4.1)
  tests/
    main.rs                  automod::dir!("tests")
    common/mod.rs            helpers; proof loader; fixture catalogs
    rows.rs                  every rules-table row: its owning test file, or a later stage
    rules_tables.rs          meta-test: reads docs/spec tables against rows.rs
    proof.rs                 every proof file checks clean
    spec_examples.rs         the spec's chosen examples
    pNN_*.rs                 one file per package's rules (section 4)
    fixtures/proof/catalogs/{capacitor,resistor,inductor}.csv
```

## 3. The model it hands on

### Entry points

```rust
pub fn check(sources: &SourceSet, options: &Options) -> Checked;
/// A spec example: items, plus statements that become the body of an implicit `module Example`.
pub fn check_fragment(src: &str, with: &SourceSet, options: &Options) -> Checked;

pub struct Options { pub lang: LangItems }        // where Part and Mating are (open question 2)
pub struct Checked { pub program: Program, pub diagnostics: Vec<Diagnostic>, pub sources: Sources }
impl Checked { pub fn is_ok(&self) -> bool; pub fn render(&self) -> String }

pub struct SourceSet {                            // no disk IO in check(); project.rs builds it from a folder
    pub modules: BTreeMap<ModulePath, SourceFile>,// std::…, proof::…, src::…, <dep>::…
    pub catalogs: Vec<CatalogFile>,               // family, display name, text, origin (Std | Project)
    pub manifest: Option<SourceFile>,
}
```

### The program

```rust
pub struct Program {
    pub modules: Vec<Module>, pub defs: Vec<Def>, pub enums: Vec<Enum>, pub fns: Vec<Function>,
    pub providers: ProviderIndex,                 // generic -> providers, in project-preference order of listing
    pub catalogs: BTreeMap<String, CatalogDecl>,  // family -> part, header columns, files
    pub builtins: Builtins,                       // ids: AssemblyMode, PinKind, PartKind, Process; lang items
}
pub struct Def {
    pub name: String, pub kind: DefKind, pub module: ModuleId, pub at: At, pub doc: Option<String>,
    pub params: Vec<TypeParam>,                   // name, bound: DefId
    pub provides: Vec<DefId>,                     // as written, plus Part for a part
    pub members: Vec<Member>,                     // all of them, MemberId = index
    pub inherited: BTreeMap<(DefId, MemberId), MemberId>, // generic's member -> this def's
    pub body: Vec<Stmt>,
    pub support: Option<Vec<Stmt>>,
    pub pins: Vec<PinTable>, pub pools: Vec<Pool>, pub offers: Vec<Offer>,
    pub dc: Vec<DcStmt>, pub order: Option<OrderTable>,
    pub checks: Vec<CheckDecl>,                   // also placed as Stmt::Check(i), so guards are structural
    pub cases: Vec<Case>,
}
pub struct Member {
    pub name: String, pub ty: Ty, pub own: bool, pub optional: bool,
    pub origin: Origin,          // Declared(At) | PinRow(At) | Offer(At) | Inherited{from, member} | BuiltIn
    pub branch: Option<BranchId>,// declared inside if/match: its condition, for elaboration (11 4.3.7)
    pub pin: Option<PinFacts>,   // default kind (12 2.2: the declared kind is a default), may_float/must_join, abs limits (const)
    pub doc: Option<String>,
}
pub enum Ty {
    Quantity(QTy), Bool, Text, Enum(EnumId), EnumSet(EnumId),
    Pin, PartPin(DefId),                          // `.pin`'s value: a pin of that part (07b 7.2)
    Inst { def: DefId, args: Vec<Ty> }, Param(ParamId),
    Group { elem: Box<Ty>, count: Count },        // Fixed(u32) | Range{lo, hi: Option<u32>} | Member(Place)
    Set(Box<Ty>), Curve { y: Box<Ty>, x: QTy }, Optional(Box<Ty>), Error,
}
pub struct QTy { pub dim: Dim, pub temp: TempKind }  // TempKind: None | Point | Difference

pub enum Stmt {
    Decl { member: MemberId, block: Vec<Stmt> },  // the block's self is the new member
    Relation(Relation), Join(Join), Chain(Chain), Check(usize), Accept(Accept),
    If { cond: TExpr, then: Vec<Stmt>, otherwise: Vec<Stmt>, branch: BranchId },
    Match { scrutinee: TExpr, arms: Vec<(Vec<VariantId>, Vec<Stmt>)>, branch: BranchId },
    For { binder: BinderId, set: TExpr, body: Vec<Stmt> }, Unused(Vec<Place>),
}
pub struct Relation { pub left: TExpr, pub op: RelOp, pub right: TExpr, pub at: At, pub text: String }
pub struct Join { pub left: Place, pub right: Place, pub pairs: Vec<(Place, Place)>, pub whole: bool, pub at: At }
pub enum Link { Pin(Place), Part(Place), Group(Place), Inline(MemberId) }
pub struct Place { pub base: Base, pub steps: Vec<Step>, pub ty: Ty, pub at: At }
pub enum Base { Block, Outer(u8), Binder(BinderId), Value(Box<TExpr>) } // Value: board(T).x, a question's answer
pub enum Step { Member(DefId, MemberId), Index(TExpr) }
pub struct TExpr { pub kind: TExprKind, pub ty: Ty, pub at: At }
pub enum TExprKind {
    Const(Value), Place(Place), Neg(Box<TExpr>), Not(Box<TExpr>), Bin(BinOp, Box<TExpr>, Box<TExpr>),
    Range(Option<Box<TExpr>>, Option<Box<TExpr>>), Tolerance(Box<TExpr>, Box<TExpr>), Else(Box<TExpr>, Box<TExpr>),
    Given(Place), Math(MathFn, Vec<TExpr>), Question(Question, Vec<QArg>),
    Aggregate { kind: AggKind, binder: BinderId, set: Box<TExpr>, filter: Option<Box<TExpr>>, body: Box<TExpr> },
    Curve(CurveKind, Vec<(TExpr, TExpr)>), CurveRead(Box<TExpr>, Box<TExpr>),
    If(Box<TExpr>, Box<TExpr>, Box<TExpr>), Match(Box<TExpr>, Vec<(Vec<VariantId>, TExpr)>),
    Set(Vec<TExpr>), Call(FnId, Vec<TExpr>),
}
pub enum Value { Range(ConstRange), Bool(bool), Text(String), Variant(EnumId, VariantId),
                 Variants(EnumId, BTreeSet<VariantId>), Curve(CurveKind, Vec<(ConstRange, ConstRange)>) }
```

The table and check types follow the same pattern: every node has its `At` and every reference is resolved.

- `DcStmt { element: DcElement, operands: BTreeMap<&'static str, Place> }`.
- `OrderTable { columns: Vec<Place>, rows: Inline(Vec<OrderRow>) | Catalog(String) }`.
- `Offer { member, placement: Pool(PoolId) | Lines(Vec<(Place, Vec<MemberId>)>) }`.
- `CheckDecl { name, severity, cond: TExpr, message: Template }`.
- `CatalogRow { file, line, cells: Vec<Option<Value>>, source, suppliers }`, returned by `pub fn load_rows(&Checked, family) -> (Vec<CatalogRow>, Vec<Diagnostic>)`.

`units`, `consts` and `display` are public modules. The elaborator, the solver and `rows.rs` reuse them.

### Spans and diagnostics

- **Places in source.** `At { file: FileId, span: netsmith_syntax::Span }`, where `Sources` holds each file's display name, text and `LineIndex`.
- **The diagnostic type.** `Diagnostic { severity: Error | Warning | Note, at: At, message: String, related: Vec<(At, String)>, rule: &'static str }`.
  - `rule` is a stable code such as `"02-not-a-member"`. Each area file defines its own constants, so no file is shared between packages.
  - A message is the spec table's third column, word for word. A message that names a line, such as "declared at line 4" or "(lines 10 and 18)", gets it from `diag::line_of`.
- **Syntax errors** become `rule: "syntax"` errors. Checking goes on past them: `ItemKind::Error` and `ExprKind::Error` lower to `Ty::Error`.
- **Poisoning.** `Ty::Error` silences any message that follows from it, and a failed import marks the name as poisoned, so one root cause gives one message.
- **Order.** Diagnostics are sorted by file, then by offset.

### Keeping the old pipeline untouched

The crate is a leaf: nothing depends on it, and it depends on no old crate. The only shared edits are the workspace `members` and `Cargo.lock`, as for `netsmith-syntax` (commit `0df92bb6`).

Do not write an adapter to the old `Model`. Its fields encode the old language: `MemberRole`, `Bank`, `Marks`, `RExpr::Min` for clamps, and `Balance` built from roles. The new elaborator and solver are built against `Program` instead.

## 4. Work packages

Waves (at most 3 at once; packages in a wave share no file):

| Wave | Packages |
|---|---|
| A | WP0 |
| B | WP1, WP2 |
| C | WP3 |
| D | WP4, WP5, WP6 |
| E | WP7, WP8, WP9 |
| F | WP10, WP11, WP12 |
| G | WP13, WP14 |
| H | WP15 |

**Rules for every package:**

- It owns only the files listed for it.
- It may add fields only in the `ir/` file it owns. `ir/mod.rs` belongs to WP0, then WP3 (wave C), then WP4 (wave D).
- It adds `its_rules_are_quiet_on_the_proof`: no diagnostic with its rule codes on the proof set.
- It passes `cargo test -p netsmith-semantics`, clippy and fmt.

### WP0 Skeleton

- **Goal:** the crate builds and runs end to end with empty passes, so later packages only fill files.
- **Owns:**
  - `Cargo.toml`; the workspace member; `lib.rs`, `check.rs`, `source.rs`, `diag.rs`, `suggest.rs`, `ids.rs`, `print.rs`, `body.rs`
  - all `ir/*.rs`, with every type and field of section 3
  - a stub with its final signature in every other `src` file, returning nothing and emitting nothing
  - `tests/main.rs`, `tests/common/mod.rs`, `tests/rows.rs`, `tests/rules_tables.rs`, `tests/proof.rs` (`#[ignore = "until WP15"]`)
- **Tests:**
  - Syntax errors come through as diagnostics.
  - `check` of the proof set (as dependency `proof`, with the fixture catalogs) returns no diagnostics.
  - The meta-test and `rows.rs` contain the full row assignment of this plan.
- **Depends on:** nothing.

### WP1 Project, imports, items, naming

- **Goal:** modules, names and imports.
- **Owns:** `project.rs`, `manifest.rs`, `items.rs`, `imports.rs`, `naming.rs`; `tests/p13_imports.rs`, `tests/p02_naming.rs`.
- **Pages:** 13 4.1–4.3 and 4.6.2; 02 7.2 (naming); 06 2 (unique names); 11 4.5.1 (function names).
- **Rows:**
  - 13: unknown module, unknown name, name imported twice, name not in scope, cut manifest key
  - 02: name in the wrong case
  - 11: function named like a built-in
- **Rules with no table row:** file name case, a name imported that the file defines (open question 22).
- **Includes** a walk that resolves every type name written, so "not imported" is testable now.
- **Depends on:** WP0.

### WP2 Units, dimensions, constants, display

- **Goal:** the value algebra of page 01, as a public API.
- **Owns:** `units.rs`, `consts.rs`, `display.rs`; `tests/p01_values.rs`.
- **Pages:** 01 2 and 4; 11 4.2.3 (dimension of `sqrt`, `ln` and `exp`).
- **Rows (tested through `consts::eval_const` and `units::*` on parsed expressions):**
  - low end above high end
  - cannot add V and A
  - tolerance in `degC`
  - sum of two temperatures
  - `ohm*F is a Time: write Time`
  - tolerance on an open range
  - divisor includes zero
- **Also tests** the worked examples of 01 4.2 and 4.4: `(1V..) + 2V`, `-40degC..125degC` in kelvin, `85degC +/- 5K`, `3.3V +/- 5%`.
- **Depends on:** WP0.

### WP3 Members, scopes, paths, types

- **Goal:** every member a definition has, and every path resolved.
- **Owns:** `members.rs`, `scope.rs`, `paths.rs`, `types.rs`, `builtins.rs`, `lang.rs`, `ir/mod.rs` (wave C); `tests/p02_members.rs`, `tests/p12_builtins.rs`, `tests/resolution.rs` (printed `Place`s).
- **Pages:** 02; 06 4.4.1 and 4.5.4; 12 2 and 4.1.1; 13 4.3; 07 4.1.1 (pin rows declare pins); 07b 2 (offers declare members); 04 4.5.2 and 05 4.2.2 (where `optional` and `own` may be written: placement only).
- **Rows:**
  - 02: not a member (did you mean), bare name at the top, declared twice, new member in a use's block, index past the end (constant count), index the solver may not make, whole group where a member is wanted, count that is not a whole number of at least 1 (constant)
  - 06: module reaching past its parameter's bound
  - 12: built-in member declared
- **Also records** the raw DC terminals of each definition (the first two operands of its, or its generic's, `dc` statement) for WP6 and WP11.
- **Depends on:** WP1, WP2.

### WP4 Expressions, enums, relation types

- **Goal:** every expression typed, and every relation lowered.
- **Owns:** `expr.rs`, `enums.rs`, `relations.rs`, `ir/mod.rs` (wave D); `tests/p01_typed.rs`, `tests/p03_enums.rs`, `tests/p11_expressions.rs`, `tests/p04_types.rs`.
- **Pages:** 01 (member rows), 03, 04 2 and 4.2.4, 11 2 and 4.1–4.4.
- **Rows:**
  - 01: wrong dimension for its member, a difference stored as a temperature, tolerance on a member
  - 03: every row except the set contradiction
  - 04: default of the wrong type
  - 11: `if` branches of two types, `match` (expression) misses a variant, `sqrt` of an odd power, curve called with the wrong type, points that do not rise
  - 12: wrong kind of value
  - 02: different values for one member of a group (open question 9)
- **Calls** `questions.rs`, `aggregates.rs` and `functions.rs` through the stubs WP0 left.
- **Depends on:** WP3.

### WP5 Definitions and generics

- **Goal:** the kind rules of page 06.
- **Owns:** `kinds.rs`, `provides.rs`, `cycles.rs`, `system.rs`, `ir/generics.rs`; `tests/p06_definitions.rs`.
- **Pages:** 06 4.1–4.7.
- **Rows:** every row of page 06 except "no provider works" and "reaching past the bound": board in a board, part with a part, provider redeclares the generic's member, provider pin of the wrong kind, providers of two kinds, nothing provides, `provides` naming an interface, type argument that does not provide the bound, system joining inside a board, contains itself.
- **Also:** absolute limits at least as strict (06 4.4.4), using `consts`.
- **Rules with no table row:** see open question 22.
- **Note:** `system.rs` resolves join paths itself through `paths.rs`, so it does not wait for WP6.
- **Depends on:** WP3.

### WP6 Connections

- **Goal:** joins and chains.
- **Owns:** `joins.rs`, `chains.rs`, `reach.rs`, `nets.rs`; `tests/p05_connections.rs`.
- **Pages:** 05 4.1–4.6.
- **Rows:** pin against an interface, member with no partner, map on two interfaces of one kind, part in a chain with no DC statement, group not alone in a chain, net named outside a board, join inside a module.
- **Also:** `unused` lowering; joins of a support section stay inside it (06 4.1.2).
- **Depends on:** WP3.

### WP7 Optional values and statement conditionals

- **Owns:** `optional.rs`, `conditions.rs`, `defaults.rs`; `tests/p04_relations.rs`, `tests/p11_statements.rs`.
- **Pages:** 04 4.4.3 and 4.5; 11 4.3.3–4.3.6.
- **Rows:**
  - 04: `optional` on a pin or part (but allowed in a generic or an interface, gap 10), an optional member read bare, `given`/`else` on a member that is not optional, two defaults (within one definition)
  - 11: statement `match` misses a variant, a join's condition the solver decides (the static part)
- **Depends on:** WP4.

### WP8 Part tables

- **Owns:** `pins.rs`, `dc.rs`, `order.rs`, `ir/tables.rs`; `tests/p07_tables.rs`, `tests/p14_dc.rs`.
- **Pages:** 07 4.1–4.3; 14 2 (DC operands).
- **Rows:**
  - 07: row for a pin already declared, package in two headers, pin that differs between packages, DC operand that is not a member, DC operand of the wrong quantity, second DC statement for one rail, equation the DC statement already writes, value of the wrong type in a row, two rows with one `.mpn`
  - 14: `reverse_max_current` with no `reverse_drop`
- **Rules with no table row:** aliases, a table that names packages, `order` with `from` and rows both.
- **Depends on:** WP4.

### WP9 User functions

- **Owns:** `functions.rs`; `tests/p11_functions.rs`.
- **Pages:** 11 4.5.
- **Rows:** a function that reads a member, a function that calls itself (directly or through others).
- **Also:** argument and result types at the declaration and at each call.
- **Depends on:** WP4.

### WP10 Checks, messages, labels

- **Owns:** `checks.rs`, `text.rs`, `ir/checks.rs` (except `Case`); `tests/p09_checks.rs`.
- **Pages:** 09; 12 4.1.5.
- **Rows:**
  - 09: condition that is not a `Bool`, name in braces that is not a member, two checks with one name, accepting a check that does not exist, accepting an error
  - 12: brace in a label that is not a member
- **Depends on:** WP4.

### WP11 Questions, sets, aggregates, `for`

- **Owns:** `questions.rs`, `aggregates.rs`; `tests/p10_questions.rs`, `tests/p14_time.rs`.
- **Pages:** 10 4.1–4.3; 14 4.2.
- **Rows:**
  - 10: set of two types, aggregate over a value that is not a set, sum of two quantities, `any`/`all`/`count` over a value that is not a `Bool`, name bound twice, declaration or join in a `for`, question's type that is not a type, `ends` of a non-interface, `voltage` with one pin, `chain_start` in a part with no DC statement
  - 14: `up_at` of something that is not a pin
- **Depends on:** WP4.

### WP12 Pin functions

- **Owns:** `offers.rs`; `tests/p07b_offers.rs`.
- **Pages:** 07b 4.1–4.3; 10 4.4.
- **Rows:**
  - 07b: pool with no offer or offer of an unknown pool, line with no pin, line put on a pin it is not offered on, line joined to its own part's pin, declaration that takes a fixed offer
  - 10: the last row (open question 10)
- **Depends on:** WP8 (pools), WP6 (join IR).

### WP13 Cases

- **Owns:** `cases.rs` (and `Case` in `ir/checks.rs`, after WP10); `tests/p14_cases.rs`.
- **Pages:** 14 4.1.
- **Rows:** case outside a board, something other than a narrowing in a case, case that narrows nothing, two cases with one name.
- **Depends on:** WP4, WP10.

### WP14 Catalogs

- **Owns:** `catalog.rs`, `csv.rs`, `rows.rs`, `ir/catalog.rs`; `tests/p08_catalogs.rs` and its CSV fixtures. It may add `netsmith_syntax::parse_expr`, a small addition to the new parser, to read cells.
- **Pages:** 08 4.1, 4.2 and 4.5; 13 4.6.
- **Rows:**
  - 08: every row except "no row works": row with no source, cell of the wrong type, empty cell in a column that is not optional, cell outside the part's own narrowing, a part twice, column the header does not list, file of no catalog
  - 13: two files for one family
- **Depends on:** WP8, WP2.

### WP15 The proof gate

- **Goal:** the proof files check clean.
- **Owns:** `tests/proof.rs` (remove the `#[ignore]`), `tests/spec_examples.rs`, the proof fixture catalogs. Because it runs alone, it may fix any file.
- **Depends on:** all.

## 5. Test strategy

- **One test per rules-table row,** named after the row. It uses the spec's example, put inside the smallest definition it needs, and asserts the exact message (the backticks of the table's code span removed) and its rule code.
- **The meta-test `rules_tables.rs`** reads every `### Errors` table in `docs/spec/*.md`. Each third-column message must be:
  - in `tests/rows.rs` with an owning test file, and once that file exists, found in it; or
  - in `rows.rs` as owned by a later stage (`Parser`, `Elaborate`, `Solve`, `Judge` or `Design`).

  Parser-owned rows are also asserted through `check`, so a pass-through is proven. A new spec row with no owner fails the test.
- **Parser messages that differ from the table** fail the meta-test. One example: the spec's text-brace message is "the message opens { at column 7 and does not close it", and `lexer.rs:528` matches it.
- **Proof gate** (`tests/proof.rs`, from WP15):
  - It loads `docs/spec/proof/*.nsm` as the dependency `proof` and the fixture catalogs (a header and one sourced row each for `capacitor`, `resistor` and `inductor`).
  - It asserts zero diagnostics of any severity.
  - It also asserts facts about the result, through `print.rs`:
    - `Capacitor` has `Part`'s members;
    - `Buck`'s `.vin` is inherited from `BuckConverter`;
    - the by-name pairs of `.ic.vin ~ .vin`;
    - `I2c.sda`'s default kind is `Passive`.
- **Quiet on the proof:** each package's test that its rules do not fire on the proof catches false errors before WP15.
- **Spec examples:** the "An example" sections are checked in fragment mode, with the proof's names put in scope by the test helper (never by the language). Each is either expected clean or listed with its expected errors and the reason. Many name std parts that do not exist yet, such as `Lt8641`.
- **Unit-level tests** cover the public `units`, `consts` and `display` APIs, and `csv.rs` (quotes, commas in curves).

## 6. Open questions for the owner

1. **A dotted path in a declaration's block that means the enclosing definition.** Page 02's example `.bulk: 1..6 x Capacitor { .max_voltage >= .supply.voltage * 2 }` conflicts with "a dotted path begins at the block it is written in". *Recommend:* dotted means the new member. Write the outer one bare (`supply.voltage`), as 02 2 already shows, and fix the example.
2. **Std definitions the language itself must find.** These are `Part` (06 4.1.3: every part provides it without saying so) and `Mating` (06 4.7.3, 12 4.3.2: what a system may reach). *Recommend:* one `lang.rs` table of their module paths, the single named exception like page 12. Tests point it at `proof::env::Part`.
3. **The DC element list that 07 4.2.3 refers to** ("operands marked optional in the list of elements") is not on the page. *Recommend* this table:
   - `resistor(from, to, resistance, current?, drop?)`
   - `diode(anode, cathode, forward_voltage, current?)`
   - `nmos`/`pmos(gate, drain, source, threshold, on_resistance)`
   - `linear_regulator(input, output, quiescent?)`
   - `switching_regulator(input, output, efficiency)`
   - `load_switch(input, output, enable, on_resistance)`
   - `source(rail, on?, rise?)`
   - `open(a, b)`

   The regulators and the load switch also take 14's optional `enable`, `enable_threshold`, `enable_delay`, `soft_start`, `reverse_drop` and `reverse_max_current`. The first two operands are the chain's terminals.
4. **What a rail operand (`input: .vin`) is, without Rust naming `Rail`, `.pos` or `.voltage`.** *Recommend:* an interface with exactly two pins, the first declared being positive. The element holds `voltage(first, second)`, and `Rail`'s own `.voltage == voltage(.pos, .neg)` ties the member to it, so 07 4.2.7 needs no member name.
5. **Is a `K` literal a point or a difference?** 01 4.4 says `K` is written for both, but the table refuses `.temp_max &= 10K`. *Recommend:* a `K` literal is always a `TemperatureDifference`, and a `Temperature` is written in `degC`. Also refuse a `Number` tolerance on a temperature.
6. **An optional value read into an optional target.** `regulator.nsm` writes `.output_esr ?= .output_cap[0].esr_here` (optional into optional), and `BuckIc` passes optional members to optional DC operands. *Recommend:* allow both. The target is then not given, and an optional operand is then absent.
7. **A question result that may be not given, read bare in a relation.** `passive.nsm` reads `board(Environment).life` in `.effective_capacitance`'s equation. *Recommend:*
   - the static error of 04 4.5.2 applies only to members declared `optional`;
   - at evaluation, a comparison with a value that is not given is "either" (11 4.1), so `if … then … else …` covers both branches.
8. **`if` inside a `for`.** 10 4.2.6 allows relations and checks only, but `bus.nsm` writes `if given(e.sink_current) { check … }`. *Recommend:* allow `if` and `match` around relations and checks.
9. **Which statements an index on the left refuses** (02 rule 5). *Recommend:* refuse an index on the left of every relation, and allow it on the right (`.output_cap[0].esr_here`).
10. **One error, two messages.** 07b row 3 (`` `.spi1.sclk` may go on .pa5, and not on .p00 ``) and the last row of 10 (`` `.u.pa0` does not offer uart1.tx; it is offered on … ``) describe the same error. *Recommend:* keep page 10's wording, which lists the allowed pins.
11. **A generic member in a chain, and `chain_start` in a generic with no DC statement** (page 10's `Tvs`). *Recommend:*
    - a chain through a generic member needs the generic's own DC statement, so the terminals are known before the pick;
    - `chain_start`/`upstream` is an error only in a `part` with none, and in a generic every provider must have one.
12. **Reaching into a provider through a generic member.** 13 4.4.2 writes `.reg.ic.manufacturer &= "TI"` with `.reg: BuckConverter`, which has no `.ic`. *Recommend:* a path through a generic member reaches only the generic's members. Fix the example, or name the provider type.
13. **Part built-ins on a generic.** Page 12's example `generic Capacitor` sets `.kind`. *Recommend:* a generic has the part built-ins and `Part`'s members. It is an error only if it narrows one while a provider is a module or an interface.
14. **`Text` as a type name.** 12 2 uses it; 13 4.3.1 lists only "the value types and `Bool`". *Recommend:* `Text` is a built-in type.
15. **One name declared in two branches** (for example in two `match` arms). *Recommend:* allowed when the type is the same. It is one member, present when either branch is taken.
16. **`order … from "capacitor"` with no catalog file anywhere.** *Recommend:* an error, `` no catalog file `capacitor.csv` in std or the project ``.
17. **When catalog rows are checked** (08 4.1.3 says "when the file loads"). *Recommend:* headers in every check; rows in `load_rows`, called by the solve and by a CI test over std's catalogs.
18. **Which values count as "the solver's" for 11 4.3.6.** *Recommend:* checked statically, a condition on a join or a declaration may not read:
    - a DC operand, an order or catalog column, a pin's `.current`, or the left side of an `==`;
    - a member through a generic-typed member;
    - `voltage`, `up_at`, `time_at` or `connected`.

    Elaboration checks the rest.
19. **The name of an inline chain group's members** (05 4.4.3, "named from its type and the chain's ends"). *Recommend:* a fixed scheme, such as `capacitor_pos_neg`, for the owner to choose.
20. **Whether a support section's parts are members of the part.** *Recommend:* yes, for relations and messages from outside (04 4.6), with joins only inside the section.
21. **`accept` on a generic-typed member** (09 4.6). *Recommend:* it may name checks of the generic only.
22. **Rules with no message in a table.** These need wording:
    - file name case (13 4.1.1); non-ASCII outside text (13 4.1.3); importing a name the file defines (13 4.2.2)
    - `own` outside an interface (05 4.2.2)
    - an interface holding a part (06 4.2.1); a generic with a pin table or order codes (06 4.3.1); two environments or processes on one board (06 4.6, `env.nsm`)
    - `order` with both rows and `from` (07 4.3.7); a table that names packages with no `.package` values (07 4.1.2); a pin with no row and no alias that is joined (07 4.1.4)
    - two parts reading one catalog (08 4.2.2)
    - an unknown aggregate name (10 4.2.1)
    - an open end where a number is required (01 4.2: "names the member and the end")
    - `.pin` off a line (12 2.2)
    - a variant narrowing something other than a field (03 rule 5)

    *Recommend:* the implementing package writes a message in the spec's style and marks it in `rows.rs` as awaiting review.
23. **`Process` is called a "std generic" in 06 4.6.1 and a built-in in 06 4.6.2 and page 12.** *Recommend:* built in, with no members until the layout spec.

### Critical Files for Implementation
- /home/noah/repos/netsmith/crates/netsmith-syntax/src/ast.rs
- /home/noah/repos/netsmith/docs/spec/02-members.md
- /home/noah/repos/netsmith/docs/spec/06-definitions.md
- /home/noah/repos/netsmith/docs/spec/proof/regulator.nsm
- /home/noah/repos/netsmith/crates/netsmith-check/src/lib.rs (the reference for why elaboration is kept apart: `check_with` and `Assignment`)
