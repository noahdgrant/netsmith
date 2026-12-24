# The std proof

The audit's plan (section 4.6) proves the spec by writing std's hardest definitions in it, before the parser and checker are rebuilt. A rule that can't be written in the spec's language shows a gap in the spec. These files are that proof. No tool reads them yet. They import each other as `proof::...`, as std's files will be `std::...`.

| File | Today's definitions | What moves out of Rust |
|---|---|---|
| [env.nsm](env.nsm) | `Environment`, the named environments, `Qualification`, `Life`, the base `Part` and `Board` | The temperature and qualification rules of `environment.rs` (433 lines in `netsmith-check`, 604 in `netsmith-design`) |
| [sources.nsm](sources.nsm) | `Rail` | Kirchhoff's law by role, and the peak a chain hands on |
| [passive.nsm](passive.nsm) | `Dielectric`, `Capacitor`, `CapacitorBank`, `Resistor`, `Inductor`: each family a generic with its rules, and std's catalog its provider part (`CatalogCapacitor`, `CatalogResistor`, `CatalogInductor`; the owner's decision of 2026-12-24) | The bias role and rule, the dielectric class ranges, `corners.rs` (662 lines), `#[series]`, `#[bank]` |
| [bus.nsm](bus.nsm) | `Levels`, `I2c`, `I2cPullups` | The bus figures of `connect.rs`: capacitance, sink current and levels of every end |
| [regulator.nsm](regulator.nsm) | `BuckIc`, `BuckConverter`, `FeedbackDivider`, `Buck` | The hand-written power balance, the inductor current and the bank's totals |

The five files are 546 lines with their comments.

## What the spec could say

- **Physics stated once.** `Inductor` is its winding's resistance at DC: `dc resistor(...)` with `.dc_resistance`, and no element of its own. `Buck` no longer writes the inductor's current or the IC's power balance, because the DC statements do.
- **Kirchhoff's law without roles.** `Rail` writes `.pos.current == .current` and `.neg.current == -.current` over the built-in pin currents (page 12).
- **Data std held in Rust.**
  - The dielectric class ranges are variant data (page 03).
  - The I2C rise-time limits are an `if` over the bus frequency, with their source.
  - The 10 pF a pin counts as is `else 10pF` in a `sum`.
- **Rules with their own words.** The environment and qualification checks are checks of `Part` over `board(Environment)`.
  - A board with no environment makes them "not evaluated", which is what today's code does by hand.
  - The I2C sink-current rule is a `for` over `ends(.bus)` with a check.
- **Corners and banks gone.**
  - End of life is an `if` on `board(Environment).life`.
  - The ESR is a curve over temperature, read at the environment.
  - A bank is `1..8 x Capacitor` with `sum(...)`.
- **A rule today's std lacks.** Today's `Capacitor` has no relation between its bias and its `max_voltage`. Here it is one line, `abs(.bias) <= .max_voltage`.

## What it could not say

[gaps.md](gaps.md) lists 14 gaps, each with where it showed up. Two were contradictions between pages, and they are fixed. The owner decided the other twelve on 2026-12-21, and the spec pages and these files take the decisions.
