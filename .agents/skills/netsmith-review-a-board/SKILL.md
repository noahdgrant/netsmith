---
name: netsmith-review-a-board
description: Review a routed netsmith board as a layout reviewer does - routing quality (long nets, layer hopping, loops, nudges, vias side by side, duplicate ways, stitching blobs), power, pours and planes, pairs and RF, what the board house gets - and report findings with a place, a number and a fix. Use when asked to review, grade or sign off a board, when a person says the routing or placement looks poor, after a routing round, and before `netsmith-prepare-fab-order`.
---

# Review a board

`board drc` says whether the copper breaks a rule. A review says whether a person would be proud of it: a board can pass every rule and still have loops, stair-steps, a via for every wire and blobs of stitching vias. This skill is the second look. It repeats no flag: `netsmith-inspect-a-board` says which picture or number answers which question and how to read a picture, `netsmith-route-a-board` has the levers that fix copper, and `netsmith-use-layout` the ones that fix a place.

A review changes nothing in the project. It ends in a report the person can act on, or hand to the agent that routes.

## Loop

1. **Floor.** `netsmith board check`, `netsmith project lock --check` and `netsmith board drc --format json --frame outline`. Group the findings by rule and quote each count. A finding is open until the person has waived it by name; a waiver is theirs, never yours.
2. **Measure.** `netsmith board nets --format json --frame outline` gives each net's routed and straight length, vias and layer changes, each pair's skew, and the `quality` section: the router's objective (the routed length over the straight length, the nets over twice theirs), the defects of each net and a line for each power net. `netsmith routes show --format json --frame outline` gives every track and via, for what the quality section does not count. Work out each row of the table below. Every row ends in a number; "looks fine" is not a row.
3. **Look.** Draw each place the numbers name: the worst nets of step 2 and the marker of every finding of step 1, with `netsmith view pcb --region X,Y,W,H --scale 40 --drc`, a layer at a time, and read the picture. A person judges by eye, so the picture is the test of a number. Keep one crop of each kind of defect for the report.
4. **Read the notes.** `netsmith board fab --for-review --locked --offline --out <scratch>` into a folder outside the project, then read `<scratch>/<Board>/fab-notes.txt` whole (`netsmith-inspect-a-board`, _Read `fab-notes.txt` in a review_, has why each flag and what it leaves alone). If `--locked` stops it, the pick lock is stale: that is a finding, and you do not update the lock.
5. **Walk the areas** below. Take the command, say what it printed.
6. **Report** as the last section says, and remove the scratch folder.

The review is done when every defect row has a number, every area has been walked, and every marker of `view pcb --drc` has been looked at and named a finding or a note.

## Defects, and how to measure each

The thresholds are starting points, not rules: a person may change them, and none is a netsmith limit except where the row says so. Say the number and let the person judge.

The `quality` section of `board nets` counts its defects over the nets no zone, pour or plane pours (`board drc` notes the totals as `routing quality:`). A poured net, ground most often, is not in it, apart from its stitching clusters: measure its other vias from `routes show` and `view pcb --stitching`.

| Defect | Measure | Usual fix |
|---|---|---|
| **Long net**: a net far longer than the straight line between its pads | `ratio` of each net; the `objective` of `quality` names the nets over twice their straight length. A ratio up to about 1.5 is usual on a dense board, so look at the picture of every signal net over 2 | move the parts the net runs round (`layout`), route the net again (`routes route NET`, with `--rip` naming the nets in its way) |
| **Layer hopping**: a net that changes layers again and again | `layer_changes` and `vias` of a signal net; start with a picture of each over 2 | give the net a straight run on one layer; move the part that blocks it |
| **Loop**: a net's own track crosses itself on one layer | `crossings` of the net in `quality` | delete the loop's tracks (`routes delete`), then `routes tidy` |
| **Duplicate way**: a second way between the same two places of a net | `duplicates` of the net in `quality` | `routes tidy`, or delete the second way |
| **Nudge or unneeded copper**: a track from a pad's or via's centre to a point still inside it, a dead stub, a dangling via, a track over another of its net | `unneeded` of the net in `quality`; `routes tidy --dry-run` lists what it would remove | `routes tidy`; end a track on the centre of the pad |
| **Short tracks**: a stair-step of tiny segments | `short` of the net in `quality` (straight tracks shorter than two of their widths) | `routes tidy` |
| **Vias side by side**: two vias of one net, each with its own track | `via_pairs` of the net in `quality`; a group no larger than the net's current needs is left out. The `power` lines say each power net's via groups against the vias its current needs | one track to the group, or one via |
| **Stitching blob**: many touching ground vias in one spot of open pour | `stitching clusters:` in `board nets`' quality section (`quality.stitching_clusters` in its JSON): the poured net's vias with no track ending on them, grouped by distance (`--stitching-radius`, 1.3 mm by default), and the groups of `--stitching-min-vias` (4) or more counted, each with its centre. The pour states the most space between stitching vias (`.stitch_pitch`), so one via per pitch meets it | one via per pitch; check the pour with `board fill` |
| **Via count** | `vias` of each net and of the `objective`, split into the poured net's stitching, power and signal | the rows above; stitching is usually the largest share |
| **Open or walled-in pad** | `board drc` `unconnected_items`; `layout check` `walled_in`; `board fill` for unjoined and starved pads | `routes join-pad`, or room |

`board nets --compare FILE` (the JSON of an earlier `board nets --format json`, or a routes file) prints each row a routing round is judged by before and after: use it to review a round against the board before it.

## Areas to walk

| Area | Take | Bad looks like |
|---|---|---|
| Power | `board power`; `board drc` `via_current` and `track_current`; `board nets --currents`, its `track drop` section and its `power` lines | a power net on one via where its current needs several; a track narrower than the net's current wants; a drop over its budget |
| Switching regulators and decoupling | `board nets --power-stage`, `board nets --decoupling`; `board drc` `switch_node_copper` | an input loop through vias; a boot capacitor far from its pin; a decoupling loop with no return copper under it |
| Pours and planes | `board copper`, `board fill`, `view pcb --islands --drc` | removed islands; pads a pour starves; a pad joined by one thin spoke |
| Pairs, RF, length groups | the pairs and groups of `board nets`; `board drc` `pair_skew` and its notes | skew over the limit; a pair coupled for a small share of its length; a via on an RF net that must stay on one layer |
| Placement against routing | `layout summary --format json` (`spread`, `intruders`), `layout summary --between U1.3 C1.1`, `view 3d` | a decoupling capacitor far from its pin; a module spread over the board; a net that detours round a part that could move |
| What the board house gets | `view gerber <scratch>/<Board>`; `fab-notes.txt` from step 4 | a via in a pad, a board under the assembly size, a hole or edge the factory dislikes: read every note |
| Enclosure | `dev board3d --format json` (`margin` of each limit, `unknown_heights`); `board drc` keep-out findings | a part over a height limit; copper inside a keep-out |

## Report

Findings first, most serious first, each with: the severity (blocking: the board cannot be ordered or does not work; should fix: a person would mark it down; note), the place in millimetres from the outline's top left corner with x right and y down (`--frame outline`), the evidence (the command and the number, with the file), and the lever that fixes it. Then the table of defect rows with its numbers, the pictures taken (the command and the path), that `fab` was run into a scratch folder and where, what you could not check, and what a person must decide (a part to move, a stackup choice, a rule to waive). A defect you measured by hand that netsmith does not count is a gap: say so, in words that name no project. Put the verdict last: ready to order, ready after the should-fix rows, or not ready, with the reason.

## Stop and ask

Ask before you act on a finding that changes the board and not only the copper (parts moved off a place the person fixed, a stackup change, a rule loosened). A review runs `fab` only into a scratch folder outside the project, with `--for-review --locked`; it never orders, never updates the pick lock, and never edits the routes file or the layout file. It names the lever and leaves the work to `netsmith-route-a-board`.
