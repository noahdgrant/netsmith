# Glossary: J

**Join by name**:
What `~` does between two ports of different kinds, `.header ~ .chip { .gpio4 ~ .io4 } except { .gnd .vdd }` (spec page 05): it joins each pin and interface of the first to the member of the second with the same name, the map `{ .x ~ .y }` pairs members whose names differ, `except` leaves members out on both sides, and a member with no partner is an error. Values do not join by name.
_Avoid_: bulk join, auto-connect, wildcard join, rename map (`{ gpio4 = io4 }`, the old spelling)
