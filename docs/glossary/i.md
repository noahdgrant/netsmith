# Glossary: I

**Impedance target**:
The impedance a design states for the tracks of one net (a `TrackImpedance`, `.rf_line: TrackImpedance { .impedance &= 50ohm }` with `.rf_line.line ~ .rf.signal`) or of the two nets of an edge-coupled pair (a `PairImpedance`, a differential impedance and the space between the tracks), both of `std::sources` (issue #1007). The router draws the net at the width that gives it on each layer, and a pair's two nets as a _Diff pair_ that keeps the stated spacing (issue #1025); `fab-notes.txt` gives that width and its impedance on each layer, and what the board cannot give (no build-up, no width in a formula's domain, a width under the process's least track) is a finding of the guideline `impedance target`.
_Avoid_: Controlled-impedance net, impedance class, net class for impedance

**Inner layer**:
A copper layer between the outer two, `.process.inner1` counted from the top: a _Plane_ or a _Signal layer_, as the board says (ADR 0111).
_Avoid_: Internal layer, mid layer

**Interface**:
A definition of a set of pins, values and relations that is joined as one: a `Rail`, an `I2c` (spec page 06). A member of an interface type is a bundle, backed by the pins of the parts joined to it; `~` between two of one kind joins them pin by pin and makes their shared values equal, except those declared `own`. An interface may provide a generic of values only, as a process does (`interface JlcTwoLayer1oz provides TwoLayer`). Nothing in it is bought, and it holds no parts.
_Avoid_: Bus (for an interface in general: a **Bus** is the interfaces of one definition that share a net), bundle (the member, not the definition), group, generic (which is picked, not joined)

**Island**:
The part of the network between the nets that a supply holds: the nets no source holds, joined by the elements between them, and the held nets at its edge, whose range is one of its values. An island is solved on its own, and one that has a pin nothing models, or too many combinations, is left to the bound from Ohm's law (ADR 0076).
_Avoid_: Subnet, partition, section, cluster

**Isolated ground**:
The ground net of a rail whose `.isolated` says what keeps it apart from the board's other grounds (`"isolated DC-DC"`): the other side of a barrier. It is a net of its own, named by the rail (`.neg.net &= "ISO_GND"`), never on the ground of a rail of the board that is not isolated, and the mates of a system must not join it to another ground of its board (issue #793).
_Avoid_: Floating ground, separate ground
