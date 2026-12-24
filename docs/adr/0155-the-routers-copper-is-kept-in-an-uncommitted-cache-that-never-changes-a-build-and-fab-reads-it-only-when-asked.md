---
status: accepted
---

# The router's copper is kept in an uncommitted cache that never changes a build, and `fab` reads it only when asked

This supersedes ADR 0138, whose decision it keeps, and writes it as the contract of `docs/spec/physical/05-the-routes-file.md` §4 and P7 §6, as question 23 of `docs/spec/physical/questions.md` recommends. The owner chose the cache, option C of issue #1019, with an opt-in for `fab`, on 2026-11-16. Meets tests 1 (a file in the project's folder, and a flag of `fab`) and 3 (the routes file itself, or a committed file beside it, are the obvious places).

**What it is.** The kept copper of a board is in `.netsmith/routes/<stem>.<board>.toml` in the project's folder (the folder of `netsmith.toml`, or the source's when there is none), never committed. `.netsmith/` ignores itself with a `.gitignore` of its own, written with the first file, so an existing project needs no edit; `netsmith project init` also ignores `/.netsmith/`. The file holds the router's copper net by net (tracks and vias as the routes file writes them) with each net's pad hash, the pose of every part it was routed round, and the source it is of. It holds no decision: a person's copper is the routes file's (P5 §1).

**The contract.**

- *Written by* every route that ran to its end. A route the budget stopped short, one the hang guard stopped, and one the editor or `fab` stopped is not kept: it is no board to start from.
- *Read by* the editor, which starts a new session's route from it; a later route, which carries the copper of every net a change left alone and routes only the rest (`netsmith_router::carry_copper`); `netsmith layout regenerate`, which says what of it a route after the regeneration keeps; and `board fab --reuse-routes`.
- *Keyed by what made it.* The file is used only when the router's version (netsmith's version and a format number), a hash of the copper the routes file puts on this board (tracks, vias, locks, zones), a hash of the board's rules (the process, the outline and its cutouts, planes, pours and keepouts, the nets' widths, clearances and currents) and the source are the board's. Otherwise none of it is used, and a note says why. The placement is not in the key: it is checked net by net, and a net whose pads are not where the file says, that a part which moved now covers, or that the routes file locks, is routed again.
- *It never changes a build.* `fab` without `--reuse-routes` neither reads nor writes it, so a clean checkout and a checkout with a cache give the same bytes on every machine. `--reuse-routes` is what a person asks for, and `netsmith project order` and a release do not take it. Carried copper is held to the design rules check as any other.

**Rejected.**

- *The router's copper in `<stem>.routes.toml` (option A).* The file of a person's decisions would change on every route, and `fab`'s copper would depend on what an editor session routed last (ADR 0030 decision 2).
- *A committed `<stem>.routes.cache.toml` beside it (option B).* A third file beside each source, and one that changes in the history on every route.
- *`fab` reading the cache by default.* Two machines would make two boards from one commit, which breaks the router's promise of the same copper on every machine (ADR 0154).
- *A hash of the routes file's text as the key.* A comment, or a record of another board, would drop the cache; the copper the file puts on this board is what the router routed round.
- *The placement in the key.* One moved part would drop the copper of every net, where the point of the cache is to keep what a change left alone.

**Cost.** `fab --reuse-routes` on two machines can give two boards, so its package is not one to order from. The key holds netsmith's version, so a build between releases with another router keeps copper the new router would draw otherwise. Two sources of one stem in different folders share a file name and overwrite each other's cache.

**Left open.** Pruning the files of boards that are gone, and a command that lists or clears the cache. P5 §4.1 puts the budgets in the key of every cache. A route that ran to its end never met its budget, and a larger one gives the same copper, so this key leaves the route budget out; whether a smaller budget should drop the cache is open.
