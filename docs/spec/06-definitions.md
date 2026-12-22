# 06 Definitions: `part`, `interface`, `module`, `board`, `system`, and `provides`

Status: draft for the owner's review. Section 7 lists the choices that are still open.

## 1. What a definition is

A definition is a named type made of members (page 02) and statements (pages 04 and 05). There are six kinds:

| Kind | What it is |
|---|---|
| `part` | One physical component: its pins, its values, what it is at DC, and the order codes it is sold by. |
| `interface` | A set of pins, values and relations that is joined as one (a `Rail`, an `I2c`), or that parts and modules can stand for (a `CoaxReceptacle`, a `BuckConverter`). |
| `module` | A reusable circuit made of parts, modules and joins. |
| `board` | One circuit board. It is a module that names its nets and is made by a process. |
| `system` | Boards, and which of their ports meet. |
| `enum` | A value from a fixed list (page 03). |

`generic` is merged into `interface` (the audit's question 1). `panel` and `enclosure` go with the physical file, which is rebuilt later.

## 2. Syntax

```nsm
kind Name {
    // members and statements
}

part Name provides Interface, Other { ... }
module Name<Param: Interface> provides Interface { ... }
```

A file holds any number of definitions, in any order. A definition's name is `UpperCamelCase` and is unique in its module path (page 13).

## 3. An example

```nsm
/// What every buck converter IC offers a buck stage.
interface BuckIc {
    .vin: Rail
    .sw: Pin
    .fb: Pin
    .fsw: Frequency
    .min_on_time: Time
}

/// A buck stage, whatever its IC.
interface BuckConverter {
    .vin: Rail
    .vout: Rail
}

part Lt8641 provides BuckIc {
    pins "QFN-18" { ... }                  // page 07
    .fsw &= 2MHz +/- 10%
    .min_on_time &= 35ns
    order { ... }                          // its order codes, page 07
}

module Buck<Ic: BuckIc> provides BuckConverter {
    .ic: Ic
    .inductor: Inductor
    .output_cap: 1..6 x Capacitor
    .vin ~ .ic.vin
    // ...
    .vout.voltage / .vin.voltage / .ic.fsw >= .ic.min_on_time
}

board Supply {
    .process: any TwoLayer                 // picked: any process that provides TwoLayer
    .input: Rail { .voltage &= 12V +/- 10%; .pos.net &= "VIN" }
    .reg: any BuckConverter { .vout.voltage &= 3.3V +/- 3% }   // the solver picks a provider
    .input ~ .reg.vin
}
```

## 4. Rules

### 4.1 `part`

1. **A part holds pins, values, interfaces and relations.** A pin table (page 07) gives its pins. A DC statement (page 07) says what it is at DC. Its order codes, or the family catalog it is picked from (page 08), say what can be bought.
2. **A part holds no parts and no modules,** with one exception: its `support` section, the application circuit that its datasheet asks for and that comes with the part wherever it is placed (a bootstrap capacitor, a resistor on `RT`). The parts of a `support` section are joined only inside it.
3. **Every part provides the std interface `Part`** (question 2). That interface declares what every part has: `.designator`, `.mpn`, `.manufacturer`, `.assembly`, `.qualification`, `.temp_min`, `.temp_max`, `.fitted`. They are written in std, not built into the checker. A part narrows them like its own members (`.designator &= "U"`). The members about placement and silk go with the physical file.

### 4.2 `interface`

1. **An interface holds pins, values, interfaces and relations.** It holds no parts, no modules and no joins between parts.
2. **An interface is used in two ways:**
   - **As a bundle.** A member of an interface type is a set of pins and values that is joined as one: `.supply: Rail`, `.supply ~ .reg.vin` (page 05).
   - **As a contract.** `part X provides I` says `X` can stand wherever `I` is used. A use asks for one with `any`: `.rf: any CoaxReceptacle { .max_frequency >= 1.61GHz }`. The solver picks a provider for which the whole design holds (question 1).
3. **A pin of an interface may state its kind** (`.signal: Pin passive`, page 07) and its absolute limits. Every provider's pin must agree with them.

### 4.3 `provides`

1. **`part X provides I` or `module X provides I`** says `X` has every member of `I` and meets every relation of `I`. `X` does not declare `I`'s members again; it narrows and joins them.
2. **A provider may provide several interfaces:** `provides CoaxReceptacle, RfConnector`.
3. **A provider whose own names differ from the interface's** joins its pin to the interface's (`.signal ~ .rf`) and equates its value (`.max_frequency == .fmax`).
4. **A provider's pin must be of the kind the interface's pin states,** and its absolute limits at least as strict.
5. **A provider is checked where it is written,** whether or not anything uses it.
6. **No definition contains itself,** directly or through another, and no provider contains a use of the interface it provides.

### 4.4 `module`

1. **A module holds members of every kind:** parts, modules, interfaces, pins, values, groups and `any` uses. It holds relations and joins between them.
2. **A module's ports are the pins and interfaces it declares itself.** A join from outside reaches only these, and the pins of the parts passed to it as type arguments (page 05). A relation or a default from outside reaches any depth (page 04).
3. **A module names no nets** (page 05). Two instances of one module are separate, and their inner nets are named from their paths.
4. **Type parameters.** `module Buck<Ic: BuckIc>` takes a type that provides `BuckIc`. A use names it: `.reg: Buck<Lt8641>`. Inside the module, the member `.ic: Ic` has the members of `BuckIc` and no others, so the module works with every provider. A board that names `Lt8641` may join any pin of `.reg.ic`.

### 4.5 `board`

1. **A board is a module that is one circuit board.** It holds everything a module holds, and also:
   - **it names its nets** (page 05);
   - **it has a process,** a member whose type provides the std interface `Process` (the design rules and the stackup). A board without one has a schematic and no layout;
   - **it may have an environment,** a member whose type provides `Environment` (its temperature range and qualification), that every part on it is checked against.
2. **Which member is the process and which the environment is found by the interface its type provides,** not by the member's name (page 12).
3. **A board is used only in a system,** never in a board or a module.
4. **A board's ports, for a system,** are the interfaces it declares itself.

### 4.6 `system`

1. **A system holds boards** and the joins between them. The same board may be placed twice, as two members.
2. **`.a.out ~ .b.in` joins two ports of the same kind on two boards.** It makes their shared values equal and balances their currents, as any join does (page 05). Each board keeps its own nets, so no net crosses.
3. **Two connectors mate** when a system joins their `Mating` interfaces: `.carrier.slot.mating ~ .card.j1.mating`. That's the one thing inside a board, besides its ports, that a system reaches. The mate joins contact N to contact N. The ports the connectors carry are joined as if the system had joined them.
4. **A system names no nets** and narrows a board through its ports and its declared values, as page 04 allows any block to.

### Errors

| Error | Example | Message |
|---|---|---|
| A board in a board or a module | `.inner: Inner` where `Inner` is a board | `` `Inner` is a board: a board is used only in a system `` |
| A part with a part outside `support` | `.r: Resistor` in a part | `a part holds no parts; put the datasheet's application circuit in its support section, or make this a module` |
| A provider that declares the interface's member | `.max_frequency: Frequency` in a provider of `CoaxReceptacle` | `` `.max_frequency` is declared by CoaxReceptacle, which this part provides; do not declare it again `` |
| A provider whose pin is of the wrong kind | `.signal output` where the interface says `passive` | `` CoaxReceptacle's `.signal` is passive, but this part's is output `` |
| An `any` use of an interface that nothing provides | `.rf: any CoaxReceptacle` | `no part or module in scope provides CoaxReceptacle` |
| No provider works | every provider fails | `no provider of BuckConverter works for .reg: ...`, with each provider's first failure, nearest first |
| A type argument that does not provide the bound | `Buck<Resistor>` | `Buck's Ic must provide BuckIc, and Resistor does not` |
| A module reaching past its parameter's bound | `.ic.en` in `Buck` | `` `en` is not in BuckIc, the bound of Ic; a module reaches only its bound's members `` |
| A system joining inside a board | `.a.stage.vout ~ .b.input` | `` a system joins a board's ports and its connectors' mating; `.a.stage` is inside the board `` |
| A definition that contains itself | `module A { .inner: A }` | `A contains itself (A > A)` |

## 5. What is not here

- **The pin table, the DC statement and the order codes** of a part. These are on page 07.
- **Family catalogs.** These are on page 08.
- **Which providers are candidates for an `any` use** (those in scope through imports) and how std is loaded. These are on page 13.
- **The attributes Rust reads** on `Process`, `Environment`, `Mating` and the rest. These are on page 12.
- **`panel` and `enclosure`.** These are in the physical file, rebuilt later.

## 6. Changes from today's language

| Today | In the reset | Why |
|---|---|---|
| `generic` is a kind of its own, with a pin table of kinds and no pads | An `interface`, used with `any` | One kind for a contract (the audit's question 1) |
| A member of a generic type is picked; a member of an interface type is a bundle; you tell them apart by the type's kind | `any I` asks for a pick, and `I` alone is a bundle (question 1) | The use shows what happens |
| 17 members every part has, built into `checker.rs` | The std interface `Part`, which every part provides | std holds them; placement goes to the physical file |
| `.process` and `.environment` are read by their names | Found by the interface their type provides | No name is read by its spelling |
| From outside a module, only `&=` reaches inside | Relations and defaults reach any depth too (page 04) | |
| A system's `~` "makes no net", and `.mating` is an exception to "only ports" | A system's `~` is a join; `Mating` is a port type a system may reach | One meaning of `~` |
| `panel`, `enclosure` | Later, with the physical file | Not circuit |
| A provider repeats its own one-row catalog | Order codes in the part (page 07) | The audit's question 7 |

## 7. Open choices for the owner

1. **How a use asks the solver to pick a provider of an interface.** Recommended: the word `any` before the type, `.rf: any CoaxReceptacle`. Without it, a member of an interface type is a bundle, so the source shows which members are picked. The other way is to infer it: a member is picked when it is never joined as a whole and some provider is in scope. That is shorter but hides the pick.
2. **The members every part has** (`.designator`, `.mpn`, `.assembly`, ...). Recommended: a std interface `Part` that every part provides without saying so, so the list is std, read and documented like any interface. The other way is to keep them built into the language, as today.
3. **`support`, the datasheet's application circuit inside a part.** Recommended: keep it, as the audit said. Every place the part goes needs its bootstrap capacitor, and a module would make every user name the part twice. The other way is to cut it and write such parts as a module around the part.
