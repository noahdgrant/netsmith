# 12 Attributes: what Rust reads

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What an attribute is

The line of the reset is: **Rust knows electricity and graphs, std knows parts and circuits, and no Rust code names a std definition or member by its spelling.** Most of what Rust used to read by name has moved on the earlier pages:

- relations and DC statements (pages 04 and 07) now say what the solver and the DC analysis need;
- the questions of page 10 hand std what the circuit is;
- checks (page 09) hold the rules.

What is left is what the tools themselves need to know about a std definition: what to put in the bill of materials, what the placer and the schematic treat a part as, and which value balances which pin's current. An **attribute** says it. An attribute is a fact for the tools, written on a definition or a member. It changes nothing the checker or solver proves.

The reset has three attributes: `kind`, `role` and `current`. Today there are seven, `bank`, `series`, `kind`, `value`, `assembly`, `role` and `name`, with nine roles and seventeen kinds, and Rust still reads about 150 member names beside them.

## 2. Syntax

```nsm
#[kind(capacitor)]                     // on a definition
generic Capacitor { ... }

generic Part {
    #[role(designator)]                // on a member
    .designator: Text
}

interface Rail {
    #[current(into: .pos, out: .neg)]  // on an `own` member of an interface
    .current: Current own
}
```

An attribute is `#[name(word)]` or `#[name(operand: path, ...)]`, on its own line, after the doc comments and before the definition, member or variant it is on. Several attributes are several lines.

## 3. An example

What std's base definitions say to the tools:

```nsm
/// Who places a part on the board.
enum AssemblyMode {
    #[role(fab)]       Fab,         // the board house places it from its stock
    #[role(consigned)] Consigned,   // the board house places parts the project sends
    #[role(hand)]      Hand,        // someone solders it after the board arrives
    #[role(none)]      None,        // nothing is soldered: a fiducial, a mounting hole
}

/// What every part has.
generic Part {
    #[role(designator)]   .designator: Text
    #[role(mpn)]          .mpn: Text
    #[role(manufacturer)] .manufacturer: Text
    #[role(package)]      .package: Text
    #[role(assembly)]     .assembly: AssemblyMode ?= AssemblyMode::Fab
    #[role(fitted)]       .fitted: Bool ?= true
    .qualification: Qualification              // read by std's checks only: no attribute
    .temp_min: Temperature
    .temp_max: Temperature
}

#[kind(capacitor)]
generic Capacitor {
    .designator ?= "C"
    #[role(value)] .capacitance: Capacitance   // the schematic prints it under the designator
    #[role(value)] .max_voltage: Voltage
    ...
}

#[kind(connector)]
generic Header {
    .assembly ?= AssemblyMode::Hand            // was #[assembly(hand)]
    ...
}
```

The schematic labels a capacitor `C3` / `100nF` / `16V`; the bill of materials lists its `.mpn` and `.manufacturer`; the placer keeps it beside the pins it decouples, as a `capacitor`. No Rust reads `capacitance`, `mpn` or `Header`.

## 4. Rules

### 4.1 Attributes in general

1. **There are three attributes, `kind`, `role` and `current`,** and each takes only the words this page lists. Any other attribute, word or operand is an error that names the nearest.
2. **An attribute is a fact for the tools.** It never makes a relation, a default or a check. What a member's value is comes from the relations, as for any member.
3. **std and a project use the same attributes.** A project's generic or part can be anything a std one can.
4. **A definition gets the attributes of the generics it provides,** its own first. Two different kinds, or two members with one role, is an error.

### 4.2 `kind`: what a part is to the tools

1. **`#[kind(word)]` is on a part, a generic or an interface.** It tells the placer, the schematic, the design rules check and `unused` what to treat the definition as.
2. **The words for parts:** `resistor`, `capacitor`, `inductor`, `ferrite_bead`, `fuse`, `led`, `diode`, `transistor`, `crystal`, `ic`, `connector`, `mounting_hole`, `plated_hole`, `fiducial`, `test_point`, `label` and `logo`. A part with no kind is an `ic`.
3. **The words for definitions the tools read:** `process`, the fabricator's design rules and stackup of a board (page 06), and `mating`, the interface by which two connectors mate. Each is on one generic or interface of std.
4. **The environment needs no attribute.** Only std's checks read it, through `board(Environment)` (page 10).

### 4.3 `role`: what a member is to the tools

1. **`#[role(word)]` is on a member, or on an enum variant.** One member has at most one role.
2. **The roles of a part's members:**

   | Role | Read by | Type |
   |---|---|---|
   | `designator` | The schematic, the bill of materials, the board: its prefix (`C`), to which the tools add a number | `Text` |
   | `mpn`, `manufacturer` | The bill of materials, the order | `Text` |
   | `package` | Which pin table and footprint (page 07) | `Text` |
   | `assembly` | The fab package: who places it | an enum whose variants have the roles below |
   | `fitted` | The bill of materials and the placement file: `false` is "do not fit" | `Bool` |
   | `value` | The schematic: the values it prints, in the order of the members | any value |

3. **The roles of the assembly enum's variants:** `fab`, `consigned`, `hand` and `none`. Each is on one variant.
4. **The process's members have roles as well:** track widths, clearances, the stackup. They come with the layout spec, which the reset writes after the language.

### 4.4 `current`: which pins an `own` current flows through

1. **`#[current(into: .p, out: .n)]` is on an `own` member of an interface of type `Current`** (page 05). It says the member is the current that flows into the end's pin `.p` and out of its pin `.n`. `out` is optional: a current that returns by no pin of the interface (a logic line's) leaves it out.
2. **Kirchhoff's current law at every net is written from these.** The solver adds the `own` currents of the ends at each net, with their signs, and holds the sum at zero.
3. **`.p` and `.n` are pins of the interface itself.** A pin has at most one `own` current into it.

### Errors

| Error | Example | Message |
|---|---|---|
| An unknown attribute | `#[bank]` | `` there is no attribute `bank`; the attributes are kind, role and current (a group with a range count replaces a bank, page 02) `` |
| An unknown word | `#[kind(capactor)]` | `` there is no kind `capactor`; did you mean `capacitor`? `` |
| A role on the wrong type | `#[role(fitted)] .fitted: Text` | `` the role fitted is on a Bool; `.fitted` is Text `` |
| Two members with one role | `#[role(mpn)]` on `.mpn` and `.part_number` | `` `.mpn` already has the role mpn (line 4) `` |
| Two kinds | `#[kind(resistor)]` on a part that provides `Capacitor` | `` the part is a resistor, and Capacitor makes it a capacitor; a part has one kind `` |
| `current` on a member that is not `own` | `#[current(into: .pos)] .current: Current` | `` `.current` is shared by every end; a current through a pin belongs to each end: declare it `own` `` |
| `current` through a pin of another definition | `#[current(into: .ic.vin)]` | `` `.ic.vin` is not a pin of this interface `` |
| Two currents into one pin | two `#[current(into: .pos)]` | `` `.pos` already has its current, `.current` (line 6) `` |

## 5. What is not here

- **Which symbol and footprint draw a part.** That is `kicad.toml`, a file beside the source, with the other files on page 13.
- **The process's rules and the physical file.** These come with the layout spec, after the language.
- **The linter's `// lint: off rule`.** It is a comment for the linter, not an attribute, and stays as it is.
- **Doc comments.** `///` documents a definition or a member, and on a variant with data it is the variant's source (page 03). It is not an attribute.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `#[bank]`, `#[role(count)]` | A group with a range count (page 02) | One way to say "many of one thing" |
| `#[series(E12, E24)]` | Cut | Every pick is a real row (page 08) |
| `#[assembly(hand)]` | `.assembly ?= AssemblyMode::Hand` | One default (page 04) |
| `#[value("LED")]` | `#[role(value)]` on the members the schematic prints | A picked part shows its real values |
| `#[role(bias)]`, `#[role(bridge_voltage)]` | `voltage(.a, .b)` (page 10) | Rust knows voltages, not capacitors |
| `#[role(current)]` | The DC statement's `current:` operand (page 07) | The part states its physics once |
| `#[role(supply_peak)]` and the other chain roles | `chain_start(T)`, `upstream(T)` (page 10) | std reads the chain itself |
| `#[role(clamping_voltage)]` | A relation in std's clamp, over page 10's questions | |
| `.designator`, `.mpn`, `.assembly`, `.fitted` and about 150 other names read by their spelling | Read by role, or not read by Rust at all | No name is read by its spelling |
| Which values `~` does not share: `is_level`, `is_pin_figure` | `own` (page 05), and `#[current]` for the currents | |

## 7. Open choices for the owner

1. **The shape of the attributes.** Recommended: three attributes with words, `#[kind(capacitor)]`, `#[role(mpn)]`, `#[current(into: .pos, out: .neg)]`, so a reader learns three names and the words are listed once each. The other way is one attribute for each fact, `#[mpn]`, `#[designator]`, `#[fitted]`: shorter on the line, but about fifteen attribute names.
2. **`kind`: keep it, or work it out.** Recommended: keep `#[kind]`, a closed list. The placer and the schematic need to know a connector from a fuse, and nothing else in a definition says it reliably. The other way works the kind out from the DC statement and the pin table: no attribute, but a fuse and a resistor have the same DC model, and a connector has none.
3. **Whether a project may use attributes.** Recommended: yes, the same three, so std is not special and a project's own part can do whatever a std one does (as today, ADR 0125). The other way keeps attributes to std, so a project's part always provides a std generic to get a kind and roles.
4. **What the schematic prints for a part.** Recommended: the members with `#[role(value)]`, in order (`100nF`, `16V`), from the picked row. The other way prints only the designator and the `.mpn`, with no attribute, which is exact but harder to read on a schematic.
