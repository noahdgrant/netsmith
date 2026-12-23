# The physical side: decisions taken while the owner was away, for review

Decisions an agent took on the physical side without the owner, one short paragraph each, for the owner's final review.

## Physical spec draft

Written with the draft in `docs/spec/physical/` (2026-12-22). Each paragraph is a point the draft states as spec although neither section 7.1 of `physical-what-is-needed.md` nor the audit's answered questions 1–4 settle it. The points the draft leaves open are in `docs/spec/physical/questions.md`.

**The physical types are built in.** `Outline`, `Cutout`, `Keepout`, `HeightLimit` and `CaseModel` are known without an import and may be declared only in a physical file or an enclosure definition (P2 §4.2.3). Page 12's accepted rule is that what the tools read is built in, and the tools read these. Whether a keepout and a height limit are one type is open (question 6).

**Only lengths need a window.** The audit's answer to its question 1 (a requirement always has a tolerance; an exact pose is a lock) is applied to `.x`, `.y`, `.left`, `.right`, `.top` and `.bottom`, and to a relation between two parts. `.turn` and `.side` stay exact values, a set or a range: a turn is chosen, not measured to a tolerance (P2 §4.4.2).

**The physical file is not a module.** It is found by its source's stem, nothing imports from it, and its imports resolve as any file's (P2 §4.1). `src/main.physical.nsm` would otherwise be a module whose name breaks page 13's rule for file names.

**A part's physical facts are built-in members.** `.height`, `.standoff` (`0mm`), `.pin_protrusion` and `.turn_step` (`90deg`) join page 12's list, since the placer and the height checks read them. A board may narrow one on an instance in its circuit source (pins cut to a length); the physical file never states one (P3 §3.1). The needs document moves them to the part; where a board's own decision about them goes was not said.

**Places are kept at 1 nm.** The model holds a place as whole nanometres and a turn as whole millionths of a degree, and the layout and routes files write those numbers, so a file never rounds below a requirement's window (P4 §4.1, P7 §4). This is how requirement 6 of the needs ("rounded only when a file is written, never below a requirement's tolerance") is met with the least rule.

**The layout file loses `source`.** The audit kept it as provenance only; the needs document's list (poses, locks, one label, the seed) has no place for it, and the only thing it ever changed (an imported overlap) is a waiver now. Git keeps who wrote an entry (P4 §5).

**Stale entries are dropped on the next tool write.** The needs document says a stale entry is "dropped with a note"; the draft reads past it with a note at every build and leaves it out the next time a tool writes the file, so that a build never writes the file (P4 §4.3).

**No stage writes a committed file but the lock.** `board build` and `board fab` write the pick lock and the caches, never the layout or routes file. This is how the draft reads "one kind of writer per file": the layout file's writers are tools a person runs, not a stage that runs anyway (P1 §2.3). Where the found seed goes is open (question 21).

**A stale record of the routes file keeps its copper.** ADR 0030 drops a record whose pads moved; the guide and the code since #1328 keep it with a warning that names each open end. The draft takes the built rule (P5 §3.3).

**A placed-board cache.** `.netsmith/placed/<stem>.<board>.toml` holds the placed board, so that commands read it instead of placing again (the needs document's command merge depends on it). It follows ADR 0138's rules for keys, and no cache changes a result except `--reuse-routes` (P5 §4).

**The placer's budget is counts only.** The place budget loses its seconds (`120s+5tries` today), by requirement 1 of the needs (budgets are counts), which owner decision 3 applies to the router first (P7 §6.1).

**The hang guard is 30 minutes and gives no board.** A stage that reaches it stops with an error that says it hung; nothing of it is cached. So no output ever depends on the clock (P7 §6.4). The figure is a guess to be measured.

**Fab's findings fall into four kinds,** applied once at the end of the steps that ran: the board house's errors, requirements (`constraints`), guidelines (`guidelines`, `--strict`), notes. This is today's policy, named once (P7 §3.2).

**The KiCad import writes only what changed,** and KiCad's footprint lock is the layout entry's `lock`. A pose or a label KiCad did not move is not written, and other keys are kept (P8 §3.3–3.4; the audit's verdict on `routes import`, #1763). A round trip with no edit must change no byte of either file, held in CI on every port with a reference copy (P8 §4).

**Both tools' files go to `version = 2`.** The layout file's keys change; the routes file's priorities change meaning (#1766). A file of version 1 is read once, with errors that print the line to write in the physical file for its waivers and keepouts (P4, P5).

**A module's layout holds every part of the module or none, and its copper holds only nets inside it** (P6 §3.2). A partial layout cannot place the instance as one body, and copper on a net that leaves the module depends on the board.
