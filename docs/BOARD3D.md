# `netsmith dev board3d` and `netsmith view 3d`: the board in 3D, as data, as glTF and as a picture

`netsmith dev board3d` places a board as `fab` and the editor place it and prints its _Scene_
(ADR 0105): the board as its stackup makes it, a summary of its copper, each part's body box from
its face to its height, each height limit as a volume with the tallest part under it, and what is
unknown. It is for an
agent, a script or a person who wants the 3D facts of a board as numbers, with no GPU, no browser
and no KiCad. The editor's 3D view displays the same scene ([below](#the-editors-3d-view)).

```sh
netsmith dev board3d examples/led.nsm                 # a short summary
netsmith dev board3d examples/led.nsm --format json          # the report below, on stdout
netsmith dev board3d examples/two_boards.nsm --board TwoBoards/led --format json
netsmith dev board3d examples/two_boards.nsm --board TwoBoards --format json   # the system scene (below)
netsmith dev board3d examples/led.nsm --glb led.glb   # the scene as glTF 2.0 binary (below)
netsmith dev board3d examples/led.nsm --step led.step # the board and its parts as STEP, for CAD (below)
```

- The board is placed exactly as `fab` places it: the pick lock beside the source holds the
  picks, the physical file's requirements and the layout file (`<stem>.pcb.toml`) are read, and
  the layout file's positions are put on the board. Nothing is routed, so the copper has pads,
  planes and pours, and no tracks or vias.
- Nothing is written but the `--glb` and `--step` files: not the pick lock, not the pin file,
  not the layout file. With `--glb` or `--step` alone nothing is printed; with `--format json` too
  the report is printed as well.
- No KiCad is needed (ADR 0097); the `no-kicad` job runs it with KiCad hidden.
- The same source gives the same bytes: every list is in a fixed order and every length is
  rounded to a nanometre.
- A file of several boards needs `--board` (`Name`, or `System/member` for a board of a system;
  `System` alone is the [system scene](#a-systems-boards-together-the-system-scene)).
  With no file it acts on the project's top-level file; a project of several needs `--board` or a
  file.
- Exit 0 when the report is printed (and the file written), 1 when the board does not build or
  cannot be placed (the error is `fab`'s), 2 when the command cannot start or the file cannot be
  written.

## The frame

Millimetres, right-handed, z up. The origin is the outline's **bottom-left** corner (as the
layout file and the editor draw the board, with its top edge up), on the board's **top face**:
x runs right, y up toward the outline's top edge, z up out of the top face. The top face is
`z = 0` and the bottom face `z = -thickness`. A face is the outside of its solder mask, which is
what a part's height is measured from.

A layout-file point `(x, y)` (from the outline's top-left corner, y down) is
`(x, outline height - y)` here. A turn is the layout file's: degrees, counterclockwise seen from
above. Each part also carries its place as the layout file writes it (`layout`), to find it there.

`--frame outline` or `--frame board-file` (issue #1588) prints the report's places in plan in that frame instead, y down, with `frame` its name (`outline` or `board-file`): the holes, the cutouts, the parts' bodies, courtyards and pins, the height limits' areas, the case findings' `at` and the case solids' boxes, and with `board-file` the `layout` places and the placement's boxes too. z and a case model's `rotation` and `offset` stay in this frame. The guide's chapter on the commands has every command's frame (_The frame of the places_).

A part on the top face stands from `z = 0` up to `z = height`. A part on the bottom face hangs
from `z = -thickness` down to `z = -thickness - height`.

## The report

```json
{
  "schema": 2,
  "units": "mm",
  "frame": "millimetres, right-handed, z up; ...",
  "board": {
    "name": "Lidded",
    "outline": { "width": 40.0, "height": 24.0, "corner_radius": 0.0 },
    "thickness": 1.6,
    "stack_thickness": 1.6,
    "layers": [ { "name": "F.Mask", "kind": "mask", "thickness": 0.01, "z_top": 0.0, "z_bottom": -0.01 }, "..." ],
    "cutouts": [],
    "holes": [ { "kind": "pad", "path": "bare", "refdes": "J3", "pad": "1", "from": [17.0, 12.0], "to": [17.0, 12.0], "diameter": 1.0, "plated": true } ],
    "mask_colour": "Black"
  },
  "copper": {
    "layers": [
      { "name": "F.Cu", "z_top": -0.01, "z_bottom": -0.045, "thickness": 0.035, "pads": 8, "tracks": 0, "vias": 0, "pours": 0,
        "nets": [ { "net": "GND", "area": 4.6 }, { "net": null, "area": 1.2 } ] },
      "..."
    ],
    "vias": 0,
    "mask_openings": { "top": 8, "bottom": 2 }
  },
  "parts": [
    {
      "path": "tall", "refdes": "J1", "kind": "Header1x2", "side": "top",
      "layout": { "x": 5.0, "y": 12.0, "rotation": 0.0 },
      "body": { "min": [3.73, 8.19], "max": [6.27, 13.27], "corners": [[3.73, 13.27], "..."], "from": "fab" },
      "z_bottom": 0.0, "z_top": 9.0, "height": 9.0, "provenance": "stated",
      "pins": { "min": [4.15, 8.61], "max": [5.85, 12.85], "protrusion": null, "z_top": null, "z_bottom": null }
    }
  ],
  "height_limits": [
    {
      "name": "lid", "min": [0.0, 0.0], "max": [20.0, 24.0], "max_height": 3.0, "faces": ["top"],
      "tallest": { "path": "tall", "refdes": "J1", "height": 9.0, "face": "top" }, "margin": -6.0,
      "per_face": [ { "face": "top", "z_bottom": 0.0, "z_top": 3.0, "tallest": { "...": "..." }, "margin": -6.0, "unknown": ["bare"] } ]
    }
  ],
  "too_tall": [ { "path": "tall", "refdes": "J1", "limit_name": "lid", "face": "top", "height": 9.0, "limit": 3.0 } ],
  "overlaps": [],
  "unknown_heights": [ { "path": "bare", "refdes": "J3", "reason": "the design states no `.height` and the part has no catalog row to take one from (...)", "under_limits": ["lid"] } ],
  "standard_passes": [],
  "coverage": { "known": 2, "total": 3, "stated": 2, "catalog": 0, "standard": 0 },
  "tallest": { "top": { "path": "tall", "refdes": "J1", "height": 9.0 }, "bottom": null }
}
```

(From `scripts/editor-verify-js/fixtures/height_limits.nsm`, shortened.)

| Field | What it is |
|---|---|
| `schema` | The version of this shape. A field removed or changed in meaning raises it; a field added does not. |
| `board.thickness` | The thickness the board chose, which the board house is asked for. |
| `board.stack_thickness` | The sum of the layers below, the process's own figures. On a four-layer JLCPCB board it is 1.6062 mm against 1.6 mm (JLC04161H-7628 is 1.5862 mm, and the mask adds 0.01 mm a face): `thickness` is the nominal, which the board house makes to within ±10% (±0.1 mm below 1 mm), and the bottom layers reach a little past `-thickness`. A test holds every stack to within that tolerance. |
| `board.layers` | Top to bottom: mask, copper, dielectrics (`core`, `prepreg`), copper, mask, each with its `z_top` and `z_bottom`. The same list the KiCad board file's stackup is written from (`crates/netsmith-pcb/src/stackup.rs`). |
| `board.cutouts`, `board.holes` | The holes through the board: cutouts as boxes with a corner radius; drilled holes by part `path`, `refdes` and `pad` (or by `net` for a via), a slot from `from` to `to`, `plated` or not. |
| `copper` | A summary of the board's copper, with no polygons (they are in the scene, `netsmith_3d::SceneCopper`, for the 3D view). One entry per copper layer, top to bottom (`F.Cu`, the inner layers, `B.Cu`): `z_top`, `z_bottom` and `thickness` (the same as the layer's entry in `board.layers`), and how many `pads`, `tracks` (straight pieces) and `vias` it has, and how many polygons of `pours` (a pour on an outer layer, a plane on an inner one). `nets` is the copper of each net on the layer in mm², to 1e-4 mm², by net name with the copper that has no net (`null`) first. It adds up each net's pad, track and pour polygons, each by itself: a pad that stands in a pour of its own net is in the number twice, and drill holes and via rings are not taken away or added. `vias` at the top is the count of the board, each a barrel through it with a ring on every layer; `mask_openings` counts the openings of the solder mask on each face. The copper is the copper of the Gerbers (`crates/netsmith-pcb/src/copper.rs`), so the pours have the clearances and thermal reliefs `fab` writes. |
| `parts` | One per part with a body (a label has none), by path. |
| `parts[].body` | The body box: the footprint's fabrication outline (`from: "fab"`), else its courtyard (`"courtyard"`), as a placement requirement and the height check measure it. `corners` are turned with the part; `min` and `max` hold them. |
| `parts[].courtyards` | The part's courtyard as a list of shapes, `min` and `max` each, in the frame of `body.min` and `body.max` and turned with the part. Each shape is its own room in the placement check, so a part may stand between two of them; a footprint that draws one courtyard has one shape. Where it draws several, a pad or hole outside every shape is a shape of its own (_A courtyard of several shapes_, `docs/language/26-projects-and-netsmith-toml.md`). Added without a new schema. |
| `parts[].z_bottom`, `z_top` | The body's Z range. The end at the board face (or at the standoff, for a body that stands off it) is always known; the far end is `null` when the height is unknown. |
| `parts[].standoff` | How far the underside of the body is above the face (`.standoff`, mm). Left out for a body on the board. The body, the package shape and the STEP body start there; the pins and a `.model` do not. |
| `parts[].height`, `provenance` | The height and where it came from (_Height provenance_): `stated` (the source or the physical file), `catalog` (the picked row's `height` cell; `catalog_row` names the row), `standard` (the _Standard height_ of the footprint, the greatest its package standard allows; `standard` names the standard and the drawing, `JEDEC MS-012, drawing TI D0008A`; ADR 0106) or `unknown`. An unknown height is `null`: never zero and never a guess (ADR 0094). |
| `parts[].pins` | For a part with plated holes: the box of its pads, and its _Pin protrusion_ below the far face where the design states one (`protrusion`, `source`, `z_top`, `z_bottom`); `null` lengths where it states none, which is unknown and not zero. |
| `height_limits` | Each placed keepout with `.max_height`, and the standoff of each body that has one (`standoff of J1`, a limit over the body of the part for the other parts on its face, which `carrier` names), by name: its box, the faces it limits, and for each face the volume (`z_bottom` to `z_top`), the tallest part of known height whose body is under it, the `margin` (the limit less that height; negative when too tall) and the parts of unknown height under it. `tallest` and `margin` at the top are the face with the least margin. A limit a part carries names it as `carrier`. |
| `too_tall` | The parts over a limit: the placement check's own finding, which stops `fab`. |
| `overlaps` | Two bodies on one face, both of known height, whose turned boxes share area and whose Z ranges share space, each from its standoff (zero for a body on the board) up to its height: they fill the same space from the higher underside to the lower top (`z_bottom` to `z_top`). New in 3D: the placement check compares courtyards in plan. | A part with plated holes (a module on pin strips) whose body stands on the board and is the larger of the two has `missing_standoff` (`path`, `refdes`, `statement`): the overlap says the `.standoff` and `.pin_protrusion` statements the physical file lacks (issue #1117; left out when neither looks like one). |
| `standard_passes` | Each part under a limit that fits it only by its _Standard height_, with the limit, the face, the standard's figure (`height`) and `standard`: a pass, but on the standard and not on the part (ADR 0106). A part whose standard height is over a limit is not `too_tall`; the board's check reports it unchecked (a `height_unchecked` finding in the `.glb`), because a part in that package may be lower. |
| `height_unknown` | The one warning `height_unknown` (issue #1117): `message` (the line `board fab` says on stderr and in `fab-notes.txt`, and the `.glb` carries as a finding of that code; it lists the first five parts and counts the rest) and `parts`, ranked as the message is (issue #1590: the least room under a limit first, then the parts under a body alone by package class), each `path`, `refdes`, `face`, `tightest_limit` (the lowest limit over it in mm; absent under a body alone) and `under`, what the part of unknown height stands under, the limits first, the lowest first: `{kind: "limit", name, limit}` for a height limit (a keepout's, or `standoff of J1`) and `{kind: "body", path, refdes, height}` for the body of a part of known height that states no `.standoff`. Left out when no part of unknown height is under a limit or another body. A warning always: `fab` still passes. Added without a new schema. `unknown_heights` lists every part of unknown height; this lists the ones the checks could not measure. |
| `unknown_heights` | Each part of unknown height, with the reason (no `.height` and no catalog row, or a row whose `height` cell is empty) and the limits it stands under, whose check it leaves unchecked. |
| `coverage` | _Height coverage_: how many parts have a known height, of all of them, and how many of those are stated, from catalog rows and package standards (`standard`, counted in `known`). The same count as the coverage line of `fab-notes.txt`. A fiducial, a mounting hole and a pad-only test point state `.height &= 0mm` in std, so they count as stated (`stated`, 0 mm, nothing drawn for the body) and not as unknown. |
| `tallest` | The tallest part of known height on each face. |
| `parts[].model` | For a part drawn from its STEP model ([below](#a-parts-step-model)): `file` (as the design states it), `sha256` (of the file's bytes) and `top` (how far the model reaches out of the part's face, mm). A drawing only: `height`, `provenance` and every check are the part's own. Left out for a part with no model, or whose file is not there or cannot be read. |
| `warnings` | What finding and drawing the models found: a file that is not there or cannot be read (the part keeps its generated shape), a model whose top is above its part's height, a model whose plan box reaches more than 0.25 mm past its footprint's courtyard or falls more than 0.25 mm short of the centres of its pads (a model turned or moved wrongly). Each is printed as a `warning:` line on stderr too. Added without a new schema. |
| `case_models` | Each case model of the board (ADR 0109), by name: `file` as stated, `checked` (`false` for a model that is only a drawing, `.check &= "none"`: it is drawn, and no finding is about it), `status` (`read`, `missing` when the file is not there, `unreadable` when netsmith's reader cannot read it), `sha256` of its bytes, its `rotation` and `offset` in this frame, the check's figures `clearance`, `reach` and `boss_gap` (std's, unless the physical file states them), the `color` the board states for it (the name of a `std::parts::passive::Color` variant, issue #756; left out when it states none), the `file_colours` its file styles its faces in (`#rrggbb`, in the order first used; left out when it has none), its `triangles`, and its `solids` (each with its `name`, `triangles`, whether it is `closed`, and its box `min` to `max`). See _The case model's fit_ below. |
| `placement` | The placement check's faults on the board as placed, each with `kind` (the editor's rule: `overlap`, `outside_outline`, `hole_too_near`...), `parts` (`refdes`, `path`, `courtyard`) and its numbers (`area`, `shared`, `past`, `distance`, `least`, `pads`, `near`, `cutout`, `keepout`, `height`, `limit`, `face`), as `board fab --format json` has them (the guide's _Where a part goes_). **In the layout file's frame**: mm from the outline's top left corner, y down, not this one. Empty for a board `fab` places. A fault of a kind other than `too_tall` makes the command end with 1, the report printed and each fault said on stderr (issue #780). Added without a new schema. |
| `conflicts` | The lines of the physical file and locks of the layout file that cannot all hold where the parts are, each with `kind`, `lines`, `parts` (with the box each courtyard lies within) and, where it has them, `overlap`, `area`, `by` and `outline`, as `board fab --format json` has them; in the layout file's frame. Added without a new schema. |
| `placement_refused` | Why the placer refused the layout file (a lock that breaks a requirement, locks that overlap or leave the free parts no room), or `null`. When it is set the board is the layout file's places and the placer's last try for the rest, the faults are in `placement`, and the command ends with 1. Added without a new schema. |
| `case_findings` | What the fit check found, each with `kind`, `severity` (`error` stops `fab`; `warning` otherwise), `strict_error` (an error when constraints are strict), `case`, `solid`, `subject` (`part`, `pins` for its pins below the far face, `board`, `solid` or `model`), the part's `path` and `refdes`, `at` (where to look, in this frame), its numbers (`depth`, `gap`, `limit`, `distance`, `edge`) and the `message` `fab` prints. |

`board.mask_colour` is the colour the board states for its solder mask (`.process.stackup.mask_colour &= Color::Black`, issue #771; a variant of `std::parts::passive::Color`: `Red`, `Green`, `Blue`, `Yellow`, `White`, `Black` or `Purple`). It is in the report only for a board that states one, so the report of a board that does not is the report it was (no new schema). The `.glb` draws the mask in it and the root names it (below), `view 3d` draws the mask in it, and the editor's 3D view draws it in the theme's own tone of that colour (`--pcb3d-mask-<colour>` in `themes.css`).

Schema 2 added `copper`: raised, though a field added does not require it, so that a reader can tell a report that has the copper summary from one that has not. The `.glb` file draws the copper, the mask and the silkscreen (below).

## The case model's fit

A board's physical file may name the STEP files of its case (`CaseModel`, the guide's _A case model_, ADR 0109). `dev board3d`, `fab` and the editor read each one with netsmith's own reader (ADR 0108) at 0.01 mm of chord, cached by its path and the SHA-256 of its bytes, turn it by `.rx`, then `.ry`, then `.rz` (degrees about x, y, z of this frame) and move it by `.x`, `.y`, `.z` (`netsmith import case place` gives these six for a pose known as a matrix; `netsmith import case model` prints the board's outline, cutouts and mounting holes from the model's section at the board's plane, for review), and measure the board against its solids (`crates/netsmith-3d/src/case.rs`). A file that is not there leaves the fit unchecked; `build` and `check` place nothing, so they only say that.

What is measured is what the height checks measure: each part's body box to its height (stated, catalog or standard), and the board's solid (its outline through its thickness, less its holes and cutouts). The pins of a through-hole part that the design states stand out of the far face (`.pin_protrusion`) are measured too, as a box: its plated pads in plan, from that face out by the stated length, as the scene's `protrusions` draw them; their findings have `subject: "pins"` and the same rules as a body's. Pins of no stated protrusion are not measured (how far they stand out is unknown, not zero), and a part's drawn `.model` is not read. A body of height zero (a hole, a fiducial) has no volume.

| Finding | When | Stops `fab` |
|---|---|---|
| `case_collision` | A body of a stated or catalog height, a part's stated pins, or the board, inside a case solid by more than 0.01 mm (touching is contact: a board on its bosses is fine). `depth` is the least move along a face of the body that parts them; a body wholly inside a solid has `depth: null`. | Always: neither `--allow-drc-violations` nor `--constraints warn` waives it. |
| `case_clearance` | A body or stated pins nearer a case surface than the case model's `.clearance` (0.5 mm in std): `gap`, measured to the body box's faces grown outward (near a corner of the box, at most the true distance). | No: a warning. |
| `case_reach` | A connector whose body box comes within 1 mm of the outline's edge (or past it): case material out from the side toward that edge (`distance`), or that side more than `.reach` (1.5 mm in std) inside the wall's outer face, measured on rays round it. A connector that mates from above is measured the same way. | No: a warning. |
| `case_boss` | A mounting hole whose ring (its body's box) has no case solid within `.boss_gap` (0.5 mm in std) above the top face or below the bottom face, in any case model. | No: a warning. |
| `case_unchecked` | A part of unknown height with case material over its face; a part of standard height that collides (a part in that package may be lower); a solid whose shell is not closed (no body or board is tested for lying wholly inside it; its surface is still measured); a file that is not there. | With strict constraints (`--constraints error`, `constraints = "error"`). A file there that the reader cannot read stops `fab` always. |

**Drawn.** The `.glb` holds each case model as a group `case:<name>` (`{kind: "case", name, file, sha256, triangles}`, and `color`, the name of the colour its board states, when it states one) with a node per solid `case:<name>:<solid>` (`{kind: "case_solid", case, solid, closed, triangles}`), material `case` (see-through), or one primitive for each colour the file styles its faces in or the board states, material `case:#rrggbb` (also `BLEND`, with the opacity of `case`; a model that states no `.color` is drawn in its file's own colours where it has them, and the case grey where it does not); the root's `findings` list the fit's findings with `severity`, `case`, `solid` (the node) and `at_mm`. `view 3d` draws the case see-through (`--case solid` draws it opaque, so it hides the board inside it; `--case hidden` leaves it out and frames the board alone), `--highlight case:<name>` lights it (a lit case model is see-through, in the highlight colour, whatever `--case` says, so what is inside shows), and `--section` cuts it with the rest. A case is one board's: a system's scene (`--board System`, the System view) draws and checks no member's case, as a case round a system is not modelled yet. The editor's 3D view draws it see-through with a `Case` toggle to hide and show it and a `Solid` toggle beside it to draw it opaque (the key `Shift+C` steps through see-through, solid and hidden; the choice is kept for the session, as x-ray is). A solid case hides the board, and is in the way of a pick: a click on it or a hover over it finds nothing behind it. A case model that a finding or `highlight` lights stays see-through, in its colour, and a finding about a part or a height limit inside a solid case makes the case see-through, so what it is about shows. The fit's findings are in the problems dock and the PCB findings, and picking one flies the camera to its part (or its point) and lights the solid.

`fab` runs the check on the placement, before routing, and writes a note per case model read (its file, SHA-256, solids and triangles) and each warning to `fab-notes.txt`. The STEP export leaves the case out (the owner's choice, ADR 0109): the engineer who reads it has the case, and a copy would spread the maker's file.

## A system's boards together: the system scene

`dev board3d --board System` places each board of a system as `--board System/member` places it,
and puts the boards against each other by their mates (ADR 0110, the _System scene_,
`crates/netsmith-3d/src/system.rs`). It is in the frame of the **base**, the first member the
system declares, so the base's numbers are those of `--board System/base`.

- **Each member moves as one rigid piece**: a turn about z, and a flip over when its connector
  would face the same way as its partner (both on top faces, or both on bottom faces), and an
  offset. A point `p` of the member's own frame is `turn(flip(p)) + offset`, where the flip is
  `(x, y, z) -> (x, -y, -z)` and the turn is counterclockwise seen from above.
- **A mate places a member.** The mates are read in the order the system states them: a mate
  with one end on a placed member places the member at its other end. Contact N meets contact
  N (pad N of a std header or socket), so the turn and offset are the least-squares fit that puts
  each pad's contact of the one connector on its partner's (a pad's contact is the centre of its
  copper unless the part's `pads` block states `.contact_offset`, as a surface-mount header whose
  feet alternate either side of its pins does, issue #1321); the two boards' faces are the mate's
  _Mated height_ apart, the least of it (the worst case for the checks). Only straight-through
  connectors on parallel boards are placed: every std header and socket is one. A mate through a
  stack-through connector places nothing, because nothing states how far apart its boards stand
  (ADR 0147).
- **A second mate of two placed members is checked, not used** (a card on two headers, a loop
  of three boards): each pad must land within 0.1 mm of its partner and the faces must be the
  mated height apart, else `mate_misaligned`. The mate that placed a member is checked the same
  way, so a pinout that fits only mirrored is found.
- **What no mate places is drawn apart**, never at a guessed height: a member whose mate has no
  mated height (a seat nobody states), whose connector has no body or fewer than two pads of one
  number, or that no mate reaches (joined by `~` alone). It is put beside the placed members
  along +x, 10 mm past their bounds, unturned, with the reason, and nothing across boards is
  checked for it.

The report (`--format json`; with none a short summary):

```json
{
  "schema": 1, "units": "mm", "frame": "the frame of the base, ...",
  "system": "TwoBoards", "base": "power",
  "members": [
    { "member": "power", "board": "TwoBoards/power",
      "motion": { "matrix": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]], "turn": 0.0, "flip": false, "offset": [0, 0, 0] },
      "placed": { "base": true }, "report": { "...": "as --board TwoBoards/power --json" } },
    { "member": "led", "board": "TwoBoards/led",
      "motion": { "matrix": [[-1, 0, 0, 25], [0, 1, 0, 2.1], [0, 0, -1, 10.65], [0, 0, 0, 1]], "turn": 180.0, "flip": true, "offset": [25, 2.1, 10.65] },
      "placed": { "mate": 0 }, "report": { "...": "..." } }
  ],
  "mates": [
    { "a": "power.power_out", "b": "led.power_in", "a_member": "power", "b_member": "led",
      "contacts": 2, "mated_height": { "min": 10.65, "max": 11.35 },
      "seats": { "a": { "min": 2.3, "max": 2.7 }, "b": { "min": 8.35, "max": 8.65 } },
      "residual": 0.0, "gap": 10.65 }
  ],
  "findings": []
}
```

| Field | What it is |
|---|---|
| `schema` | The version of this shape, apart from the board report's. |
| `members[]` | As the system declares them. `motion.matrix` is the motion by rows, acting on `(x, y, z, 1)` of the member's frame; `turn` (degrees), `flip` and `offset` are its parts. `placed` is `{"base": true}` or `{"mate": i}` (the index into `mates` of the mate that placed it); a member drawn apart has `apart: {"reason"}` in its place. `report` is the member's own report, in its own frame. |
| `mates[]` | As the system states them: the two connectors by path in the system and their members, `contacts` (the pads of one number on both), `mated_height` (the two `seats` added; `null` when a seat is unknown, and for a mate through a stack-through connector, which places no board and is not measured), and once both members are placed `residual` (the largest distance in plan from a pad to its partner) and `gap` (the distance between the two connectors' faces). |
| `findings[]` | `code`, `severity` (`error` or `warning`), `error_when_strict` (an error with strict constraints, `--constraints error`, or for `pin1_unmarked` with strict guidelines), `message`, `members`, `parts` (`member/path`; a board is `member/`), and for some `mate`, `z_bottom` and `z_top` (the z both fill) and `distance` (how far into each other in plan, or how far a pad lands from its partner). |

The findings, checked only between placed members, with exact geometry: every body (its box to
its height), pin protrusion of a stated length and board (its outline with its rounded corners)
is a prism, a convex polygon in plan and a z interval, so a collision is a z overlap and a plan
overlap measured as the depth one reaches into the other. The two connectors of a mate are
exempt against each other, and a body wholly inside another board's cutout does not meet it.

| Code | When | Severity |
|---|---|---|
| `system_collision` | A body, pins or a board reaches more than 0.01 mm into another member's, in plan and in z, each of a stated or catalog height (or a board, or pins of a stated length). | error |
| `mate_misaligned` | A mate's contact lands more than 0.1 mm from its partner's, the connectors face the same way, or the faces are not the mated height apart (to within 0.1 mm). | error |
| `system_unchecked` | A collision in which a height is a package standard's maximum (a part in that package may be lower), or a part of unknown height whose face looks at another member's board over it. | warning, an error with strict constraints |
| `system_apart` | A member drawn apart, with the reason. | warning, an error with strict constraints |
| `pin1_unmarked` | A connector of a mate that neither connector keys (`.mating.keyed`) whose pad 1, with its pads turned half round about their centre, lands on another pad of the same shape, size and hole, while every pad lands on a pad: pin 1 cannot be told from the pads. Checked for every member, placed or apart. | warning, an error with strict guidelines (`--strict`, `guidelines = "error"`) |

### The system's files

- **`dev board3d --board System --glb <file>`**: the root node is `system` (`extras.netsmith`:
  `kind: "system"`, `schema`, `system`, `base`, `mates` with `mated_height_mm`, `residual_mm`
  and `gap_mm`, and `findings` as in the report), with one child per member in the order the
  system declares them, named by the member: `kind: "member"`, `member`, `board`
  (`System/member`), `placed`, `base`, `mate` (the index of the mate that placed it), `apart`
  (the reason, or `null`), `turn_deg`, `flip`, `offset_mm`. The member node carries the motion
  as its glTF `matrix`, in glTF's frame (metres, y up), the one node of the file that has a
  transform. Under it is the board's subtree as the board's own file has it, with every node's
  name starting with the member (`led/board`, `led/J1`, `led/copper:F.Cu:GND`) and `member` in
  the `extras` of the board and each part; the vertex data are in the member's own frame. A
  board's own file is unchanged, byte for byte.
- **`dev board3d --board System --step <file>`**: the root product is the system; its children, in
  order, are one product per member (id `System/member`), each the board's assembly as the
  board's own STEP file has it (its parts' ids `member/path`, its board `member/board`), placed
  by an `ITEM_DEFINED_TRANSFORMATION` that is the member's motion.
- **`view 3d --board System`** draws every member moved into the system's frame and frames the
  whole. `--highlight` names `member/<id>` (`led/J1`, `led/net:GND`, `led/limit:lid`,
  `led/module:reg`), or a member alone for all of it. A net, a limit or a module may also be
  written with the member after its prefix, `net:led/GND`, `limit:led/lid` and
  `module:led/reg`, as the editor's 3D view names them: the same id. `--section` cuts in the system's frame; the cut faces are filled,
  each board as one block, not its stackup.
- **`fab` of a file with a system** makes each board as before and then the system scene, from
  the boards as routed, after all of its members are made: `<out>/<System>/<System>.glb` and
  `<System>.step`, beside the members' folders. `--no-glb` and `glb = false`, `--no-step` and
  `step = false` leave them out as they leave out a board's, and remove an earlier run's. A
  file that cannot be written is a warning. A `system_collision` or a `mate_misaligned` stops
  the run (exit 1) and no system file is written, and `--allow-drc-violations` does not waive
  it; `system_unchecked` and `system_apart` are warnings, errors with `--constraints error`
  or `constraints = "error"`, and `pin1_unmarked` is a warning, an error with `--strict` or
  `guidelines = "error"`. The boards' own packages are written first, as for a panel.

Not checked yet: a clearance between members (ADR 0110's `system_clearance`, which waits for its
std figure), right-angle and edge connectors, cables, and a case round a system. Each such member
is drawn apart until it is modelled.

## The `.glb` file

`dev board3d --glb <file.glb>` writes the same scene as glTF 2.0 binary
(`crates/netsmith-3d/src/gltf.rs`). It is the file the editor's 3D view displays: the editor
serves it at `GET /api/pcb/3d?board=<name>` (`model/gltf-binary`), drawn from the placement its
PCB view shows, with that placement's layout stamp in the `X-Netsmith-Layout-Stamp` header. For
a board the editor has not routed, its bytes are the ones `dev board3d --glb` writes. Any glTF viewer
opens it, and a script reads the ids from the JSON chunk. The file passes the Khronos glTF
validator with no errors and no warnings.

The contract, schema 1 (a viewer is written against it: a field removed or changed in meaning
raises `schema`, a field added does not):

- **Units and axes are glTF's**: metres, right-handed, Y up. A scene point `(x, y, z)` in mm is
  `(x, z, -y) * 0.001` in the file, in the vertex data (no node has a transform, but a member of
  a [system's file](#the-systems-files)): the top face is
  `y = 0`, the outline's bottom-left corner the origin, its top edge toward `-z`. The numbers in
  the `extras` stay in the frame above, in mm, as in the JSON report (their names end in `_mm`).
- **The same scene gives the same bytes.** The order of nodes, meshes, materials and accessors is
  fixed, and `asset.generator` is `netsmith`, with no version and no time.
- **Nodes.** Each carries `extras.netsmith.kind`. The one root, `board`, has its children in this
  order:

| Node | `extras.netsmith` |
|---|---|
| `board` (the root) | `kind: "board"`, `schema`, `board` (the label, `system/member` for a board of a system), `thickness_mm`, `stack_thickness_mm`, `width_mm`, `height_mm`, `layers: [{name, kind, thickness_mm, z_top_mm, z_bottom_mm}]` (the stackup top face down, as `board.layers` of the report; `kind` is `mask`, `copper`, `core` or `prepreg`; added in schema 1), `coverage: {known, total, standard}` (`standard`, the known heights that are a package standard's, added without a new schema), `mask_colour` (the colour the board states for its solder mask, `"Black"`; present only when it states one, added without a new schema), `findings: [{code, message, parts: [path...], limit?, face}]` with `code` `too_tall`, `height_unknown` (one, for every part of unknown height under a limit or another body, with `parts`), `height_unchecked` or `body_overlap` |
| `substrate` | `kind: "substrate"`: the laminate, between the outer copper layers. Children `mask:top`, `mask:bottom` (`kind: "mask"`, `face`: the mask with its openings cut out, two primitives: material `mask-top` or `mask-bottom` over bare laminate and `mask-over-copper` where copper is under it), one per plated hole, `hole:<refdes>.<pad>` (`kind: "hole"`, `path`, `refdes`, `pad`) or `via:<net>` (`kind: "hole"`, `net`), the barrel, and last `silk:top`, `silk:bottom` (`kind: "silk"`, `face`): the silkscreen (the legend Gerber's ink, kept off the mask's openings and the holes), flat 0.015 mm off the mask, material `mark` |
| one per part, named by its designator | `kind: "part"`, `path`, `refdes`, `side` (`top` or `bottom`), `provenance` (`stated`, `catalog`, `standard` or `unknown`), `standard` (for a `standard` height, the standard and the drawing; else `null`; added without a new schema, like the word `standard`, because no field changed meaning), `height_mm`, `z_bottom_mm`, `z_top_mm`, `part_kind`, `category`, `margin_mm`, `margin_limit`. A known height is a solid (material `body`); an unknown one is the body's flat outline (material `body-unknown`), and `height_mm` and the far end (`z_top_mm` on the top face, `z_bottom_mm` on the bottom) are `null`: never a guessed height. `part_kind` is the part's kind as the design names it (`Resistor`, `Header1x2`). `category` is what sort of part it is, from the standard generic it provides (`Connector`, `Resistor`, `NMosfet`...), else from the designator letters its kind states (`R`, `U`...; never `J`: a connector is one by its generic only): `resistor`, `capacitor`, `inductor`, `diode`, `transistor`, `crystal`, `fuse`, `ic`, `connector`, `mechanical` or `other`. `margin_mm` is the part's least margin to a height limit over it on its face (the limit less its height, negative when too tall), and `margin_limit` names that limit; both `null` when no limit is over it or its height is unknown. `model` is `{file, sha256, top_mm}` for a part drawn from its STEP model, else `null` (added without a new schema), so that a changed model shows in a diff of the file |
| `limits` | one child per face of each height limit, `limit:<name>:<face>`: `kind: "height_limit"`, `name`, `face`, `max_height_mm`, `tallest` (a path or `null`), `margin_mm` (or `null`), `violated`, `unknown` (the paths of parts of unknown height under it), `under` (the paths of every part under it on that face); its volume is the mesh |
| `protrusions` | one child per part whose pins stand out of the far face by a stated length, `pins:<refdes>`: `kind: "protrusion"`, `path`, `length_mm` |
| `copper:<layer>` | one per copper layer, top face down, after `protrusions`: `kind: "copper_layer"`, `layer`, `z_top_mm`, `z_bottom_mm`. One child per net with copper on the layer, `copper:<layer>:<net>` (`copper:<layer>:(no net)` for the copper with no net, first): `kind: "copper"`, `layer`, `net` (`null` for no net). Its mesh is the net's pads, tracks, pours or plane and via rings joined, the drills open, through the layer's thickness: material `copper` under the mask (and on inner layers), `finish` where the mask is open. No copper groups when the copper cannot be drawn |

A node whose shape has no area has no mesh, and is still there.

- **Materials**, by name, metallic-roughness: `substrate`, `mask-top`, `mask-bottom`, `copper`,
  `body`, `body-unknown`, `metal`, `mark`, `limit`, `limit-violated` (these two see-through,
  `alphaMode: BLEND`), `finish` (the gold of copper the mask leaves bare), `mask-over-copper`
  (the lighter green of the mask over copper) and `prepreg` (the second laminate tone of a
  section picture: no mesh of the file uses it), then `case` (a case model's solids, ADR 0109,
  see-through, `BLEND`). All fourteen are always written, in this order, so a fixed material's
  index does not move when one is added at the end. Their colours are the rasterizer's light
  palette in linear light. After them comes one material per colour of a part's STEP model,
  `model:#rrggbb`, in the order the colours are first used (none when no part is drawn from a
  model); a reader finds those by name, as their place follows the fixed ones. A case model's
  pieces in a colour of their own (its file's, or its board's `.color`, issue #756) have
  `case:#rrggbb` after those, see-through as `case` is. No glTF extension
  is used.
- **Still schema 1.** The copper groups, the silk nodes, the mask's openings and the two
  materials `finish` and `mask-over-copper` were added; nothing was removed or changed in meaning.
- **Layers in Z.** From the top: the silkscreen 0.015 mm above the mask, the mask's outside at
  `z = 0`, the outer copper under the mask's thickness, the substrate from the outer copper's
  bottom; the bottom face mirrors it. The mask is opaque (two greens tell copper under it from
  laminate) and fills the outer copper's thickness where there is no copper, so no two surfaces
  that show share a plane.

### In the fab package

`netsmith board fab` writes the scene of each board it makes as `<board>.glb` into the board's folder in
the package (`fab/<Board>/<Board>.glb`), beside `fab-notes.txt`, the `.kicad_pcb` and the pin map.
It is not inside the Gerber zip, which holds what the board house takes and nothing else. It
needs no KiCad (ADR 0097), and `project order` writes it for each board of the order.

- **Which board.** The board `fab` made: placed as `dev board3d` places it, then routed, so the copper
  holds the routed tracks and vias (the editor's `GET /api/pcb/3d` draws the board it has routed
  the same way). The file is `dev board3d --glb` of the same board with the routing added. A board
  with nothing to route, or `dev board3d --glb` on a board `fab` has not routed, has the same bytes in
  both. A board `fab` writes as INCOMPLETE has the scene of its routed part.
- **Off.** `board fab --no-glb` leaves it out for one run, and `glb = false` under `[project]` in
  `netsmith.toml` leaves it out for the project; the flag wins where both are given (the flag
  only turns it off: remove the key to turn it back on). A run that leaves it out removes the
  `<board>.glb` of an earlier run, so that the folder never holds the scene of another layout.
- **If it cannot be written** (the folder is not writable, say) `fab` goes on: the package is
  complete without it, and a `warning:` line in the run's output and in `fab-notes.txt` says
  which file was not written. Building the scene has no error of its own: a copper shape that
  cannot be drawn leaves its copper groups out of the file, as above.

## The STEP file

`dev board3d --step <file.step>` writes the board and its parts as a STEP file (ISO 10303-21, AP214
`AUTOMOTIVE_DESIGN`; `crates/netsmith-3d/src/step/`, ADR 0107), for a mechanical engineer who
fits a case to the board in FreeCAD, Fusion, SolidWorks or KiCad's own reader. It is written from
the same scene as the `.glb`, by netsmith's own writer: no KiCad, no CAD kernel, and the same
scene gives the same bytes (the header's time stamp is fixed at `1970-01-01T00:00:00`).

```sh
netsmith dev board3d examples/four_layer.nsm --step four_layer.step
netsmith dev board3d examples/two_boards.nsm --board TwoBoards/led --step led.step
```

- **Millimetres, Z up, the frame above**: the outline's bottom-left corner on the top face is
  the origin. Every solid is where the scene puts it; no part has a transform of its own.
- **An assembly.** The root product is named by the board's label. Its children are `board` and
  one product per part with a body, by path: the product's id is the part's path, its name the
  designator (the name the CAD tool's tree shows), its description the part's kind and where its
  height came from (`Resistor; height catalog`, _Height provenance_).
- **Exact solids**: planes and cylinders, so a hole's diameter can be measured and its centre
  snapped to. The board runs through its chosen thickness (`board.thickness`, from `-thickness`
  to 0) with its outline (its rounded rectangle, or a `polygon`'s own lines and arcs, an arc a
  cylinder), its cutouts and every drilled hole, round or a slot. A part is
  its _Package shape_, one solid per piece named `body`, `metal` or `mark`, or else its body box
  from its face to its far end (`body`); pins that stand out of the far face by a stated length
  are named `pins`: one solid per pin of a pin header or socket, from the far end of its
  protrusion up through the board to the part's face, else one box of its pads. A BGA's balls are the one shape made of flat faces: the 3D view's
  polygons of an ellipsoid, which STEP has no exact surface for. A body box that a mark sits
  level with ends 0.02 mm short of it, as the 3D view draws it; the part's top is still its
  height.
- **A part of unknown height has no solid**: its body's outline is a closed polyline on its face,
  and its description says `height unknown: outline only`. Never a guessed height (ADR 0094).
- **A part drawn from its STEP model** ([above](#a-parts-step-model)) holds the model's own
  solids, copied from its file with no tessellation (ADR 0108): each solid's entities, the
  styles that colour them and everything they refer to, renumbered in the order of their ids,
  with every number as the file has it. Each solid is a child product of the part's
  (`<path>:<solid name>`), in a representation with the model's own units (an inch model stays
  in inches), placed where the scene draws it by an `ITEM_DEFINED_TRANSFORMATION`; a solid the
  file places twice is copied once. The part's description names the file and its SHA-256
  (`Header1x2; height standard; drawn from models/usb.step (sha256 ...)`). A model that places a
  solid in a mirror, which an assembly cannot hold, is a warning, and the export draws that part
  with its generated shape.
- **Colours** are the 3D view's light palette: the board the top mask's green (the laminate's
  colour on a board with no mask), a body dark grey, metal light grey, a mark white, an unknown
  part's outline orange.
- **Left out**: the copper, the mask and silkscreen, a hole's plating and the height limits. They
  are in the `.glb`.
- **Size**: about a fifth of the `.glb`, or less, since the copper is left out: `led` 23 kB,
  `four_layer` 88 kB, `rp2350_minimal` 372 kB, `orbit` 776 kB.

### In the fab package (STEP)

`netsmith board fab` writes the STEP file of each board it makes as `<board>.step` into the board's
folder in the package (`fab/<Board>/<Board>.step`), beside the `.glb`, `fab-notes.txt` and the
`.kicad_pcb`, and not inside the Gerber zip. It needs no KiCad (ADR 0097), and `project order`
writes it for each board of the order.

- **Which board.** The board `fab` made, placed and routed. The STEP holds no copper, so the
  routing does not change it: the file is byte for byte what `dev board3d --step` writes for the same
  placement. A board `fab` writes as INCOMPLETE has the STEP of its routed part, which is the same
  board.
- **Off.** `board fab --no-step` leaves it out for one run, and `step = false` under `[project]` in
  `netsmith.toml` leaves it out for the project; the flag wins where both are given (the flag only
  turns it off: remove the key to turn it back on). `--no-glb` and `glb = false` do not touch it,
  nor the other way round. A run that leaves it out removes the `<board>.step` of an earlier run,
  so that the folder never holds the board of another layout.
- **If it cannot be written** (the folder is not writable, say) `fab` goes on: the package is
  complete without it, and a `warning:` line in the run's output and in `fab-notes.txt` says
  which file was not written.

## A part's STEP model

A part whose `.model.file` names a STEP file of the project (ADR 0108; the guide's _A part's
STEP model_) is drawn from that model in place of its generated shape, and so is a part that states none and
whose footprint has a model in the project's model table (`[models] folder` and `[[model]]` rows
of `netsmith.toml`, the guide's _A model table_). netsmith reads the file
with its own reader (`crates/netsmith-3d/src/step/read/`), once per build and again only when
its bytes change, and draws its triangles at 0.01 mm.

- **Where it goes.** The model's frame is the one KiCad gives a footprint's model, so that the
  numbers of a footprint's `(model ... (offset (xyz x y z)) (rotate (xyz rx ry rz)))` line can
  be copied into `.model.x` ... `.model.rz`: x along the footprint's x, **y up the footprint as
  the footprint editor shows it** (a footprint's own y runs down, so the model's `+y` is the
  footprint's `-y`), z out of the part's face. Each point is turned about x by `-rx`, then about
  y by `-ry`, then about z by `-rz` (a positive angle turns clockwise seen from the axis's
  positive end, as KiCad turns a model), then moved by the offset, then put on the board as the
  footprint is: turned with the part, mirrored and hanging down on the bottom face. This is KiCad
  9's order (`STEP_PCB_MODEL::getModelLocation`: "aOrientation is applied -Z*-Y*-X, b. aOffset
  is applied", the footprint's y negated and the offset's not), and `crates/netsmith-3d/tests/step_model.rs`
  checks every vertex against that chain on both faces.
- **A drawing, never a height.** The height, its provenance, the height limits, the overlaps and
  every report measure the part as before. A model whose top is above the part's height by more
  than the reader's 0.01 mm is a warning naming both figures:

  ```text
  warning: Board: the model of `usb` (`models/usb.step`) stands 3.260 mm out of its face, above the part's height of 3.160 mm (catalog); the model is drawn and never gives a height, so if the model is right state `.usb.height &= 3.26mm`
  ```

- **When it is not drawn.** A file that is not there, or that the reader refuses (an entity it
  does not read, a face it cannot cut into triangles: the message names the entity and its
  line), is a warning, and the part keeps its generated shape. A model is never half drawn.
- **Where it shows.** `view 3d`, the `.glb` (and so the editor's 3D view) and the STEP export
  draw it, whatever the part's height. In the `.glb` and `view 3d` it is the model's triangles,
  one mesh per colour, each in the colour the file gives its faces (a material
  `model:#rrggbb` after the fixed materials) or `body` where it gives none; the STEP export copies its
  solids exactly ([below](#the-step-file)). `dev board3d --format json` lists it per part
  (`parts[].model`), and the `.glb` records its SHA-256 in the part's node, so a changed model
  shows in a diff. `fab-notes.txt` names the parts drawn from a model: the `.glb` and `.step` hold
  the model, and are the user's to share only as its maker's license allows.

## The editor's 3D view

The PCB section of the editor (`netsmith view editor`) shows the board in 3D: `3D` in the toolbar's
`2D | 3D` switch, or the key `D`. It displays the `.glb` file above, the one
`dev board3d --glb` writes, for the board and placement the 2D view shows; when the board is edited,
routed or built again it fetches the file again and keeps the camera.

What it is:

- **netsmith's own data, and only that.** The board as its stackup makes it, the holes, each part's
  body to its known height (its package shape where the footprint generator made the footprint,
  else a box; a part's own STEP model where the project names one, in the model's colours, and
  the hover adds `Drawn from <file>`), the height limits as see-through volumes (in the error colour when a part breaks
  one) and the pins out of the far face where their length is stated. The copper of each net,
  the solder mask with its openings (a second tone over copper, in the colour the board states for its mask: `.process.stackup.mask_colour`, issue #771, else the theme's own), the gold finish of the bare
  copper and the silkscreen are in the same file, and the view draws each mesh by its
  material's name in the theme's colours.
- **Honest about heights.** A part's body (its `body` material, not its leads or marks) is tinted
  by where its height came from: stated in the design, from the catalog row, or the package
  standard's maximum (a colour of its own, ADR 0106). A part with no known height is a flat hatched outline on its
  face, never a box of a guessed height (ADR 0094). A chip says how many parts have a known height
  (_Height coverage_), and how many of those are a package standard's ("3 of 4 parts have a known
  height (1 from the package standard)"); it lists the parts with none, and a click on one selects it. A hover names a part's
  designator, its height and where the height came from. A package shape is built to that
  height and adds none: its highest point is the part's height. A pin header is the one shape
  with a height of its own below that: its plastic, 2.5 mm at 2.54 mm pitch and 2.0 mm at
  2.0 mm, from the makers' drawings that `data/jlcpcb/README.md` names; the pins go on up to the
  part's height, which for a header is the tip of its pins (8.9 mm for the catalog's 2.54 mm
  headers). A header shorter than its plastic is drawn as tall as its height.
- **A project's own pin header is drawn as one.** A footprint read from a file (a project's
  `.pretty` library, KiCad's) whose name starts as KiCad names a vertical header or socket
  (`PinHeader_2x18_P2.54mm`, `PinSocket_1x04_P2.00mm`, then the end of the name or `_` and
  anything) and whose pads are what that name says (rows x pins round plated holes on a full grid
  at that pitch, inside its `F.Fab` body) is drawn with the generated header's shape: its body
  as the plastic, to the family's figure, and a post on each pad up to the part's height (a
  socket: the body to its height, with an opening over each pad). Both must agree; any other
  file footprint is the box of its body. The plastic is the family's figure, not the part's
  own (the example's Samtec TSW prints .100 in, 2.54 mm, where the family's is 2.50 mm).
- **Pins through the board where their length is stated.** A pin header or socket, generated
  or drawn as one, whose `.pin_protrusion` is stated has each pin drawn from the far end of
  the protrusion up through its hole to the face it stands on, the family's square section
  (0.64 mm at 2.54 mm pitch). Another part of a stated protrusion has the box of its pads out
  of the far face, whose pins' section the data does not hold. A part of no stated protrusion
  has none: how far its pins stand out is unknown, not zero, and none is drawn. The case fit
  measures the box in both cases.
- **One selection with the rest of the editor.** A click selects a part in every view (the 2D
  board, the schematic, the tree, the bill of materials), and a selection made in any of them is
  lit here; the hover is shared the same way. A double click opens the part's declaration in the
  source.
- **A picked part moves here as in the 2D view.** A drag that starts on a picked part moves the
  selection in the board's plane: the part taken ends on the grid of the 2D view's toolbar, a part
  too tall for a height limit stops at its edge (its tip says which limit held it), and the drop
  writes `<stem>.pcb.toml` through the same edit as a drag in 2D, so the scene, its findings and
  the 2D view are placed again from it. A locked part does not move. With parts picked, `R`
  (`Shift+R` the other way), `F` and `L` rotate, flip to the other face and lock or unlock them,
  and the arrow keys nudge them along the board's axes (`Shift` for ten steps), whichever way the
  camera looks; `Ctrl+Z` undoes. The parts move only in the plane: their height is the face they
  are on. In a system's scene parts are not dragged (each member has a frame of its own).
- **A camera to look with.** A drag anywhere but on a picked part orbits, right or middle drag
  pans, the wheel zooms at the pointer; top, bottom, front, back, left, right and isometric views (`T`, `B`, `I` and the bar),
  a flip to the other face (`Shift+F`), fit (`0`, or `F` with no part picked), and perspective or
  orthographic (`P`); with no part picked the arrow keys orbit (`Shift` to pan).
  The colours follow the editor's theme. With reduced motion the camera jumps instead of moving.
- **Ways of looking**, in the bar at the bottom left (and the palette), none of them data:
  - **X-ray** (`V`): the board, the mask and the bodies see-through, so the inner copper, the
    vias and the pads under parts show.
  - **Lit nets.** A net hovered or picked in the nets list, the problems dock or the schematic,
    or a pad clicked here (any copper while in x-ray), is lit on every layer with its vias'
    barrels, and the rest is dimmed and seen through. It is the page's one net selection.
  - **Colour by** (`C` steps through them): _height provenance_ (the default, above), _kind_
    (each body by the part's `category` in the file: IC, connector, resistor, capacitor and the
    rest) or _height margin_, a height map: each body by its `margin_mm` to the height limit over
    it, red when too tall, amber at no margin blending to green at 1 mm or more, grey where no limit
    is over it. Each has its legend. A part of unknown height stays hatched in all three.
  - **Case** (on a board with a case model, in the tools beside _Layers apart_): `Case` hides and
    shows it and `Solid` draws it opaque instead of see-through (`Shift+C` steps through
    see-through, solid and hidden), as `view 3d --case` does. It is see-through at every start.
    A board with two or more case models also shows one checkbox for each, by name, above the
    legend: unchecking one hides that model alone, whatever the mode (as `render --case
    hidden:<name>` does), and a model lit by name or by a finding shows again. A model is drawn
    in the colours its STEP file styles it in where it has them, or in the `Color` its `.color`
    states (issue #756), in the same see-through or solid look; the case's edges keep the
    theme's own ink.
  - **Height preview** (`H`), labelled "preview at N mm" (N from 0.1 to 50 mm, 1 mm unless
    changed): stands the parts of unknown height up at N mm, striped and see-through in a colour of
    its own, under a "Preview" label that says how many parts it stands up and that it is not a
    height (ADR 0105). Nothing else reads it: not the coverage chip, a check, a finding, a report
    or a written file. It is off at every start.
- **A system's boards together.** On a board of a system, the list at the start of the view's
  bar has `System <name>` above the system's boards: it shows the
  [system scene](#a-systems-boards-together-the-system-scene), every board placed against the
  others by its mates (`GET /api/pcb/3d?board=<System>` serves the system's `.glb`, each board as
  the 2D view has it placed). A chip says how many boards and the mated heights, and lists the
  findings across the boards; a click on one flies the camera to its parts. A part of another
  board picked here makes that board the page's (its 2D board and schematic follow) and selects
  it there; the view stays on the system and the camera where it is. A net is its board's
  (`led/GND`): the net picked on the page's board is lit on that board alone, and copper of
  another board picked makes that board the page's and lights its net there. The section cuts
  every board, each in its own stackup's bands; the layers apart pull each board's stackup apart
  and move the boards apart with them, the base staying where it is, so that their layers do not
  meet. A checkbox per board, under the chip, shows or hides it (the last one shown stays): a
  hidden board is not drawn, picked, cut or framed.
- **Findings in 3D.** A finding picked in the problems dock or the board's findings list flies
  the camera to its parts (or to its limit, when it names no part) and lights them; the limit it is
  about is lit too, and a broken limit's volume pulses once (not with reduced motion).

Its tools, in the bar under the camera's (each also a command of the palette):

- **Measure** (`M`; `Esc` leaves it). A click sets a point and a second click measures from it:
  the distance and its parts along x, y and z (`dx`, `dy`, `dz`, in mm with two or three
  decimals), drawn as a line and a label that stay when the camera moves, listed in the tool's
  panel, removed one by one or all at once (Clear all, or the command "3D view: Clear the
  measurements"). A point snaps, in this order, to a pad's centre (from the 2D scene; a pad under
  a body is hidden by it and is not snapped to), a corner (of a body, or of the board's outline),
  the board's edge, the top of a body (its exact height) and the board's top or bottom face; the
  target and its coordinates show while the pointer is over it. With one part picked
  (Shift+click picks while measuring) the panel and two upright lines give its height above its
  face and its margin to the height limit above it (the least, where several are), from the
  file's numbers; a part of unknown height has neither.
- **Section** (`S` on or off; `X`, `Y`, `Z` across that axis). The scene is cut at a place in mm
  of [the frame](#the-frame), dragged with the handle or typed; the side nearer the camera is not
  drawn, as `netsmith view 3d --section` decides. The cut of every closed solid is filled in its
  colour, and the board's laminate is drawn as its layers, so the cut shows the stackup as bands
  at their true thickness: the mask, the copper where the file has it, the core and the prepreg
  in two laminate tones (a copper layer's band is the insulator round its copper, as the render
  draws it).
- **Layers apart** (`E`). The stackup pulled apart along z, eased (at once with reduced motion):
  each layer of `layers` (and each face's silkscreen, where the file has it) as a sheet of the
  board's outline, with its name, its kind and its thickness beside it. A copper layer is a
  see-through sheet with its copper, where the file has it; the parts and the height limits lift
  with the face they stand on. `E` again puts them back. The measure tool waits until they are.
- **Copy as command** (the `…` menu, or "3D view: Copy as a netsmith view 3d command"). The
  `netsmith view 3d` command that draws the view: its view (the nearest of the command's, said
  when the camera is turned from it), its section, what is lit as `--highlight` (the parts picked
  by designator, the net picked as `net:<name>`, the limits lit as `limit:<name>`, the case
  models lit as `case:<name>`, the modules lit as `module:<path>`), the dark
  theme and the lens.
- **Modules lit** (issue #1129). All the parts of a module instance are lit at once, in the 3D
  view and the 2D one, each module in its own colour (six, round again after the sixth; a
  palette for each theme, the same as `view 3d` and `view pcb` draw), and the other parts are
  dimmed: where a module's parts are and how far they spread shows at a glance. In the PCB
  panel's Modules tab, the pointer on a row lights that module while it is there, and a click
  keeps it lit (and picks its parts, and the module in every view); Ctrl or Shift and a click
  adds a module, and a click on one lit takes it off ("Clear" puts them all out). A part's
  inspector has "Light" for the part's module, with the modules around it to choose from; a
  module picked in the schematic (a card of its overview) or with go to anything is lit too.
  A part of a module lit is drawn in the module's colour even when it is picked; its edges say
  it is picked. A module is every leading part of a part's path that ends before a `.` or a `[`
  (`reg`, `radio.row_a`, `bank`), as `layout regenerate` and `layout summary` read it.

What it is not:

- **Not an editor of anything but placement.** In 3D a part is moved, turned, flipped and locked
  as in the 2D view, which writes the layout file (ADR 0032); tracks, vias, keepouts and outlines
  are edited in 2D.
- **Not a model library.** No third-party 3D model is bundled or downloaded: not KiCad's, not a
  maker's (ADR 0105). The one STEP file drawn is one the project names for a part and keeps in its
  own tree (ADR 0108, [above](#a-parts-step-model)). Otherwise a body is a box, or a shape made
  from the footprint generator's own numbers. Still boxes, because the data
  does not hold their lead span and width yet (each family is added with a sourced row, one at a
  time): SOT-343 (SC-70-4), SC-70-8, the DPAK of four or five lead pads (TO-252-4, -5), the
  D2PAK of four to nine (TO-263-4 to -9) and SOT-89-5, and the mechanical items (holes,
  fiducials, test points). SOT-223 is drawn with its three pins and its wide tab (dimensions and
  sources in
  `crates/netsmith-pcb/src/generate/sot.rs`), and SOT-89-3 with its three short leads and the
  wide tab of pin 2 that runs under the body and out of the other side, and the DPAK and D2PAK
  of two or three lead pads with their two outer leads and the tab out of the other side and flat
  under the body (a three-pad package's centre lead is a cut stub in every outline read, so it
  is not drawn); both in `crates/netsmith-pcb/src/generate/tab.rs`. SC-70 with three, five or six
  leads (SOT-323, SOT-353, SOT-363) has the gull-wing leads of the makers' drawings (in
  `crates/netsmith-pcb/src/generate/sot.rs`). The molded diodes are drawn with two terminals and
  a cathode band: gull-wing for SOD-123 and SOD-323, J-bend and folded under the body for SMA,
  SMB and SMC (dimensions and sources in `crates/netsmith-pcb/src/generate/diode.rs`).
- **Not a check.** The tools measure the file's numbers and change nothing: a measurement, a
  section or the layers apart are the picture only, and no report or file reads them. The findings it shows (`too_tall`, `height_unknown`, `height_unchecked`, `body_overlap`) are the
  scene's, from the same numbers `fab` checks; the view decides nothing of its own.
- **Not on the network.** three.js is in the editor's binary, in a chunk of its own that the page
  loads the first time 3D opens (at most 250 kB gzipped, held by a test in
  `crates/netsmith-editor/tests/bundle.rs`); nothing is fetched from elsewhere (ADR 0019). It
  needs WebGL 2; without it the view says so and the 2D view works as before.

## Driving the editor's 3D view: `/api/view`

An agent can do in a running editor what a person does in its 3D view, with the names of
[`netsmith view 3d`](#pictures-for-agents-netsmith-view-3d), and read back what the page shows.
Three routes of the editor's server, behind the same guard as every other route (the Host is
`127.0.0.1:<port>` or `localhost:<port>`, an `Origin` must be the editor's own, and the `POST`
carries `X-Netsmith: 1`):

```sh
port=8080   # the editor's, as `netsmith view editor` prints it
curl -s localhost:$port/api/view                                          # the state, as JSON
curl -s -X POST -H 'X-Netsmith: 1' localhost:$port/api/view \
  -d '{"board":"LedExample","view":"top","highlight":["J1"],"xray":true}' # change it
curl -s localhost:$port/api/view/picture -o view.png                      # what the canvas shows
```

The page draws the view, so a page must be open: the server carries each ask to the page over
its socket (`/api/events`) and answers when the page has. **The page driven is the one focused
last**: the window that last got the focus, or the page opened last when none has said so since.
The others are not told.

**`GET /api/view`** answers what the page shows now:

| Field | What it is |
|---|---|
| `board` | the board the PCB section is on (`BoardSummary.name`, `Demo/main` for a board of a system), or the system (`Demo`) while the 3D view shows its [System view](#a-systems-boards-together-the-system-scene); null with none |
| `member` | in the System view, the member the page's board is (`main`); absent otherwise |
| `shown` | the 3D view of that board (or system) is on screen and drawn; when false, the next five are absent |
| `view` | the view of `view 3d` the camera is at (`top`, `bottom`, `front`, `back`, `left`, `right`, `iso`, `iso-bottom`), within a few degrees; absent when it is turned from all of them |
| `camera` | `position` (the eye), `target` and `up` (the screen's up), each `[x, y, z]` in mm of [the frame](#the-frame); for an orthographic camera the eye is where a perspective one would show the same at the target |
| `ortho` | true for the parallel projection |
| `section` | the cut as `--section` writes it (`x=13`), absent with none |
| `exploded` | the stackup pulled apart |
| `command` | the `netsmith view 3d` command that draws the view, as "Copy as command" gives it |
| `highlight` | what is lit, as `--highlight` names it: the parts picked by designator, the net picked as `net:<name>`, the limits lit as `limit:<name>`, the case models lit as `case:<name>` (one lit by name, or the model of a solid a picked finding lights), the modules lit as `module:<path>`; in the System view a part, a net and a module are their member's, `led/J1`, `net:led/GND` and `module:led/reg` |
| `modules` | the modules lit in the 2D and 3D views, in the order of their colours: each its `path`, its `colour` (`#rrggbb`, in the page's theme) and its `parts` by designator; `[]` with none |
| `selection` | the page's selection: parts by designator, one `net:<name>`, or one `module:<path>` |
| `hover` | what the pointer (or a row of another view) lights: a designator or `net:<name>`; absent with nothing |
| `case` | how the case model is drawn, `hidden`, `see-through` or `solid`, as `--case` names it; absent when the board has no case model |
| `caseHidden` | the case models hidden one by one, by name, as `--case hidden:<name>[,<name>]` names them; absent when none is |
| `xray`, `colourBy`, `heightPreview` | x-ray; `provenance`, `kind` or `margin`; the preview's height in mm while it is on, absent when off |
| `theme` | `light` or `dark`, as `--theme` names the page's palette (read-only) |

**`POST /api/view`** takes a JSON object with any of these, and answers with the state above once
the page has made the change and drawn it (a camera move is eased as a person's is, at once with
reduced motion or in a hidden tab). It opens the PCB section in 3D on `board`, or on the board the
page is on (`{}` only opens it):

| Field | What it does |
|---|---|
| `board` | the board to show, or a system's name for its System view (on the member the page is on, else the first); a name the project does not have is `404` with the list of its boards and systems |
| `view` | a view of `view 3d --view`: the camera looks at the board's middle from that side, framed to fit, as the view's bar and keys move it (`iso` is the key `I`'s view, a few degrees from render's corner; `iso-bottom`, which the bar does not have, is render's) |
| `camera` | `{"position": [x, y, z], "target": [x, y, z]}` in mm of the frame (an `up` is not taken: the view keeps z up); not with `view` |
| `section` | `x=13`, `y=8`, `z=-0.8` as `--section` reads it, or `none` |
| `highlight` | `["J1", "net:GND", "limit:lid", "case:lid", "module:reg"]`, as `--highlight` reads it (an item may be comma-separated): the parts or the net become the page's selection, the limits are lit, the case models (ADR 0109) are lit in the selection's colour and shown if the `Case` toggle hid them, and the modules are lit in the 2D and 3D views, each in its own colour in the order given; it replaces what was lit, and `[]` lights nothing |
| `select` | the page's selection alone, as a click makes it: parts, one `net:<name>`, or one `module:<path>` (which is lit too, as a module picked in the schematic is); the limits and case models lit stay (a `limit:` or `case:` here is refused); not with `highlight` |
| `xray`, `exploded` | true or false |
| `case` | `hidden`, `see-through` or `solid`: how the case model is drawn; refused (`409`) on a board with no case model, and in the System view, which draws none |
| `caseHidden` | the names of the case models to hide one by one (an item may be comma-separated), whatever `case` says; it replaces the list, `[]` shows every model, a model lit by `highlight` in the same change is shown; refused (`409`) as `case` is, and `400` with the list of the board's case models for a name it has none of |
| `ortho` or `perspective` | the lens: `"ortho": true` is `"perspective": false` |
| `colourBy` | `provenance`, `kind` or `margin` |
| `heightPreview` | a height in mm (0.1 to 50) turns the preview on at it; true or false turns it on or off |

In the System view a part, a net and a module are their member's: `led/J1` (or the path,
`led/power_in`), `net:led/GND` (`led/net:GND`, `view 3d`'s spelling, is the same) and
`module:led/reg` (`led/module:reg` too). The page's selection and the modules lit are one
board's, so the ids of `highlight` and `select` are of one member, which becomes the page's board
as a click on it does; ids of two members are refused (`view 3d --board System` lights them all),
and a designator without its member (`J1`) is an id the system does not have, refused with the
list. A case model is one board's and the System view draws none, so `case:<name>` there is
refused with that reason.

The change is checked against the board's scene before any of it is made, and one that is
refused changes nothing (only the PCB section has been opened). An id the board does not have is
`400`, with the message `view 3d` gives: it names the id and lists the parts, nets, limits, case models and modules
the board has (a case model whose file is not there or cannot be read is not drawn, so it is not
one of them, as for `view 3d`). The editor's selection holds parts or one net, so `highlight` with two nets, or with
parts and a net, is refused, where `view 3d --highlight` draws them all. `theme` is refused: the
theme is the person's own setting for the whole editor, not a view of the board (`view 3d --theme`
draws either).

**`GET /api/view/picture`** answers a PNG of the 3D canvas, drawn for the ask: what the person
sees in the view, at the canvas's size in device pixels, without the overlays (the bars, the
labels, the tooltip). `409` when the 3D view is not on screen.

| Status | When |
|---|---|
| `400` | a change of the wrong shape (a field the server does not know, a view that is not one, `view` with `camera`, `ortho` with `perspective` saying the opposite) or one the page refuses (an id, a section, a preview height) |
| `403` | the guard: another Host or Origin, or a `POST` without `X-Netsmith` |
| `404` | a board the project does not have |
| `409` | no page is open (the answer says which address to open), the page closed before it answered, the 3D view is not on screen (a picture), cannot draw (no WebGL 2), or the board has no stackup to pull apart |
| `504` | the page did not answer in time: 10 s for a read or a picture, 45 s for a change (the first loads the 3D view and the board's scene); a page loaded from an older editor does not answer at all, so reload it |

Nothing here changes the design or a file. The camera moves, the picture is cut, lit or seen
through, and the selection picks parts, as a person's clicks would; a part is still moved only in
the 2D view.

## Driving a running editor: `netsmith view editor-3d`

`netsmith view editor-3d` is the command for the routes above, with the flags of
[`netsmith view 3d`](#pictures-for-agents-netsmith-view-3d) where they apply, so that an agent
switches between the two by changing the verb. `view 3d` draws a picture of the source on its own
(no editor, no page, a theme of its choice, deterministic bytes). `view editor-3d` shows what the
editor's page shows, the view a person is looking at, and needs `netsmith view editor` running with
a page open.

```sh
netsmith view editor-3d                                              # the state of the page: a short summary
netsmith view editor-3d --format json                                # the route's JSON as it came (the table above)
netsmith view editor-3d --view top --highlight J1 --picture j1.png   # light J1, look from the top, save the page's picture
netsmith view editor-3d --board TwoBoards/led --section x=7 --xray   # another board, cut at x = 7 mm, seen through
netsmith view editor-3d --highlight none --section none              # nothing lit, no cut
netsmith view editor-3d --port 9001 --colour-by margin --height-preview 2.5 --layers-apart
```

`--port` is the editor's (8787 unless `netsmith view editor --port` said another). With no flag that
changes something, `view editor-3d` reads the page and prints its state: the board, the view and lens, the
camera, the section, what is lit and selected, x-ray, the colouring, the height preview, the
theme and the `netsmith view 3d` command that draws the same. `--format json` prints the editor's
JSON instead, as it came. With a flag that changes something, it makes the change, waits until the
page has drawn it, and prints the state that results. The page driven is the one focused last.

| Flag | The route's field | Notes |
|---|---|---|
| `--board <name>` | `board` | `System/member` for a board of a system, `System` for its System view (ids then `led/J1`, `net:led/GND`; the summary adds `member:`) |
| `--view top\|bottom\|front\|back\|left\|right\|iso\|iso-bottom` | `view` | as `view 3d --view`; the editor's `iso` is the key `I`'s view |
| `--section x=<mm>\|y=<mm>\|z=<mm>\|none` | `section` | as `view 3d --section` |
| `--highlight <id>[,<id>...]`, repeatable | `highlight` | as `view 3d --highlight` (`module:<path>` too, each module in its own colour; the summary prints each module lit as `module reg: #ff5fa2, C1, L1, U1`); `--highlight none` lights nothing |
| `--xray` \| `--no-xray` | `xray` | |
| `--ortho` \| `--perspective` | `ortho` | |
| `--select <id>[,<id>...]`, repeatable | `select` | the page's selection alone, as a click makes it: parts, one `net:<name>` or one `module:<path>`; `none` clears it; not with `--highlight` |
| `--colour-by provenance\|kind\|margin` | `colourBy` | `--color-by` too |
| `--height-preview <mm>\|on\|off` | `heightPreview` | 0.1 to 50 mm |
| `--layers-apart` \| `--no-layers-apart` | `exploded` | the stackup pulled apart or together |
| `--case hidden\|see-through\|solid\|hidden:<name>[,<name>]` | `case`, `caseHidden` | as `view 3d --case`; the flag repeats (`--case solid --case hidden:lid`), and any `--case` replaces the list of the models hidden (a mode alone shows every model again); a board with no case model refuses it |
| `--format json` | | print the JSON of the state, not the summary |
| `--picture <file.png>` | `GET /api/view/picture` | after the change, save what the canvas shows; with no other change flag it opens the 3D view first, as `POST {}` does |

There is no `--theme`, `--size`, `--out` or `--no-caps`: the theme is the person's own setting for
the whole editor (the state reports it; `view editor-3d --theme` says so and exits 2), the picture has the
canvas's size, and the picture is saved with `--picture`, as `view 3d` saves its own. A camera at a place (`camera`) is not a flag: use
`--view`, or `curl` the route.

Exit status: 0 when the page answered; **2** with the message on stderr when a change is refused
(the page's message, as the route sends it: an id the board does not have comes with the parts,
nets and limits it has), when no page is open (`no editor page is open; open
http://127.0.0.1:<port>`), when the editor does not answer in time, and when nothing is listening
on the port (the message says to start `netsmith view editor`). Flags that cannot work (`--theme`,
`--ortho` with `--perspective`, `--highlight` with `--select`, a view or colouring the editor does
not have) are refused before anything is asked. A refused change changes nothing. Like the routes,
the command never changes the design or a file; `--picture` writes only its PNG.

## Pictures for agents: `netsmith view 3d`

`netsmith view 3d` places the board exactly as `dev board3d` does (the same code: the pick lock, the
physical file and the layout file are read, nothing is routed, nothing is written but the
picture), makes the scene's meshes (`netsmith_3d::meshes_of_scene`, the ones the `.glb` file is written
from) and draws them to a PNG with netsmith's own software rasterizer
(`netsmith_3d::render_view`, ADR 0105). It is for an agent that can read an image, a golden test
and a person without a 3D viewer: **no GPU, no browser and no KiCad**, and the same source and
options give the same bytes on every machine (all geometry is `f64` arithmetic in a fixed order,
coverage is decided in integers, and there are no threads).

```sh
netsmith view 3d examples/led.nsm                              # LedExample-iso.png, 1600x1000
netsmith view 3d examples/led.nsm --view top --picture top.png     # straight down at the top face
netsmith view 3d examples/led.nsm --highlight J1               # the part lit up, the rest dimmed
netsmith view 3d lidded.nsm --highlight limit:lid --xray       # a height limit's volume, in x-ray
netsmith view 3d cased.nsm --highlight case:lid                # a case model, see-through, lit
netsmith view 3d buck.nsm --highlight module:reg,module:usb      # two modules, each in its own colour
netsmith view 3d cased.nsm --case solid                        # the case opaque, hiding the board inside it
netsmith view 3d cased.nsm --case hidden:lid                   # every case model but the lid, see-through
netsmith view 3d examples/led.nsm --view front --section x=7   # cut at x = 7 mm
netsmith view 3d examples/four_layer.nsm --view right --section x=13   # the stackup in the cut
netsmith view 3d examples/four_layer.nsm --view right --section x=13 --no-caps   # the cut left open
netsmith view 3d examples/two_boards.nsm --board TwoBoards/led --view iso-bottom --theme dark
```

The command prints the path it wrote. Read the file with the image viewer of the agent (or
open it): a picture to look at, with the numbers from `dev board3d --format json` to quote.

| Option | What it does |
|---|---|
| `--view` | `top`, `bottom`, `front`, `back`, `left`, `right`, `iso` (the default) or `iso-bottom`. See the table below. |
| `--picture <file.png>` | Where to write; default `<board>-<view>.png` in the current folder (a board of a system, `System/member`, is `System-member`). The folder must exist. |
| `--size <w>x<h>` | The picture in pixels; default `1600x1000`. 64 to 8192 a side and at most 16 million pixels, else exit 2. |
| `--section x=<mm>` (or `y=`, `z=`) | One cut at right angles to an axis, at that position in the scene's frame (below). The side nearer the camera is not drawn, so the cut is seen; for a view along the axis the lower side is kept. The cut faces are filled (caps, below). |
| `--no-caps` | With `--section`: leave the cut faces open, as the cut of a hollow shell, and draw the board as one block, as without a section. |
| `--highlight <id>[,<id>...]` | May be repeated. A part by **designator** (`J1`) or **path** (`power_in`), `net:<name>`, `limit:<name>` (a height limit, as `dev board3d` names it), `case:<name>` (a case model, ADR 0109) and `module:<path>` (every part of a module instance, by its path in the design as `layout summary` and the editor's Modules tab name it: `reg`, `radio.row_a`; issue #1129). What is named is drawn in the highlight colour, each module named in its own colour in the order given (the editor's six, light or dark with `--theme`), and the rest is dimmed. An id the board does not have is an error (exit 2) that names it and lists the parts, nets, limits, case models and modules the board has; nothing is written. |
| `--xray` | Every mesh see-through, to look through the board and the bodies. |
| `--case hidden\|see-through\|solid\|hidden:<name>[,<name>]` | How a case model is drawn: `see-through` (the default), `solid` (opaque: it hides the board inside it; x-ray still sees through it) or `hidden` (left out, the picture framed on the board alone). A case model that `--highlight case:<name>` names is drawn see-through, in the highlight colour, in every mode. A board with no case model draws the same in each. `--case hidden:<name>[,<name>]` leaves those case models out and draws the rest as the mode says (the flag repeats: `--case solid --case hidden:lid`); a name the board has no case model of is an error (exit 2) that lists the ones it has. |
| `--theme light\|dark` | The palette; default `light`. The solder mask is drawn in the colour the board states (`.process.stackup.mask_colour`, issue #771), in the palette's tone of it (the mask over copper a lighter one); a board that states none keeps the palette's green. A system's scene (`--board System`) keeps the green: one palette draws every member. |
| `--ortho` \| `--perspective` | Parallel projection (the default, so lengths are comparable) or a pinhole with a 30° field of view. |

The views look at the board's middle, framed to fit it with a margin, in the frame of this
document (millimetres, right-handed, z up, origin at the outline's bottom-left corner on the top
face, y up toward the outline's top edge):

| View | Seen from | In the picture |
|---|---|---|
| `top` | above (+z) | x to the right, y up; the board as the editor's PCB view draws it |
| `bottom` | below (-z) | x to the left, y up: the board turned over left to right |
| `front` | -y | x to the right, z up |
| `back` | +y | z up |
| `left` | -x | z up |
| `right` | +x | z up |
| `iso` | the corner at +x, -y, +z | z up |
| `iso-bottom` | the corner at +x, -y, -z | z up |

`--section` is in the same frame: `z=0` is the top face and `z=-1.6` the bottom face of a 1.6 mm
board, `x=7` is 7 mm in from the outline's left edge, and `y=3.5` is 3.5 mm up from its bottom
edge. A layout-file point (from the top-left corner, y down) is `(x, outline height - y)`.

**A section is a drawing of the stackup.** Where the plane cuts a closed solid, the cut face is
filled (a cap, flat in the plane, in the solid's colour), so the cut reads as a real
cross-section. The board is drawn for it as the stackup `dev board3d --format json` lists (`board.layers`):
a slab per layer at its own Z and true thickness, the **solder mask** in green, the **core** and
the **prepreg** in two laminate tones, and the **copper** of each layer in copper colour where
the plane crosses it (the pads, tracks, pours and via rings the scene has, less the drilled
holes; where a layer has no copper at the cut, the insulator it is embedded in: the mask for
an outer layer, the prepreg for an inner one). A plated barrel is a ring of copper 25 µm thick
(a picture's figure, not the fab's), so a cut through a hole shows two strips of copper either
side of it. A part's body, its pins and a height limit's volume are cut solid. No line is drawn
between the bands. The layers are to scale: at the default size a whole board's 10 µm mask and
35 µm copper are a fraction of a pixel, so to read the bands, look at a narrow board or use a
camera framed on the edge (the library's `Camera`, with `netsmith_3d::meshes_of_scene_section`
for the meshes); the picture is a view of the scene, and a copper layer's polygons are not
checked against the Gerbers here.

What is drawn is what the scene has: the board (laminate with its outline, cutouts and drilled
holes), the solder mask with its openings (dark green over laminate, lighter green over copper),
the copper of every layer net by net (gold where the mask is open), the silkscreen in white, the
plated barrels, each part's body as a dark box from its face to its height (or its package
shape), a part of **unknown height as a flat orange outline** on the board (never a
box, ADR 0094), pins that stand out below the far face where the design states a protrusion, and
each height limit as a see-through blue volume, red where a part is too tall for it. `net:<name>`
lights that net's copper on every layer and its vias' barrels. A picture
is a view of the scene and not a check: the numbers of `dev board3d --format json` are.

Exit 0 when the picture is written, 1 when the board does not build or cannot be placed (the
error is `fab`'s), 2 when the command cannot start, an option is wrong (a view, a size, a section,
a theme, an id of `--highlight` the board does not have) or the file cannot be written.
