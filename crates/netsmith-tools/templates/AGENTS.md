# Working in this project

This is a netsmith project. Boards are written in `.nsm` files under `src/`; `netsmith` checks them, picks real parts that work in the worst case, and writes KiCad files and a package for JLCPCB. `netsmith.toml` lists the files that hold boards.

## Commands

- `netsmith board build`: check and solve the boards, write a KiCad schematic to `out/`.
- `netsmith view editor`: the source editor in a browser, with the compiler's messages inline and the schematic, power tree, bill of materials and PCB beside it.
- `netsmith board fab`: place and route, run the design rules check, write the files to upload to `fab/`.
- `netsmith catalog age` lists the rows of the project's `catalogs/*.csv` whose price and stock (`date`) are more than 90 days old; read JLCPCB's parts page and edit them by hand. `netsmith catalog refresh --dry-run` shows what checking the rows against LCSC's record would write: only the day in a `checked` column (if the file has one), never a price, stock or library. JLCPCB data is not fetched, and LCSC's terms of use are unread. It is opt-in and uses the network; nothing else does.

## Where to read

- `docs/netsmith/LANGUAGE.md` is the language guide's index; its chapters, a file each, are in `docs/netsmith/language/`: the syntax, a runnable example and the real error for each construct, and a catalogue of the standard library. Read it before you write `.nsm`.
- `.agents/skills/` has the netsmith skills (`.claude/skills` links to it). Start with `netsmith-use-netsmith`, then use the one that matches the task:
  - `netsmith-use-netsmith`: the map: the loop of commands, which file is whose, exit codes, JSON output, which skill for which job, what to ask the person.
  - `netsmith-design-a-board`: requirements to a fab package.
  - `netsmith-write-nsm`: a cheat sheet for `.nsm`.
  - `netsmith-write-a-module`: splitting a circuit into modules and interfaces.
  - `netsmith-read-errors`: what each message means.
  - `netsmith-use-constraints`: where parts must be (a case, a carrier) and the findings when they are not.
  - `netsmith-use-layout`: where parts are (the layout file): place, turn, flip and lock them, and check.
  - `netsmith-route-a-board`: copper the router left open, copper by hand (`routes`), `fab --reuse-routes`, `board drc`.
  - `netsmith-inspect-a-board`: which picture or number answers which question (the schematic, the placement, the heights, the copper, the Gerbers, the editor's 3D view), how to read a picture, when to ask the person to look.
  - `netsmith-review-a-board`: a second look at a routed board (long nets, loops, vias, power, pours, pairs, the notes), with findings a person can act on.
  - `netsmith-prepare-fab-order`: `fab-notes.txt` and the order preview checklist.
  - `netsmith-pick-parts`: why a part was picked, keeping a pick (the lock), choosing a row by hand, adding a catalog part with its source.
  - `netsmith-port-a-kicad-board`: porting a KiCad design a sheet at a time.

## Rules

- A board's circuit source holds the circuit. What the case and the layout designer require (the outline, cutouts, mounting holes, keepouts, where a part must be) is physical intent and goes in the board's physical file beside it, `src/<stem>.physical.nsm`, as `physical for Board { ... }`; a board that states it itself is an error that says where it goes. Read the guide's "The physical file".
- Run `netsmith board build` before you say a design works. Say what it printed.
- A catalog part needs a source for its number. Do not write a part number from memory. The project's own parts are rows of `catalogs/<catalog>.csv` (every `*.csv` in `catalogs/` is a catalog, named by its file name; `netsmith.toml` needs no line for it); a row that names a part has a `source` cell.
- Ask the user before a decision about the language or its semantics. Present the options; do not choose.
