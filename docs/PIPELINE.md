# The pipeline: from source to a board

What netsmith does with a design, in order. Nothing is kept between runs but one file: `build`,
`fab` and the editor each start from the source text and run the stages again. The files a
person writes beside a board (layout files, the physical file) are inputs. The files netsmith
writes are outputs, and no stage reads one back, except the pick lock (`<stem>.lock.toml`):
`build`, `fab` and `project order` write it when it is absent, `netsmith project lock --update`
rewrites it, and the resolve stage then holds each part to the row it names, each line of an
offer to the pin it names, and each part to its designator.
`NETSMITH_TIMINGS=1` prints how long each stage took.

The language is the one in `docs/spec/`. The code is the authority:
`crates/netsmith-pipeline/src/reset.rs` (`outcome_with`) drives stages 1 to 5,
`crates/netsmith-fabricate/src/fab.rs` (`fab_board`) stage 7, and each stage is its own crate,
named in the diagram. The editor's backend, which runs the stages again on each edit and
answers the page with what they make, is `crates/netsmith-workspace` (`Workspace`). The supply
providers and the catalog tools are in `crates/netsmith-catalog`.

## The stages

```mermaid
flowchart TD
    src[/"Source: src/*.nsm, std (in the binary), dependencies, netsmith.toml"/]
    cat[/"Catalogs: std/catalogs/*.csv, the project's catalogs/"/]
    lock[/"The pick lock: <stem>.lock.toml"/]
    side[/"Side files a person writes:<br/>physical, layout, schematic layout, routes"/]

    src --> parse
    subgraph S1["1. Parse (netsmith-syntax)"]
        parse["Each file to a syntax tree"]
    end
    parse -- "a syntax error" --> stop1(["Stop: errors with source lines"])

    parse --> check
    subgraph S2["2. Check (netsmith-semantics)"]
        check["Names, imports, types, units, the rules of each page;<br/>the checked program"]
    end
    check -- "any error" --> stop1

    check --> elab
    subgraph S3["3. Elaborate (netsmith-elaborate)"]
        elab["One board, with the providers chosen so far:<br/>instances, nets, value slots, statements"]
    end

    elab --> resolve
    cat --> resolve
    lock --> resolve
    subgraph S4["4. Resolve (netsmith-resolve)"]
        resolve["Pick providers, counts, lines' pins and rows;<br/>DC analysis; judge every relation and check<br/>(its steps are in the next diagram)"]
        prov{"Failed?"}
        resolve --> prov
        prov -- "yes: the next provider" --> elab
    end
    prov -- "no way out" --> stop2(["Stop: the failures with numbers, nearest provider first"])

    prov -- "resolved" --> real
    subgraph S5["5. Realize (netsmith-realize)"]
        real["The Design: designators, pins on pads, net names,<br/>currents and widths, areas on nets, part facts"]
        bridge["The physical file read into it<br/>(netsmith-pipeline, reset/physical.rs)"]
        real --> bridge
    end
    side --> bridge
    bridge -- "a line the bridge does not read" --> stop3(["Stop: refused at its line"])

    bridge --> export
    subgraph S6["6. Export"]
        export["Map parts to symbols and footprints (netsmith's own,<br/>KiCad's libraries only for a project's KiCad id),<br/>check pin table against them, write the schematic"]
    end
    export --> sch[("out/: .kicad_sch, .kicad_pro<br/>netsmith board build ends here")]

    export --> pre
    subgraph S7["7. Fab (netsmith board fab; runs 1 to 6 first)"]
        sup["Every assembled part has a supplier number"]
        pre["Precheck the physical constraints"]
        place["Place (netsmith-placer)"]
        route["Route (netsmith-router)"]
        drc["Design rules check (netsmith's own)"]
        pack["Write board, Gerbers, drill, bom.csv, cpl.csv, fab-notes.txt,<br/>3D scene (.glb), board as STEP (.step), schematic (.pdf),<br/>pin map for firmware (.pins.h, .pins.json) when a board takes pins from offers"]
        pre --> sup --> place --> route --> drc --> pack
    end
    side --> place
    pack --> fabout[("fab/: the package for the board house")]
    pack -.-> xc["Cross-check: viewer comparison, and KiCad's when installed"]
    route -- "connections left" --> inc(["Written as INCOMPLETE, run fails"])
```

A board with no process (P9 4.7) stops after stage 6: it has a schematic and no layout, and
`fab` says so.

A line of an offer (`.status: .u.gpio`, page 07b) is put on a pin in stage 4, with the row picks,
so every later stage sees the pins as if the source had named them. Each line keeps the pin the
lock gives it while that holds, and takes the first that fits otherwise. `build` and `fab` write
the lock when a run picks a pin, and `--locked` makes a run that would change it stop. The editor
assigns in memory and never writes it.

The pipeline has one back edge, from stage 7 to the lock's pins, taken only when the router
leaves connections of a board whose lines may move (the pin optimizer,
`crates/netsmith-fabricate/src/pin_swap.rs`, the loop in `fab_board_pinned`). The edge goes
through the pins, not through memory: a round searches the placed board for a better pin map,
then stages 1 to 7 run again from the source and that map, so no stage runs out of order. At
most three rounds, each route with the whole of the router's work budget. `--pins locked` takes
no edge: it writes the proposed map to `pins.proposed.toml` in the output folder and the run
fails as before. The schematic of `build` is drawn from the lock's pins, so it follows the map
`fab` ended with.

```mermaid
flowchart TD
    src[/"Source + the lock's pins"/] --> s16["1 to 6: parse, check, elaborate, resolve, realize, export"]
    s16 --> place["7: place, route"]
    place -- "complete" --> pack[("fab/ package")]
    place -- "connections left" --> opt{"--pins auto?<br/>rounds left (3)?<br/>a swap lowers crossings<br/>or ratsnest?"}
    opt -- "yes: the new map" --> pf[/"the lock's pins (written when it ends)"/]
    pf -- "back edge: stages 1 to 7 again" --> src
    opt -- "no, or --pins locked" --> inc(["INCOMPLETE as before,<br/>proposal in out/pins.proposed.toml"])
```

`build` runs stages 1 to 6. The editor runs the same stages on each edit. None of `build`, `fab` and
the editor needs a KiCad install: netsmith answers the ids of its own mapping itself, and reads an
installed KiCad library only for a KiCad id of a project's `kicad.toml` that it does not make (ADR
0097). `fab` repeats stages 1 to 6 in the same process, then goes on.

The board file `fab` writes (`<board>.kicad_pcb`) holds netsmith's own fill of every pour, plane and
zone of the routes file, the fill its Gerbers get, as KiCad's `filled_polygon`s, so the board opens
poured in KiCad with no refill (`netsmith_pcb::kicad_pcb_filled`, issue #1184). netsmith reads the
fill of a file it wrote as none and makes it again, so the package, `board drc` of the file and
the cross-check see the board itself. The stages keep the board in memory unfilled
(`netsmith_pcb::kicad_pcb`), and `layout export` writes it so. The points of a fill are written
a line of about 100 bytes at a time: KiCad 9 refuses a whole file with a line over 1,000,000
bytes, and a plane's fill on one line was longer (issue #1221). A zone whose fill still could not
be written as KiCad reads it is written unfilled, and `fab-notes.txt` has a warning that names it.
The file is in KiCad 9.0's format, so a footprint from a library saved by a newer KiCad is written
without the fields 9.0.0 refuses a board for (its `units` and its jumper pads).

The linter (`netsmith project lint`, `crates/netsmith-lint`, issue #1104) is not a stage: it runs stages 1 and 2 on the project as `check` does, reads the syntax trees and the checked program (and the catalogs, for a row that gives a narrowing), and writes nothing.

## Inside the resolve stage

The resolve stage is where the analysis happens. There is no separate simulation stage: the DC
analysis is part of it, and so is the judge of std's checks. Its design is
`docs/research/resolve-design.md`, and its method ADR 0150.

```mermaid
flowchart TD
    p["For each choice of providers, in the order of the lock,<br/>the preferred list, then std's and the project's order"]
    a["Elaborate the board with those providers"]
    b["Put each line of an offer on a pin:<br/>the lock's, else the first that fits"]
    c["The quantity graph: every value as a range<br/>over the ranges it comes from"]
    d["Judge the relations that read no pick"]
    e["Pick rows and group counts, group by coupled group:<br/>the lock's, then the preferred, then the channel's class, then file order"]
    f["DC analysis of the picked network:<br/>every driven pin's state, and each case again"]
    g["Judge every relation and every check, in the worst case"]
    i["Resolved: picks, values, operating points, findings,<br/>the lock to write, and every check that could not be made"]

    p --> a --> b --> c --> d --> e --> f --> g --> i
    d -. "a relation fails" .-> p
    g -. "a relation fails" .-> e
    g -. "a value is unknown" .-> n["Listed as: not evaluated"]
```

Three points to hold on to:

- The DC analysis is worst case and static. It does not model time beyond `up_at` and
  `time_at` (page 14): no inrush, ripple, AC or heating. ADR 0076 says why it does not run a
  circuit simulator.
- A check that cannot be made is never a pass. It is listed as not evaluated, with what is
  missing.
- The first choice that holds, in the order of preference, wins, and every loop runs in path
  order, so a source gives the same picks on every machine. Nothing is timed: the stage counts
  its work.

## One run as states

```mermaid
stateDiagram-v2
    [*] --> Source
    Source --> Checked: parse and check pass
    Source --> Failed: syntax or check error
    Checked --> Resolved: providers and rows picked, relations and checks hold
    Checked --> Failed: no provider or row works
    Resolved --> Designed: realize, and the physical file read
    Designed --> Failed: a line the bridge does not read; a warning with --strict
    Designed --> Schematic: export (build ends)
    Schematic --> Placed: a board with a process
    Placed --> Routed
    Routed --> Packaged: design rules pass
    Routed --> Incomplete: connections left
    Packaged --> [*]
    Incomplete --> [*]
    Failed --> [*]
```

`Failed` ends the run with the errors. `Incomplete` writes the board and the Gerbers anyway, marked
INCOMPLETE, so a person can open the routed part, and the run still fails.

## What is decided late

- **Price and stock.** No stage knows them. The order tools ask the supplier (issues #8 and #30).
- **Where parts go.** Only stage 7 places and routes. The schematic never depends on the layout.
