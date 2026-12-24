---
status: accepted
---

# The router takes a placed board and gives copper that passes the design rules check, the same on every machine

This supersedes ADR 0133, which said how the router draws on inner signal layers but not what it promises; its rules on layers and widths stand below. It writes the router's contract of `docs/spec/physical/07-stage-contracts.md` (P7 §3 and §6) and the routes file's rules it reads (P5 §3.2), as question 23 of `docs/spec/physical/questions.md` recommends. Meets tests 1 (the budget is a flag and a key of `netsmith.toml`, and a person's copper is a file format) and 3 (a clock, and a router that may leave errors for the check to find, are the obvious alternatives).

**The contract.** The router takes a placed board, the routes file's copper, the kept copper when a person asks for it (ADR 0155) and a route budget. It gives a routed board and the connections it left. It promises three things. Its copper never has an error of the design rules check: what it cannot route legally it leaves as a connection, never as a fault. The same inputs and budget give the same copper on every machine, with any number of threads. The routes file's copper is kept as it is, never moved or removed, and a net the routes file locks gets no copper from the router.

**Where it starts.** From what the board's copper already joins, by the one connectivity model the design rules check, `routes show` and `fab`'s unrouted list read (P7 §5). An outer pour of a net that no routes file locks and that has no plane joins its pads by its fill, worked out as the Gerbers fill it round the pads and the copper already there; so the router routes nothing the fill joins, and its start is the list `routes show` gives. A pad the fill starves of spokes keeps its line. A track of another net can cut a pad off the fill, so after each try the router works the fills out again round that try's copper and routes the lines of the net's tree whose pads the fill no longer joins. A plane's net is the exception: each pad gets a via to the plane, and the vias its pour makes needless are taken out once the board is routed.

**Where it stops.** On a count of its work, never on a clock (ADR 0151): the states its searches take, 2 billion by default, `--route-budget` for a run and `route_budget` in `netsmith.toml`. A route that spends it gives the routed board with the connections it left, which `fab` refuses as not connected. The wall clock is only a hang guard of an hour, five times what a debug build takes to spend the default budget: a route that reaches it gives no board, says it hung as a fault of the router to report, and leaves nothing in the cache.

**Layers and widths** (ADR 0133). The router draws on every inner layer the process declares a signal layer, as on the outer ones, with the vias the process makes (ADR 0141; a through via on a process that is not HDI). A net with a known current has a width for each kind of layer: the inner one is sized by IPC-2221's inner constant in the inner copper, at the same rise, and is never necked. A track on a signal layer keeps the process's space between inner copper and a hole from every hole.

**Rejected.**

- *Copper with errors, left for the check.* Every later reader (`fab`, the editor, a person) would have to tell the router's faults from the board's; a connection left is honest and is listed.
- *A start that ignores the pour's fill* (route every pad, then remove what the pour joins, for every net). The router's list and `routes show` would disagree, and it would route copper the fill already joins. Kept only for a plane's net, which joins through vias.
- *Routing a poured net last, against a fill worked out after each net.* It puts a fill in the search loop, a fill per net per try, where mending after each try costs one fill a try for the same answer.
- *A clock, a longer clock, or no budget* (ADR 0151).
- *An inner layer that costs more per step, keeping a net with a current on the outer layers, or one width for every layer* (ADR 0133): the search's price of two vias already keeps a small board outside; a full board needs the inner layers most for its supply nets; and one inner width would widen every outer track.

**Cost.** A board whose poured net still has lines costs a fill per try. A change to the router that does more work for the same copper can tip a board near its budget over it, which then fails in CI, not on one laptop. A run's length still depends on the machine; only its result does not. On a board with a plane and vias already on it, the router's start and `routes show` differ.

**Left open.** The fill's own budget (P7 §6.5). The coarse plan and the escape lanes on inner layers.
