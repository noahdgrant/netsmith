// Generated from crates/netsmith-editor/src/api.rs. Do not edit: run
// `NETSMITH_WRITE_API_TS=1 cargo test -p netsmith-editor` after changing the Rust types.

export type Location = { file: string, line: number, column: number, endLine: number, endColumn: number, };

export type Severity = "error" | "warning" | "note";

export type ProblemStage = "syntax" | "check" | "solve" | "design" | "guideline" | "power" | "layout";

export type Cause = "not_stated" | "part_model" | "unjudged" | "circular" | "supply" | "pick" | "track" | "other";

export type Problem = { severity: Severity, 
/**
 * Without the file and line.
 */
message: string, 
/**
 * What the command line prints, with the source line underlined.
 */
rendered: string, at: Location | null, 
/**
 * The stage that found it. Always set by this server; optional so that a page written
 * before it was added still type checks.
 */
stage?: ProblemStage, 
/**
 * The board it is about, as `BoardSummary::name` has it (`Demo/main` for a board of a
 * system), where the problem belongs to one board: every solver, design-stage and guideline
 * message and note, and a checker error written inside the definition of a board. A
 * parse error, and a mistake in a module or a system (which boards share), have none.
 */
board?: string, 
/**
 * The instance it is about, from the board (`status_indicator.led`), where the server
 * knows one: a note, a not-chosen warning and a guideline finding. The mistakes of the
 * checker and the solver have none: they are about a statement, which `at` locates.
 */
path?: string, 
/**
 * Why a note is there, which the dock groups the notes by. Set on every note of a
 * build (the tool that made it says it); a problem that is not a note has none.
 */
cause?: Cause, };

export type HintFault = { 
/**
 * 1 for the first line of the file.
 */
line: number, message: string, };

export type HintFindingKind = "stale_sheet" | "stale_entry" | "wrong_sheet" | "unknown_board" | "unusable";

export type HintFindingInfo = { kind: HintFindingKind, 
/**
 * The line of the entry's table header; 0 if it has none.
 */
line: number, 
/**
 * The entry as the file names it: `[Trellis.sheets.stage.parts."output_cap"]`.
 */
entry: string, 
/**
 * What is wrong with it, ending with what happens to it.
 */
message: string, };

export type HintPart = { 
/**
 * Moved by this much from where the automatic drawing puts it.
 */
dx?: number, dy?: number, 
/**
 * Instead of `dx` and `dy`: the block's origin at this place from the sheet's reference
 * part.
 */
pin?: [number, number], 
/**
 * 0, 90, 180 or 270 degrees counterclockwise, replacing the automatic turn.
 */
rotate?: number, 
/**
 * Flipped left to right before the turn, replacing the automatic mirror.
 */
mirror?: boolean, 
/**
 * The line of the entry's table header in the file.
 */
line: number, };

export type HintNote = { dx: number, dy: number, line: number, };

export type HintAt = { x: number, y: number, 
/**
 * The line of `at` in the file.
 */
line: number, };

export type HintSheet = { at?: HintAt, parts: { [key in string]: HintPart }, notes: { [key in string]: HintNote }, };

export type HintBoard = { 
/**
 * The place of the board's own sheet on the page.
 */
at?: HintAt, parts: { [key in string]: HintPart }, notes: { [key in string]: HintNote }, sheets: { [key in string]: HintSheet }, };

export type SchematicHints = { 
/**
 * The board asked for, as `BoardSummary.name` has it.
 */
board: string, 
/**
 * The file's name in the project (`src/main.sch.toml`): where the file is or goes.
 */
file: string, 
/**
 * Whether the file is on disk. Without it there are no hints and nothing is wrong.
 */
exists: boolean, 
/**
 * What the file was like when read: a `PUT` that sends it back is refused (`409`) if the
 * file is different now. `none` for a file that is not there.
 */
stamp: string, 
/**
 * The file as it is on disk; empty without one.
 */
text: string, 
/**
 * What the text says wrong, in the order of the file. When there is any the file is
 * ignored: `boards` is empty and the drawing is the one there is without a file.
 */
errors: Array<HintFault>, 
/**
 * The tables of the file, by the board's definition name, as the text says them.
 */
boards: { [key in string]: HintBoard }, 
/**
 * The entries not used for this board, and the tables for boards the source lacks, in the
 * order of the file. The same notes are in the problems list.
 */
findings: Array<HintFindingInfo>, 
/**
 * The version of the analysis the drawing and the findings are of (`Analysis.version`).
 */
version: bigint, };

export type FileRole = "top_level" | "module" | "dependency" | "std" | "manifest" | "physical" | "schematic_layout";

export type Def = { kind: string, name: string, line: number, 
/**
 * The line its closing brace is on (the last line of the definition), so the source
 * outline and the breadcrumbs know which definition a line is in without reading text.
 */
endLine?: number, 
/**
 * The declarations written directly in its body (`.vin: Rail`), in source order, not the
 * ones inside a declaration's own block. Left out when there are none.
 */
children?: Array<DefChild>, };

export type DefChild = { 
/**
 * As written, without the leading dot (`stage.regulator` for a path).
 */
name: string, 
/**
 * What the type is: `board`, `system`, `panel`, `part`, `interface` or `module`. Left
 * out when the type names no definition that the file or its imports reach.
 */
kind?: string, 
/**
 * The line the declaration starts on.
 */
line: number, 
/**
 * The line it ends on; the same as `line` for a declaration with no block.
 */
endLine: number, 
/**
 * The type as written, last segment only: `LinearRegulator` for `std::parts::LinearRegulator`.
 */
typeName: string, };

export type TreeFile = { 
/**
 * The name in the tree, which is also what diagnostics call the file.
 */
path: string, role: FileRole, readonly: boolean, defs: Array<Def>, };

export type Project = { title: string, 
/**
 * Whether there is a `netsmith.toml`.
 */
hasManifest: boolean, 
/**
 * Whether KiCad's command-line tool was found. Nothing needs it: the design rules check
 * and the fabrication files are netsmith's own. With it the Findings tab can also run
 * KiCad's check as a second opinion.
 */
kicad: boolean, files: Array<TreeFile>, 
/**
 * The folders below `src/`, with their path from the project root (`src/sheets`), so the
 * tree can show one that has no file in it yet.
 */
folders: Array<string>, 
/**
 * The version of the netsmith that serves this page (`0.1.0`, the crate's).
 */
version?: string, 
/**
 * `git describe --tags --always` of the checkout netsmith was built from, as it was when
 * the build script last ran (a commit made later with no other change is not seen until
 * the next build; uncommitted edits are not marked). Absent when netsmith was built
 * outside a git checkout or without `git`.
 */
gitDescribe?: string, 
/**
 * The project folder, absolute: where `netsmith.toml` is, or for a single file the folder
 * it is in.
 */
root?: string, 
/**
 * Where `kicad-cli` was found (`$KICAD_CLI`, `PATH`, or the Windows KiCad under WSL).
 * Absent when `kicad` is false.
 */
kicadPath?: string, 
/**
 * The hash of the page embedded in this binary: a hash of the sources in `web/` that the
 * page was built from. Absent when the binary has only the placeholder page (it was
 * built without Node).
 */
bundleHash?: string, };

export type FileContent = { path: string, text: string, 
/**
 * What the file was like when read; a save must give it back.
 */
stamp: string, readonly: boolean, };

export type Saved = { stamp: string, };

export type PinLock = { 
/**
 * The board as the page names it (`GET /api/board?name=`).
 */
board: string, 
/**
 * The request's path, the key of its entry in the pin file (`status`).
 */
request: string, locked: boolean, };

export type PinMove = { board: string, request: string, 
/**
 * The pin's path in the part (`p03`).
 */
pin: string, };

export type PinWritten = { 
/**
 * The pin file, as the project names it (`src/main.pins.toml`).
 */
file: string, };

export type NewFile = { path: string, text: string, };

export type NewFolder = { path: string, };

export type Rename = { from: string, to: string, };

export type Delete = { path: string, confirm: boolean, };

export type Changed = { path: string, };

export type BoardSummary = { 
/**
 * `LedExample`, or `Demo/main` for a board of a system.
 */
name: string, 
/**
 * The `board` definition it is made from: `LedBoard`.
 */
definition: string, file: string, system: string | null, 
/**
 * The source has a mistake now; this is the last board that built.
 */
stale: boolean, parts: number, nets: number, };

export type SystemSummary = { name: string, file: string, boards: Array<string>, };

export type PanelSummary = { name: string, file: string, 
/**
 * The `board` definition it repeats.
 */
board: string, columns: number, rows: number, };

export type PanelFinding = { 
/**
 * An error stops `fab`; otherwise it is advice.
 */
error: boolean, message: string, };

export type PanelView = { name: string, board: string, columns: number, rows: number, 
/**
 * Sizes in mm.
 */
cellWidth: number, cellHeight: number, width: number, height: number, rail: number, svg: string, findings: Array<PanelFinding>, };

export type ModuleUse = { 
/**
 * The module's name: `LdoStage`.
 */
name: string, 
/**
 * The file it is defined in, as the tree names it, and the line of its definition
 * (`Def::line`).
 */
file: string, line: number, 
/**
 * The boards that have an instance of it, as `BoardSummary::name` has them
 * (`Demo/main` for a board of a system), in the order of `Analysis::boards`.
 */
usedBy: Array<string>, };

export type Analysis = { version: number, errors: number, warnings: number, notes: number, problems: Array<Problem>, boards: Array<BoardSummary>, systems: Array<SystemSummary>, panels: Array<PanelSummary>, 
/**
 * For each module definition that some board uses, directly or inside another module,
 * the boards that use it, so a declaration in a shared module can show its card for
 * each board. Sorted by file and line; left out when no board uses a module. It is here
 * and not on `Def` because `GET /api/project` is answered before the first analysis.
 */
moduleUses?: Array<ModuleUse>, 
/**
 * How long the analysis took, in milliseconds: of the files on disk for `/api/analysis`
 * and `rebuilt`, of the text on the page for `checked`.
 */
elapsedMs?: number, 
/**
 * The last analysis of the files on disk was cancelled (ADR 0062): this is the reading
 * before it (or, for the first, an empty one with a note), which does not show the files as
 * they are. It stays so until a file changes or `POST /api/analysis/run`.
 */
cancelled?: boolean, 
/**
 * A file on disk changed and was not analysed, because the page asked for no analysis on
 * change (`POST /api/analysis/auto`): this is the reading before it. It stays so until
 * `POST /api/analysis/run`.
 */
stale?: boolean, };

export type Pending = { 
/**
 * Always `true`: what tells this answer from the route's own.
 */
pending: boolean, 
/**
 * How long the first analysis has been running, in milliseconds.
 */
elapsedMs: number, };

export type PartInfo = { refdes: string, kind: string, value: string, package: string | null, 
/**
 * Where it is from the board: `stage.regulator`.
 */
path: string, 
/**
 * The part's number in the supply channel that buys it (ADR 0143).
 */
sku: string | null, assembled: boolean, 
/**
 * The declaration that made it (`.r1: Resistor`), in the file it is written in.
 */
decl: Location | null, 
/**
 * The declarations of what contains it, innermost first (`.stage: LdoStage`).
 */
scopes: Array<Location>, 
/**
 * What the solver worked out for the part and the source did not state. Absent when
 * there is nothing to say (a part with no catalog row and no derived value).
 */
solved?: Solved, 
/**
 * The pin requests that ask this part for a pin (`.status: .u.GPIO`, ADR 0101), in the byte
 * order of their paths, each with the pin it got or the message of the check when it got
 * none. Absent for a part no request asks. What the editor shows of the pin file: it
 * computes the assignment in memory; the page's padlock and move write only the `lock`, `pin` and
 * `source` lines of one entry (`POST /api/pins/lock`, `/api/pins/move`).
 */
pinRequests?: Array<PinRequestInfo>, 
/**
 * The statement that gave the part its package, and what kind of statement it is (issue
 * 625): a `&=`, a `?=` on the field, or a line of the board's `defaults`. Absent when no
 * statement states the package (the solver chose it with the row).
 */
packageFrom?: ValueFrom, };

export type PinRequestInfo = { 
/**
 * The request's path in the board, the key of its entry in the pin file (`status`).
 */
request: string, 
/**
 * The function it asks the part for, which the pin offers and the file records (`GPIO`).
 */
function: string, 
/**
 * The pin it got, by its path in the part (`p02`); absent when it got none.
 */
pin?: string, 
/**
 * The pad of that pin in the package, as the board's design has it (`2`); several pads
 * are joined with a comma. Absent when the pin has no pad in the design.
 */
pad?: string, 
/**
 * Whether the entry is locked (`lock = true`): the optimizer never moves it.
 */
locked: boolean, 
/**
 * The entry's `source` in the pin file: `hand` or `auto`.
 */
entry?: string, 
/**
 * Where the pin came from: `file` (the pin file beside the source holds this entry and it
 * still holds) or `run` (picked now, from the source's request, with no entry in the file
 * yet: `build` would write it).
 */
from?: string, 
/**
 * Why the request has no pin: the message the check gave, in its own words. Absent when
 * the request has one.
 */
message?: string, 
/**
 * The pins the request may be moved to, which is what the page offers to move it: every
 * pin of the part that offers the function and that the source does not hold (the one it
 * has now is among them), in the byte order of the paths. Empty for a request with no pin.
 */
offers: Array<PinOffer>, };

export type ValueFrom = { 
/**
 * The statement: the last one that narrowed the field.
 */
at: Location, how: ValueHow, };

export type ValueHow = "stated" | "default" | "boardDefault";

export type PinOffer = { 
/**
 * The pin's path in the part (`p03`).
 */
pin: string, 
/**
 * Its pad in the package, as the design has it; absent when it has none.
 */
pad?: string, 
/**
 * The request that has this pin now, which a move to it is refused for; absent for a free
 * pin.
 */
heldBy?: string, };

export type Solved = { 
/**
 * A capacitor's capacitance in use: the marked value after the DC bias across it and
 * after its tolerance (`1.72uF..2.916uF` for a 10 uF part at 5 V). Present where the
 * bias derating applies, that is when the part has a curve and a bias.
 */
effectiveCapacitance?: Range, 
/**
 * The DC voltage across the part that the derating used (taken from the rail the part
 * sits across, ADR 0013). Present with `effective_capacitance`.
 */
bias?: Range, 
/**
 * The tolerance of the resistance, capacitance or inductance the solver chose, when the
 * source did not state the value's range.
 */
tolerance?: Tolerance, 
/**
 * The ratings of the row that was picked (`max_voltage`, `max_current`, `max_power`,
 * `rated_current`, `saturation_current`, ...), the voltages, currents and powers the
 * part is built for, in the order its definition lists them.
 */
ratings?: Array<Rating>, 
/**
 * The catalog row that stands for the part.
 */
row?: SolvedRow, };

export type Tolerance = { 
/**
 * `20` for `+/- 20%`, rounded to three decimals.
 */
percent: number, 
/**
 * `+/- 20%`.
 */
text: string, };

export type Rating = { 
/**
 * The field of the part: `max_voltage`.
 */
name: string, range: Range, };

export type SolvedRow = { 
/**
 * The catalog table the part's definition draws from (`resistor`, `ldo`), if it names one.
 */
catalog?: string, 
/**
 * The manufacturer's part number.
 */
mpn?: string, 
/**
 * The row's number in the supply channel that buys it (ADR 0143): LCSC's `C25104` for
 * `jlcpcb-assembly` and `lcsc-retail`.
 */
sku?: string, 
/**
 * `Basic`, `Extended` or `Preferred`.
 */
library?: string, 
/**
 * The solver chose only a value and a package (ADR 0047) and no row stands for the part
 * yet; `mpn`, `sku` and `library` are then absent.
 */
generic: boolean, };

export type PinInfo = { refdes: string, 
/**
 * The pad number as the symbol names it (`"1"`, `"A5"`).
 */
pin: string, 
/**
 * The name the part's datasheet prints for the pin (`VIN`, `EN`, `SW`), where the part
 * has a pin table that lists the pad. Absent for a part with no pin table.
 */
name?: string, 
/**
 * The function the board chose for the pin (`UART1_TX`), when the pin can be several
 * things and the board picked one. Absent otherwise.
 */
function?: string, };

export type NetInfo = { name: string, named: boolean, pins: Array<PinInfo>, };

export type BoardDetail = { name: string, file: string, parts: Array<PartInfo>, nets: Array<NetInfo>, notes: Array<string>, 
/**
 * The pick lock beside the board's source file (ADR 0100): whether it exists and is
 * current, read-only. Absent when there is nothing to compare, because the source does not
 * build (the problems list says why).
 */
lock?: PickLockInfo, 
/**
 * The pin budget of each host processor of the board (issue 1284), in the order of the
 * parts: what `netsmith board explain <host>` prints under _pin budget_. Empty for a board
 * with no part whose pin table lists a function, and then absent.
 */
pin_budgets?: Array<PinBudget>, };

export type PickLockInfo = { 
/**
 * The lock file, named as the files of the project are (`src/main.lock.toml`).
 */
file: string, 
/**
 * Whether the file exists. A source with no part to lock needs none.
 */
exists: boolean, 
/**
 * Whether the lock is as `netsmith project lock --update` would write it.
 */
current: boolean, 
/**
 * What `project lock --check` prints when it is not: one line for each part whose row changed, was
 * added or was dropped. Empty when the file does not exist: `--check` prints no lines then.
 */
diff: Array<string>, 
/**
 * What the solver said when it held the parts to the rows of the file as it is: the rows
 * that no longer pass or are no longer in a catalog, in its own words. Empty when every
 * locked row still holds.
 */
reported: string, 
/**
 * Why the lock could not be checked: the file is not a lock this netsmith reads (its own
 * words, with the place in it). Then the other fields say nothing of the rows.
 */
error?: string, };

export type PinBudget = { 
/**
 * The host's path from the board: `mcu`, `core.mcu`.
 */
host: string, 
/**
 * Its definition: `Stm32F030C8`.
 */
kind: string, refdes: string, 
/**
 * How many of its pins list a function.
 */
pins: number, 
/**
 * How many of them are used.
 */
used: number, 
/**
 * `pins - used`.
 */
left: number, 
/**
 * Each module that uses a pin or a serial block of the host, in the byte order of the
 * paths; the board itself (a part declared in the board) is the module `""`.
 */
modules: Array<PinBudgetModule>, 
/**
 * Each peripheral of the host, in the order the part states them.
 */
blocks: Array<SerialBlock>, };

export type PinBudgetModule = { 
/**
 * The module's path from the board: `sensors`; `""` for the board itself.
 */
module: string, 
/**
 * The pins of the host it uses, by the datasheet's names (`PA9`), in pin table order.
 */
pins: Array<string>, 
/**
 * The serial blocks it uses, by name (`USART1`).
 */
blocks: Array<string>, };

export type SerialBlock = { 
/**
 * The peripheral's name: `USART1`.
 */
name: string, 
/**
 * The bus it is an end of (`peripheral USART1 as Uart`): `Uart`, `Spi`, `I2c`. Absent for
 * a peripheral that names no bus.
 */
bus?: string, 
/**
 * Whether the board chose one of its functions on a pin.
 */
used: boolean, 
/**
 * Whether it is free to use: not used, and every `shared` resource it is in has room.
 */
left: boolean, 
/**
 * The modules that use it, as in `PinBudget::modules`.
 */
modules: Array<string>, };

export type Range = { lo: number, hi: number, text: string, };

export type Draw = { 
/**
 * The rail or part it belongs to, from the board.
 */
who: string, 
/**
 * `rail`, or `chain` for the current through a chain of parts.
 */
kind: string, 
/**
 * `None` while the solver has not settled it.
 */
range: Range | null, at: Location | null, };

export type Budget = "within" | "over" | "unlimited" | "unknown";

export type PowerNode = { id: string, net: string, 
/**
 * The board it is on, in a system.
 */
board: string | null, voltage: Range | null, loads: Array<Draw>, supplies: Array<Draw>, 
/**
 * The sum of the loads.
 */
demand: Range | null, 
/**
 * What the part that supplies it can give (`max_current`).
 */
capacity: Range | null, capacityFrom: string | null, budget: Budget, 
/**
 * Where to look when the node has an issue: the declaration of the part or stage that
 * supplies it (the one `capacity_from` names), else of its first supply, else of its first
 * load. A `Draw` has its own `at`.
 */
at?: Location, };

export type EdgeKind = "converts" | "join" | "net";

export type Edge = { from: string, to: string, label: string, kind: EdgeKind, at: Location | null, };

export type PowerTree = { title: string, nodes: Array<PowerNode>, edges: Array<Edge>, 
/**
 * The converters of the edges, with the efficiency of each that has one.
 */
stages: Array<Stage>, 
/**
 * The rails and converters with trouble, worst first: what `netsmith board build` and the
 * analysis report as the `power` stage. Computed here, not by the page.
 */
issues: Array<PowerIssue>, };

export type PowerIssue = { 
/**
 * The node it is on: a rail's id, or `stage:<label>` for a converter.
 */
id: string, 
/**
 * `Error` for an overdrawn supply, `Note` for the rest.
 */
severity: Severity, 
/**
 * What it is about: the rail's net (`V3V3`), or the converter's name (`ldo`).
 */
subject: string, 
/**
 * What is wrong, to read after the subject: `has no source: nothing supplies it`.
 */
text: string, 
/**
 * The place in the source to look at: the node's, else its first draw's; a converter's
 * declaration.
 */
at?: Location, 
/**
 * The board of a system it is on, as `PowerNode::board` has it; none for a stand-alone
 * board.
 */
board?: string, };

export type Stage = { 
/**
 * The label of the edge the converter makes (`Edge::label`).
 */
label: string, 
/**
 * Its efficiency, a range of fractions, when it has one and the solver settled it.
 */
efficiency: Range | null, 
/**
 * It has an efficiency that the solver did not settle: its input current is then not worked out.
 */
efficiencyUnsettled: boolean, 
/**
 * The declaration of the converter.
 */
at?: Location, };

export type Port = { name: string, 
/**
 * `3.135V..3.465V` (see `Range::text`), if the port is a rail.
 */
voltage: string | null, current: string | null, };

export type SystemNode = { id: string, name: string, 
/**
 * The definition: `PowerBoard`, `Resistor`.
 */
typeName: string, 
/**
 * `board`, `module`, `part` or `port`.
 */
kind: string, ports: Array<Port>, at: Location | null, };

export type MateContact = { 
/**
 * From 1.
 */
number: number, 
/**
 * `ground`, `power`, `signal` or `open`, on the first connector's board.
 */
aRole: string, bRole: string, 
/**
 * The net the pin is on in its board, if it is on one.
 */
aNet: string | null, bNet: string | null, };

export type MateView = { 
/**
 * The connector of the first board: `carrier.slot_a`.
 */
a: string, b: string, 
/**
 * The members the two connectors are on.
 */
aBoard: string, bBoard: string, contacts: Array<MateContact>, 
/**
 * The ports the mate joins, `carrier.cards ~ sensor.supply`.
 */
ports: Array<string>, 
/**
 * Set when the pinout would also work turned end for end and neither connector is keyed.
 */
reversible: string | null, at: Location | null, };

export type GroundGroupView = { 
/**
 * `carrier.GND`: the board member and the name of its net.
 */
nets: Array<string>, 
/**
 * `carrier.slot_a / sensor.j1: 2`: how many ground contacts each mate gives the group.
 */
contacts: Array<string>, };

export type SystemView = { name: string, 
/**
 * `system` or `board`.
 */
kind: string, nodes: Array<SystemNode>, edges: Array<Edge>, 
/**
 * The mated connectors of a system; none for a board.
 */
mates: Array<MateView>, 
/**
 * The grounds the mates join; none for a board.
 */
groundGroups: Array<GroundGroupView>, };

export type BomLine = { designators: Array<string>, quantity: number, value: string, kind: string, package: string | null, footprint: string | null, 
/**
 * The part's number in the supply channel that buys it (ADR 0143): LCSC's `C25104` for
 * `jlcpcb-assembly` and `lcsc-retail`, Digi-Key's or Mouser's for theirs. `None` for a part
 * no channel has an offer of.
 */
sku: string | null, 
/**
 * The word of the supply channel that buys the part (`jlcpcb-assembly`, `digikey-retail`):
 * the first of the project's channels with an offer of it, or the one `[supply.parts]` of
 * `netsmith.toml` names. `None` when no channel buys it.
 */
channel: string | null, 
/**
 * The part's manufacturer, as its datasheet spells it, if its row names one.
 */
manufacturer: string | null, mpn: string | null, 
/**
 * The class of the offer that buys it: JLCPCB's `Basic`, `Preferred` or `Extended` for an
 * LCSC offer.
 */
library: string | null, unitUsd: number | null, lineUsd: number | null, stock: number | null, 
/**
 * The day the price and stock were read, `2026-10-31`: the day of the provider's
 * answer (ADR 0047), or the row's `date` cell if no provider answered. `None` if
 * they are unknown.
 */
date: string | null, 
/**
 * How many days before today that was.
 */
ageDays: number | null, 
/**
 * The price and stock were read more than [`Bom::stale_after_days`] days ago. A line
 * whose price is unknown is not stale: see [`BomLine::unknown`].
 */
stale: boolean, 
/**
 * Where the price and stock come from and which stock it is: `file, JLCPCB assembly
 * stock`. `None` if they are unknown.
 */
supply: string | null, 
/**
 * Why the price and stock are unknown, for a part with a supplier number that no
 * provider has an answer for (ADR 0047). Never a guess, and never a stock of 0.
 */
unknown: string | null, 
/**
 * For a generic part that no catalog row stands for: what is wanted and the nearest
 * rows (ADR 0047). Such a line has no supplier number and cannot be ordered.
 */
unresolved: string | null, 
/**
 * Soldered by hand: the board house does not place it.
 */
handSolder: boolean, 
/**
 * Consigned (ADR 0084): the owner buys it, in its `channel`, and ships it to the board
 * house, which places it. `bom.csv` lists it with its manufacturer's number as the comment.
 */
consigned: boolean, 
/**
 * The generic this part was picked to provide (`CoaxReceptacle`, ADR 0068): `kind` is
 * the provider's name. `None` for a part written by its own type.
 */
via: string | null, };

export type Bom = { board: string, 
/**
 * Assembled by the board house, grouped as `bom.csv` is.
 */
lines: Array<BomLine>, 
/**
 * Soldered by hand.
 */
hand: Array<BomLine>, 
/**
 * Not fitted (`.fitted &= false`, issue 1273): a footprint on the board whose value is
 * chosen on the bench, a `DNP` line of `bom.csv` with no number to buy. The value is the
 * line's comment there (`DNP (tune 1pF..10pF)`).
 * And each `alternate` part of the board (issue 1312), on the designator of the part whose
 * footprint it may take, one line each: in no line of `bom.csv`. Not in the total.
 */
notFitted: Array<BomLine>, 
/**
 * The sum of the lines that have a price.
 */
totalUsd: number | null, 
/**
 * Where the prices and stock come from, and how old they are.
 */
note: string, 
/**
 * A price or stock read more than this many days ago (its `date`) is marked stale.
 */
staleAfterDays: number, 
/**
 * The project's own catalog files, which "Check parts against LCSC" checks (ADR 0039). Empty if the
 * manifest lists none.
 */
catalogs: Array<string>, 
/**
 * The designators whose part the swap offers other rows for on the reset road (issue 1864): a
 * part whose order has rows near the one picked. On the old road the swap is offered on
 * each [`BomLine::unresolved`] line, and this is empty.
 */
swaps: Array<string>, };

export type Swap = { board: string, refdes: string, 
/**
 * The part's path in the board (`r1`), as the pick lock names it.
 */
path: string, 
/**
 * What is wanted and why no row stands for it: the unresolved message of the bill of
 * materials, without the checks, which are in `alternatives`.
 */
message: string, 
/**
 * The member the swap writes (`resistance`), if the part's kind has a value.
 */
member: string | null, 
/**
 * Where the value is stated now, if it is stated once.
 */
stated: Location | null, 
/**
 * Why no alternative can be written by the swap (the value is stated in several places,
 * in a definition other parts share, or in the standard library): the person changes the
 * value by hand. `None` when each alternative has its edit.
 */
refused: string | null, alternatives: Array<SwapAlternative>, };

export type SwapAlternative = { 
/**
 * The row's name, `240Ω 1% 0402 C25094`.
 */
name: string, 
/**
 * The name with how far it is from the value and its library, `240Ω 1% 0402 C25094 (-3.6%,
 * Extended)`.
 */
line: string, 
/**
 * The row's number in the supply channel that buys it.
 */
sku: string | null, mpn: string | null, check: SwapCheck, 
/**
 * What fails, in one line, when `check` is `fails`.
 */
why: string | null, 
/**
 * The text the swap writes for the value (`240ohm +/- 1%`), when it can write one.
 */
value: string | null, 
/**
 * The source as the swap would change it, when it can.
 */
edit: SwapEdit | null, };

export type SwapCheck = "passes" | "fails" | "notChecked";

export type SwapEdit = { 
/**
 * The place of the text that is replaced (where it is inserted, for an empty one).
 */
at: Location, 
/**
 * The text there now.
 */
old: string, 
/**
 * The text that replaces it.
 */
new: string, };

export type SwapApply = { board: string, refdes: string, 
/**
 * The alternative's row name.
 */
alternative: string, };

export type Swapped = { 
/**
 * The source file, as the project names it.
 */
file: string, 
/**
 * The pick lock, if it was written too.
 */
lock: string | null, };

export type CatalogChange = { column: string, from: string, to: string, };

export type CatalogRow = { line: number, lcsc: string, 
/**
 * `VERIFIED`, `CONFLICT`, `MISSING` or `SKIPPED`.
 */
status: string, 
/**
 * Why, for the last three.
 */
message: string, changes: Array<CatalogChange>, notes: Array<string>, };

export type CatalogFile = { file: string, 
/**
 * How many rows were looked up.
 */
lookedUp: number, 
/**
 * How many of them are verified: LCSC's record agrees with the row.
 */
verified: number, 
/**
 * The rows that need a look (a conflict, a missing part, a note); a verified row without
 * a note is only counted.
 */
rows: Array<CatalogRow>, 
/**
 * The `checked` cells were written.
 */
written: boolean, notes: Array<string>, };

export type CatalogRefresh = { dryRun: boolean, offline: boolean, files: Array<CatalogFile>, requests: number, 
/**
 * Why nothing was done or why the run stopped, if it did; then nothing was written.
 */
error: string | null, 
/**
 * The command line's summary, as text.
 */
summary: string, 
/**
 * What the refresh does and never writes, why JLCPCB is not asked, and what is unchecked
 * (`netsmith_fabricate::refresh::NOTICE`), the same words as the command prints.
 */
notice: string, };

export type PcbReport = { board: string, routed: boolean, unrouted: Array<string>, placementProblems: Array<string>, tracks: number, vias: number, 
/**
 * The router stopped before it was done: it spent its work budget, was cancelled, or hung.
 */
stopped: boolean, 
/**
 * The nets whose copper was kept from the board routed before the last change of the
 * placement (partial routing, issue 825), and those routed again; both empty when the
 * board was routed from nothing.
 */
carried: Array<string>, rerouted: Array<string>, 
/**
 * Why there is no board to draw, if there is none.
 */
error: string | null, 
/**
 * How long placing and routing took, in milliseconds.
 */
elapsedMs: number, };

export type PcbBox = { x: number, y: number, width: number, height: number, };

export type PcbLive = { board: string, task: string, region?: PcbBox, parts: Array<PcbLivePart>, tracks: Array<PcbLiveTrack>, vias: Array<PcbLiveVia>, };

export type PcbLivePart = { refdes: string, box: PcbBox, back: boolean, };

export type PcbLiveTrack = { x1: number, y1: number, x2: number, y2: number, width: number, layer: string, };

export type PcbLiveVia = { x: number, y: number, diameter: number, };

export type OutsideProgress = { run: string, command: string, board: string, message: string, unit?: string, done?: number, total?: number, ended: boolean, ok?: boolean, };

export type PcbSide = "top" | "bottom";

export type PcbPad = { number: string, x: number, y: number, net: string | null, };

export type PcbPart = { refdes: string, 
/**
 * The part's path in the design: what the layout file keys it by.
 */
path: string, kind: string, value: string, package: string | null, 
/**
 * The footprint's origin on the sheet.
 */
x: number, y: number, 
/**
 * Degrees, counterclockwise on screen.
 */
rotation: number, side: PcbSide, 
/**
 * The placer and the editor leave a locked part where it is.
 */
locked: boolean, 
/**
 * `derived` while the layout file has no entry for the part, else who wrote the entry
 * (`hand`, `auto` or `regen`).
 */
placement: string, 
/**
 * The box round the courtyard.
 */
courtyard: PcbBox, 
/**
 * The courtyard's shapes, each its own room against other parts, keepouts and
 * cutouts (the box `courtyard` holds them all): a part may stand between two of them.
 */
courtyards: Array<PcbBox>, 
/**
 * What stands above the board: the footprint's fabrication outline, else its courtyard
 * (the box a height limit is measured on, ADR 0045 section 11).
 */
body: PcbBox, 
/**
 * How tall the body stands, in mm, if the design states it (never a guess: `None` is
 * unknown).
 */
height: number | null, pads: Array<PcbPad>, 
/**
 * The placement requirements the placer holds the part to (ADR 0045): its own and the half
 * of each of its modules' that keeps it inside. The PCB view draws their window and holds a
 * drag inside it (issue 815).
 */
requirements: Array<PcbRequirement>, 
/**
 * The fields of the part's `.place` that the physical file states in the shape "Require
 * here" writes (`.usb.place.x &= 12.5mm`, one plain `&=` of a literal each): what such an
 * edit changes, and gives back as its `before`.
 */
required: RequiredPlace, 
/**
 * Why "Require here" may not write the part's place: the physical file states it in
 * another shape (a window, an edge, a relation), named with its line. `None` when it may.
 */
requiredElsewhere: string | null, };

export type PcbRequirement = { 
/**
 * `x`, `y` (the centre of the body), `left`, `right`, `top`, `bottom` (its edges) or
 * `rotation`.
 */
field: string, lo: number | null, hi: number | null, 
/**
 * `usb.place.left`, or a module's `block.place.left`.
 */
id: string, 
/**
 * `main.physical.nsm:14`; empty if unknown.
 */
source: string, 
/**
 * Stated on a module the part is in, for every part of it (only the half that keeps the
 * part inside).
 */
module: boolean, };

export type RequiredPlace = { x: number | null, y: number | null, rotation: number | null, side: PcbSide | null, };

export type KeepoutOrigin = "source" | "placed" | "drawn" | "stated" | "part";

export type PcbKeepout = { name: string, origin: KeepoutOrigin, 
/**
 * Where it is on the sheet, if it has a place.
 */
area: PcbBox | null, width: number, height: number, layers: Array<string>, tracks: boolean, vias: boolean, copper: boolean, parts: boolean, 
/**
 * The tallest a part may stand where it is, in mm, on the faces in `layers`.
 */
maxHeight: number | null, };

export type PcbCutout = { name: string, area: PcbBox | null, };

export type PcbScene = { board: string, 
/**
 * The drawing (`netsmith_pcb::render_svg_view`): its groups, `data-ref`, `data-path`,
 * `data-pad`, `data-net`, `data-keepout` and `data-cutout` tie it to the rest.
 */
svg: string, 
/**
 * The outline's top left corner on the sheet: a position in the layout file is this far
 * from the sheet's origin.
 */
originX: number, originY: number, outline: PcbBox, 
/**
 * The layout file beside the source, which may not exist yet.
 */
layoutFile: string, 
/**
 * What the layout file and the board's physical file were like when read (an edit writes
 * a keepout it draws to the physical file, ADR 0048): an edit must give it back, and is
 * refused if either file changed since.
 */
layoutStamp: string, 
/**
 * The copper layers of the board, top first: `top`, `inner1`, `bottom`.
 */
layers: Array<string>, 
/**
 * The layers the track tool draws on, top first: `top`, the inner signal layers
 * (`inner2`), `bottom` (issue 833).
 */
trackLayers: Array<string>, 
/**
 * Whether the board has routed copper (an edit takes it away).
 */
routed: boolean, parts: Array<PcbPart>, keepouts: Array<PcbKeepout>, cutouts: Array<PcbCutout>, 
/**
 * The routes file beside the source (`<stem>.routes.toml`, issue 599), which may not
 * exist yet.
 */
routesFile: string, 
/**
 * What it was like when read: a change to it must give it back.
 */
routesStamp: string, 
/**
 * Its records for this board, by net: the fixed copper, drawn on the board before the
 * router's.
 */
routes: Array<PcbRouteNet>, 
/**
 * The width of each net's tracks by the board's rules: what a track drawn in the view
 * gets.
 */
netWidths: Array<PcbNetWidth>, 
/**
 * The process's via, which a via placed in the view gets: diameter and drill in mm.
 */
viaDiameter: number, viaDrill: number, 
/**
 * The kinds of via the process makes, which the via tool chooses from (issue 1071): the
 * blind and buried vias of an HDI process, then the through via, which is the only one of
 * any other process.
 */
viaOffers: Array<PcbViaOffer>, };

export type PcbPours = { board: string, 
/**
 * [`PcbScene::layout_stamp`], [`PcbScene::routes_stamp`] and [`PcbScene::routed`] of the
 * placement that was filled.
 */
layoutStamp: string, routesStamp: string, routed: boolean, 
/**
 * Each copper layer that has a fill, front to back.
 */
layers: Array<PcbPourLayer>, 
/**
 * Why the board could not be filled, if it could not: then `layers` is empty.
 */
error: string | null, };

export type PcbPourLayer = { 
/**
 * KiCad's name of the layer: `F.Cu`, `In1.Cu`, `B.Cu`.
 */
layer: string, 
/**
 * One entry for each net that has a fill on the layer (and one for a fill of no net).
 */
nets: Array<PcbPourNet>, };

export type PcbPourNet = { net: string | null, d: string, };

export type PcbPoint = { x: number, y: number, };

export type PcbRouteNet = { net: string, 
/**
 * The router adds no copper to the net.
 */
lock: boolean, 
/**
 * The net's pads are where the record was written. When not, every shape is still drawn
 * and the findings say where it is open (issue 1328); a net the board does not have draws
 * none.
 */
current: boolean, tracks: Array<PcbRouteTrack>, vias: Array<PcbRouteVia>, };

export type PcbRouteTrack = { 
/**
 * `top`, `bottom` or an inner signal layer, `inner2` (issue 833).
 */
layer: string, width: number, from: PcbPoint, 
/**
 * For an arc, a point on it halfway from `from` to `to`.
 */
mid: PcbPoint | null, to: PcbPoint, 
/**
 * Not deleted, moved or tidied until unlocked.
 */
lock: boolean, 
/**
 * Whether it is on the board: false only for a net the board does not have.
 */
drawn: boolean, };

export type PcbRouteVia = { at: PcbPoint, diameter: number, drill: number, 
/**
 * The two layers a blind or a buried via ends on, the upper first; empty for a through via.
 */
layers: Array<string>, lock: boolean, drawn: boolean, };

export type PcbViaOffer = { 
/**
 * The two layers a blind or a buried via ends on, the upper first (`top`, `inner1`); empty
 * for the through via.
 */
layers: Array<string>, diameter: number, drill: number, };

export type RoutesChange = { "what": "delete", net: string, track: number | null, via: number | null, } | { "what": "lock", net: string, track: number | null, via: number | null, 
/**
 * Lock, or unlock.
 */
lock: boolean, } | { "what": "add_track", net: string, layer: string, width: number | null, from: PcbPoint, to: PcbPoint, } | { "what": "add_via", net: string, at: PcbPoint, layers?: Array<string>, } | { "what": "move_track", net: string, track: number, from: PcbPoint, to: PcbPoint, mid?: PcbPoint, } | { "what": "move_via", net: string, via: number, at: PcbPoint, } | { "what": "restore", net: string, before: string | null, after: string | null, };

export type PcbRoutesEdit = { board: string, 
/**
 * `PcbScene::routes_stamp` as the page read it.
 */
stamp: string, changes: Array<RoutesChange>, };

export type PcbRoutesEdited = { scene: PcbScene, said: string, 
/**
 * One for each net the edit changed, in the order the nets first appear in its changes: all
 * of them are one step of undo (and of redo).
 */
undo: Array<RoutesUndo>, };

export type RoutesUndo = { net: string, before: string | null, after: string | null, };

export type PcbWalk = { board: string, net: string, 
/**
 * `top`, `bottom` or an inner signal layer (`inner2`).
 */
layer: string, 
/**
 * `None` is the net's width from the board's rules, as in [`RoutesChange::AddTrack`].
 */
width: number | null, from: PcbPoint, to: PcbPoint, 
/**
 * The direction of the segment that arrives at `from`, if one does: the way the first
 * segment may turn from by 45 degrees at most.
 */
heading: PcbPoint | null, 
/**
 * The corners of the track drawn so far, the last of them `from`: the router's copper that
 * the whole track crosses is answered in [`PcbWalked::crossed`], not only what the one
 * segment crosses. Empty: the segment alone.
 */
track: Array<PcbPoint>, 
/**
 * Shove the unlocked shapes of the routes file out of the way of the track (issue 726, the
 * third slice) before going round them: `false` (also when the field is missing) is the
 * walkaround alone.
 */
shove: boolean, 
/**
 * The track's corners on the layers it was drawn on before its last layer change, one run
 * for each layer in turn (issue 1009): the walk is on `layer` from `from`, and this copper,
 * with `vias`, is more of the new track, which a shove moves copper out of the way of and
 * whose crossed router copper is answered too. Empty: the track is on one layer.
 */
earlier: Array<PcbRun>, 
/**
 * The vias (the process's) at the track's layer changes, the last of them at the first
 * corner of `track`.
 */
vias: Array<PcbPoint>, };

export type PcbWalked = { points: Array<PcbPoint> | null, reason: string | null, tried: number, 
/**
 * The router's copper that the track (`PcbWalk::track`, then `points`) crosses: copper the
 * edit discards, which the walk does not go round (issue 726). Empty on a board the
 * router has not routed.
 */
crossed: PcbCrossed, 
/**
 * The unlocked shapes of the routes file that the way found shoves out of its way, in their
 * new places (`PcbWalk::shove`). Empty where nothing is in the way or the walk went round.
 */
shoved: PcbShoved, 
/**
 * Why nothing was shoved though a shove was asked and something is in the way: the shape
 * that cannot move far enough, and the walkaround was used instead.
 */
stuck: string | null, };

export type PcbCrossed = { tracks: Array<PcbCrossedTrack>, vias: Array<PcbCrossedVia>, };

export type PcbCrossedTrack = { net: string, 
/**
 * `top` or `bottom`.
 */
layer: string, width: number, from: PcbPoint, mid: PcbPoint | null, to: PcbPoint, };

export type PcbCrossedVia = { net: string, at: PcbPoint, diameter: number, };

export type PcbShoved = { tracks: Array<PcbShovedTrack>, vias: Array<PcbShovedVia>, };

export type PcbShovedTrack = { net: string, track: number, 
/**
 * `top` or `bottom`.
 */
layer: string, width: number, wasFrom: PcbPoint, wasTo: PcbPoint, from: PcbPoint, to: PcbPoint, 
/**
 * An arc's middle, where it was and where it goes (issue 1009: an arc is shoved whole);
 * `None` for a straight track.
 */
wasMid: PcbPoint | null, mid: PcbPoint | null, };

export type PcbShovedVia = { net: string, via: number, diameter: number, wasAt: PcbPoint, at: PcbPoint, };

export type PcbRun = { 
/**
 * `top`, `bottom` or an inner signal layer.
 */
layer: string, points: Array<PcbPoint>, };

export type PcbShove = { board: string, net: string, tracks: Array<PcbShoveTrack>, vias: Array<PcbShoveVia>, moving: Array<PcbShapeRef>, shove: boolean, };

export type PcbShoveTrack = { layer: string, width: number | null, from: PcbPoint, to: PcbPoint, };

export type PcbShoveVia = { at: PcbPoint, diameter: number | null, layers?: Array<string>, };

export type PcbShapeRef = { net: string, track: number | null, via: number | null, };

export type PcbShoveAnswer = { reason: string | null, shoved: PcbShoved, stuck: string | null, };

export type PcbRerouted = { 
/**
 * The nets crossed, routed again.
 */
nets: Array<string>, tracks: Array<PcbCrossedTrack>, vias: Array<PcbCrossedVia>, 
/**
 * The connections of those nets the router could not make round the track.
 */
left: number, };

export type PcbNetWidth = { net: string, 
/**
 * On the outer layers.
 */
width: number, 
/**
 * On the inner signal layers, which a net with a known current is drawn wider on (issue
 * 833); `None` when the board has none.
 */
inner_width: number | null, };

export type PartPlacement = { x: number, y: number, rotation: number, side: PcbSide, locked: boolean, 
/**
 * Who wrote it: `hand`, `auto` or `regen`; the editor writes `hand`.
 */
source: string | null, };

export type DrawnKeepout = { width: number, height: number, 
/**
 * `top`, `bottom`, `inner1`, ...
 */
layers: Array<string>, tracks: boolean, vias: boolean, copper: boolean, parts: boolean, };

export type KeepoutPlacement = { x: number, y: number, drawn: DrawnKeepout | null, };

export type PcbChange = { "what": "part", path: string, before: PartPlacement | null, after: PartPlacement | null, } | { "what": "keepout", name: string, before: KeepoutPlacement | null, after: KeepoutPlacement | null, } | { "what": "required", path: string, before: RequiredPlace, after: RequiredPlace, };

export type PcbEdit = { board: string, 
/**
 * `PcbScene::layout_stamp` as the page read it.
 */
stamp: string, changes: Array<PcbChange>, };

export type PcbEdited = { scene: PcbScene, 
/**
 * What the route of the board says, when the edit put back a placement that was routed
 * (an undo, issue 825): its copper is drawn again with no router. None when it is unrouted.
 */
report?: PcbReport, };

export type PcbRegenerate = { board: string, 
/**
 * `PcbScene::layout_stamp` as the page read it.
 */
stamp: string, 
/**
 * The module's path in the design (`stage`, `channels[1]`).
 */
module: string, 
/**
 * The same seed gives the same arrangement, another seed another.
 */
seed: number, 
/**
 * How far round the module's parts they may go, in mm; the default (3 mm) when not given.
 */
margin?: number, };

export type PcbRegeneratedPart = { path: string, refdes: string, courtyard: PcbBox, };

export type PcbTotals = { hpwl: number, ratsnest: number, crossings: number, };

export type PcbRegenerated = { module: string, seed: number, 
/**
 * Where the parts were placed, on the sheet.
 */
region: PcbBox, 
/**
 * An entry for each part placed again, unlocked, `source = "regen"`.
 */
changes: Array<PcbChange>, parts: Array<PcbRegeneratedPart>, 
/**
 * The parts of the module the layout file locks or the requirements pin, by path.
 */
held: Array<string>, 
/**
 * The nets with a pad on a part placed again: routed again; the rest keep their copper.
 */
nets: Array<string>, 
/**
 * The nets whose routes file record no longer matches its pads once the parts moved.
 */
routesDropped: Array<string>, 
/**
 * The placement check's findings that the proposal adds, and those it takes away.
 */
appeared: Array<string>, gone: Array<string>, before: PcbTotals, after: PcbTotals, };

export type FindingSource = "placement" | "unrouted" | "drc" | "kicad" | "routes";

export type PcbFinding = { 
/**
 * Names it within one answer: the same finding has the same id in the next.
 */
id: string, source: FindingSource, severity: Severity, 
/**
 * KiCad's name for the rule (`clearance`, `courtyards_overlap`) or ours (`overlap`).
 */
rule: string, message: string, 
/**
 * Where it is on the sheet, in mm: the point, and the box the page zooms to.
 */
x: number, y: number, area: PcbBox, 
/**
 * The references of the parts it is about.
 */
parts: Array<string>, 
/**
 * The keepout the finding is about, by name, where it is about one (a part in it, or too
 * tall for its limit): the page lights it when the finding is picked.
 */
keepout?: string, 
/**
 * The line of a physical file (or of the circuit source) that states the requirement the
 * finding quotes, where it quotes one; the first of them if it quotes several. A point at
 * the start of the line (`column` and `endColumn` are 1), `file` as the checker names it.
 */
at?: Location, 
/**
 * The case model's solid the finding is about (ADR 0109), as the 3D scene's node names it
 * (`case:<model>:<solid>`), or the model's group (`case:<model>`): the 3D view lights it.
 */
caseSolid?: string, 
/**
 * Where to look in 3D, in mm in the scene's frame (`docs/BOARD3D.md`), for a finding of
 * the case fit check: the 3D view flies there when no part is named.
 */
point3d?: [number, number, number], };

export type KicadState = "not_run" | "ran" | "unavailable";

export type PcbFindings = { board: string, 
/**
 * Whether the board has routed copper: only then are the connections that are left a finding.
 */
routed: boolean, 
/**
 * Errors first, then warnings, each in the order found.
 */
findings: Array<PcbFinding>, kicad: KicadState, kicadNote: string, };

export type SummaryBox = { min: [number, number], max: [number, number], };

export type SummaryTotals = { 
/**
 * The sum over the nets of the half perimeter of the box round the net's pads, in mm.
 */
hpwl: number, 
/**
 * The length of the ratsnest, in mm.
 */
ratsnest: number, 
/**
 * The pairs of ratsnest lines of different nets that cross.
 */
crossings: number, 
/**
 * The mean and the greatest distance of a decoupling capacitor from its part, in mm.
 */
decouplingMean: number, decouplingMax: number, };

export type SummaryFace = { 
/**
 * `top` or `bottom`.
 */
face: string, parts: number, 
/**
 * The area a courtyard may take, in mm2.
 */
usable: number, 
/**
 * The area the parts' courtyards take, in mm2.
 */
courtyards: number, 
/**
 * `courtyards` over `usable`.
 */
fill: number, 
/**
 * The usable area no part takes, in mm2.
 */
free: number, 
/**
 * The side of a cell of the grid the areas are measured on, in mm.
 */
cell: number, 
/**
 * The largest empty rectangles, largest first.
 */
largestFree: Array<SummaryBox>, };

export type SummaryModule = { path: string, 
/**
 * The parts' designators, in board order.
 */
parts: Array<string>, 
/**
 * The box round the parts' courtyards.
 */
box: SummaryBox, boxArea: number, courtyards: number, 
/**
 * The half perimeter of the box round the parts' courtyard centres, in mm.
 */
spread: number, 
/**
 * The parts of other modules whose courtyard centre is inside that box, by designator.
 */
intruders: Array<string>, };

export type SummaryDecoupling = { cap: string, capPath: string, part: string, 
/**
 * The mean distance of the capacitor's pads from the part's nearest pin pad on their net, in mm.
 */
distance: number, };

export type SummaryGuideline = { 
/**
 * The path of the part that states it, and the guideline's name.
 */
part: string, name: string, 
/**
 * `near`, `away`, `loop`, `edge`, `vias` or `route`.
 */
statement: string, 
/**
 * The designator of the part found, for `near`, `away` and `loop`.
 */
other?: string, 
/**
 * In mm (a count of vias for `vias`); none when a pad to measure is not on the footprint.
 */
measured?: number, 
/**
 * The most the datasheet allows, or the least it asks for; neither for "close to".
 */
atMost?: number, atLeast?: number, 
/**
 * Whether the measure meets the number; none when there is no number.
 */
met?: boolean, 
/**
 * The document and section the part's block cites.
 */
source: string, };

export type SummaryLine = { from: string, to: string, length: number, };

export type SummaryNet = { name: string, pads: number, hpwl: number, crossings: number, 
/**
 * Its longest ratsnest line; left out for a net all of whose lines go to its plane.
 */
longest?: SummaryLine, };

export type SummaryNeighbour = { part: string, path: string, face: string, 
/**
 * The space between the two courtyards, in mm: 0 where they touch or overlap.
 */
gap: number, };

export type SummaryNeighbours = { part: string, path: string, face: string, within: number, near: Array<SummaryNeighbour>, };

export type SummaryPads = { 
/**
 * The pads, `R1.2`.
 */
from: string, to: string, fromNet?: string, toNet?: string, 
/**
 * Between the pads' centres, in mm.
 */
distance: number, 
/**
 * From the first pad to the second, in mm.
 */
dx: number, dy: number, 
/**
 * Between the pads' copper, in mm: 0 where they touch.
 */
gap: number, };

export type PcbSummary = { board: string, 
/**
 * The layout stamp of the placement this is of, as `PcbScene.layoutStamp` has it.
 */
layoutStamp: string, width: number, height: number, 
/**
 * The space the placer keeps between a courtyard and the edge, in mm.
 */
edgeWall: number, parts: number, totals: SummaryTotals, 
/**
 * The top face, then the bottom.
 */
faces: Array<SummaryFace>, modules: Array<SummaryModule>, decoupling: Array<SummaryDecoupling>, nets: Array<SummaryNet>, 
/**
 * What each guideline of the parts' `layout` blocks measures, by part and guideline.
 */
guidelines: Array<SummaryGuideline>, 
/**
 * The parts near each `near` part of the request.
 */
neighbours: Array<SummaryNeighbours>, 
/**
 * The distance of each `between` pair of the request.
 */
pads: Array<SummaryPads>, 
/**
 * What the placement check finds, as `fab` says it.
 */
findings: Array<string>, };

export type CopperPour = { stitchPitch: number | null, thermalGap: number | null, spokeWidth: number | null, clearance: number | null, minWidth: number | null, 
/**
 * `solid`, `thermal`, `none` or `thru_hole_only`; null for the default, a thermal relief.
 */
pads: string | null, };

export type CopperLayer = { 
/**
 * `top`, `inner1`, `bottom`: the routes file's word for it.
 */
layer: string, 
/**
 * `plane`, `pour` or `signal`.
 */
kind: string, 
/**
 * The net of a plane or a pour.
 */
net: string | null, pour: CopperPour | null, 
/**
 * How many zones of the routes file are on the layer.
 */
zones: number, 
/**
 * Whether a zone of the plane's or the pour's own net replaces it: the design's copper on
 * the layer is then not drawn. Zones of other nets cut it and leave it drawn round them
 * (issue 1314), and a patch of its own net (issue 1608) keeps it.
 */
replacedByZones: boolean, 
/**
 * Whether a patch of the plane's or the pour's own net is on the layer (issue 1608): the
 * copper is drawn, and the patch holds its settings inside its outline.
 */
patchedByZones: boolean, };

export type CopperZone = { net: string, layers: Array<string>, priority: number, clearance: number, minWidth: number, pads: string, thermalGap: number, spokeWidth: number, 
/**
 * `remove`, `keep` or `remove_below`.
 */
islands: string, 
/**
 * The outline's area less its holes, in mm2, on one layer.
 */
area: number, locked: boolean, 
/**
 * A patch of the plane or pour of its net (issue 1608): the pour is kept, and the zone's
 * settings hold inside its outline alone.
 */
patch: boolean, };

export type CopperTeardrops = { layer: string, count: number, };

export type CopperFills = { 
/**
 * False when the board has not been routed: the source holds none.
 */
counted: boolean, total: number, layers: Array<CopperTeardrops>, };

export type PcbCopper = { board: string, 
/**
 * Every copper layer, from the top.
 */
layers: Array<CopperLayer>, 
/**
 * The zones of the routes file.
 */
zones: Array<CopperZone>, teardrops: CopperFills, };

export type FillAt = { x: number, y: number, };

export type FillPad = { part: string, pad: string, at: FillAt, 
/**
 * `solid`, `thermal` or `none`.
 */
join: string, 
/**
 * Of a thermal relief: its spokes, and how many of them reach the fill.
 */
spokes: number | null, joinedSpokes: number | null, 
/**
 * The tracks of its net that run from it onto the fill.
 */
tracks: number, 
/**
 * Whether the fill reaches it at all.
 */
joined: boolean, 
/**
 * Whether it is a starved thermal relief (`starved_thermal`).
 */
starved: boolean, 
/**
 * Of a thermal relief that no spoke and no track joins (`unjoinable_thermal`, issue 1222):
 * why the fill makes none of its spokes.
 */
unjoinable: string | null, 
/**
 * Of a thermal relief that no spoke and no track joins to this fill: whether another fill
 * of its net joins the pad, which makes it not unjoinable (issue 1292).
 */
joinedElsewhere: boolean, 
/**
 * The path of the pin whose own `.pour_connection` or `.spoke_width` joins the pad, over
 * what the pour says (issue 1276), when one does (`radio.gnd`).
 */
statedBy: string | null, 
/**
 * The width of the spokes that pin states, in mm, if it states one.
 */
spokeWidth: number | null, };

export type FillCleared = { part: string, pad: string, net: string | null, at: FillAt, };

export type FillIsland = { at: FillAt, area: number, 
/**
 * Of an island the fill took out: its rings, the outline first and then its holes, which
 * the 2D view outlines (issue 1188). Empty for an island kept, which is drawn as the fill.
 */
outline: Array<Array<FillAt>>, };

export type FillCounts = { noSpokes: number, oneSpoke: number, twoOrMoreSpokes: number, solid: number, none: number, starved: number, unjoinable: number, };

export type FillArea = { 
/**
 * `top`, `inner1`, `bottom`, and KiCad's name of it.
 */
layer: string, layerName: string, net: string, 
/**
 * `plane`, `pour` or `zone`.
 */
source: string, 
/**
 * Whether it is the fill the board file holds.
 */
held: boolean, 
/**
 * Its area in mm2.
 */
area: number, pads: Array<FillPad>, counts: FillCounts, cleared: Array<FillCleared>, islands: Array<FillIsland>, removedIslands: Array<FillIsland>, };

export type FillStarved = { layer: string, net: string, part: string, pad: string, at: FillAt, spokes: number, joinedSpokes: number, tracks: number, };

export type FillUnjoinable = { layer: string, net: string, part: string, pad: string, at: FillAt, spokes: number, why: string, };

export type FillRegulatorFill = { 
/**
 * `pour`, `plane` or `zone`.
 */
source: string, 
/**
 * `thermal`, `none`, or `solid` where the fill does not reach it.
 */
join: string, joined: boolean, spokes: number | null, joinedSpokes: number | null, starved: boolean, };

export type FillRegulatorGround = { 
/**
 * The regulator IC's path in the design (`reg.ic`).
 */
path: string, layer: string, net: string, part: string, pad: string, at: FillAt, 
/**
 * `thermal` or `none` (or `solid` where the fill does not reach it).
 */
join: string, 
/**
 * Of a thermal relief: its spokes, and how many of them reach the fill.
 */
spokes: number | null, joinedSpokes: number | null, 
/**
 * Whether it is also a starved thermal relief.
 */
starved: boolean, 
/**
 * The path of the pin that states the pad's connection, when one does (`reg.ic.vin.neg`).
 */
statedBy: string | null, 
/**
 * The path of the IC's pin that has the pad (`reg.ic.gnd2`), whose `.pour_connection` the
 * fill takes for it, and the pads of the part that its setting reaches.
 */
pin: string, pinPads: Array<string>, 
/**
 * Each fill of the net on the layer that holds the pad; none joins it solid.
 */
fills: Array<FillRegulatorFill>, 
/**
 * The warning in words after the pad and its place, as `board fill` prints it.
 */
warning: string, };

export type PcbFill = { board: string, 
/**
 * The stamps of the placement and of the routes file it was filled on, and whether it was
 * routed.
 */
layoutStamp: string, routesStamp: string, routed: boolean, outlineAt: FillAt, 
/**
 * Each fill, by layer from the top.
 */
fills: Array<FillArea>, counts: FillCounts, starved: Array<FillStarved>, 
/**
 * The thermal reliefs the fill joins by nothing, which the 2D view rings as it rings the
 * starved ones.
 */
unjoinable: Array<FillUnjoinable>, 
/**
 * The switching regulators' ground pads a fill holds and does not join solid.
 */
regulatorGrounds: Array<FillRegulatorGround>, };

export type StitchingVia = { net: string, x: number, y: number, diameter: number, };

export type PcbStitching = { board: string, 
/**
 * The stamps of the placement and of the routes file they were found on, and whether the
 * board was routed.
 */
layoutStamp: string, routesStamp: string, routed: boolean, vias: Array<StitchingVia>, };

export type RuleArea = { name: string, 
/**
 * The part whose footprint carries it; `None` for the board's. A footprint's area does not
 * forbid the footprint itself.
 */
part: string | null, 
/**
 * KiCad's names of its copper layers (`F.Cu`, `In1.Cu`, `B.Cu`).
 */
layers: Array<string>, outlines: Array<Array<PcbPoint>>, holes: Array<Array<PcbPoint>>, 
/**
 * The kinds it forbids: `tracks`, `vias`, `pads`, `copperpour`, `footprints`.
 */
forbids: Array<string>, };

export type PcbRuleAreas = { board: string, 
/**
 * The stamps of the placement and of the routes file they were found on, and whether the
 * board was routed.
 */
layoutStamp: string, routesStamp: string, routed: boolean, areas: Array<RuleArea>, };

export type NetsUncountedKind = "stub" | "second_way";

export type NetsPiece = { from: [number, number], to: [number, number], width: number, };

export type NetsUncounted = { kind: NetsUncountedKind, 
/**
 * The copper layer, as the board file names it (`F.Cu`).
 */
layer: string, length: number, 
/**
 * A point at one end of it.
 */
at: [number, number], pieces: Array<NetsPiece>, };

export type NetsRow = { net: string, 
/**
 * The length of its connection: the copper that takes its pads to each other, not a
 * second way of one connection or a dead stub (issue 1487).
 */
length: number, 
/**
 * The length of all its tracks.
 */
copper: number, 
/**
 * The shortest tree of straight lines between its pads' centres.
 */
straight: number, 
/**
 * `length` over `straight`; 0 for pads on one point.
 */
ratio: number, vias: number, 
/**
 * The vias where its tracks meet on two layers or more.
 */
layerChanges: number, 
/**
 * The copper layers its tracks are on, front to back, as the board file names them.
 */
layers: Array<string>, 
/**
 * The copper `length` does not count, longest first (issue 1495): none for most nets.
 */
notCounted: Array<NetsUncounted>, };

export type NetsPair = { 
/**
 * The two nets, the positive first.
 */
p: string, n: string, lengthP: number, lengthN: number, skew: number, 
/**
 * The skew the pair may have: its `.skew`, else the router's target (issue 1234).
 */
limit: number, over: boolean, 
/**
 * The length of `p` that runs coupled, and its share of `p`, 0 to 1.
 */
coupled: number, share: number, 
/**
 * The least and the largest gap, edge to edge, over the coupled length.
 */
gaps: [number, number] | null, viasP: number, viasN: number, 
/**
 * The vias of `p` with a via of `n` beside them.
 */
viaPairs: number, };

export type NetsGroupNet = { net: string, length: number, 
/**
 * How much shorter it is than the group's longest net.
 */
shortBy: number, };

export type NetsGroup = { 
/**
 * The path of the member that states the group.
 */
path: string, 
/**
 * Its nets with a track, in the order of its lines.
 */
nets: Array<NetsGroupNet>, 
/**
 * The longest net's length less the shortest's.
 */
spread: number, 
/**
 * The spread the group may have.
 */
tolerance: number, over: boolean, };

export type PcbNets = { board: string, 
/**
 * The stamps of the placement and of the routes file it was measured on, and whether it
 * was routed.
 */
layoutStamp: string, routesStamp: string, routed: boolean, 
/**
 * The nets, by name.
 */
nets: Array<NetsRow>, pairs: Array<NetsPair>, groups: Array<NetsGroup>, };

export type PcbFitPart = { refdes: string, path: string, };

export type PcbFitNear = { x: number, y: number, 
/**
 * The part, when `near` named one.
 */
part?: PcbFitPart, };

export type PcbFitFault = { kind: string, parts: Array<string>, };

export type PcbFitMiss = { 
/**
 * What the design calls it: `power_in.place.left`.
 */
id: string, 
/**
 * The line of the physical file that states it, when the design knows it.
 */
source?: string, 
/**
 * The designators of the parts it is about.
 */
parts: Array<string>, };

export type PcbFitPlace = { 
/**
 * Degrees, counterclockwise on screen.
 */
turn: number, 
/**
 * `top` or `bottom`.
 */
side: string, 
/**
 * The footprint's origin, as the layout file's `at`.
 */
at: [number, number], 
/**
 * From `near` to the centre of the part's courtyard, in mm.
 */
distance: number, 
/**
 * Whether nothing is found there.
 */
fits: boolean, 
/**
 * The placement check's faults about the part there.
 */
placement: Array<PcbFitFault>, 
/**
 * The requirements the part does not meet there.
 */
requirements: Array<PcbFitMiss>, 
/**
 * The sentence for each of them, as the command line prints them.
 */
messages: Array<string>, };

export type PcbFit = { 
/**
 * The board asked for, as `BoardSummary.name` has it.
 */
board: string, 
/**
 * The stamp of the layout file the placement was made with, as `PcbScene` has it.
 */
layoutStamp: string, part: PcbFitPart, near: PcbFitNear, 
/**
 * The grid the origins were tried on, in mm.
 */
step: number, 
/**
 * The part where it is now.
 */
now: PcbFitPlace, 
/**
 * A pose for each turn and face; those that fit first, nearest first.
 */
poses: Array<PcbFitPlace>, };

export type GerberExtent = { x: number, y: number, width: number, height: number, };

export type GerberFile = { 
/**
 * Its path in the package; the drawing's group of it has it as `data-file`.
 */
file: string, 
/**
 * `gerber` or `excellon`.
 */
format: string, 
/**
 * `copper`, `mask`, `paste`, `silk`, `outline`, `drill` or `other`.
 */
function: string, 
/**
 * The view that draws it as its own: `top`, `bottom`, `inner<n>`; null for the outline, the
 * drill and a file of no known function.
 */
layer: string | null, 
/**
 * What said its function: `x2`, `name`, `format` (a drill file); null when nothing did.
 */
identifiedBy: string | null, 
/**
 * Its X2 `%TF.FileFunction`, as written.
 */
fileFunction: string | null, 
/**
 * Whether it was read; a file not read is in `unread` and is not drawn.
 */
read: boolean, extent: GerberExtent | null, 
/**
 * A drill file's round holes and slots.
 */
holes: number | null, slots: number | null, };

export type GerberHoles = { 
/**
 * The tool's diameter in mm.
 */
diameter: number, plated: boolean, holes: number, slots: number, };

export type GerberUnread = { file: string, 
/**
 * The line of the command, from 1.
 */
line: number | null, message: string, };

export type GerberSkipped = { file: string, why: string, };

export type GerberView = { 
/**
 * The zip's or the folder's name.
 */
package: string, 
/**
 * `fab`: the package `fab` wrote for the board; `opened`: one the page sent.
 */
source: string, 
/**
 * Where the package is, from the project's folder where it is in it, for the command that
 * draws the same (`netsmith view gerber <path> --layer <layer>`); null for an opened one.
 */
path: string | null, 
/**
 * The board's size, the box of the outline's centrelines; null with no outline file.
 */
board: GerberExtent | null, 
/**
 * The views the package can be drawn as, in the reader's order (its `--layer` words).
 */
views: Array<string>, files: Array<GerberFile>, 
/**
 * Holes by size, smallest first, plated before not.
 */
holes: Array<GerberHoles>, unread: Array<GerberUnread>, skipped: Array<GerberSkipped>, 
/**
 * The view drawn.
 */
layer: string, 
/**
 * The SVG of the view: what `netsmith view gerber --format svg` writes. Its `viewBox` is
 * `region`, in mm in the viewer's frame; the bottom is mirrored left to right.
 */
svg: string, 
/**
 * The region drawn: x, y, width, height in mm.
 */
region: Array<number>, 
/**
 * Whether the drawing is mirrored (the bottom, as a person sees it turned over).
 */
mirrored: boolean, 
/**
 * The files drawn, in the order drawn.
 */
drawn: Array<string>, };

export type BuildReport = { ok: boolean, written: Array<string>, output: string, 
/**
 * How long it took, in milliseconds.
 */
elapsedMs: number, };

export type Drc = "passed" | "failed" | "not_run";

export type Download = { 
/**
 * `gerbers`, `bom`, `cpl`, `notes` or `pcb`.
 */
key: string, name: string, };

export type FabReport = { board: string, ok: boolean, drc: Drc, summary: string, 
/**
 * The text of `fab-notes.txt`.
 */
notes: string, 
/**
 * What `fab` printed when it stopped.
 */
output: string, downloads: Array<Download>, 
/**
 * How long it took, in milliseconds.
 */
elapsedMs: number, };

export type OrderBoardInfo = { 
/**
 * A board as its folder is named, or a system for all its members.
 */
name: string, quantity: number, };

export type OrderInfo = { name: string, boards: Array<OrderBoardInfo>, };

export type OrderReport = { name: string, ok: boolean, 
/**
 * Where the order was written.
 */
dir: string, 
/**
 * The text of `order.txt`: the boards, the combined bill of materials, the notes to
 * read before ordering and the unverified items.
 */
summary: string, 
/**
 * What `fab` printed when it stopped.
 */
output: string, 
/**
 * `summary` and `bom`.
 */
downloads: Array<Download>, 
/**
 * How long it took, in milliseconds.
 */
elapsedMs: number, };

export type Definition = { at: Location, 
/**
 * A one-line signature of what is defined, in a stable short form: the keyword, the
 * name and the declarations that make its interface, at most six, then `...` if the
 * body has more (`module LdoStage { .vin: Rail .vout: Rail ... }`; the ports of a
 * module or board are the declarations whose type is an interface, and an interface or
 * part lists its own). For a member it is the declaration, `.vin: Rail`. Absent when
 * the name is an imported module (see `doc`).
 */
signature?: string, 
/**
 * The `///` lines directly above the definition or declaration, one line of the answer
 * for each, the leading space of a line trimmed; for an imported module, the `//!` lines
 * at the top of its file. Absent when there are none. A hover card needs no library file.
 */
doc?: string, };

export type GitCommit = { 
/**
 * The full hash: what a compare is cached by.
 */
hash: string, short: string, subject: string, author: string, 
/**
 * The author date, ISO 8601 with its offset (`2026-11-04T09:30:00+01:00`).
 */
date: string, };

export type GitRefKind = "head" | "upstream" | "default" | "branch" | "tag";

export type GitRef = { 
/**
 * What to pass as `ref`: `HEAD`, `origin/main`, `feature`, `v1.2`.
 */
name: string, kind: GitRefKind, 
/**
 * The commit it points at (a tag's own commit, not the tag object).
 */
hash: string, short: string, subject: string, date: string, 
/**
 * The branch that is checked out.
 */
current: boolean, };

export type GitInfo = { available: boolean, reason?: string, 
/**
 * The top of the work tree, an absolute path.
 */
root?: string, 
/**
 * Where the project is in the work tree, with `/`: empty if it is the top, else
 * `hardware/board`.
 */
projectDir?: string, 
/**
 * The checked-out branch; absent when HEAD is detached.
 */
branch?: string, head?: GitCommit, 
/**
 * Anything in the work tree differs from HEAD, untracked files included.
 */
dirty: boolean, 
/**
 * The same for the project's folder: what a compare against HEAD sees.
 */
projectDirty: boolean, 
/**
 * `HEAD`, the upstream, the default branch, the local branches (50 at most) and the
 * tags (30 at most), in that order; a name that comes twice is listed once.
 */
refs: Array<GitRef>, 
/**
 * The last 30 commits reachable from HEAD, newest first.
 */
commits: Array<GitCommit>, };

export type CompareHead = { 
/**
 * HEAD, if the project is in a work tree that has one.
 */
commit?: GitCommit, 
/**
 * The project's folder has changes that are not committed: the files on disk are what is
 * compared, so they are in the diff.
 */
dirty: boolean, 
/**
 * How many errors the files on disk have now. While there are some, a board that does
 * not build is shown as of its last good reading (`CompareBoard.stale`).
 */
errors: number, };

export type SourceStatus = "modified" | "added" | "deleted" | "untracked";

export type SourceFile = { 
/**
 * Relative to the project's folder, with `/`.
 */
path: string, status: SourceStatus, added: number, removed: number, };

export type SourceDiff = { filesChanged: number, added: number, removed: number, files: Array<SourceFile>, 
/**
 * Why the numbers are missing, if git could not give them.
 */
error?: string, };

export type BoardStatus = "added" | "removed" | "changed" | "unchanged";

export type ComparePart = { path: string, designator: string, kind: string, value: string, package?: string, 
/**
 * The number in the supply channel that buys the part (ADR 0143).
 */
sku?: string, mpn?: string, 
/**
 * `fab`, `hand` or `none` (ADR 0024).
 */
assembly: string, 
/**
 * The declaration: on the head side for an added part, on the base side for a removed one.
 */
at?: Location, };

export type CompareField = { field: string, old?: string, new?: string, };

export type ComparePartChange = { 
/**
 * Its path on the head side.
 */
path: string, 
/**
 * Its path at the ref, when the part moved (a module was renamed or the part now sits in
 * another): then `fields` has a `path` entry too.
 */
basePath?: string, designatorBase: string, designatorHead: string, 
/**
 * What the part is on the head side: `Capacitor`, `Led`, `Header1x2` (the library part it
 * is made from). A changed row can say what it is.
 */
kind: string, 
/**
 * What it was at the ref, when that is another kind: the part is a different library part,
 * not the same one with another value (and `fields` has a `kind` entry). Absent when the
 * kind is the same.
 */
baseKind?: string, 
/**
 * In a fixed order: `path`, `kind`, `value`, `package`, `sku`, `mpn`, `assembly`,
 * `designator`. Never empty; a part in `renumbered` has only `designator`.
 */
fields: Array<CompareField>, 
/**
 * Its declaration on the head side.
 */
at?: Location, 
/**
 * Its declaration at the ref.
 */
baseAt?: Location, };

export type PartsDiff = { added: Array<ComparePart>, removed: Array<ComparePart>, 
/**
 * Something other than the designator differs (a moved part is here).
 */
changed: Array<ComparePartChange>, 
/**
 * Only the designator differs: adding a part renumbers the ones after it, so this is
 * long and mostly noise.
 */
renumbered: Array<ComparePartChange>, unchanged: number, };

export type ComparePin = { 
/**
 * The part's path on the side the pin is listed from.
 */
part: string, designator: string, pin: string, 
/**
 * The part's declaration on that side.
 */
at?: Location, };

export type CompareNet = { name: string, 
/**
 * The design names it (`3V3`), as against `net-r1.1`, which netsmith names after the
 * smallest pin it joins.
 */
named: boolean, pins: Array<ComparePin>, 
/**
 * The first pin's part, where the net can be pointed at in the source.
 */
at?: Location, };

export type CompareNetChange = { 
/**
 * The name on the head side.
 */
name: string, 
/**
 * The name at the ref.
 */
baseName: string, 
/**
 * The names differ, and at least one is a name the design gave. (A change between two
 * generated names follows from the pins and is listed as `changed`.)
 */
renamed: boolean, 
/**
 * Pins on the head side that the net did not have at the ref, with the head side's
 * designators.
 */
joined: Array<ComparePin>, 
/**
 * Pins the net had at the ref and has no more, with the ref's designators.
 */
left: Array<ComparePin>, 
/**
 * The first joined pin's part, else the first that left (on its own side).
 */
at?: Location, };

export type NetsDiff = { added: Array<CompareNet>, removed: Array<CompareNet>, 
/**
 * Same pins (or most of them) under another name.
 */
renamed: Array<CompareNetChange>, 
/**
 * Same name, other pins.
 */
changed: Array<CompareNetChange>, unchanged: number, };

export type CompareRail = { net: string, voltage?: Range, demand?: Range, capacity?: Range, budget: Budget, at?: Location, };

export type RangeChange = { base?: Range, head?: Range, };

export type BudgetChange = { base: Budget, head: Budget, };

export type CompareRailChange = { 
/**
 * The net's name on the head side.
 */
net: string, 
/**
 * Its name at the ref, when the net was renamed.
 */
baseNet?: string, voltage?: RangeChange, demand?: RangeChange, capacity?: RangeChange, budget?: BudgetChange, 
/**
 * Amperes the supply can give above the largest demand (`capacity.hi - demand.hi`),
 * when both are known on that side. Shrinking is the thing to look at.
 */
headroomBase?: number, headroomHead?: number, at?: Location, baseAt?: Location, };

export type RailsDiff = { added: Array<CompareRail>, removed: Array<CompareRail>, changed: Array<CompareRailChange>, unchanged: number, };

export type CompareInstance = { path: string, 
/**
 * The definition it was made from: `LdoStage`, `Rail`.
 */
typeName: string, at?: Location, };

export type CompareInstanceChange = { path: string, baseType: string, headType: string, at?: Location, };

export type InstancesDiff = { added: Array<CompareInstance>, removed: Array<CompareInstance>, changed: Array<CompareInstanceChange>, };

export type CompareBomLine = { kind: string, value: string, package?: string, footprint?: string, 
/**
 * The number in the supply channel that buys the part (ADR 0143).
 */
sku?: string, mpn?: string, handSolder: boolean, quantity: number, designators: Array<string>, unitUsd?: number, };

export type CompareBomChange = { kind: string, value: string, package?: string, footprint?: string, 
/**
 * The number in the supply channel that buys the part (ADR 0143).
 */
sku?: string, mpn?: string, handSolder: boolean, quantityBase: number, quantityHead: number, designatorsBase: Array<string>, designatorsHead: Array<string>, unitUsdBase?: number, unitUsdHead?: number, };

export type BomDiff = { added: Array<CompareBomLine>, removed: Array<CompareBomLine>, changed: Array<CompareBomChange>, unchanged: number, 
/**
 * The total of the priced lines for one board, as `GET /api/bom` has it, on each side.
 * Prices are those of each side's own catalogs and the supply file as they are now.
 */
totalUsdBase?: number, totalUsdHead?: number, 
/**
 * `total_usd_head - total_usd_base`, when both are known.
 */
deltaUsd?: number, };

export type ProblemsDiff = { 
/**
 * On the head side only, with the head side's `at`.
 */
new: Array<Problem>, 
/**
 * At the ref only, with the ref's `at`.
 */
resolved: Array<Problem>, unchanged: number, };

export type ComparePcbPlace = { x: number, y: number, 
/**
 * Degrees, counterclockwise on screen.
 */
rotation: number, side: PcbSide, locked: boolean, 
/**
 * `derived` when the layout file has no entry for the part (the placer chose), else who
 * wrote the entry: `hand`, `auto` or `regen` (`PcbPart.placement`).
 */
placement: string, };

export type ComparePcbPartChange = { 
/**
 * Its path on the head side.
 */
path: string, 
/**
 * Its path at the ref, when the part moved in the source.
 */
basePath?: string, designatorBase: string, designatorHead: string, base: ComparePcbPlace, head: ComparePcbPlace, 
/**
 * In a fixed order, only what differs: `position` (`12.5, 3 mm`), `rotation`, `side`,
 * `locked`.
 */
fields: Array<CompareField>, 
/**
 * How far the origin moved, in millimetres (0 when it did not).
 */
distanceMm: number, };

export type CompareSize = { width: number, height: number, };

export type OutlineChange = { base: CompareSize, head: CompareSize, };

export type LayersChange = { base: Array<string>, head: Array<string>, };

export type ComparePcbArea = { name: string, 
/**
 * `added`, `removed` or `changed`.
 */
status: BoardStatus, base?: PcbBox, head?: PcbBox, };

export type PcbDiff = { 
/**
 * The layout file of the board, as the project names it (`src/main.pcb.toml`), which the
 * page can open at both refs.
 */
layoutFile: string, outline?: OutlineChange, layers?: LayersChange, moved: Array<ComparePcbPartChange>, keepouts: Array<ComparePcbArea>, cutouts: Array<ComparePcbArea>, 
/**
 * Parts on both sides that are where they were.
 */
unchanged: number, };

export type CompareSystemPort = { 
/**
 * The member of the system: `power`.
 */
board: string, name: string, voltage?: string, current?: string, };

export type CompareSystemPortChange = { board: string, name: string, 
/**
 * `voltage`, `current`, in that order, only what differs; an absent side had none.
 */
fields: Array<CompareField>, };

export type SystemPortsDiff = { added: Array<CompareSystemPort>, removed: Array<CompareSystemPort>, changed: Array<CompareSystemPortChange>, };

export type NamesDiff = { added: Array<string>, removed: Array<string>, };

export type CompareMate = { a: string, b: string, 
/**
 * The ports it joins.
 */
ports: Array<string>, at?: Location, };

export type CompareMateChange = { a: string, b: string, 
/**
 * One per contact that differs, `contact 3`: what each side had behind it (`ground`,
 * `power on 3V3`, `signal on SDA`, `open`), then the ports that joined and left as `ports`.
 */
fields: Array<CompareField>, at?: Location, };

export type MatesDiff = { added: Array<CompareMate>, removed: Array<CompareMate>, changed: Array<CompareMateChange>, };

export type CompareSystem = { name: string, status: BoardStatus, baseFile?: string, headFile?: string, summary: string, 
/**
 * The boards it holds, by their member name (`led`); the type is the board's definition.
 */
boards: InstancesDiff, ports: SystemPortsDiff, joins: NamesDiff, mates: MatesDiff, groundGroups: NamesDiff, 
/**
 * The rails of the system's power tree that no board's own comparison already lists: what a
 * join gives a rail (its capacity, so its budget) differs from one side to the other. A
 * rail is `led:3V3` (the member, the net).
 */
rails: RailsDiff, };

export type CompareBoard = { 
/**
 * As `BoardSummary.name` has it: what `?board=` and the other endpoints take.
 */
name: string, status: BoardStatus, 
/**
 * The source file of the board on each side, absent on the side that has no such board.
 */
baseFile?: string, headFile?: string, 
/**
 * The head side is the last good reading of a file that does not build now.
 */
stale: boolean, summary: string, parts: PartsDiff, nets: NetsDiff, rails: RailsDiff, 
/**
 * Module instances by path.
 */
modules: InstancesDiff, 
/**
 * Interface instances that are ports of the board or of a module, by path.
 */
interfaces: InstancesDiff, 
/**
 * Absent when the bill of materials cannot be made on one side (`bom_error` says why).
 */
bom?: BomDiff, bomError?: string, problems: ProblemsDiff, 
/**
 * What changed on the PCB: where the parts are, the outline, the layers, the keepouts and
 * cutouts. Absent when the board has no PCB on either side (it has no process) or
 * `pcb_error` says it cannot be compared.
 */
pcb?: PcbDiff, 
/**
 * Why the PCB is not compared: the board is placed on one side only, or cannot be placed on
 * one of them (a footprint is missing), and a comparison of the other side alone would say
 * nothing.
 */
pcbError?: string, };

export type Compare = { 
/**
 * The ref as asked.
 */
ref: string, 
/**
 * The second ref, when the comparison is of two refs (`?against=`): then `head.commit` is
 * the commit it resolved to, `head.dirty` is false and the files on disk are not read.
 * Absent when the ref is compared with the files on disk.
 */
against?: string, 
/**
 * What it resolved to.
 */
base: GitCommit, head: CompareHead, 
/**
 * Set when the project at the ref cannot be compared: it has no `netsmith.toml` there, or
 * it does not build.
 */
error?: string, 
/**
 * The errors of the analysis at the ref, when `error` is set because of them.
 */
baseProblems: Array<Problem>, 
/**
 * The analysis of the ref was kept from an earlier compare (by commit hash).
 */
cached: boolean, 
/**
 * The whole request, in milliseconds.
 */
elapsedMs: number, 
/**
 * One line: `3 parts added, 1 removed, 2 values changed, 1 rail's headroom shrank from
 * 80 mA to 20 mA`; `No circuit changes` when there are none.
 */
summary: string, 
/**
 * Whether anything in the circuit differs (a renumbering alone is not).
 */
changed: boolean, source: SourceDiff, 
/**
 * By name; every board of either side, or the one asked for.
 */
boards: Array<CompareBoard>, 
/**
 * The systems of either side, by name; empty when a board is asked for.
 */
systems: Array<CompareSystem>, 
/**
 * The problems that name no board (a mistake in a module, a file that did not read).
 */
problems: ProblemsDiff, };

export type CancelAnswer = { cancelled: boolean, };

export type AutoBuild = { auto: boolean, };

export type RenderView = "top" | "bottom" | "front" | "back" | "left" | "right" | "iso" | "iso-bottom";

export type CaseMode = "hidden" | "see-through" | "solid";

export type ColourBy = "provenance" | "kind" | "margin";

export type CameraPlace = { position: [number, number, number], target: [number, number, number], up?: [number, number, number], };

export type PreviewSetting = boolean | number;

export type ViewChange = { 
/**
 * The board, as `BoardSummary::name` has it (`Demo/main` for a board of a system), or a
 * system's name (`Demo`), which shows its System view (ADR 0110): every member placed by
 * its mates. The page's board is then a member of it: the one it is on, else the first.
 */
board?: string, 
/**
 * A view of `view 3d`; with `camera` too, an error.
 */
view?: RenderView, 
/**
 * The camera put at a place (its `up` is not taken).
 */
camera?: CameraPlace, 
/**
 * `x=13`, `y=8` or `z=-0.8` as `view 3d --section` reads it, or `none` for no cut.
 */
section?: string, 
/**
 * What is lit, as `view 3d --highlight` names it (a designator, a path, `net:<name>`,
 * `limit:<name>`, `case:<name>`, `module:<path>`; an item may be comma-separated): the parts
 * and the net through the page's selection, the limits and the case models in the view, the
 * modules in the 2D and 3D views, each in its own colour in the order given (issue 1129).
 * It replaces what was lit; `[]` lights nothing. In the System view a part, a net and a
 * module are a member's, `led/J1`, `net:led/GND` (`led/net:GND` too) and `module:led/reg`;
 * one of another member makes it the page's board; a case model is one board's, so `case:`
 * there is refused.
 */
highlight?: Array<string>, 
/**
 * The page's selection, as a click makes it: parts by designator or path, one `net:<name>`,
 * or one `module:<path>`, which is lit too, as a module picked in the schematic is (in the
 * System view, `led/J1` and `net:led/GND`, of one member). The limits and the case models
 * lit stay as they are; `[]` clears it.
 */
select?: Array<string>, xray?: boolean, 
/**
 * `true` for the parallel projection; `perspective: true` is the same as `ortho: false`.
 */
ortho?: boolean, perspective?: boolean, 
/**
 * How the case model is drawn. A board with no case model refuses it (409).
 */
case?: CaseMode, 
/**
 * The case models hidden one by one, by name (`view 3d --case hidden:<name>[,<name>]`),
 * whatever `case` says; it replaces the list, and `[]` shows every model. A model lit by
 * `highlight` is shown. A board with no case model refuses it (409), and a name it has no
 * case model of is refused (400) with the list.
 */
caseHidden?: Array<string>, colourBy?: ColourBy, heightPreview?: PreviewSetting, 
/**
 * The stackup pulled apart (`true`) or together.
 */
exploded?: boolean, };

export type LitModule = { 
/**
 * As `--highlight module:<path>` names it (`reg`, `radio.row_a`).
 */
path: string, 
/**
 * `#rrggbb`.
 */
colour: string, 
/**
 * The designators of its parts.
 */
parts: Array<string>, };

export type ViewState = { 
/**
 * The board the PCB section is on, or the system whose System view the 3D view shows; none
 * when the project has no board.
 */
board: string | null, 
/**
 * In the System view, the member the page's board is (`led`): its parts and nets are named
 * `led/J1` and `net:led/GND`, as every member's are. Absent otherwise.
 */
member?: string, 
/**
 * The 3D view of `board` is on screen and drawn. When false, `view`, `camera`, `section`,
 * `exploded` and `ortho` are absent.
 */
shown: boolean, 
/**
 * The view of `view 3d` the camera is at (within a few degrees), else none.
 */
view?: RenderView, camera?: CameraPlace, ortho?: boolean, 
/**
 * The cut as `view 3d --section` writes it (`x=13`), or none.
 */
section?: string, exploded?: boolean, 
/**
 * What is lit, as `view 3d --highlight` would name it: the parts picked by designator, the
 * net picked as `net:<name>`, the limits lit as `limit:<name>`, the case models lit as
 * `case:<name>`, the modules lit as `module:<path>` (in the System view, the member first:
 * `led/J1`, `net:led/GND`, `module:led/reg`).
 */
highlight: Array<string>, 
/**
 * The modules lit in the 2D and 3D views (issue 1129), in the order of their colours.
 */
modules: Array<LitModule>, 
/**
 * The page's selection: the parts by designator, one `net:<name>`, or one `module:<path>`.
 */
selection: Array<string>, 
/**
 * What the pointer (or a row of another view) lights now: a designator or `net:<name>`.
 */
hover?: string, xray: boolean, 
/**
 * How the case model is drawn; absent when the board has none (or the view is not shown).
 */
case?: CaseMode, 
/**
 * The case models hidden one by one, by name; absent when none is (or the board has no case
 * model, or the view is not shown).
 */
caseHidden?: Array<string>, colourBy: ColourBy, 
/**
 * The height preview's height in mm while it is on, else none.
 */
heightPreview?: number, 
/**
 * The page's palette, as `view 3d --theme` names one: `light` or `dark`. Read-only.
 */
theme: string, 
/**
 * The `netsmith view 3d` command that draws what the view shows, as "Copy as command" has
 * it; absent when the view is not shown.
 */
command?: string, };

export type ClientMessage = { "type": "check", id: number, path: string, text: string, } | { "type": "focus" } | { "type": "view_state", id: number, state: ViewState, } | { "type": "view_error", id: number, message: string, status?: number, };

export type ServerMessage = { "type": "rebuilt", analysis: Analysis, elapsedMs?: number, } | { "type": "analysing", since: number, } | { "type": "checked", id: number, analysis: Analysis, } | { "type": "progress", task: string, board: string, message: string, stage?: string, done?: number, total?: number, unit?: string, unitDone?: number, unitTotal?: number, } | { "type": "cancelled", task: string, board: string, message: string, } | { "type": "view", id: number, change?: ViewChange, } | { "type": "view_picture", id: number, } | { "type": "pcb_live", live: PcbLive, } | { "type": "outside", progress: OutsideProgress, };
