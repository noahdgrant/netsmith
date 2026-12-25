---
status: superseded by ADR-0156
---

# Price and stock come from a provider when the bill of materials is made, and passives are generic until a later step resolves them

Replaced by [page 08](../spec/08-catalogs.md) of the spec.

Meets tests 1 (`[supply]` in `netsmith.toml`, the quote file and cache formats, and the removal of price and stock from the solver are interfaces users' projects depend on) and 3 (a price in the catalog files, and a solver that only picks values with a row, are the obvious alternatives). Issues #8 and #9. The status line said "provisional (written by the agent ...; to be reviewed by the maintainer)"; the owner accepted the ADR, with the choices below as built, on 2026-11-11. The text before the cut is `git show 3e54ce1:docs/adr/0047-supplier-data-comes-from-a-provider-and-passives-are-generic.md` (183 lines: the audit of how the solver picks, the interface, the cache, the first implementation, the generic capacitors, inductors and LEDs, and the open questions).

**The problem.** A catalog row mixed what a part is with what a supplier says today. The second goes stale within days, the suppliers' terms are unread, and every standard row counted as "undated". The solver could only pick a value that has a row, so a value nobody stocks blocked the build although any resistor of that value would do. A row with `stock` 0 was dropped silently before the search, so a design that built last week might not build today. The solver's policy is the file order and nothing else (ADR 0022 item 6), which encoded prices nobody can re-check.

**Decision.**

1. Identity stays in the repository; price, stock and date do not. A row keeps `lcsc`, `mpn`, `library`, `package`, the values, `source` and `checked`. A file that still has the price columns is read as the last resort of the chain. The solver never reads them, and the stock-0 rule of ADR 0039 item 9 is withdrawn. This replaces ADR 0022 items 4 and 6 and ADR 0039 items 9 and 10; the refresh stays as the identity check against LCSC.
2. A price comes from a `SupplyProvider` (`crates/netsmith/src/supply/`) when the bill of materials or `fab` is made, and is kept in a cache. A quote says which stock it is (`jlcpcb-assembly` or `lcsc-retail`), because the two differ for the same number. A part with no quote has price and stock **unknown**, which is never 0 and never guessed from a neighbouring row. The formats are interfaces: the quote file `lcsc,mpn,channel,stock,price_breaks,currency,date` and the cache `lcsc,mpn,channel,stock,price_breaks,currency,fetched`; the rules (24 hours, 90 days, the older answer used when offline) are in the header of `supply/mod.rs`.
3. A project names its provider in a `[supply]` table (`provider`, `file`, `channel`, `cache_hours`). The manifest has no field for a key's value; a credential is given by the name of an environment variable written in that table (owner, 2026-11-03), and there is no user-level credentials file for now (owner, 2026-11-11). The spelling of the manifest field is decided together with the first real provider (issue #30). The series of generic parts is the `series` key of `[project]` (owner, 2026-11-04). A quantity below the first price break shows the first break's price, marked "from N pieces", and the cache lasts 24 hours and a price is stale after 90 days (owner, 2026-11-04).
4. The solver may pick a **generic part**: a value of the series with a tolerance, a package and a rating, no supplier and no part number. **Resolution** is a separate step: it picks the row of the same catalog that is at least as good (Basic, then Preferred, then Extended, then file order), passing over a row a provider says has no stock. A part no row fits is unresolved, and `fab` refuses it by name with the three nearest rows and the result of the checks with each.
5. A generic ceramic capacitor resolves only to a row with a recorded DC-bias curve; with none it is unresolved, by name (owner, 2026-11-03). No conservative curve and no derating rule.
6. Nothing contacts a supplier. A real provider waits until the maintainer has read the supplier's terms and the official API's licence; JLCPCB's `robots.txt` disallows `/api`.

**Rejected.** Price and stock in the catalog files (stale; ADR 0039 ended with blank cells). A provider in a user-level file only, with the channel in the manifest (the owner chose the table). A statement in the language for the series. A conservative bias curve for a generic capacitor (a modelling invention, so no row is guessed to have one). Converting currencies, and a price from a nearby row.

**The cost.** Two new interfaces to keep honest, the quote file and the cache. The generic parts come after the rows, so a row that serves is taken first, and a generic capacitor, inductor or LED is mostly *unresolved*, listed with its near rows: useful, but the end state (the solver picks generic parts only, resolution picks the row) would change which part existing designs get. A standard catalog never goes stale, and a design builds the same offline and online.

**Choices accepted as built by the owner, 2026-11-11.** The mechanism is in `supply/mod.rs`, `resolve.rs` and `crates/netsmith-solve/src/generic.rs`, with the longer lists in their headers:
- Generic parts are appended after the identity rows and not put instead of them (decided 2026-11-03): appended keeps every design as it is. Instead is the clean model and changes which part existing designs get; it is not planned.
- "JLCPCB Basic, then Preferred, then Extended, then file order" is the preferred-parts rule of resolution, in code. A file of its own that a project can set (`preferred.csv`) is not now; issue #32.
- `fab` refuses an unresolved part, by name.
- The shipped `price`, `stock` and `date` columns stay in the format as the `catalog` provider's input.
- The generic capacitor, inductor and LED choices stay as built, the five assumptions of the header of `generic.rs`: the series of a capacitor or an inductor (E96 gives E24), the packages, tolerances and value ranges, `Stated` for an LED, a rating left unknown when nothing bounds it, and the cap of 30 re-solves with the judging of a swapped-in alternative.

**Not built.**
- Which real providers, and in which order (the LCSC API, JLCAPI, an aggregator such as the Nexar API, or a community snapshot such as the one the KiCad JLCPCB plugin downloads daily): not now; issue #30. Each needs a person to read its terms of use and to decide whose key a user brings: a person must do this, checklist in issue #10.
- A provider that asks a supplier, the editor's swap with the checks run for each alternative (issue #31), `--offline` for the bill and `fab`, a named preferred-parts file and the quantity of an order across boards (issue #32). Currency, taxes, shipping and JLCPCB's feeder fee are not planned until a board needs them.
- Gaps in the catalogs, nothing added: an LED has no maximum forward current column, an inductor no rms current column, a capacitor no dielectric column. A column is added only with a recorded source (`data/jlcpcb/README.md`), and is not planned until a board needs it.
