---
status: accepted
---

# A plane or a whole-layer pour is an area of the circuit joined to its net, and a local area of copper is a zone of the routes file

This supersedes ADR 0048 decision 5 for local pours; the rest of that decision stands. Meets tests 1 (where a board states its planes, pours and zones, and the routes file's format) and 3 (ADR 0048 put local pours in the physical file, the obvious home for where copper goes). The owner decided it on 2026-12-23 (`docs/spec/physical/questions.md`, question 17, option a).

**Decision.** A plane, or a pour that covers a whole layer, is the board's, stated in its circuit as an area member joined to its net. The process says only what the board house can make, not which net a layer carries (the audit's question 12). A local area of copper, a patch of one net on part of a layer, is a zone of the routes file (`[[Board.nets.GND.zones]]`, P5 §2), as `netsmith routes add-zone` and `netsmith routes import` already write it. The physical file holds no copper.

**Why.** The circuit's checks read what net a layer carries: the current a net's copper is held to, the ratsnest and the router's start (a pad on a plane's net gets a via; an outer pour joins its pads by its fill), the thermal reliefs and the design rules check. So a whole-layer area is the kind of fact ADR 0048 decision 5 keeps in the circuit by its own test, "would a circuit check consume it?". A local patch is a decision about copper, as a track is: someone draws it round copper that is already there, it changes when the copper does, and it is reviewed with the copper. The routes file holds exactly that, and a zone there already has every field a local pour needs (layers, priority, clearance, least width, pad connection, thermal gap and spoke width, islands, outline) in the board's one order of priorities with its planes and pours (P5 §3.2). The physical file holds requirements, never solutions (ADR 0048 decision 1), and a patch of copper is a solution.

**Rejected.**

- *Local pours in the physical file (option b, ADR 0048 decision 5).* Two homes for one thing: an area there and a zone in the routes file, with the same fields and one order of priority across two files and two writers. It also puts a solution in the file of requirements, and a KiCad import would have to choose which file a zone goes to.
- *The nets of planes and pours in the process, as today (option c, `.process.top.net &= "GND"`).* The process is the board house's offer: what it can make, shared by every board that names it. The net a layer carries is the board's circuit, and kept among the process's members it is a fact of the circuit that every circuit check must read through the board house's numbers.

**Cost.** Today's spelling on the process becomes an area member of the board: a breaking change of the source, with an entry in `docs/MIGRATING.md` (ADR 0134) when it is built. A local pour is no longer in any `.nsm` file, so a person reviewing the circuit does not see it; it is in the routes file's diff, written by tools on a person's command (P5 §3.4). A board that wants a patch of copper before anything is routed draws it as a zone, which the router routes round as it does any of the routes file's copper.

**Left open.** The spelling of the area member, which comes with the page on `Process`. Whether a module may state an area of its own.
