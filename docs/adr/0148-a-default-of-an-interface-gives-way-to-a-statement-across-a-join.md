---
status: superseded by ADR-0156
---

# A default of an interface gives way to a statement across a join

Replaced by [page 04](../spec/04-relations.md) of the spec.

A `?=` in an `interface` is on every port of that kind, so a port that only passes the interface on carries it too. ADR 0051 says that a join does not state a field, so such a port's default stayed and was equated with what the other port states. A module that stated `.can.skew &= 0mm..10mm`, wrapped by a module with a `.can` port that states nothing, was judged against the 2.5 mm that `Can` offers: the wrapper, which says nothing, tightened the design. A statement outside the offer (`.can.impedance &= 100ohm` against `120ohm`) was a contradiction between two ports, one of them silent.

Now a default written in an interface's own definition gives way to a `&=` on any value that a join holds equal to the field: a `~` or `~>`, parts wired onto one bus, or a mate or a port join of a system. With no such statement it applies as before, so ports that nothing states still have the interface's value, and statements on two joined ports still intersect. It meets two tests of the README: the obvious reading of ADR 0051 gets it wrong, and it rejects obvious alternatives.

This replaces, for these defaults only, the part of ADR 0051 that says a join does not state a field. A `?=` that a module or a part writes on a member is still that module's offer and is still judged against what a join brings, as the guide's `Sensor` shows. That module chose the value for its own circuit; an interface's offer is the same on both ends of the join, and neither end chose it.

A relation (`==`, `>=`, `<=`) does not state the field, as in ADR 0051. A net name keeps its own rule (ADR 0121).

The nets say which ports are on one bus only once they are built, so a default of an interface whose member some `&=` states on any port waits in the checker until every join is an equality (`apply_joined_defaults`). Every other default is applied where it was.

**Rejected.** Intersecting as before and asking the design to state the field on each wrapper: the wrapper's author cannot know what the module inside will say, and a `&=` there cannot be loosened later. Dropping every default (also a module's) across a join: a module that runs from 3.3 V, joined to a 5 V rail, would take 5 V with no word. Letting the wider value win: a statement is a requirement, and a default that no one stated is not one to compare.

**Cost.** A design whose routing or checks relied on a silent port's default now gets the stated, wider value. Whether a default applies is no longer known from one port's text: it depends on what is joined to it.

**Left open.** Whether the same should hold for a value that reaches a port through `==`.
