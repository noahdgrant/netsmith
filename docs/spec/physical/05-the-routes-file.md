# P5 The routes file and the caches

Status: draft for the owner's review, 2026-12-22 (see P1).

## 1. What they are

- **The routes file** holds copper someone decided: imported from KiCad, drawn by hand in the editor, or added with the routes commands. It is `<stem>.routes.toml` beside the source, committed, optional, and written only by tools on a person's command.
- **The caches** hold what a stage made, so that a later command or session need not make it again. They are in `.netsmith/` in the project's folder and are never committed (ADR 0138).

The routes file and the layout file stay two files: a change of copper is reviewed apart from a move. **Open:** question 22.

## 2. Format of the routes file

```toml
version = 2

# One record for each net of a board, keyed by the board's name and the net's name.
[Node.nets.VCC]
pads = "273e3844dab94584"   # a hash of the net's pads when the record was written
lock = true                 # the router adds no copper to this net
tracks = [
  { layer = "top", width = 0.15, from = [5.25, 2.8], to = [8.6, 2.8] },
  { layer = "top", width = 0.15, from = [8.6, 2.8], mid = [9.1, 3.0], to = [9.3, 3.5] },
  { layer = "bottom", width = 0.4, from = [2.0, 5.0], to = [6.0, 5.0], lock = true },
]
vias = [
  { at = [6.0, 5.0], diameter = 0.45, drill = 0.2 },
  { at = [9.3, 3.5], diameter = 0.3, drill = 0.15, layers = ["top", "inner1"] },
]

[[Node.nets.GND.zones]]
layers = ["top"]
priority = 1
clearance = 0.2
min_width = 0.2
pads = "solid"
thermal_gap = 0.5
spoke_width = 0.5
islands = "remove"
outline = [[1.0, 1.0], [11.0, 1.0], [11.0, 7.0], [1.0, 7.0]]
```

## 3. Rules of the routes file

### 3.1 Keys and numbers

1. **A record is keyed by the board's name and the net's name.** `pads` is a hash of the net's pads: each pad's part by its path, its number, its centre to 1 nm and its copper layers.
2. **Places are in the board's frame (P1 §3), in mm, written to 0.000001.** Layers are spelled as P1 §3.5 spells them. Each shape is on a line of its own, so one changed shape is one changed line.
3. **A track is straight from `from` to `to`, or an arc through `mid`.** A via is through unless `layers` names the two layers it ends on. A zone is copper filled inside its outline, less its holes, on its layers, with the settings that change the fill.
4. **An unknown key, or a shape wrong in itself** (a width of zero, a drill as wide as its via, a track on a plane) **is an error** that names the line.

### 3.2 What a record does

1. **The routes file's copper goes on the placed board before the router runs.** The router keeps it as copper of its net, never moves or removes it, and routes only the connections it leaves.
2. **`lock = true` on a record** says the net's copper is the file's alone: the router adds nothing to it. **On a shape,** it says the shape is a person's, and no command or drag moves or deletes it without unlocking it.
3. **A zone's `priority` is the board's own,** in one order with the board's planes and pours (P3 §4.5): the higher has the area, as in KiCad. The file writes what the board has, and the KiCad export and import write and read the same number (P8), so a round trip changes none (#1766).
4. **A zone of the net of a plane or pour** replaces it on that layer, or, with `patch = true`, changes it only inside its outline.

### 3.3 Stale records

1. **A record whose pads moved keeps its copper** and is a warning: each track end or via that now reaches nothing of its net is named, by the nearest pad. The person decides whether to keep, delete or route it again.
2. **A record for a net the board no longer has** is a note and is not drawn. The next tool write leaves it out.
3. **A record on a renamed net** follows the rule of P4 §4.3.2: carried when the net's pads are exactly the pads a stale record names, else stale.

### 3.4 Writers

1. **The routes commands, the editor and the KiCad import** read and write the file with one piece of code, which keeps what it does not change and writes in name order.
2. **Every edit passes the rule of every change:** an added or moved shape that brings an error of the design rules check the board did not have is refused, and the file is left as it was.
3. **No stage writes it:** not the router, not `board fab`.

## 4. The caches

| Cache | Holds | Written by | Read by |
|---|---|---|---|
| `.netsmith/placed/<stem>.<board>.toml` | The placed board's poses, and the seed that placed it | Every run that places | Commands that need a placed board, instead of placing again; the next placement, as its start |
| `.netsmith/routes/<stem>.<board>.toml` | The router's copper, net by net, with each net's pad hash | Every route that ran to its end | The editor; a later route, to carry what a change left alone; `board fab --reuse-routes` |

1. **A cache is keyed by what made it:** netsmith's version, a hash of the inputs (the design, the physical file, the layout file, the routes file's copper, the rules) and the budgets. A cache whose key does not match is not used, and the reason is said.
2. **A cache never changes a result.** A run that reads a cache gives the bytes it would give without it. The one exception is `board fab --reuse-routes`, which a person asks for, and which a release and an order refuse.
3. **A route that stopped short is not cached.** It is no board to start from.
4. **`.netsmith/` ignores itself** with a `.gitignore` of its own, written with the first file.

**Open:** whether ADR 0138 and the router's ADR 0133 are accepted as they are or rewritten with these rules and the contracts of P7 (question 23).

### Errors

| Error | Example | Message |
|---|---|---|
| A track on a plane | `layer = "inner1"` where inner1 is GND's plane | `` main.routes.toml:12: inner1 is a plane of GND; a track goes on a signal layer `` |
| An edit that adds a fault | `routes add-track` across another net | `` refused: the track shorts VCC to GND at (8.6, 2.8); the file is unchanged `` |
| Two zones of two nets, one priority | both `priority = 1`, outlines overlap | `` main.routes.toml: zones of VCC (line 20) and GND (line 31) overlap at one priority; give one a higher priority `` |
| A stale cache | another netsmith version | (a note: `` the kept copper is of netsmith 0.41; routing again ``) |

## 5. Changes from today

| Today | In the reset | Why |
|---|---|---|
| Zone priorities lifted by one on export and guessed on import | The board's own priorities, one order with planes and pours | #1766 |
| `routes import` rewrites the layout file's entries and drops label keys | It writes only the parts whose pose changed (P8) | #1763 |
| ADR 0030 drops a stale route, the guide keeps it | Kept, with a warning that names each open end | One rule, the built one (#1328) |
| 17 commands repeat the placer | A placed-board cache | One placement, read by every command |
| `version = 1` | `version = 2` | A zone's priority now means the board's own, so a file of version 1 is read once with its priorities moved into the board's order |
