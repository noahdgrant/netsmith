# P7 The stages: place, route, fab

Status: draft for the owner's review, 2026-12-22 (see P1).

## 1. What this page is

What each stage of the physical side takes, gives and promises, and the model they share: the staged board, one encoding of a place, one layer id, one connectivity model, and budgets that count work. A stage is free in how it works; it is held to its contract.

## 2. The staged board

| Type | Holds | It is valid when |
|---|---|---|
| `Designed` | The solved design's parts with their footprints and facts (P3), the nets with their intent (P3 §4), the outline, cutouts, holes, keepouts and height limits (P2), the areas on nets, the process | The design solved and every part has a footprint |
| `Placed` | A `Designed` board and a pose for every part | No hard fault: no overlap, nothing outside the outline but a declared overhang, every requirement and lock met |
| `Routed` | A `Placed` board and copper (tracks, vias, filled areas), each item on its net | The design rules check finds no error; the connections it leaves are listed |

1. **Each type is the one before with more filled in.** A field of a later stage does not exist on an earlier type, so no code reads a pose of a board that was not placed.
2. **The layout file is an edit applied to a `Placed` board, and the routes file one applied to a `Routed` board** (P4, P5).
3. **The fab package is not a model.** Gerbers, drill, bill of materials, placement file and the KiCad files are written from a `Routed` board.
4. **KiCad's file is never the way one stage hands a board to the next,** and no query of the model goes through printed KiCad text (P8).

## 3. The contracts

| Stage | Takes | Gives | Promises |
|---|---|---|---|
| **place** | A `Designed` board, the layout file, the placer's budget | A `Placed` board, or a refusal | The same inputs give the same board on any machine. A locked part does not move. Every entry is an obstacle (P4 §4.2). A refusal comes before any copper and names the requirement or the entry it cannot meet, and the lines that conflict where it can prove them |
| **route** | A `Placed` board, the routes file's copper, the kept copper when asked, a work budget | A `Routed` board and the connections it left | Never an error of the design rules check. The same inputs and budget give the same copper on any machine. The routes file's copper is kept as it is, and a locked net gets nothing |
| **fab** | A `Routed` board, the sourcing (the pick lock and the catalogs) | The package, or every refusal at once | Never an orderable package for a board that fails the design rules check, is not fully connected, breaks a hard requirement, or has a fitted part with no `.mpn` |

1. **Every answer has a cause.** A refusal or a finding leads to a line of a source (a requirement, a lock, a narrowing), a circuit quantity (a current, a voltage, an impedance) or a catalog row, and says what to change.
2. **One findings policy, applied once.** Each finding has a kind: an error of the board house (always an error), a requirement (an error; `constraints = "warn"` makes it a warning), a guideline (a warning; `guidelines = "error"` or a strict run makes it an error), a note. `fab` is a list of named steps (check, solve, design, place, route, fill, design rules check, measure, write), and the policy is applied to all their findings at the end of the steps that ran.
3. **A refusal stops the steps after it,** and `fab` gives every finding of the steps that ran.

## 4. One place, one layer

1. **A pose is a place, a turn and a face.** The model holds a place as whole nanometres in the board's frame and a turn as whole millionths of a degree, so that every machine computes the same place and the files write it exactly (P4 §4.1).
2. **Nothing is rounded between stages.** A file writes the model's number; a printed message may round, and says the unit.
3. **A copper layer has one id,** counted from the top face down. Files spell it `top`, `inner1` ... `innerN`, `bottom` (P1 §3.5), and only the KiCad edge (P8) knows KiCad's names. A face (`Side`) is not a layer: a part's face says which outer layer its pads are on.
4. **One clearance resolver** answers what space two items need, from the process, the nets' intent and the areas (P9 §4.5); the placer, the router, the fill and the design rules check all ask it.

## 5. One connectivity model

1. **One model, built from a `Routed` board** (or incrementally while routing), answers every question of what copper is joined and what flows through it. It lives beside the copper geometry, below the board model, the router and fab.
2. **Its nodes** are each pad, via, track and region of filled copper, by layer, with exact shapes.
3. **One join rule:** two items of one net join where their exact shapes overlap by more than the design rules check's join length, as KiCad joins them. Boxes only find the candidates. **Open:** question 28.
4. **An area joins through its fill,** the copper the Gerbers get, not its outline. **Open:** question 29.
5. **Its answers:** the pieces of each net, the connections left, copper that reaches nothing, whether a pad reaches an area, and a nodal network for current through tracks, vias and fills.
6. **Its readers:** the router's start and end, the design rules check's unconnected items and `fab`'s unrouted list (one list), the current checks of tracks and vias, the voltage a track drops, a net's resistance and length, a thermal relief's spokes, and the editor.
7. **A measurement it cannot make says so** ("not measured: a zone cuts the net"), and is never left out in silence. **Open:** question 30.

## 6. Budgets count work

1. **The placer, the router and the fill stop on counts, never on a clock** (owner decision 3; needs §3 requirement 1). The placer counts its moves and the poses it tries a part at (`place_budget`, ADR 0152); the router counts the states its searches take (`route_budget`, ADR 0151).
2. **The same inputs and budgets give the same bytes,** on any machine, with any number of threads.
3. **A route that spends its budget** gives the `Routed` board with the connections it left, which `fab` refuses as not connected.
4. **A wall clock is only a hang guard,** of an hour by default, the same for every stage: five times what a debug build takes to spend the router's default budget, so a slow machine does not meet it. A stage that reaches it gives no board: it stops with an error that says it hung, and a cache keeps nothing of it.
5. **The budgets are in `netsmith.toml`,** with defaults, and a run may raise them: `route_budget` (2 billion) and `place_budget` (30 million). **Open:** the fill's budget.

## 7. Checks over the routed board

1. **A circuit rule that reads copper is a std check** over measurement functions of the connectivity model (a net's length, the resistance between two pads, a loop's length, the copper on a node), evaluated on the `Routed` board. Rust holds the measurements, std the rules. **Open:** which reports move, and when (questions 15 and 16).

### Errors

| Error | Example | Message |
|---|---|---|
| A placement refused | two windows that cannot both hold on the outline | `` placing Node: `usb` (main.physical.nsm:12) and `hole2` (line 9) both need x 2mm..4mm at the top edge; no place meets both `` |
| A route left short | the budget spent | `` Node: 3 connections left after the router's budget (route_work 2,000,000): GND U1.4–C3.2, ... ; raise route_work or see routing-report.json `` |
| A hang | a stage past the guard | `` the placer hung: 60 min with no end; this is a fault of the placer, not a result: please report it with the board `` |
| fab on an open board | connections left | `` not orderable: 3 connections are not routed (listed above) `` |
