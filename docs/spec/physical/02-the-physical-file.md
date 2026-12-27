# P2 The physical file

Status: accepted by the owner, 2026-12-27; not built yet (issues #1906, #1910, #1911). Drafted 2026-12-22 (see P1).

## 1. What it is

The physical file states what the product requires of a board and the circuit does not: the case and its outline, openings and holes, areas where nothing may go or nothing may be tall, where some parts must be, how far some parts must be from others, which face parts are on, the panel, and the waivers a person decided. It holds requirements, never solutions: where a part ended up is the layout file's (P4).

It is `<stem>.physical.nsm` beside the source `<stem>.nsm`, and holds one `physical for Board { ... }` block for each board of that source that has physical requirements (ADR 0048). The case and the circuit are reviewed by different people, so they are different files.

## 2. Syntax

```nsm
physical for Board {
    case SnapCase                                       // the case: an enclosure definition
    .slot: Cutout { .x &= 3mm; .y &= 60mm; .width &= 5mm; .height &= 3mm }
    .hole1: MountingHole { .package &= "M3" }           // a part with no net
    .rib: HeightLimit { .x &= 22mm; .y &= 0mm; .width &= 30mm; .height &= 16mm
        .side &= Side::Top; .max_height &= 3mm }
    .under_antenna: Keepout { .x &= 30mm; .y &= 0mm; .width &= 14mm; .height &= 8mm
        .layers &= Layer::{Top, Bottom}; .forbid &= Forbid::{Copper, Parts} }

    .hole1.place.x &= 4mm +/- 0.05mm                    // a window: a requirement
    .usb.place.left &= -0.5mm +/- 0.05mm                // a window past the edge: an overhang
    .usb.place.turn &= 180deg
    .usb.place.side &= Side::Top
    .radio.row_b.place.x - .radio.row_a.place.x == 22.86mm +/- 0.05mm   // a relation
    distance(.antenna, .radio.ant) <= 8mm               // a distance: hard
    distance(BuckIc, Crystal) >= 10mm soft              // a distance: soft
    .supply.place.side &= Side::Bottom                  // a module's face: all its parts
    row .pads along x pitch 2.54mm +/- 0.05mm           // a group on a pitch
    .panel: VCutPanel { .columns &= 3; .rows &= 2; .rail &= 5mm }
    accept .reg.ic.input_cap "the case puts Cin 3 mm out; ripple measured at 12 mV"
}

enclosure SnapCase {
    .outline: Outline { .width &= 44mm; .height &= 72mm; .corner_radius &= 1.5mm }
    .shell: CaseModel { .file &= "case/snap.step"; .z &= -1.6mm; .rx &= 180deg }
}
```

## 3. An example

```nsm
//! The sensor board in its case (drawing SC-3 rev B). The case is shared with the display
//! board, so it is an enclosure definition in src/sensor_case.physical.nsm.

import src::sensor_case::SensorCase
import std::parts::mechanical::Fiducial
import std::parts::regulator::BuckIc
import std::parts::passive::Crystal

physical for EnclosureSensor {
    case SensorCase                         // outline, strap slot, four holes, the lid's rib

    // Two fiducials, near opposite corners: the board house asks 3.35 mm from the edge.
    .fid1: Fiducial
    .fid2: Fiducial
    .fid1.place.x &= 12mm +/- 1mm
    .fid1.place.y &= 4mm +/- 0.5mm
    .fid2.place.x &= 78mm +/- 1mm
    .fid2.place.y &= 58mm +/- 0.5mm

    // SC-3 slot A: the plug sticks 8 mm out of the left edge, centred along it, pins outward.
    .plug.place.left &= -8mm +/- 0.1mm
    .plug.place.y &= .outline.height / 2 +/- 0.5mm
    .plug.place.turn &= 180deg
    .plug.place.side &= Side::Top

    // The radio carrier's datasheet: two socket rows 0.9 inch apart, on one line.
    .radio.row_b.place.x - .radio.row_a.place.x == 22.86mm +/- 0.05mm
    .radio.row_b.place.y - .radio.row_a.place.y == 0mm +/- 0.05mm

    // The antenna's feed is short; the regulator's field stays off the crystal.
    distance(.coax, .radio.ant) <= 8mm
    distance(BuckIc, Crystal) >= 10mm

    // Lights on the back; the LED under the light pipe is a part of its own, on the front.
    .lights.place.side &= Side::Bottom
    .pipe_led.place.side &= Side::Top

    // The test pads: a row of twelve on the front, near the bottom edge.
    .pads.place.side &= Side::Top
    .pads[0].place.y >= .outline.height - 8mm
    row .pads along x pitch 2.54mm +/- 0.05mm
}
```

## 4. Rules

### 4.1 The file

1. **A physical file is found by the stem of its source,** as the lock and the layout file are. It is not a module: no file imports from it, and the board's source does not name it. Its imports resolve as any file's (page 13). The built-in physical types (4.2) need no import.
2. **`physical for Board` names a board of its source.** Two blocks for one board, or a block for a board the source lacks, are errors.
3. **A statement reaches any part or module of the board by its path,** at any depth, and only reads it (ADR 0048 decision 4). It may state a requirement about the part; it changes nothing the circuit means. A narrowing of a circuit member (`.r1.resistance`) is an error that names the circuit source.
4. **The order of statements never matters** (page 04 §4.7).

### 4.2 The case

1. **A board names at most one enclosure definition with `case Name`.** The definition holds what a case fixes: the outline, cutouts, holes, fiducials, labels, keepouts, height limits and case models, and statements about them. Its members become the board's under the names it gives them, so `.outline` is the board's outline whether it is written in the block or in the definition (ADR 0132). A name both declare is declared twice.
2. **An enclosure definition is written in a physical file,** or in a file of its own that holds only enclosure definitions. It holds no `case` line. **Open:** the form and its spelling (question 1).
3. **The built-in physical types** are `Outline`, `Cutout`, `Keepout`, `HeightLimit` and `CaseModel`. The tools read them, so they are built in (page 12's rule), and a member of one may be declared only in a physical file or an enclosure definition.
4. **`Outline`** is `.width`, `.height` and `.corner_radius ?= 0mm`, or a polygon. A board has at most one. With none, the placer sizes the board to its parts. **Open:** the polygon's spelling (question 7).
5. **`Cutout`** is a hole through the board inside the outline: `.x`, `.y` (its top left corner), `.width`, `.height`, `.corner_radius`, or a polygon.
6. **A hole, a fiducial, a label or a logo is a part** (`PartKind::MountingHole`, `PlatedHole`, `Fiducial`, `Label`, `Logo`), declared in the physical file and placed by a requirement or by the placer. A part declared here joins no net. A hole that is on a net is a part of the circuit, and the physical file places it. **Open:** question 2.
7. **`CaseModel`** names a STEP file the board is drawn in and checked against, never a source of the board's shape (ADR 0109).

### 4.3 Keepouts and height limits

1. **A keepout is whole in the physical file:** its place and its size. The layout file holds no keepout (P4). A keepout the editor draws is appended here.
2. **`Keepout`** is an area (the fields of a `Cutout`), `.layers`, a set of copper layers, and `.forbid`, a set of `Forbid::{Tracks, Vias, Copper, Parts}`. What it does not forbid is allowed.
3. **`HeightLimit`** is an area, a `.side` and a `.max_height`: on that face, no body over the area stands taller than the limit, measured from the face, with a part's standoff and the far face's pin protrusion counted (P3). A part whose height is not given is reported by name under a limit, never taken as zero.
4. **A part's own keepouts** come from its layout guidelines (P3), in the part's frame. **Open:** whether keepouts and height limits are one type or two, and the spelling of `.forbid` (question 6).

### 4.4 Placement windows

1. **Every part and every module has a built-in `.place`,** read and narrowed only in a physical file. Its fields are `.x`, `.y` (the body's centre), `.left`, `.right`, `.top`, `.bottom` (the body's edges after the turn), all `Length`; `.turn`, an `Angle`; and `.side`, a `Side`. The board's own `.place` has `.side` only. **Open:** the names `.turn` (question 4) and `.side` and `Side` (question 5), and the angle type (question 3).
2. **A requirement on a length always has a window.** A single value (`.x &= 46mm`) is an error: a drawing gives a tolerance, and a part fixed exactly is locked in the layout file (the audit's question 1, answer (b)). A relation between two parts (`.b.place.x - .a.place.x == 22.86mm +/- 0.05mm`) needs a window too. `.turn` and `.side` are exact values, a set or a range of them.
3. **A module's requirement is a requirement on each of its parts:** a module's `.left >= 20mm` keeps every part's body right of 20 mm, and its `.side` puts every part on that face. A part's own requirement narrows the module's; one that cannot hold with it (a part on the other face) is a contradiction that names both lines. A module with one part on the other face states its faces part by part.
4. **A window wholly past an edge of the outline** on `.left`, `.right`, `.top` or `.bottom` says the part overhangs that edge. Any other part's courtyard past the edge is an error.
5. **The requirements are hard.** The placer meets them or refuses before any copper, naming the line, and the lines that conflict where it can prove it. `fab` refuses a board that does not meet one; `constraints = "warn"` makes that a warning.
6. **`row G along x pitch P`** holds the members of the group `G`, in index order, each at the pitch from the one before, along `x` or `y`, on one line. **Open:** question 9.

### 4.5 Distance

1. **`distance(A, B) >= D` or `distance(A, B) <= D`** is the one distance requirement, with `D` a length, followed by nothing (hard) or `soft`. **Open:** question 8.
2. **An end is a path to a part, a module or a pin, or a type.** A type reaches every part of that type or providing it, at any depth. `<=` takes two paths; `>=` takes any ends and holds for every pair. Two ends that reach no pair are a note.
3. **The measure follows the ends:** between parts or modules, courtyard to courtyard in the board's plane, whatever faces they are on; with a pin at one end, pad centre to pad centre, from the nearest pad.
4. **Hard** is kept by the placer as a wall and refused by `fab` as any requirement is. **Soft** is pulled toward by the placer and reported by `fab` as a guideline: a warning, an error with `guidelines = "error"`.

### 4.6 The panel

1. **A board's panel is a member of its physical file,** `.panel: VCutPanel { ... }`: the cells, the rails and the cuts are board-house geometry and name no net. **Open:** question 10.
2. **The panel is named by its `.name`,** a `Text` that may be left out (`.name &= "LedPanel"`): the folder `fab` writes the panel's files to and what `--board` selects. A panel with no `.name` is named after its board, followed by `Panel` (`LedTilePanel`).
3. **The panel is frozen** (owner decision 5). The form above is the target. Until an order needs it, today's `panel` definition stays as built and gets no new work.

### 4.7 Waivers

1. **A waiver is a person's decision, so it is in the physical file** (the audit's question 3, answer (b)). It always gives a reason, as text.
2. **A guideline of a part's layout block** (P3) is waived with `accept PATH.NAME "REASON"`, as a check is accepted (page 09).
3. **A finding of the design rules check of a part's own footprint** is waived with `accept rule RULE on PATH pads "2", "3" "REASON"`. A finding with a track, a via, an area, the edge or another part in it is the board's and is never waived; a courtyard overlap that a person accepts names both parts (`on .mcu, .c16`).
4. **A waiver that waives nothing is an error.** **Open:** the spelling (question 11).

### Errors

| Error | Example | Message |
|---|---|---|
| An exact length | `.hole1.place.x &= 46mm` | `` a requirement needs the drawing's tolerance (46mm +/- ...); to fix `hole1` exactly, lock it: netsmith layout set hole1 --lock `` |
| A circuit member narrowed | `.r1.resistance &= 1kohm` | `` the physical file states requirements on where parts go; `.r1.resistance` belongs in main.nsm `` |
| A part-level fact here | `.plug.height &= 9.2mm` | `` `.height` is the part's own fact: state it in the part or narrow it in main.nsm `` |
| Two enclosures | `case A` and `case B` | `` a board names one enclosure; `case A` (line 2) and `case B` (line 3) `` |
| A net on a physical part | `.hole1.p ~ .gnd` | `` a part of the physical file joins no net; declare the hole in main.nsm and place it here `` |
| Windows that cannot hold | `.j.place.y >= 12mm` and `<= 3mm` | `` the requirements on `j.place.y` cannot all hold: at least 12mm (line 3) and at most 3mm (line 4) `` |
| A `<=` distance to a type | `distance(.ant, Crystal) <= 5mm` | `` `<=` needs one thing at each end; name the crystal's path `` |
| A waiver with nothing to waive | `accept .reg.ic.input_cap` met | `` `.reg.ic.input_cap` is met; remove the waiver `` |

## 5. What is not here

- **A part's height, standoff, pin protrusion and turn step, and its datasheet guidelines.** They are the part's facts (P3).
- **A net's widths, clearance, impedance, pairs, class and layer.** The circuit's checks read them, so they are in the circuit (the audit's question 4, answer (a); P3).
- **A module's own requirements and layout** (P6).

## 6. Changes from today's physical file

| Today | In the reset | Why |
|---|---|---|
| `case { }`, `case Name` and `enclosure` | `case Name` and the enclosure definition; the board's own additions in its block | One form for the case |
| `.place.x &= 46mm`, exact | A window; an exact place is a lock | One way to fix a part; ends #1764 |
| `.height`, `.pin_protrusion`, `.standoff`, `.place.turn_step` per board | In the part (P3) | A part's facts have one home |
| `within`, `keep between`, `soft margin`, `.routing_margin` | `distance(A, B)` with a strength | One statement for one job |
| `route one_layer` | On the net, in the circuit (P3) | The audit's question 4 |
| `.rotation`, `"top"`/`"bottom"` | `.turn` (an `Angle`), `Side::Top` | One name for the turn; a fixed set is an enum (page 01) |
| `Keepout .max_height` | `HeightLimit` | A height limit allows parts |
| `waive.*` in the layout file | `accept` in the physical file | A waiver is a person's decision |
| Keepout and cutout places in the layout file | Whole in the physical file | One object, one file |
| `anchor`, a module's `physical "file"`, `.silk`, `defaults { }` | Cut; a module's physical file is reshaped in P6; a part's label in the layout file (P4) | No use |
| `panel P { .cell: Board ... }` in the circuit | `.panel` in the physical file, frozen | It names no net |
