# Design rules

The rules that decide what the language accepts. A change to syntax or semantics is checked
against them first (`GLOSSARY.md` has the vocabulary, `docs/spec/` the language and
`docs/adr/` the decisions behind it).

- **One correct way.** If two spellings mean the same thing, one of them goes (ADR 0001). A
  supplied rail is a plain `Rail`, not a source part wrapping one; a pin's pads are in the
  part's `pins` table, not also a member or a catalog column; `?=` is the only default
  ([page 04](spec/04-relations.md)); a bare name is only a member
  ([page 02](spec/02-members.md)).
- **Statement order never matters.** A block means the same thing in any order.
- **Libraries state only what is always true.** A design narrows the rest, so a part
  never pre-names a net or fixes a value a design might need to change. A narrowing is never
  widened again, and a library offers the rest as a default.
- **Rust knows electricity and graphs, std knows parts and circuits.** No Rust code names a std
  definition or member by its spelling. What the tools read is a built-in member
  ([page 12](spec/12-built-ins.md)); every other rule is std's, as a relation or a `check`
  ([page 09](spec/09-check.md)) over the questions of [page 10](spec/10-circuit-questions.md).
- **A module is reached through its ports by joins, and at any depth by relations.** A join
  from outside reaches the pins and interfaces a module declares, and the pins of the part its
  user named for a type parameter (`.reg.ic.pg` of `Buck<Lt8641>`). A relation or a default
  reaches any member at any depth (`.stage.divider.rtop.resistance &= 100kohm +/- 1%`), since
  it can only remove possibilities ([page 04](spec/04-relations.md) 4.6,
  [page 05](spec/05-connections.md) 4.6).
- **A system joins ports and mates connectors, and nothing else.** A `system` holds boards and
  says which of their ports meet (`.main.output ~ .io.input`), or which connectors are mated
  (`.carrier.slot.mating ~ .card.j1.mating`, contact N to contact N), which joins the ports
  the connectors carry. A port is an interface a board declares itself; what is inside a
  board stays private, except the `.mating` of a connector. Only a board names nets, and a
  net never crosses boards: each board keeps its own ground
  ([page 05](spec/05-connections.md), [page 06](spec/06-definitions.md) 4.7).
- **A board is made by a process.** Design rules and the stackup are a member of the board
  whose type provides the built-in `Process` (`.process: TwoLayer`, from
  `std::mfg::jlcpcb`), not tool constants. A board narrows them like any value
  (`.process.min_track &= 0.15mm..`); a board with no process has a schematic but no layout
  ([P9](spec/physical/09-the-process.md)).
- **A part number needs a source.** No part number goes into a catalog or an order table from
  memory, and no curve either ([page 08](spec/08-catalogs.md), `data/jlcpcb/README.md`).
- **A part states its own requirements.** What a datasheet says a part needs and draws (its
  supply range, its current, its ratings, what it asks of its neighbours) is stated by the
  part, with the page cited. A design states only what is specific to it, and never a load or
  a rating that a part's datasheet already bounds. An assumption on the board is the last
  resort, when no datasheet bounds the value.
- **The user chooses the level of abstraction.** A design can name a specific part
  (`AcmeCoax200`) or a generic that the solver picks a provider of from the requirements put
  on it (`CoaxReceptacle`), and can use a std module (`Buck<Lt8641>`) or build the circuit
  from parts by hand. Each level is complete on its own ([page 06](spec/06-definitions.md)).
