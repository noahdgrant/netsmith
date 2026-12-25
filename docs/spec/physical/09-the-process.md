# P9 The process: the design rules and the stackup

Status: draft for the owner's review, 2026-12-24 (see P1). Its one owner question, question 32 of [questions.md](questions.md), is decided (§4.8 rule 4); every point it settles on its own is logged in `docs/research/physical-decisions-log.md`.

## 1. What this page is

Page 06 decided the shape: a board has a process, a member whose type is or provides the built-in generic `Process`, found by its type (4.6). A board house's process family is a generic that provides it (`generic TwoLayer provides Process`), and each of its offers is an interface that provides that (`interface JlcTwoLayer1oz provides TwoLayer`, 4.2 rule 3). The solver picks the provider (4.3). This page gives `Process` its members.

**The process is the board house's offer:** what it can make, what it advises and what it lets the board choose, shared by every board that names it. It is not the board's circuit: which net a layer carries is an area of the board (ADR 0153, §4.8).

**Its members are built in,** by page 12's rule: the design rules check, the router, the placer, the design stage and fab read them, so they are the language's own names, and no Rust code reads a std member. The built-in types are:

| Type | Kind | What |
|---|---|---|
| `Process` | generic | The design rules, and `.stackup` |
| `HdiProcess` | generic, provides `Process` | A process that makes blind and buried vias (an _HDI process_), with its laser and buried vias |
| `Stackup` | interface | The layers: their count, the thickness, the copper, the dielectric layers and the impedance inputs |
| `DielectricLayer` | interface | The dielectric between two copper layers, one ply or several |
| `Ply` | interface | One sheet of prepreg or core |
| `PlyKind`, `Finish`, `MaskColour` | enum | A ply's kind, a surface finish, a solder mask's colour |

`Layer` (question 27) and `Angle` (question 3) are the physical side's, from P1 and P2.

## 2. Syntax

```nsm
/// JLCPCB's standard two-layer rigid board, https://jlcpcb.com/capabilities/pcb-capabilities
/// (std::mfg::jlcpcb, shown in part).
generic TwoLayer provides Process {
    .fabricator &= "JLCPCB"
    .source &= "https://jlcpcb.com/capabilities/pcb-capabilities"
    .min_drill &= 0.15mm..                  // a limit: the least it makes, which a board may raise
    .min_edge_clearance &= 0.2mm..
    .via_in_pad &= 0mm..0.55mm              // an upper limit: the largest via it fills and caps
    .via_drill ?= 0.2mm                     // an offer: the via the router draws
    .via_diameter ?= 0.45mm
    .min_fiducials &= 2..                   // a guideline: its advice
    .finishes &= Finish::{HaslLeaded, HaslLeadFree, Enig, Osp}
    .finish ?= Finish::HaslLeadFree         // a choice, with the house's default
    .stackup.layers &= 2
    .stackup.thickness >= 0.4mm             // a choice: bounds, so the default stays (page 04 4.4.2)
    .stackup.thickness <= 2mm
    .stackup.thickness ?= 1.6mm             // fab needs one value: this one, unless the board chooses
}

/// The page's "1 oz" rows: track and space 0.10 / 0.10 mm, PTH annular ring 0.18 mm,
/// solder mask bridge 0.13 mm (any colour). Listed first, so a board that says nothing gets it.
interface JlcTwoLayer1oz provides TwoLayer {
    .min_track &= 0.1mm..
    .min_clearance &= 0.1mm..
    .min_annular_ring &= 0.18mm..
    .min_mask_bridge &= 0.13mm..
    .stackup.copper_weight &= 1
}

/// JLCPCB's build-up JLC04161H-7628, 1.6 mm, https://jlcpcb.com/impedance (read 2026-11-16).
interface JlcFourLayer04161H7628 provides FourLayer {
    .stackup.thickness &= 1.6mm
    .stackup.build &= "JLC04161H-7628"
    .stackup.inner_copper &= 0.0152mm
    .stackup.dielectrics[0].plies[0].kind &= PlyKind::Prepreg
    .stackup.dielectrics[0].plies[0].glass &= "7628"
    .stackup.dielectrics[0].plies[0].thickness &= 0.2104mm
    .stackup.dielectrics[0].plies[0].epsilon &= 4.4
    .stackup.dielectrics[1].plies[0].kind &= PlyKind::Core
    .stackup.dielectrics[1].plies[0].thickness &= 1.065mm
    .stackup.dielectrics[1].plies[0].epsilon &= 4.6
    .stackup.dielectrics[2].plies[0].kind &= PlyKind::Prepreg
    .stackup.dielectrics[2].plies[0].glass &= "7628"
    .stackup.dielectrics[2].plies[0].thickness &= 0.2104mm
    .stackup.dielectrics[2].plies[0].epsilon &= 4.4
}

board Node {
    .process: TwoLayer                      // the solver picks JlcTwoLayer1oz
    .process.stackup.thickness &= 1.6mm     // the board's choice
    .process.min_track &= 0.15mm..          // more margin than the house needs
    .process.stackup.mask_colour &= MaskColour::Black
}
```

The built-in stackup types, as they would be written (no file holds them):

```nsm
interface Stackup {
    .layers: Number                         // copper layers: a whole number of at least 2
    .thickness: Length                      // the finished board, copper and mask included
    .copper_weight: Number                  // finished outer copper, in ounces per square foot
    .inner_copper: Length optional          // an inner layer's copper; stated when .layers > 2
    .build: Text optional                   // the board house's name for the build-up
    .dielectric_count: Number
    .dielectric_count == .layers - 1
    .dielectrics: .dielectric_count x DielectricLayer    // from the top
    .mask_thickness: Length optional        // the impedance inputs (4.3 rule 5)
    .mask_epsilon: Number optional
    .outer_copper_thickness: Length optional
    .loss_tangent: Number optional
    .mask_colour: MaskColour optional       // the board's choice
}

interface DielectricLayer {
    .ply_count: Number
    .ply_count ?= 1
    .plies: .ply_count x Ply                // from the top
    .thickness: Length
    .epsilon: Number
    .thickness == sum(p in .plies: p.thickness)
    .epsilon == .thickness / sum(p in .plies: p.thickness / p.epsilon)   // in series
}

interface Ply {
    .kind: PlyKind
    .glass: Text optional                   // a prepreg's glass style, "7628"; a core has none
    .thickness: Length
    .epsilon: Number                        // the relative permittivity
}

enum PlyKind { Prepreg; Core }
enum Finish { HaslLeaded; HaslLeadFree; Enig; Enepig; Osp; ImmersionSilver; ImmersionTin; HardGold }
enum MaskColour { Green; Red; Yellow; Blue; Purple; Black; White }
```

## 3. The members

### 3.1 How a member is read

Every member is a value like any other (page 01): a range, narrowed by the house's generic, its provider and the board (page 04). Narrowings intersect and a narrowed range is never widened, so a board can ask for more margin than the house needs and never for less. Each member has one of six kinds, which says who states it and which end the tools read:

| Kind | Who states it | Written | The tools read |
|---|---|---|---|
| **limit** | The house: the least (or most) it can make | `&= 0.1mm..`, or `&= ..0.55mm` for an upper limit | The low end of a lower limit, the high end of an upper one. Past it is an error of the board house (P7 §3.2) |
| **guideline** | The house: its advice | As a limit | As a limit. Past it is a guideline's finding, a warning |
| **offer** | The house's default, which the board may replace | `?= 0.2mm` | The one value, checked against the limits |
| **choice** | The board, among what the house offers; the house may give a default | `?=`, a range or a set | The one value: fab refuses a choice that is still a range or several variants (§4.1) |
| **fact** | The house: a figure of what it makes | `&= 18um`, text | The value |
| **threshold** | netsmith's own figure, which no house publishes; the board may replace it | A built-in `?=`, or `optional` | The value. Past it is a note |

The tables give each member's type, kind, built-in default, readers and the field of `netsmith_core::Process` it becomes (§5 lists what does not map one to one). Lengths become millimetres, rounded to a nanometre, as today. _Readers:_ **D** the design rules check, **R** the router, **P** the placer, **F** fab's writers (the KiCad files, `fab-notes.txt`, the order), **S** the design stage (widths and impedance).

### 3.2 Who makes it

| Member | Type | Kind | Default | Readers | Field |
|---|---|---|---|---|---|
| `.fabricator` | `Text` | fact | | F, D's messages | `fabricator` |
| `.source` | `Text` | fact | | D's messages | `source` |
| `.fictional` | `Bool` | fact | `false` | F (`project order` refuses, ADR 0112) | `is_fictional()` |

### 3.3 The design rules

Copper and holes:

| Member | Type | Kind | Readers | Field |
|---|---|---|---|---|
| `.min_track` | `Length` | limit | D, R, S (the floor of every net class) | `min_track` |
| `.min_clearance` | `Length` | limit | D, R, P, the clearance resolver (§4.5) | `min_clearance` |
| `.min_pad_to_pad` | `Length` | limit | D, the resolver | `min_pad_to_pad` |
| `.min_edge_clearance` | `Length` | limit | D, R, P | `min_edge_clearance` |
| `.min_drill` | `Length` | limit | D | `min_drill` |
| `.min_via_diameter` | `Length` | limit | D | `min_via_diameter` |
| `.min_annular_ring` | `Length` | limit | D | `min_annular_ring` |
| `.min_via_ring` | `Length` | limit | D | `min_via_ring` |
| `.min_hole_clearance` | `Length` | limit | D, the resolver | `min_hole_clearance` |
| `.min_plated_hole_clearance` | `Length` | limit | D, the resolver | `min_plated_hole_clearance` |
| `.min_plane_hole_clearance` | `Length optional` | limit, stated when `.stackup.layers > 2` | D, R, the fill | `stackup.inner.hole_clearance` |
| `.min_hole_to_hole` | `Length` | limit | D | `min_hole_to_hole` |
| `.min_via_hole_to_hole` | `Length` | limit | D | `min_via_hole_to_hole` |
| `.min_npth_drill` | `Length` | limit | D | `min_npth_drill` |
| `.min_plated_slot` | `Length` | limit | D | `min_plated_slot` |
| `.min_npth_slot` | `Length` | limit | D | `min_npth_slot` |
| `.via_in_pad` | `Length` | upper limit: the largest via the house fills and caps; `0mm` for none | R, D, F (the order option) | `via_in_pad` |
| `.via_drill` | `Length` | offer | R, F | `via_drill` |
| `.via_diameter` | `Length` | offer | R, F | `via_diameter` |
| `.track_width_tolerance` | `Number` | fact (`20%`) | S, D (the current a track carries) | `track_width_tolerance` |
| `.hole_plating` | `Length` | fact | D, S (the current a via carries) | `hole_plating` |

Solder mask and silkscreen:

| Member | Type | Kind | Readers | Field |
|---|---|---|---|---|
| `.min_mask_bridge` | `Length` | limit | D, F | `min_mask_bridge` |
| `.min_mask_to_track` | `Length` | limit | D, the resolver | `min_mask_to_track` |
| `.min_silk_width` | `Length` | limit | D | `min_silk_width` |
| `.min_text_height` | `Length` | limit | D, P (the labels) | `min_text_height` |
| `.min_silk_to_pad` | `Length` | limit | D | `min_silk_to_pad` |
| `.min_silk_to_silk` | `Length` | limit; KiCad's check holds silkscreen to the edge by it too | D | `min_silk_to_silk` |

The house clips silkscreen over a mask opening and keeps a web only where it can, so the check reports the silkscreen and mask bridge rules as warnings, as it does today (`netsmith_pcb::rules`).

Assembly, fiducials and test points:

| Member | Type | Kind | Readers | Field |
|---|---|---|---|---|
| `.min_fiducials` | `Number` | guideline: on each face with assembled parts | D | `min_fiducials` |
| `.fiducial_diameter` | `Length` | guideline (`?=`) | D | `fiducial_diameter` |
| `.fiducial_mask_ratio` | `Number` | guideline | D | `fiducial_mask_ratio` |
| `.min_fiducial_edge` | `Length` | limit | D | `min_fiducial_edge` |
| `.fiducial_round_angle` | `Angle` | guideline (`?=`) | D | `fiducial_round_angle`, in degrees |
| `.min_test_point_pad` | `Length` | guideline | D | `min_test_point_pad` |
| `.min_power_test_point_pad` | `Length` | guideline | D | `min_power_test_point_pad` |
| `.min_test_point_pitch` | `Length` | guideline | D | `min_test_point_pitch` |
| `.min_test_point_body` | `Length` | guideline | D | `min_test_point_body` |
| `.tall_part_height` | `Length` | guideline (`?=`) | D | `tall_part_height` |
| `.min_test_point_tall_body` | `Length` | guideline | D | `min_test_point_tall_body` |
| `.min_test_point_edge` | `Length` | guideline | D | `min_test_point_edge` |
| `.fine_pitch` | `Length` | guideline (`?=`): at or under it, the finish advice applies | D | `fine_pitch` |
| `.min_single_sided_assembly_size` | `Length optional` | guideline | D | `min_single_sided_assembly_size` |
| `.min_double_sided_assembly_size` | `Length optional` | guideline | D | `min_double_sided_assembly_size` |
| `.assembly_size_source` | `Text optional` | fact | D's message | `assembly_size_source` |
| `.min_v_cut_edge_clearance` | `Length optional` | guideline | D | `min_v_cut_edge_clearance` |
| `.v_cut_edge_clearance_source` | `Text optional` | fact | D's message | `v_cut_edge_clearance_source` |

The surface finish:

| Member | Type | Kind | Readers | Field |
|---|---|---|---|---|
| `.finishes` | `{Finish}` | fact: the finishes the house offers | the built-in check `.finish in .finishes` | none |
| `.finish` | `Finish` | choice | F (the board file, the order), D (the finish advice) | `finish`, as the house's word |

netsmith's thresholds, for notes and for checks no house publishes a figure for:

| Member | Type | Kind | Built-in default | Readers | Field |
|---|---|---|---|---|---|
| `.rule_area_reach` | `Length` | threshold | `?= 3mm` | D (`near_rule_area`) | `rule_area_reach` |
| `.via_hole_pad_reach` | `Length` | threshold | `?= 0.1mm` | D (`via_hole_near_pad`) | `via_hole_pad_reach` |
| `.via_ring_pad_reach` | `Length` | threshold | `?= 0mm` | D (`via_ring_near_pad`) | `via_ring_pad_reach` |
| `.switch_node_keepout` | `Length` | threshold | `?= 1mm` | D (`switch_node_copper`) | `switch_node_keepout` |
| `.via_group_gap` | `Length optional` | threshold, an upper limit | not given: `.min_clearance` | D, R, S (a group of vias) | `via_group_gap` |
| `.min_round_track_angle` | `Angle optional` | threshold | not given: round copper is not judged | D (`acid_trap`) | `min_round_track_angle`, in degrees |
| `.max_temperature_rise` | `TemperatureDifference optional` | threshold, an upper limit | not given: 10 K, and the finding says so (ADR 0036) | S, D (track and via current) | `max_temperature_rise` |

### 3.4 The stackup

`.stackup: Stackup` is one member of `Process`, and the only one with members of its own: a stackup is a thing with parts, and the rules are a flat list (§2 for its definition).

| Member | Type | Kind | Readers | Field |
|---|---|---|---|---|
| `.layers` | `Number` | fact | every stage | `stackup.layers` |
| `.thickness` | `Length` | choice | F, D, S (impedance), the 3D view | `stackup.thickness`, its two ends |
| `.copper_weight` | `Number` | fact of the provider; a board picks the provider by it | S, D (IPC-2221), F | `stackup.copper_weight` |
| `.inner_copper` | `Length optional` | fact, stated when `.layers > 2` | S, F | `stackup.inner.copper` |
| `.build` | `Text optional` | fact | F (the order), the editor | `stackup.inner.build` |
| `.dielectric_count` | `Number` | `.layers - 1` | | none: the length of `dielectrics` |
| `.dielectrics` | a group of `DielectricLayer` | fact | S (impedance), F (the board file's stackup) | `stackup.inner.dielectrics` |
| `.mask_thickness`, `.mask_epsilon` | `Length optional`, `Number optional` | fact: the house's impedance calculator | S | `stackup.inner.mask` |
| `.outer_copper_thickness` | `Length optional` | fact: the same | S | `stackup.inner.outer_copper` |
| `.loss_tangent` | `Number optional` | fact, from a laminate's datasheet | S (track loss) | `stackup.inner.loss_tangent` |
| `.mask_colour` | `MaskColour optional` | choice | F, the 3D view | `stackup.mask_colour`, the variant's name |

A `DielectricLayer`'s `.plies`, `.thickness` and `.epsilon` become a `netsmith_core::DielectricLayer` as `DielectricLayer::of_plies` makes one; a `Ply`'s `.kind`, `.glass`, `.thickness` and `.epsilon` a `DielectricPly`.

### 3.5 HDI

`HdiProcess` provides `Process` and adds the vias an HDI process makes. A process family that makes them provides `HdiProcess` (`generic HdiFourLayer provides HdiProcess`), and a board on it has, in `netsmith_core::Process`, an `hdi`.

| Member | Type | Kind | Field of `Hdi` |
|---|---|---|---|
| `.hdi_order` | `Number` | fact: build-up layers on each face, 1 to 3 | `order` |
| `.buried_vias` | `Bool` | fact, or the board's choice where the house offers both | `buried` |
| `.laser_drill`, `.laser_via_diameter` | `Length` | offer: the blind via the router draws | `laser_drill`, `laser_via_diameter` |
| `.min_laser_drill`, `.max_laser_drill` | `Length` | limits | `min_laser_drill`, `max_laser_drill` |
| `.min_hdi_via_ring` | `Length` | limit | `min_ring` |
| `.max_laser_aspect`, `.max_drill_aspect` | `Number` | upper limits | `max_laser_aspect`, `max_drill_aspect` |
| `.min_laser_dielectric`, `.max_laser_dielectric` | `Length` | limits | `min_laser_dielectric`, `max_laser_dielectric` |
| `.min_buried_core` | `Length` | limit | `min_buried_core` |
| `.max_buried_drill` | `Length` | upper limit | `max_buried_drill` |

## 4. Rules

### 4.1 What the house fixes and what the board chooses

1. **The house states its limits, guidelines, offers and facts** in its generic and its providers. A member every provider shares is in the generic (`.min_drill`); one that differs between offers is in each provider (`.min_track` by copper weight, the build-up by thickness).
2. **A board narrows a limit or a guideline toward more margin:** up for a lower limit (`.process.min_track &= 0.15mm..`), down for an upper one (`.process.via_in_pad &= 0mm`). Narrowings intersect (page 04 4.1.1), so one that reaches past the house's leaves the house's figure: `.process.min_track &= 0.05mm..` is still `0.1mm..`.
3. **A board replaces an offer or a threshold** with a narrowing (`.process.via_drill &= 0.3mm`), as any default is replaced (page 04 4.4). The design rules check holds the offer to the limits: a via drawn smaller than `.min_drill` is an error of the board house, as any via is.
4. **A board makes a choice among what the house offers:** `.stackup.thickness` within the house's range, `.finish` in `.finishes`, `.stackup.mask_colour`, `.buried_vias` where both are offered. A choice may stay a range or several variants through `build`, which reads it as it is; `fab` and `project order` need one value and refuse otherwise, naming the member.
5. **A fact is the house's.** A board that narrows one is held to it like any narrowing, so a board cannot change the copper of a provider; it picks another provider (rule 6).
6. **A board picks among a house's offers by narrowing,** never by naming the provider unless it wants that one: `.process.stackup.copper_weight &= 2` leaves only the 2 oz provider, `.process.stackup.thickness &= 1.2mm` only the 1.2 mm build-up. Among the offers that hold, the board gets the first std lists (page 13 4.4.3): std lists the 1 oz provider first, and the 1.6 mm build-up of each family first, so a board that says nothing gets those. A generic's `?=` cannot make that choice: each provider states the member that tells it apart, which replaces the default (page 04 4.4.1), and a provider that wrote an equation instead (`.stackup.copper_weight == 2`) would keep the default and contradict it when a board names that provider. A generic's default chooses only what no provider states, as `TwoLayer`'s `.stackup.thickness ?= 1.6mm`. A board that needs one provider's own members names its type (page 06 4.3.2: `.process: JlcFourLayer04161H3313`).
7. **The built-in relations and checks of `Process` hold on every process:** `.finish in .finishes`; `.stackup.layers` is a whole number of at least 2; a process of more than two layers states `.stackup.inner_copper` and `.min_plane_hole_clearance`. Each is an error at the provider when it is written (page 06 4.4.5), or at the board's line that broke it. The offers are held to the limits by the design rules check, as any via is (rule 3).

### 4.2 Generics and providers

1. **A process family is a generic that provides `Process`** (`generic TwoLayer provides Process`), or `HdiProcess` for one that makes blind and buried vias. It narrows and defaults the built-in members; it may declare members of its own, which only std reads.
2. **Each offer of the family is an interface that provides the generic** (`interface JlcTwoLayer1oz provides TwoLayer`, page 06 4.2.3): a set of values only, with no pins.
3. **A board's `.process: TwoLayer` is picked like any member of a generic type** (page 06 4.3.2): the solver chooses the provider for which the whole design holds, and the build names it. A relation of std that reads `board(Process)` (4.6) takes part in the pick.
4. **Two houses are two generics.** A board that may be made by either says so with a generic of its own that both provide; std states no such list.

### 4.3 The layers

1. **A board of n copper layers has n − 1 dielectric layers,** `.stackup.dielectrics`, a group whose count is the member `.dielectric_count` (page 02: a count is a number, a range or a member), and `.dielectric_count == .layers - 1` holds in every stackup. A process states `.layers` only: the equation gives the count before the solve (page 02 rule 7). `.dielectrics[0]` lies under the top copper.
2. **Each dielectric layer is said by its index** (page 02 4.6: a literal index on the left into a group of interfaces): `.stackup.dielectrics[1].plies[0].thickness &= 1.065mm`. The members of a group of interfaces may differ in their values; only a group of parts is one part.
3. **A dielectric layer is one ply or several,** `.plies`, counted by `.ply_count` (default 1) from the top. Its `.thickness` is the plies' sum and its `.epsilon` theirs in series, by the equations of `DielectricLayer`, so a reader of a layer's figures gets them from the language, and the seam builds the same layer as `DielectricLayer::of_plies` does.
4. **The copper layers are counted from the top:** `Layer::Top`, then `Layer::Inner1` and on, one for each inner layer, then `Layer::Bottom` (P1 §3.5, question 27). A `Layer` past the process's count, in an area or a keepout, is an error at its line.
5. **The impedance inputs** (`.mask_thickness`, `.mask_epsilon`, `.outer_copper_thickness`, `.loss_tangent`) are what the house's impedance calculator uses. A process states them where its calculator's page does; unstated, a track's impedance is worked out with no mask and with the copper weight's nominal thickness, and no loss is worked out, as today (issues #1007, #1405).
6. **A two-layer process may leave its one dielectric layer unstated** when the house publishes no core. A reader that needs it finds no build-up, as a `TrackImpedance` does today, and the board file's stackup writes the core as it does today (§5).
7. **The outer copper is one weight and the inner copper one thickness,** as every house in std offers. A build-up with different copper on different inner layers is not said; it waits for a house that offers one.
8. **No relation holds the dielectrics' sum to `.thickness`.** A house's table adds up to a pressed thickness within its tolerance of the nominal; std may check that tolerance.

### 4.4 What reads the process

1. **The design rules check** holds the routed board to every limit (an error of the board house), every guideline (a warning, an error with `guidelines = "error"`) and every threshold (a note), in one findings policy (P7 §3.2). Its message names the member and the process: `` the track is 0.08mm wide, under .process.min_track 0.1mm (JlcTwoLayer1oz) ``.
2. **The router** draws at `.min_track` or the net's width, with the via the offer gives (or an HDI process's blind via), keeps every space the clearance resolver gives, stands a via in a pad only up to `.via_in_pad`, and routes on the copper layers `.stackup.layers` gives, round the areas (§4.8).
3. **The placer** keeps parts and labels `.min_edge_clearance` from the edge and texts at `.min_text_height`.
4. **The design stage** sizes each net class: never under `.min_track`, and by IPC-2221 from the net's current, the copper (`.copper_weight`, `.inner_copper`), `.track_width_tolerance` and `.max_temperature_rise`; a via by `.hole_plating`; a `TrackImpedance` by the stackup.
5. **fab's writers** put the rules in the KiCad project file, the stackup, finish and mask colour in the board file, and the house, thickness, copper, build-up, finish, mask colour and the filled-and-capped via option in `fab-notes.txt` and the order. A process with `.fictional` true makes a package that says it is not for ordering.

### 4.5 The clearance resolver

One resolver answers the space two items need (P7 §4.4), and the placer, the router, the fill and the design rules check all ask it.

1. **The process gives the floor for each pair of kinds of item:**

   | Items | Member |
   |---|---|
   | Copper of two nets: tracks, vias, pads, an area's fill | `.min_clearance` |
   | Two surface-mount pads of two nets | `.min_pad_to_pad` |
   | A via's hole or a non-plated hole, and copper of another net | `.min_hole_clearance` |
   | A plated pad's hole, and a track of another net | `.min_plated_hole_clearance` |
   | An inner area's copper, and a hole not on its net | `.min_plane_hole_clearance` |
   | Two holes, one of them a pad's; two vias' holes | `.min_hole_to_hole`; `.min_via_hole_to_hole` |
   | Copper, and the board's edge | `.min_edge_clearance` (`.min_v_cut_edge_clearance`, a guideline, at a V-cut) |
   | A solder mask opening, and a track of another net | `.min_mask_to_track` |
   | Silkscreen, and a pad; and silkscreen or the edge | `.min_silk_to_pad`; `.min_silk_to_silk` |
   | A fiducial's copper, and the edge | `.min_fiducial_edge` |

2. **The nets' intent and the areas raise it, never lower it.** The answer is the largest of the process's floor, each net's least clearance (P3 §4.1, the rail's `.min_clearance`; between two nets the larger), and the clearance an area states (§4.8). A net that states less than the floor gets the floor. An area that does is an error at its line, as a pour's is today.
3. **A lower limit is read at its low end,** after the board's narrowing: a board's `.process.min_clearance &= 0.15mm..` makes every floor of copper 0.15 mm.
4. **What a net carries is not a clearance.** The router orders and spaces nets by `.carries` (P3 §4.2), and that spacing is a preference of the router, not a rule the check holds.
5. **The KiCad project file gets the same numbers,** so KiCad's own check of the board `fab` writes agrees (`netsmith_pcb::rules`).

### 4.6 `board(Process)` in a std check

1. **`board(Process)` is the board's process as a `Process`** (page 10 4.3.7), so a check reads every member of this page through it, and `board(HdiProcess)` an HDI process's too. A house's own members are read through its type, `board(TwoLayer)`.
2. **A limit is a range with an open end, so a check reads its end:** `min(board(Process).min_track)` for a lower limit, `max(board(Process).via_in_pad)` for an upper one (page 11). A bound against the bare range compares with its open end and fails.
3. **On a board with no process,** `board(Process)` is not given, and what reads it is not evaluated (page 10 4.3.7). std's `Board` reports it once (4.7).

```nsm
/// A track held to an impedance (std::sources, shown in part).
generic TrackImpedance {
    .width: Length
    check .width >= min(board(Process).min_track)
        else error "{self}: {.width} is narrower than the process makes, {min(board(Process).min_track)}"
}

/// A module whose datasheet asks for a ground layer under its antenna feed.
generic RadioModule {
    check board(Process).stackup.layers >= 4
        else warning "{self}: the datasheet asks for an inner ground layer; this board has {board(Process).stackup.layers} layers"
}
```

### 4.7 A board with no process

1. **A board with no member that provides `Process` has a schematic and no layout** (page 06 4.6.1). `board build` checks, solves and designs it, and gives its schematic and its design file, with no process in it.
2. **Every stage after the design refuses it,** once, before any work: `place`, `route`, `fab`, `project order`, and every command that places to show or measure. The message names the board and the line to add: `` Node has no process, so it has no layout: add a member such as `.process: TwoLayer` (std::mfg::jlcpcb) ``.
3. **std's `Board` notes it** (page 10 4.3.7), and every check that reads `board(Process)` is listed as not evaluated.
4. **A board has at most one process** (page 06 4.6.1); two are an error that names both.

### 4.8 What the process does not hold: areas

1. **The net a layer carries is the board's,** an area of the circuit joined to its net (ADR 0153, question 17). The process holds no `.top`, `.bottom` or `.innerN`: the old `Pour` and `InnerLayer` become areas, and a local patch of copper is a zone of the routes file (P5).
2. **An inner layer with a whole-layer area on it is a plane; one with none is a signal layer** that the router draws on. The seam reads this from the areas (§5).
3. **An area holds what a pour held:** its layer, its clearance, its least width, how it joins its net's pads, its thermal gap and spoke width, and the pitch of its stitching vias. Each is held to the process's floor (§4.5 rule 2): an area's least width under `.min_track` is an error.

4. **An area is a built-in interface joined to its net** (question 32, decided by the owner, 2026-12-24): `Plane` for an inner layer and `Pour` for an outer one, each with one pin, `.copper`, joined to the net as any pin is: `.ground: Plane { .layer &= Layer::Inner1 }` and `.ground.copper ~ .gnd.neg`. The pin is the area's copper: no part backs it, and it carries no current in the DC analysis (page 12 4.2 rule 6). A module may state an area of its own, as it states a part; a part, an interface or a generic may not.

## 5. The map to `netsmith_core::Process`

The tables of §3 map each member to its field. These do not map one to one, with what to do:

| Field or member | What differs | What to do |
|---|---|---|
| `name` | No member: it is the type the board wrote (`TwoLayer`), whichever provider was picked, as today | The seam takes the member's type |
| `is_fictional()`, `FICTIONAL_FABRICATORS` | Rust names std's ACME by its spelling, which page 12 forbids | Read `.fictional`; drop the list. `std::mfg::acme` states `.fictional &= true` |
| `stackup.inner.layers` (`InnerUse`) | No member: the use of an inner layer comes from the board's areas (§4.8) | The seam builds the build-up with every inner layer a signal layer, and the design stage makes a layer with a `Plane` on it `InnerUse::Plane` on the area's net (§4.8 rule 2), since only it knows the net. A `Pour` becomes a `Pour` of the design's features. The core holds a plane's net only, so a `Plane` that states a pour's settings is an error until it holds them |
| `stackup.inner.mask`, `outer_copper`, `loss_tangent` | Under `inner` in the core, though they describe the outer layers and the laminate; members of `Stackup` here | The seam fills them only for more than two layers, as today; move them to `Stackup` in the core when a two-layer process states one |
| `stackup.inner.dielectrics` for two layers | The core has no dielectric for a two-layer board and `netsmith_pcb::stackup` guesses an FR4 core of 4.5; `.dielectrics` has one | The seam keeps `inner` empty for two layers; when a two-layer process states its core, move `dielectrics` to `Stackup` in the core and drop the guess |
| `stackup.inner.hole_clearance` | A member of the design rules, `.min_plane_hole_clearance`, not of the stackup | The seam reads it there |
| `finish` (text) | A `Finish` variant | The seam writes the house's word for the variant (`Finish::HaslLeadFree` is `HASL lead-free`), so the files are unchanged |
| `.finishes` | No field | The built-in check `.finish in .finishes` replaces the design stage's check of the comma list |
| `stackup.mask_colour` (text) | A `MaskColour` variant, built in, where today it is std's `Color` | The seam writes the variant's name, as today |
| `fiducial_round_angle`, `min_round_track_angle` | `Angle` members; the fields are degrees | The seam converts |
| `max_temperature_rise` | `TemperatureDifference` here, `Temperature` in today's std | Kelvin, as today |
| `rule_area_reach`, `via_hole_pad_reach`, `via_ring_pad_reach`, `switch_node_keepout` | Built-in defaults here; `Option`s or a serde default with constants in Rust (`DEFAULT_VIA_HOLE_PAD_REACH`, `DEFAULT_SWITCH_NODE_KEEPOUT`) | The seam reads the member, which always has a value; an `Option` it equals the constant of is `None`, the same number, so a design file is unchanged. The constants stay to read design files, and go with the old road |
| `min_silk_to_silk` | Today a process that states none falls back to `min_silk_to_pad` | No fallback: every process states it. The serde default stays for old design files |
| `hdi` | Present when the process's type provides `HdiProcess`, not when a member named `hdi_order` exists | The seam asks the type |
| `buried` | `.buried_vias` is a `Bool`; today's std writes `"core"` or `"none"` | One to one |
| `.dielectric_count`, `.ply_count`, a layer's `.thickness` and `.epsilon` | No fields: a count, and figures the core works out again | Read for checks only; the seam builds layers from the plies |
| `PanelSpec`, `PanelRules` | Not the process: the panel is P2's (question 10), frozen | Unchanged |

## 6. What comes next

Two pull requests build this page, in order.

1. **The pipeline seam.** `crates/netsmith-semantics/src/builtins.rs` gives the built-in `Process` the members of §3, and installs `HdiProcess`, `Stackup`, `DielectricLayer`, `Ply` and the three enums, with the built-in relations and checks of 4.1 rule 7 and 4.3. `crates/netsmith-pipeline/src/reset.rs` builds `netsmith_core::Process` from the board's member: it finds the member by its type, reads each member's solved range at the end its kind says (§3.1), refuses a choice that is not one value where §4.1 rule 4 does, maps the enums and the plies as §5 says, and fills `hdi` for an `HdiProcess`. A board with none gets no process (§4.7), so `Settings::process` becomes an override for the tests and `two_layer()` goes once the reset ports state `.process: TwoLayer`. A test holds the process built from the ported `JlcTwoLayer1oz` equal to `reset/two_layer.json`, field for field.
2. **The port of `std/mfg`** (step 10 of the new std). `std-next/mfg/jlcpcb.nsm`, `jlcpcb_buildups.nsm` and `acme.nsm` write the generics `TwoLayer`, `FourLayer`, `SixLayer` (providing `Process`) and `HdiFourLayer`, `HdiSixLayer`, `HdiEightLayer` (providing `HdiProcess`) and their providers, with every figure and its source word for word. `.dielectricN` and `.plyN` become `.dielectrics[N-1].plies[M-1]`; `"prepreg"` and `"core"` become `PlyKind`; the finish's text and its comma list become `Finish` and `.finishes`; `Color` becomes `MaskColour`. The order std lists the providers in replaces the names that ordered a pick (ADR 0068's `A` to `E`), which the providers drop (§4.1 rule 6). `stackup.nsm` is not ported: its types are built in, and `Pour`, `InnerLayer` and `PadConnection` go to the areas (§4.8). The pick of every example and the fab witness (`scripts/fab-witness`) are unchanged.

## Errors

| Error | Example | Message |
|---|---|---|
| A choice that is not one value at fab | `.stackup.thickness` left `0.4mm..2mm` | `` Node: fab needs one `.process.stackup.thickness`, and it is 0.4mm..2mm: choose one, as `.process.stackup.thickness &= 1.6mm` `` |
| A finish the house does not offer | `.process.finish &= Finish::Enepig` | `` `.process.finish` is Finish::Enepig, but TwoLayer offers Finish::{HaslLeaded, HaslLeadFree, Enig, Osp} `` |
| An inner layer's copper not stated | a four-layer provider with no `.stackup.inner_copper` | `` JlcFourLayerX has 4 copper layers and states no `.stackup.inner_copper` `` |
| A dielectric layer past the count | `.stackup.dielectrics[3]` on four layers | `` `.stackup.dielectrics` is a group of 3, `[0]` to `[2]` `` |
| An area under the floor | an area's clearance of 0.05 mm | `` the area's clearance is 0.05mm, under .process.min_clearance 0.1mm (JlcTwoLayer1oz) `` |
| A layer the process does not have | `Layer::Inner1` on two layers | `` Node's process has 2 copper layers, so it has no Layer::Inner1 `` |
| A stage on a board with no process | `board fab` | `` Node has no process, so it has no layout: add a member such as `.process: TwoLayer` (std::mfg::jlcpcb) `` |

## 7. Changes from today

| Today | In the reset | Why |
|---|---|---|
| About 80 members of std's `TwoLayer`, `FourLayer`... read by their spelling (`process_of`) | Built-in members of `Process` | Page 12: what the tools read is built in |
| `.dielectric1` to `.dielectric9`, `.ply1` to `.ply4` | A group `.dielectrics` of `.layers - 1`, each a group `.plies` | Page 02: one way to say many of one thing |
| `.kind &= "prepreg"`, `.finish &= "ENIG"`, `.finishes &= "HASL leaded, ..."` | `PlyKind`, `Finish`, `.finishes: {Finish}` | Page 01: a fixed set of words is an enum |
| `.process.top.net &= "GND"`, `.process.inner1.net`, `.inner2.use &= "signal"` | An area of the board (§4.8) | ADR 0153 |
| `.stackup.mask_colour: Color` (std's enum) | `MaskColour`, built in | No Rust reads a std enum |
| `FICTIONAL_FABRICATORS = ["ACME"]` | `.fictional` | No Rust names a std definition |
| `.max_temperature_rise: Temperature` | `TemperatureDifference` | Page 01 4.4: a rise is a difference |
| `.fiducial_round_angle ?= 90`, `.min_round_track_angle &= 60..` | `Angle`, `90deg` | Question 3 |
| The provider an unstated board gets is the first by name (`JlcFourLayerA...`) | The first std lists (page 13 4.4.3), with no letter in the name (`JlcFourLayer04161H7628`) | The order of std's listing is the language's, a name's spelling is not |
| `.buried_vias &= "core"` | `.buried_vias &= true` | A yes or no is a `Bool` |
| HDI found by a member named `hdi_order` | By the type, `HdiProcess` | Page 06 4.6.2: found by type |
