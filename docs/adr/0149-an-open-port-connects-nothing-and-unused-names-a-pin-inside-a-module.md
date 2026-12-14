---
status: proposed
---

# An open port connects nothing, and `unused` names a pin, inside a module too

A module is written to be reused: it holds an IC, its support parts and its pin choices, and shows a port for each pin. A board wires the ports it needs. Two things stopped that. A port joined to an inner pin and left unwired made a net of one pin, so a pin with several functions asked for a choice and the schematic had a label on nothing. And a board could not say `unused` of anything inside a module, so a supply pin of a port the board did not use stayed an error. An agent wrote what follows; the owner has not decided. Tests 2 and 3.

A port is a way through. A net that nobody names, and that holds one part pin or none apart from the ports of modules, is no net. The pin is unconnected, exactly as a pin of the board's own part that no statement names. A rail or a port the board declares is a connection, and so is a name (`.div.tap.net &= "TAP"`). The checker sets such nets aside as its last step (`Model::open_nets`), so the current balances are still made from what `~` joins, and a module rail the board forgot to feed is still found. Every rule of a pin then applies as it does to a bare part: a pin that must be connected is an error that names the open port (#848), and a pin that may float floats. A forwarded function that nothing chose (`.u.p0.function == .p0.function`) is no longer listed as not evaluated.

`unused` names an interface or one pin, and its path may enter a module, as a narrowing does (ADR 0116). It does to a pin what ADR 0083 says it does to an interface, a required connection included. It is still the board's statement: only the board knows what it leaves unused. A join through a module's ports is followed to its far end, so an open port is no use of what is behind it.

This replaces two points of ADR 0083, which named an interface only and left forwarding open, and adds one exception to ADR 0116, which lets nothing but `&=` reach inside.

Rejected:

- **A statement that marks a port as open** (`open .div.tap`) before the net goes away. A board that reuses a module with many ports would write a line for each one it does not want, and a bare part asks for no such line.
- **A net of one pin kept, and ignored by the rules that ask.** Every stage that reads nets (the schematic, the layout, the levels) would need the exception, and the next one would forget it.
- **`unused` on ports only, never inside a module.** A module would need a port for every interface and pin of its parts for a board to be able to speak of them.

Cost. A forgotten connection to a pin that may float is not reported, on a port as on a bare part; it was not before either, except by accident for a pin with several functions. `unused` inside a module names the module's internal members, so renaming one breaks the boards that name it, as with a narrowing.

Left open:

- A module cannot say that a port must be wired when the part behind it allows the pin to float.
- `unused` on a module's port does not reach the limits a part states for the interface behind it; the board names the part's interface.
- A function a module fixes on a pin counts as a use of the pin, so a board cannot state that pin unused.
