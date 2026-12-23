# P8 KiCad import and export

Status: draft for the owner's review, 2026-12-22 (see P1).

## 1. What this page is

netsmith works fully without KiCad (owner decision 1): it builds, places, routes, checks and fabs a board with no KiCad installed (ADR 0097). It exchanges with KiCad at one edge: it exports a board for a person to look at or change in KiCad, and imports what they changed. This page says what the edge writes and reads, and what must survive a round trip.

## 2. Export

1. **netsmith writes `.kicad_sch`, `.kicad_pcb` and `.kicad_pro` from the model** (a `Routed` board, or a `Placed` board with no copper). Nothing of the model is read back from them.
2. **Every footprint carries a hidden `netsmith_path` property,** its part's path, so an import finds the part whatever designator KiCad gives it.
3. **Every item is written as the model has it:** each part's pose, lock and label; each track, arc and via (blind ones too); each area on a net (planes, pours, zones) at the model's own priority (P5 §3.2.3), with its settings; each net by its name.
4. **A part's own keepout is a rule area inside its footprint,** so its owner is in the file and the design rules check does not flag the footprint against its own keepout (#1745).
5. **A board exported with no copper says it is not for fabrication,** in its title block and in a text on the board.
6. **The files pass KiCad's ERC and DRC** where netsmith's own checks pass. A test witness (`kicad-cli`, in a test-support crate) holds this in CI; no command needs KiCad.

## 3. Import

1. **One reader of `.kicad_pcb`** serves every import, the ports' parity tools and the tests.
2. **A footprint is the part its `netsmith_path` names,** else the part the port's parts file (`reference/parts.toml`) pairs it with. A footprint with neither is reported and left out.
3. **A pose is imported only when it differs from the board's** (by more than 1 nm, or another turn or face): it becomes the part's layout entry, keeping the entry's lock unless KiCad's own lock changed. A part KiCad did not move is not written (#1763). KiCad's lock is the entry's `lock`.
4. **A label is imported only when KiCad moved the designator text:** it becomes the entry's `label = { at, turn }`. Other keys of the layout file are kept as they are.
5. **Copper becomes the routes file's records:** tracks, arcs, vias and zones, each on the net its pads are on, with each zone's priority as KiCad has it. A KiCad net is the design's net that most of its pads are on, and the import says each pad it could not pair.
6. **An import never writes a source:** not the circuit, not the physical file. Requirements are never guessed from a KiCad board. (`dxf import` and `case import` print source for a person to paste.)
7. **A footprint file** (`.kicad_mod`) is imported into `footprints/<package>.kicad_mod`, its pads named as the part's pin table names them (page 13 §4.6).

## 4. What survives a round trip

**A board exported and imported with no edit in KiCad changes no byte of the layout file or the routes file.** CI holds this on every port that keeps a reference copy, not only on `led`.

| Item | Export | Import | Lost today |
|---|---|---|---|
| A part's place, turn, face | `at`, KiCad's angle, the back layer | The same, exactly | Turns rewritten as KiCad has them (#1763) |
| A part's lock | KiCad's footprint lock | `lock` | Locks added on import |
| A part's label | The reference text's place and turn | `label` | Label keys dropped (#1763) |
| A part's identity | `netsmith_path` | The part by its path | |
| Designators | From the pick lock | Not read: KiCad's renumbering changes nothing | |
| Tracks, arcs, vias, blind vias | As the model has them | Records of the routes file | |
| Zones and their priority | At the model's priority | At KiCad's priority, which is the model's | Priorities lowered by one (#1766) |
| A part's keepout | A rule area in its footprint | Not imported: it is the part's fact (P3) | Owner lost (#1745) |
| Planes and pours | Zones at their priority | Not imported as zones when they are the board's own areas | |

## 5. What is not here

- **The Altium and Eagle footprint readers** are frozen (owner decision 2): they compile and keep their tests, and they are reworked onto this page's import when they are needed.
- **A schematic import.** A KiCad schematic is ported into `.nsm` by a person or an agent (the port skill), with its nets proved; it is not an import command.
- **KiCad library bytes.** netsmith generates its footprints and draws its symbols, and redistributes no KiCad library file. What `--portable` and the 3D models copy is left to the 3D rework (owner decision 5).

### Errors

| Error | Example | Message |
|---|---|---|
| A footprint with no part | no `netsmith_path`, no parts file row | (a note: `` R14 at (12.0, 8.5) is no part of the design: not imported ``) |
| A pad with no net of the design | a pad on KiCad's net `Net-(U1-PA0)` | (a warning: `` U1.12 is on KiCad's net Net-(U1-PA0), which pairs with no net of the design `` ) |
