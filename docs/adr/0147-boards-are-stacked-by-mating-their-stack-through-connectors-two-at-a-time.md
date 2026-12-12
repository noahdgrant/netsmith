---
status: proposed
---

# Boards are stacked by mating their stack-through connectors two at a time

Issue #1744. The owner has not decided. It meets the first test (the gender value is in users' parts) and the third (a statement for the whole stack is the obvious alternative), and it amends the rule of ADR 0040 that a connector is in one mate. The checks are the header of `crates/netsmith-check/src/stack.rs`, the user's view is the guide ("Boards stacked on stack-through connectors"), and the tests are `mate_stack.rs` in `netsmith-check` and `netsmith-solve`.

**Decision 1: the part says it stacks, and the system writes mates.** A stack-through header is one part with one footprint, a socket on one face and long pins on the other. Its `.mating.gender` is `"stack_through"`, and such a connector may be in two mates, to two different boards. Every other connector is still in one. There is no new syntax: each pair of connectors that touch is a `~`, as between any two boards, and the mates give the order of the boards. Mates that make a ring, a column with a header or a socket at both ends, and columns that put two boards both ways round are refused, because they cannot be built.

**Decision 2: a stack is judged by the whole line.** The nets that the contacts join through every board are one line. Roles must agree along it, a board that passes power or ground through has that role on its contacts, and ports on a line are joined though their boards are not neighbours.

**Decision 3: the current is what crosses each gap.** Between two neighbouring boards a contact carries what the loads on one side draw from the sources on the other: with the ports above and below as `U` and `L`, at most `min(sum U, -sum L)` one way and `min(-sum U, sum L)` the other. Power may be fed in at any board, and a supply's ability to give more is not current that flows. Any mate that carries a line of a stack, a card in a socket on one of its boards included, is judged this way. Each connector must carry the whole on its own.

**Decision 4: the system scene places no board by such a mate.** A seat (ADR 0110) is the height of a header's body and a socket's; a stack-through part has two faces and no data says how far its boards stand apart. The boards are drawn apart with that reason.

**Rejected.** A statement for the whole stack (`stack(.a, .b, .c)`, or `a ~ b ~ c`): it names boards where the rest of a system names connectors, so it needs a rule for which connector is under which, and a second spelling of a mate. A `bool` beside the gender: a stack-through connector would still have to claim `header` or `socket`, and both are half true. Sharing the current between connectors side by side that carry one line: the split depends on the contact and copper resistances, which nothing states, and the same is not done for two contacts of different ratings. One figure for the whole chain, or the current of the port joined to fewer others (what one mate does): both are wrong as soon as boards draw at both ends. Guessing a height for the scene: a wrong height reports collisions that are not there, or misses one.

**The cost.** A connector rule that was local is now a rule over a graph of boards, with its own refusals. A design that relies on two connectors to share a current is refused. Current is counted only for a rail a board declares as a port, as for any mate. `verify_join` no longer asks a port that draws nothing to cover the draws of the others, in every system, because a board that declares a rail and takes no current is usual in a stack.

**Left open.** The mated height of a stack-through connector, and so the scene and its collision check. A std part and catalog rows: no datasheet has been read for one. Two boards that both supply one rail are refused, as at any join today. A `.contacts` subset on a connector mated on both faces. Two ports of one board on one line are ambiguous.
