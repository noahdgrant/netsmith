# The physical side: open questions

Status: decided, 2026-12-23 (see the triage below); question 32, added with P9, decided by the owner on 2026-12-24.

Every point the draft left open, in page order.

## Triage (2026-12-23)

Two questions need the owner: **8** (a new statement form and the word `soft`) and **17** (it moves local pours from the physical file, where ADR 0048 decision 5 put them, to the routes file). Every other question is decided by its recommendation. Those either follow a rule already accepted (every quantity has a unit and a fixed set of words is an enum, page 01; what the tools read is built in, page 12; `accept` is the language's word for a person's waiver, page 09; intent is declared, not guessed), or they are inside the implementation, or the owner's decisions of `physical-what-is-needed.md` §7.1 settle them (the panel is frozen, kelvin and the radio notes have no users and are cut by the cut rule, #1790 settled the budget in 31: a count of search states, `--route-budget`, `route_budget`, 2 billion by default). The pages already use the recommendations, so no page changes. The decisions log (`docs/research/physical-decisions-log.md`) holds no choice for the owner. Its one conflict, the hang guard of 30 minutes or an hour, is settled at an hour in P7 §6.

The owner answered both on 2026-12-23. For question 8 they chose (a), keeping the word `soft`: a soft bound is a preference the placer may break with a warning, not an approximate distance, which is a hard bound with a tolerance (`&= 8mm +/- 1mm`). An operator such as `~>=` was considered, and turned down because `~` reads as "about". For question 17 they chose (a), so ADR 0048 decision 5 is to be superseded for local pours.

Read the rest of this file as a record of the options, not as open work. Each has its options and a recommendation, which the pages already use, so that accepting a recommendation changes no page. The audit's remaining questions 5–8, 10, 11, 13, 14, 16 and 19 are here as 8, 4, 22, 10, 28, 29, 30, 15, 16 and 23. What the draft settled itself is in `docs/research/physical-decisions-log.md`.

## The physical file (P2)

1. **The case: which form, and how is it spelled?**
   - (a) An `enclosure Name { ... }` definition, which a board's block names with one line, `case Name`; a board's own additions are in its block, and there is no `case { }` section.
   - (b) (a), but the line is a member, `.case: Name`, and statements write `.case.outline`.
   - (c) A `case { }` section only, with no shared definition.

   *Recommended: (a).* One form; a shared case and a board's own case read the same, and lifting a case out changes no other line (ADR 0132).
2. **Where is a mounting hole, a fiducial or a label declared?**
   - (a) In the physical file, joining no net; a hole that is on a net is declared in the circuit and placed by the physical file.
   - (b) Always in the circuit; the physical file only places it.
   - (c) In the physical file, which may join it to a net.

   *Recommended: (a).* Most holes and every fiducial are case facts with no net; a net is the circuit's, so the one hole on GND is a circuit part.
3. **The type of a turn.**
   - (a) A built-in `Angle` with the unit `deg` (`180deg`).
   - (b) A plain number of degrees, as today (`180`).
   - (c) `Angle` with `deg` and `rad`.

   *Recommended: (a).* Page 01 gives every quantity a unit; one unit is enough.
4. **`rotation` or `turn`** (the audit's question 6)?
   - (a) `turn`, in the physical file, the layout file and the commands.
   - (b) `rotation` everywhere.

   *Recommended: (a).* The commands and the glossary already say turn.
5. **The face: its name and its values.**
   - (a) `.place.side`, a built-in enum `Side { Top; Bottom }`.
   - (b) `.place.face`, an enum `Face { Front; Back }`.
   - (c) `.place.side` with the text `"top"` and `"bottom"`, as today.

   *Recommended: (a).* A fixed set of words is an enum (page 01), and _Side_ is the glossary's term; `top` and `bottom` are the process's words.
6. **A keepout and a height limit: one type or two? And how is what a keepout forbids written?**
   - (a) Two built-in types, `Keepout` (`.layers`, `.forbid &= Forbid::{Tracks, Vias, Copper, Parts}`) and `HeightLimit` (`.side`, `.max_height`).
   - (b) One `Keepout` with an optional `.max_height`, as today.
   - (c) (a), with `.forbid` as four `Bool` members (`.tracks &= false`).

   *Recommended: (a).* A height limit allows parts and a keepout forbids things: one job each. An enum set says the four words once.
7. **A polygon outline: how are its corners written?**
   - (a) Today's statement in the block: `polygon (0mm, 0mm) (40mm, 0mm) round 2mm (40mm, 30mm) arc through (20mm, 34mm) (0mm, 30mm)`.
   - (b) A group of `Point` members, `.corners: 5 x Point { ... }`, with `.round` on a point.
   - (c) A path in a file (`.file &= "case/outline.dxf"`), read at build.

   *Recommended: (a),* with units on every number. (b) is long for a common shape, and (c) breaks a build without the file (ADR 0109's reason).
8. **One distance statement: how is it spelled, and how is its strength written** (the audit's question 5)?
   - (a) A bound on a built-in `distance(A, B)`, with `soft` after a soft one: `distance(BuckIc, Crystal) >= 10mm`, `distance(.u1, Part) >= 3mm soft`. An end is a path or a type; the measure follows the ends (P2 §4.5).
   - (b) A statement: `keep 10mm between BuckIc and Crystal`, `keep .ant within 8mm of .radio.ant`, `keep 3mm round .u1 soft`.
   - (c) (a), with a soft one written as a check, `check distance(.u1, Part) >= 3mm else warning "..."`, which the placer also reads.

   *Recommended: (a).* It is a bound like any other (page 04), and one spelling covers the four of today.
9. **The `row` statement.**
   - (a) Keep it over a group: `row .pads along x pitch 2.54mm +/- 0.05mm`, the members in index order.
   - (b) Keep today's run of numbered names, `row .pads.tp1 .. .pads.tp12 ...`.
   - (c) Cut it; write the relations with `for` (page 10).

   *Recommended: (a).* Groups (page 02) say what a numbered run said, with no sort of names.
10. **Where is the panel written** (the audit's question 8)?
    - (a) A member of the board's physical file, `.panel: VCutPanel { ... }`.
    - (b) A `panel` definition, as today.
    - (c) A key of `netsmith.toml`.

    *Recommended: (a).* It is board-house geometry and names no net. Frozen either way (owner decision 5).
11. **A waiver: how is it spelled?**
    - (a) `accept PATH.NAME "REASON"` for a guideline, as a check is accepted (page 09), and `accept rule RULE on PATH pads "2", "3" "REASON"` for a footprint's finding of the design rules check.
    - (b) One form, `waive PATH.NAME "REASON"`, for both, as the layout file does today.
    - (c) A member, `.waivers: ...`, with a reason and a source.

    *Recommended: (a).* One word for "a person accepted this" across the language, and the two kinds are told apart by the words, not by which names exist.

## Part facts and net intent (P3)

12. **The `layout` block in the reset grammar.**
    - (a) Today's seven statements, with the source as text after `layout`, a type in place of a kind word (`on .fb Resistor`), and `for "PACKAGE"` for one package.
    - (b) The same statements, with selectors written as page 10's questions (`near feedback: parts_on(.fb, Resistor) to .fb`).
    - (c) Guidelines as checks over measurement functions, which the placer also reads.

    *Recommended: (a)* now; (b) once page 10's sets can say "bridging".
13. **`kelvin`: keep or cut?** No part or example states it (679 lines).
    - (a) Cut it, with the router's kelvin code.
    - (b) Keep it as a guideline statement.

    *Recommended: (a).* The needs document lists it under cuts with no users; a current-sense part can bring it back with its first use.
14. **What a net carries, and one layer: how are they declared?**
    - (a) Built-in pin members `.carries` (`Carries::{Signal, Clock, Rf, Power}`, the net takes the strongest) and `.one_layer` (`Bool`).
    - (b) Members of std interfaces (`Clock`, `RfLine`), which a part's pins join.
    - (c) A list of nets per class in the board.

    *Recommended: (a).* The router reads them, so they are built in (page 12's rule); a crystal or an antenna states them once on its pins. The name is not _Net class_, which the glossary gives to a width.
15. **Decoupling: declared or guessed** (the audit's question 14)?
    - (a) Keep the guess.
    - (b) Declared only, by `near ... bridging` in std; nothing guessed.
    - (c) The declaration where there is one, the guess otherwise, with a note that names each guessed pair.

    *Recommended: (c)* while std's parts are ported, then (b).
16. **Where do circuit reports live** (the audit's question 16)?
    - (a) Rust in the stages.
    - (b) std checks over measurement functions of the connectivity model (P7 §7).
    - (c) Cut them.

    *Recommended: (b)* for the power stage and the decoupling loop; the radio notes are cut until a board needs them.
17. **Areas on nets: where are planes and pours stated?**
    - (a) A plane or a whole-layer pour in the board's circuit, as an area member joined to its net; a local area is a zone of the routes file.
    - (b) Planes in the circuit, local pours in the physical file (ADR 0048 decision 5).
    - (c) In the process, as today.

    *Recommended: (a).* The circuit's checks read what net a layer carries; a local patch of copper is a decision about copper, which the routes file holds. The spelling of the area member comes with the page on `Process`.

## The layout file (P4)

18. **The layout file's keys.** The draft uses `version = 2`, `at`, `turn`, `side`, `lock`, `label` and `seed`. Accept these names, or choose others? *Recommended: accept.* They are today's, with `turn` for `rotation` and one `label` for `text` and `designator`.
19. **How is a renamed part matched?**
    - (a) Only when certain: one stale entry and one new part with the same footprint and the same nets on its pads; otherwise stale, with a note.
    - (b) Never automatically; a command renames an entry.
    - (c) (a), and a command for the rest.

    *Recommended: (c).* The common rename is carried, and nothing uncertain is guessed.
20. **An unlocked entry that is no longer legal** (its footprint grew, the outline shrank).
    - (a) The placer places that part again, with a note.
    - (b) The build refuses, as for a locked entry.
    - (c) The build keeps it where it is and reports the fault.

    *Recommended: (a).* An unlocked pose is output; only a lock is a promise.
21. **The seed the placer found: is it kept?**
    - (a) In the placed-board cache only; `fab` reports it, and a person keeps it with a layout command.
    - (b) `fab` writes it to the layout file, as today.
    - (c) Not kept: the search runs again each time.

    *Recommended: (a).* No stage writes a committed file, and the cache makes the next run start from it.

## The routes file and caches (P5)

22. **One solution file, or the layout and routes files apart** (the audit's question 7)? *Recommended: apart.* Copper is reviewed apart from moves; both are tools' files.
23. **ADRs 0133 (the router) and 0138 (the routes cache)** (the audit's question 19): accept as they are, or rewrite with P5 and P7? *Recommended: rewrite,* each to one page with its contract.

## A module's layout (P6)

24. **How does a module's layout and its own physical file attach to the module?**
    - (a) By the stem of the module's source, as a board's do: `src/radio.pcb.toml` and `src/radio.physical.nsm`, with a table or block per module.
    - (b) By a statement in the module that names its physical file (ADR 0048's T3).
    - (c) In the board's files, under the instance's path.

    *Recommended: (a).* One rule for boards and modules; (c) cannot be reused across boards.
25. **Where is a module frame's origin?**
    - (a) Where the module's layout file puts `[0, 0]`, as its author laid it out.
    - (b) The centre of the box round its parts' bodies.
    - (c) The footprint origin of one part the module names.

    *Recommended: (a).* It does not move when a part's footprint changes; (b) does.
26. **A board's entry for one part inside a grouped instance.**
    - (a) It takes that part out of the group, which the rest keeps.
    - (b) It is an error while the instance is grouped.
    - (c) It takes the whole instance out of the group.

    *Recommended: (a).* A board can move one part of a reused layout without losing the rest.

## The model and the stages (P1, P7)

27. **How is a copper layer written in `.nsm`** (a keepout's `.layers`, an area's layer)?
    - (a) A built-in enum `Layer { Top; Inner1; ...; Inner30; Bottom }`, with sets `Layer::{Top, Bottom}`.
    - (b) Text, `"top"`, `"inner1"`, as the files spell it.
    - (c) A number counted from the top.

    *Recommended: (a).* A fixed set is an enum; a layer the process does not have is an error at the line.
28. **Which geometry decides a join** (the audit's question 10)? Exact shapes, boxes, or exact shapes with boxes as a pre-filter. *Recommended: exact shapes, with boxes as a pre-filter,* as the needs document's requirement 2 says.
29. **Does an area join by its fill or by its outline** (the audit's question 11)? *Recommended: its fill,* computed once and cached, since the Gerbers need it anyway.
30. **Does a check say so when it cannot measure** (the audit's question 13)? *Recommended: yes,* "not measured" with the reason, as a note; a strict run makes it an error.
31. **The router's work budget: its unit, default and name.**
    - (a) A count of the router's searches and rip-ups together, `route_work` in `netsmith.toml`, with a default that routes every example.
    - (b) A count of the cells the search expands: finer, but a large number a person cannot judge.
    - (c) Separate counts for searches, rip-ups and polish passes.

    *Recommended: (a),* with (b) measured first to set the default; one number a person can raise.

## The process (P9)

32. **Areas on nets: how is an area written, and how is it joined to its net?** ADR 0153 puts a plane or a whole-layer pour in the board's circuit as an area member joined to its net, and leaves its spelling to the page on `Process` (P9 §4.8). An area holds its layer, its clearance, its least width, how it joins its net's pads (`PadConnection`), its thermal gap and spoke width, and the pitch of its stitching vias.
    - (a) A built-in interface (`Plane` for an inner layer, `Pour` for an outer one) with one pin, `.copper`, joined to the net: `.ground: Plane { .layer &= Layer::Inner1 }` and `.ground.copper ~ .gnd.neg`. The pin is the area's copper: no part backs it, and it carries no current in the DC analysis, a rule page 12 4.2 does not have.
    - (b) The same interfaces with the net named as text, `.ground: Plane { .layer &= Layer::Inner1; .net &= "GND" }`, a name the board's nets must have, as `.process.inner1.net` is today. Only a board names nets (page 05), so a module could state no area.
    - (c) A part with no order codes and one pad (`AssemblyMode::None`, as a test pad is), whose pin is joined to the net. It would have a designator and a line of the bill of materials to leave out, and a footprint the size of a layer.

    *Recommended: (a).* A join is how the language says what is on a net, so the area, the ratsnest and the router read one net model, and a module could state an area of its own (ADR 0153 left that open too). It needs one new rule: an area's pin carries no current.

    **Decided by the owner, 2026-12-24: (a).**
