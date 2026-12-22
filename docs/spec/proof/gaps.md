# Gaps the std proof found

Each gap says where it showed up, what the spec says or leaves out, and the recommended answer. Gaps 2 and 13 were contradictions between pages, and they are fixed. Each other gap says *Decided* once the owner has chosen.

## The DC analysis

**1. A capacitor has no DC element, so a chain cannot pass through it.** `passive.nsm`, `regulator.nsm`. Page 07 has eight elements and none is "open". Page 07 4.2.4 says a part with no DC statement is a boundary that a chain cannot pass through. Yet pages 02, 05 and 11 chain through capacitors (`.supply.pos ~> .decoupling ~> .supply.neg`), and so does `Buck`.
*Recommended:* add a ninth element, `open(a:, b:)`. It carries no current at DC and gives the chain its two terminals. The analysis still gives the voltage across it, which is the capacitor's bias.
*Decided:* the ninth element, `open(a:, b:)` (page 07).

**8. A pull-up into a logic line has no DC current.** `bus.nsm`. `.supply.pos ~> .sda_pullup ~> .bus.sda` ends at an open-drain line, and no element says what the line's voltage is. So the resistor's current, its power and the supply's current are "not evaluated". Today's std works around it with `.sda_low: 0..1`, a fraction of the time the line is low.
*Recommended:* the DC analysis treats a pin of a driving kind (`output`, `open_drain`, `bidirectional`, `tri_state`) as low or high, or for `open_drain` low or released, and judges every state. A pull-up's current is then the range over them. Rust already knows the pin kinds, so it names no std member.
*Decided:* a pin that drives is low or high at DC, by its kind, and every state is judged (page 07).

**11. How a regulator's output and the DC analysis agree.** `sources.nsm`, `regulator.nsm`. `Rail` writes `.voltage == voltage(.pos, .neg)`, and `Buck` sets the output from the divider (`.ic.sw.voltage == .vout.voltage`). The spec doesn't say whether the analysis takes a regulator's set point from the members or the members take it from the analysis.
*Recommended:* say on page 07 that a regulator or source holds its output rail at that rail's `.voltage`, as a voltage source, and that the analysis and the relations are one system, solved together. `voltage(.a, .b)` is then the same value either way, and `Rail`'s equation holds by construction.
*Decided:* one system; a source or regulator holds its output rail at the rail's `.voltage` (page 07).

**12. A range read several times widens a formula.** `regulator.nsm`. The ripple formula reads `.vin.voltage` three times. Page 14 4.3.3 has the solver split a range only for temperature.
*Recommended:* make page 14's rule general. The solver splits any range that one result reads more than once, and where it can't, the widening is reported (page 01).
*Decided:* the meaning is in page 01: every stated range is one quantity, the same wherever it is read, and a worked-out member keeps its link to the ranges it comes from. Page 14's temperature rule follows it. The method (a monotonicity test, affine arithmetic, splitting last, a reported widening) is the engine's, for an ADR when the solver is rebuilt.

## Members and interfaces

**3. A declaration with its default on one line.** Page 11's examples write `.enable: Enable ?= Enable::Tied` and `.bias_ratio: Number over Voltage ?= 1`. Page 02's syntax has no such form, so the proof writes two lines.
*Recommended:* fix page 11's examples to two lines, so a default is always a statement of its own. The other way allows the one-line form as a second spelling.
*Decided:* two lines. Page 11's examples are fixed.

**4. A bundle inside an interface that belongs to each end.** `bus.nsm`. An I2C end's `.levels` holds its own supply rail, `.levels.reference`. Joining two ends joins every member of the same name (page 05 4.3.1), so every end's supply would be joined. Page 05's `own` is for values only.
*Recommended:* allow `own` on a member of an interface type. The outer join leaves it alone, and each end keeps its own.
*Decided:* `own` on a member of an interface type (page 05).

**5. Pin kinds that depend on a role, and an end with no role.** `bus.nsm`. Today's `lines I2cRole::Target { .scl input }` has no form in the spec. Page 07b says the kinds come from the interface's role and leaves the form open. The pull-ups are an end of neither role.
*Recommended:* every pin gets a built-in `.kind: PinKind` (page 12). The declaration's kind is its default, and an interface narrows it in a `match .role { ... }` (page 11). An end with no role keeps the declared kind. Electrical rules checking (ERC) reads `.kind`. The other way declares the pins inside the `match` arms, but then an end with no role has no pins.
*Decided:* every pin has a built-in `.kind: PinKind`, narrowed by role in a `match` (page 12). `bus.nsm` writes I2C's kinds so.

**6. `given` of a member that an equation works out.** `passive.nsm`, `regulator.nsm`. `.esr_here` has a value only when `.esr` is given, and `.output_esr ?= .output_cap[0].esr_here` reads it. Page 04 makes `given(.x)` true when something *states* `.x`, and an equation does not state. So a member worked out from an optional one cannot itself be optional: it just has no value, and every relation that reads it becomes a "not evaluated" note.
*Recommended:* `given(.x)` is true when `.x` has a value from any statement, an equation included. `optional` then says only that having no value is not a fault. Page 04's rule that a default gives way to a narrowing and not to an equation is separate, and stays.
*Decided:* `given(.x)` is true when `.x` has a value from any statement, an equation included (page 04).

**7. A default that reads a picked value.** `passive.nsm`. `.temp_min ?= .dielectric.temp_min` reads the dielectric of the picked row, so the default is known only with the pick. Page 04 4.1.4 lets a narrowing wait for the members it reads, but says nothing of a default.
*Recommended:* say on page 04 that a default may read members and waits for them, as a narrowing does. It is how a row with no temperature range falls back to its class's range.
*Decided:* a default may read members and waits for them (page 04).

**9. One pin known by two paths, and joins in a generic.** `regulator.nsm`. A buck IC's switch-node return and its input ground are one `GND` pin (`.sw.neg` and `.vin.neg`). Today `BuckIc` joins them, but page 06 4.3.1 lets a generic hold no joins. The proof uses `check connected(...)`, which says it must be so without making it so.
*Recommended:* a generic and an interface may join their own members' pins (`.sw.neg ~ .vin.neg`). That says the two are one net in every provider, and a provider's pin table then gives the pin once.
*Decided:* a generic or an interface may join its own members' pins (page 06). `BuckIc` joins `.sw.neg ~ .vin.neg`.

**10. A pin that a provider may not have.** `regulator.nsm`. A buck IC may have an enable pin or not. Today's `Swd` has `.swo: Pin optional`. Page 04 says `optional` is for values only.
*Recommended:* allow `optional` on a pin of a generic or interface. A provider or end may lack it, and a rule reads or joins it inside `if given(.en) { ... }`. The DC statement's `enable:` operand then takes an optional pin.
*Decided:* `optional` on a pin of a generic or an interface (pages 04 and 06). `BuckIc` has `.en: Pin input optional`.

## Text

**14. Quotes inside a message's braces.** `env.nsm`. `"{.qualification else "not stated"}"` puts text inside an interpolation. Page 09 doesn't say how the lexer reads it.
*Recommended:* inside `{ }` is an expression, which may hold text literals, and the message ends only at a quote outside the braces.
*Decided:* inside `{ }` is an expression, text literals included (page 09).

## Fixed: contradictions between pages

**2. Commas between enum variants.** Page 03 writes variants one to a line, or separated by `;`. Page 12's built-in `AssemblyMode` and `PartKind` used commas. *Fixed:* page 12 now writes them as page 03 does.

**13. Whether a narrowing may read members.** Page 11 4.4.5 said "A narrowing takes constants only (page 04)", but page 04 4.1.4 says a narrowing may read members and waits for them. *Fixed:* page 11 now follows page 04.
