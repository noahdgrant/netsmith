# Glossary: Q

**Qualification**:
The family of automotive qualification (AEC-Q100, Q101 or Q200) that a part's datasheet says its ordering code has: std's enum `Qualification` (`std::env`), the member `.qualification` of std's `Part`, which its order table or catalog row gives, and what a board's environment requires of every fitted part (`.env.qualification &= Qualification::Aec`). `Aec` is written only where a datasheet or a maker's product page says so, and an empty cell says nothing: the part is judged with its qualification not stated. The row's `source` says which AEC document and the page.
_Avoid_: Grade (the temperature grades of AEC-Q100 are an _Environment_'s range, not a qualification), certification, automotive grade (for the column)

**Question**:
A built-in function that asks about the circuit: `connected(.a, .b)`, `voltage(.a, .b)`, `parts_on(.a, T)`, `ends(.x)`, `chain_start(T)`, `upstream(T)`, `board(T)` and `used(.o)` (spec page 10). A question that finds things takes the type it looks for, so Rust names no std type; its answer is a value or a **set** whose members can be read. std's rules are written with them.
_Avoid_: Query (alone), role (`#[role(bias)]`, which `voltage(.a, .b)` replaced), magic member

**Quiescent current**:
The current a regulator draws from its input for itself, with its output unloaded: the datasheet's quiescent (or ground pin) current. `LinearRegulator` has it as the member `.quiescent_current` (default none), a part narrows it from its datasheet, the regulator's input current is the load and this, and the part's `dc linear_regulator` statement names it as its third operand, so the DC analysis draws it at the input too (ADR 0076, amendment 9). A buck IC states its own, the same member and the `dc switching_regulator` statement's optional fourth operand (the LT8641's `.quiescent_current`, from `.iq_max` in Burst Mode and `.iq_skipping_max` otherwise, ADR 0096).
_Avoid_: Ground current, standby current, supply current (a regulator's supply current is what its input draws, the load included)
