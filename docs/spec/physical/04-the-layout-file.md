# P4 The layout file

Status: draft for the owner's review, 2026-12-22 (see P1).

## 1. What it is

The layout file holds the poses of a board's parts that someone kept: where each stands, how it is turned, on which face, whether it is locked, where its designator's text goes, and the seed of the placer for the rest. It is a solution, never a requirement: requirements are in the physical file (P2).

It is `<stem>.pcb.toml` beside the source, committed, optional, and written only by tools: the layout commands, the editor, and the KiCad import (P8). No stage writes it as a side effect (P1 §2).

## 2. Format

```toml
version = 2

# One table for each board of the source, keyed by the board's name.
[EnclosureSensor]
seed = 3                      # the arrangement of the parts that have no entry; absent is 0

# One entry for each part someone kept, keyed by its path in the design.
[EnclosureSensor.parts."stage.output_cap"]
at = [31.5, 22.0]             # the footprint's origin, mm, in the board's frame (P1 §3)
turn = 90                     # degrees, counterclockwise seen from above; absent is 0
side = "top"                  # "top" or "bottom"; absent is "top"
lock = true                   # absent is false

[EnclosureSensor.parts."decoupling[2]"]
at = [12.25, 8.0]
label = { side = "below" }    # where the designator's text goes; one of the three forms of 4.5
```

## 3. An example

A person drags the USB receptacle in the editor and locks it, and the placer places the rest:

```toml
version = 2

[Node]
seed = 0

[Node.parts.usb]
at = [25.0, 5.0]
turn = 180
lock = true
```

The next build places every other part round `usb`. Later the person accepts a regenerate of the module `power`; its parts get unlocked entries, which the build keeps where they are while they stay legal:

```toml
[Node.parts."power.reg"]
at = [40.12, 18.5]
turn = 90

[Node.parts."power.l1"]
at = [44.0, 18.5]
```

## 4. Rules

### 4.1 Keys and numbers

1. **A part is keyed by its path in the design** (`stage.output_cap`, `decoupling[2]`), never by its designator, so renumbering changes nothing. A group member's index is quoted as TOML needs.
2. **Every place is in the board's frame (P1 §3), in mm, and is the footprint's origin.** A requirement measures the body; `board fab` prints the offset between the two for every part.
3. **Places and turns are written to 0.000001 (1 nm, and a millionth of a degree),** the model's own precision (P7 §4). What is read is exactly what was written, so no rounding can break a requirement's window.
4. **An unknown key is an error that names it.** **Open:** the names of the keys, and the version (question 18).

### 4.2 What an entry does

1. **An entry is where the part stands.** The placer places only the parts with no entry, round every entry, locked or not: every entry is an obstacle while the rest are placed.
2. **A locked entry is never moved:** not by the placer, not by a regenerate. A locked entry that breaks a hard requirement, overlaps another part or leaves the outline is refused before anything is placed, with the entry and the requirement's line.
3. **An unlocked entry is output that someone kept.** It stays while it is legal. A regenerate of its module may move it. An unlocked entry that is no longer legal (its footprint grew, the outline shrank) is placed again by the placer, and a note names the entry and the fault. **Open:** question 20.
4. **A lock and a requirement agree or the build stops.** A locked part is checked against every requirement of the physical file before placing.
5. **`seed`** chooses the arrangement of the parts that have no entry. The same source, physical file, layout file and seed give the same board on any machine. When the seed does not place the board, the placer tries the seeds after it, up to the manifest's `place_seeds`, and reports the seed that placed it. **Open:** whether that seed is written back (question 21).

### 4.3 Stale entries

1. **An entry whose path the board no longer has is not an error.** The build reads past it, with a note that names it. The next tool write of the file leaves it out.
2. **A renamed part is matched when the match is certain:** a stale entry and exactly one part with no entry that has the same footprint, with each pad on the net the stale part's pad was on. The entry is carried to the new path, with a note. Anything less certain is a stale entry. **Open:** question 19.
3. **A table for a board the source no longer has** is the same: a note, and the next write leaves it out.

### 4.4 Writers

1. **The layout commands, the editor and the KiCad import** read and write the file with one piece of code. A write keeps every table and entry it did not change, and the comments with their entries, and writes boards and parts in name order, so the same file gives the same text.
2. **A capture** writes an unlocked entry for every part as the board is placed now, so that a result can be kept.
3. **`board build` and `board fab` never write it.**

### 4.5 The label

1. **`label` is the one entry for a part's designator text**, in one of three forms:
   - `{ side = "above" }`, `"below"`, `"left"` or `"right"`: the side of the part the text goes on, upright;
   - `{ at = [dx, dy], turn = 90 }`: the text's place from the footprint's origin, x right and y down, and its turn;
   - `{ hidden = true }`: no designator text is printed.
2. **With no `label`, the placer chooses the side** from what lies round the part.

### Errors

| Error | Example | Message |
|---|---|---|
| An unknown key | `rotate = 90` | `` main.pcb.toml:7: unknown key `rotate`; an entry has at, turn, side, lock, label `` |
| A locked entry in a fault | `usb` locked over `j1` | `` main.pcb.toml:5: `usb` is locked where its courtyard overlaps `j1` by 0.4 mm; move or unlock it `` |
| A lock against a requirement | `hole1` locked at x 47 mm | `` `hole1` is locked at x 47mm, and main.physical.nsm:9 requires 46mm +/- 0.05mm `` |
| A key of version 1 | `[Board.waive."reg.ic.input_cap"]` | `` waivers are in the physical file now: write accept .reg.ic.input_cap "..." in main.physical.nsm `` |
| A keepout of version 1 | `[Board.keepouts.antenna]` | `` a keepout is whole in the physical file: give `.antenna` its .x and .y there `` |
| Two forms of label | `label = { side = "below", at = [1, 0] }` | `` a label is a side, a place, or hidden: give one `` |

## 5. Changes from today's layout file

| Today | In the reset | Why |
|---|---|---|
| Only locked entries are obstacles; unlocked ones are pasted on after placing | Every entry is an obstacle | A new part is placed knowing where the others are (bet D) |
| A stale entry is an error (`LayoutError::Stale`) | A note, dropped on the next write; certain renames carried | A rename does not break the build |
| `rotation` | `turn` | One name for the turn |
| Places rounded to 0.01 mm in four functions | Written at 1 nm | Rounding never breaks a requirement (#1764) |
| `text` and `designator { }` | One `label` | One entry |
| `source` | Cut | It changed nothing but the import's overlap, which is a waiver now |
| `keepouts.*`, `cutouts.*`, `waive.*` | In the physical file | One object, one file; a waiver is a person's |
| `fab` writes the seed | No stage writes the file | One kind of writer |
| `version = 1` | `version = 2` | The keys changed |
