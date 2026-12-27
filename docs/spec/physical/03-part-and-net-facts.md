# P3 What the circuit states for the physical side: part facts and net intent

Status: accepted by the owner, 2026-12-27; not built yet (issues #1906, #1910, #1911). Drafted 2026-12-22 (see P1).

## 1. What this page is

Some facts the placer, the router and the checks need belong to the circuit, not to the case:

- **a part's own facts:** how tall it is, how far it stands off the board, how far its pins come out of the far face, by what step it may turn, and what its datasheet says about the parts around it;
- **a net's routing requirements:** its widths, clearance, impedance, pairs, what it carries and whether it stays on one layer.

A part's facts hold in every board that uses it, so they are written once, in the part or its catalog row. A net's requirements are read by the circuit's checks, so they stay in the circuit (the audit's question 4, answer (a); ADR 0048's test). None of them is in the physical file.

## 2. Syntax

```nsm
part Bme280 {
    .height &= 0.93mm                                // the datasheet's package drawing
    // ... its pin table and order codes (page 07)
}

part RadioCarrier {
    .standoff &= 2.5mm                               // it sits on its pins with a gap under it
    .turn_step &= 45deg                              // the placer may try the eight turns
    layout "CARRIER-1 datasheet, 6 Antenna, p.9" {
        /// "Keep copper away from the antenna end."
        keepout antenna at 0mm, -4mm size 18mm, 4mm forbid copper
    }
}

board Node {
    .radio: RadioCarrier
    .radio.pin_protrusion &= 0.2mm                   // this board's pins are cut after soldering
    .clk: Pin
    .clk.carries &= Carries::Clock                   // a net's intent, declared on a pin
}
```

## 3. Part facts

### 3.1 The members

These are built-in members of every part (page 12's rule: what the tools read is built in). They join the list of page 12 §2.

| Member | Type | Default | Read by |
|---|---|---|---|
| `.height` | `Length` | not given | Height limits, the case-fit check, the 3D view: the body's top above the face it is on |
| `.standoff` | `Length` | `0mm` | The same: the body stands from the standoff up to `.height`. The gap under it is a height limit for parts on that face |
| `.pin_protrusion` | `Length` | not given | Height limits and the placer on the far face, for a part with through-hole pads |
| `.turn_step` | `Angle` | `90deg` | The placer: the step it may turn the part by from the turn it starts at |

1. **A fact is stated in the part, by its picked row, or on the instance in the circuit source.** A catalog or order-code column of the same name narrows it as any column does (page 08). A board narrows it on an instance when the board decides it (pins cut to a length): `.radio.pin_protrusion &= 0.2mm`. The physical file never states one (P2).
2. **A height or a protrusion that is not given is unknown, never zero.** A check that needs it says so by name, and a strict run makes that an error. It behaves as an `optional` member (page 04 §4.5).
3. **`.turn_step` is a part's own,** never a module's. A requirement on `.place.turn` (P2) still limits the turns, and a locked part keeps its own.

### 3.2 Datasheet layout guidelines

A datasheet's layout section ("the input capacitor close to VIN") is a fact of the part, written once in a `layout` block with its source (ADR 0030). Every board that uses the part gets it.

1. **`layout "SOURCE" { ... }`** gives the document and section. A part whose guidelines differ by package has `layout "SOURCE" for "PACKAGE" { ... }` for that package. A block is only in a part.
2. **Its statements name the part's own pins,** and find the board's parts from their nets, so the part names no other part and no net:
   - `near NAME SELECTOR to .pin [within LENGTH]`;
   - `away NAME SELECTOR from .pin beyond LENGTH`;
   - `loop NAME bridging .a .b [within LENGTH]`;
   - `keepout NAME at X, Y size W, H [forbid ...]`, in the part's frame;
   - `edge NAME .pin [within LENGTH]`;
   - `vias NAME .pin N`;
   - `route NAME .pin [width LENGTH] [length LENGTH]`.

   A selector is `on .pin [Type]` or `bridging .a .b [Type]`, with a type in place of today's kind word.
3. **A guideline is a finding, never an error of `build`:** the placer and the router work toward it, and `fab` reports one the board does not meet as a warning, an error with `guidelines = "error"`. A person waives one in the physical file with `accept` (P2 §4.7).
4. **`layout "MPN" for G` is cut.** A catalog row's guidelines go in its part.

**Open:** the block's spelling in the reset grammar (question 12). `kelvin` is cut (question 13): no part or example stated it.

## 4. Net intent

1. **A net's routing requirements are in the circuit,** on the pins and interfaces it joins, as they are today:
   - its least width, `Rail.min_track`, and its least clearance (the _Net class_);
   - its impedance (`TrackImpedance`) and its pairs (`DiffPair`);
   - its current, which gives a width by IPC-2221 when nothing states one.
2. **What a net carries is declared, never guessed from its name** (needs §3 requirement 3). A pin has a built-in `.carries`, a `Carries` that defaults to `Carries::Signal`; a net carries the strongest of its pins' (`Rf` over `Clock` over `Power` over `Signal`). A crystal's pins carry `Clock`, an antenna's `Rf`, a rail's `Power`. The router orders and spaces nets by it, and no code tests a net's name. **Open:** question 14.
3. **A net that must stay on one layer** says so on a pin of it, `.ant.one_layer &= true` (today's `route one_layer`). **Open:** question 14.
4. **Decoupling pairs and a power stage's loop are declared in std,** with the layout guidelines of 3.2 (`near ... bridging`, `loop`), and the reports read those declarations. **Open:** questions 15 and 16.
5. **Areas on nets:** a plane or a pour that covers a layer is the board's, in the circuit, as an area on a net; the process says only what the board house can make (the audit's question 12). A local area of copper is a zone of the routes file (P5; ADR 0153, question 17).

## Errors

| Error | Example | Message |
|---|---|---|
| A part fact declared | `.height: Length` in a part | `` every part has `.height`; narrow it, do not declare it `` |
| A guideline with no source | `layout { near ... }` | `` a layout block names its document: layout "DOC, section, page" { ... } `` |
| A selector's kind word | `on .fb kind resistor` | `` name a type: on .fb Resistor `` |
| A guideline in a module | `layout "..." { }` in a module | `` a layout block is a part's datasheet; a module states its own placement in its physical file (P6) `` |

## 5. Changes from today

| Today | In the reset | Why |
|---|---|---|
| `.height` in the physical file, the circuit and the catalog | In the part or its row; narrowed in the circuit | One home |
| `.pin_protrusion`, `.standoff`, `.place.turn_step` in the physical file | Built-in members of the part | A part's facts go with the part |
| `kind resistor` in a selector | A type | Types, not words (page 12) |
| Clock nets found by name (`clk`, `xtal`), power by `POWER_CURRENT = 0.1 A` | `.carries`, declared | Requirement 3 of the needs |
| `route one_layer` in the physical file | `.one_layer` on a pin | The audit's question 4 |
| `layout "MPN" for G` | Cut | No use |
