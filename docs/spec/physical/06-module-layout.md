# P6 A module's layout: the module frame and group placement

Status: draft for the owner's review, 2026-12-22 (see P1). **Specified now and built later,** after regeneration (bet D) works (owner decision 4). Until then, a file or a key of this page is an error that says module layouts are not built yet.

## 1. What it is

Bet F is a reusable module with its proven interface **and its layout**. A radio front end, a buck stage or a USB input is laid out once, reviewed once, and placed on every board that uses it as one group, in the arrangement its author kept, with the copper inside it if the author kept that too.

This page gives three things:

- **the module frame:** where a module's own placement is measured from;
- **the module's files:** its layout, its copper and its own requirements, beside its source;
- **group placement:** how a board places an instance as one group, and what its layout file then keys.

The layout file's keys of P4 are designed so that this page adds to them and changes none.

On this page a **group** is an instance placed as one body, as the needs document says ("a group move in the annealer"); it is not a group of members of page 02. The glossary needs an entry for it when the page is accepted.

## 2. Format

A module `Radio` in `src/radio.nsm` has, beside it:

```toml
# src/radio.pcb.toml: the module's layout, in its own frame
version = 2

[Radio.parts.ic]
at = [0.0, 0.0]
turn = 0

[Radio.parts.balun]
at = [4.2, 0.0]
turn = 90

[Radio.parts."decoupling[0]"]
at = [-1.6, 1.4]
```

```nsm
// src/radio.physical.nsm: what the module itself requires, in its own frame
physical for Radio {
    .balun.place.y - .ic.place.y == 0mm +/- 0.1mm
    distance(.balun, .ic.rf) <= 3mm
    .place.side &= Side::Top                  // every part on the face the instance is on
}
```

And the board's layout file places the instance as one group:

```toml
# src/main.pcb.toml
[Node.modules.radio]          # the instance `.radio`, placed as one group
at = [30.0, 12.0]             # where the module frame's origin is, in the board's frame
turn = 90
side = "top"
lock = true
```

## 3. Rules

### 3.1 The module frame

1. **A module's frame** has its origin where the module's layout file puts `[0, 0]`, x right, y down, as seen from above with the module on the top face and not turned. **Open:** question 25.
2. **A pose inside the module** is measured in the module frame, as a board's pose is in the board's frame (P1 §3): the footprint's origin in the layout file, the body in a requirement.
3. **An instance's pose** is the pose of its module frame in the board's frame: a place, a turn and a face. A part's pose on the board is its pose in the module, mirrored when the instance is on the bottom face, turned by the instance's turn, then moved by its place.

### 3.2 The module's files

1. **A module's layout** is the table `[ModuleName]` of the layout file beside the module's source, keyed by the paths of its parts inside it. It holds every part of the module or none: a layout of some parts is a layout of none, and a note says which are missing.
2. **A module's copper** is the table `[ModuleName]` of the routes file beside its source. It holds only nets whose every pad is a part inside the module; a net that leaves the module through its interface is the board's.
3. **A module's own requirements** are `physical for ModuleName { ... }` in the physical file beside its source: relations and distances between its parts, faces and turns, and keepouts in the module frame. It states no window in the board's frame, since a module has no outline. A board's physical file may only narrow them (ADR 0048, V1). **Open:** question 24.
4. **A sub-module with a layout is a group inside the group,** keyed under `[ModuleName.modules."path"]`.
5. **A module of a dependency** brings its files with it, read-only: a project never writes a dependency's file.
6. **The writers** are the tools, as for a board's files (P4 §4.4): a module's layout is captured from an instance on a board, or by placing the module alone.

### 3.3 Group placement

1. **An instance of a module that has a layout is placed as one group.** The placer moves it as one body: it turns it by 90 degrees at a time, mirrors it on the bottom face, keeps its arrangement, and places the other parts round it.
2. **The board's layout file keys a grouped instance once,** under `modules`, by its path. Its entry is a pose (`at`, `turn`, `side`) and a `lock`, with the rules of P4 §4.2. The instance's parts have no entries of their own.
3. **A requirement of the board on a part inside a grouped instance** holds the group's pose: `.radio.balun.place.left &= 2mm +/- 0.1mm` places the group so that the balun meets it, and fails if no pose of the group can.
4. **The module's copper is carried to each instance,** moved with the group. A net of it whose pads do not match the instance (a footprint changed) is stale, as a record of P5 §3.3 is.
5. **A board entry for a part inside a grouped instance** takes that part out of the group, which the rest keeps. **Open:** question 26.
6. **A generic member picked as a module** uses the layout of the module that was picked, so the layout follows the pick.

### 3.4 Regeneration

1. **Regenerating an instance** places the group again, with its arrangement kept: a new pose.
2. **Regenerating inside an instance** places the module's parts again, for that instance, as a proposal. Accepting it writes either the module's layout (every board that uses the module then changes) or entries in the board's layout file for those parts (which take them out of the group). The proposal says which.

### Errors

| Error | Example | Message |
|---|---|---|
| Not built yet | `[Node.modules.radio]` before F is built | `` main.pcb.toml:3: module layouts are not built yet (spec P6); place the parts one by one `` |
| A layout of some parts | `src/radio.pcb.toml` lacks `balun` | (a note: `` the layout of Radio does not place balun; Radio is placed part by part ``) |
| A board-frame window in a module | `.ic.place.x &= 3mm +/- 0.1mm` in `physical for Radio` | `` a module has no outline; state where Radio's parts stand to each other, and its place in the board's physical file `` |
| No pose of the group meets a requirement | `.radio.balun.place.left` and `.radio.ic.place.left` both fixed | `` no pose of the group `radio` puts balun at left 2mm and ic at left 9mm; they are 4.2 mm apart in Radio's layout `` |

## 4. What is built when

This page is the target of the design, so that the layout file's keys and the placer's group move are known before regeneration is rebuilt. Built first (P4): every part keyed by its full path, every entry an obstacle. Built after D works: the module frame, the module's files, the group move in the annealer, the `modules` table, and the carried copper.
