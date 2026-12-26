## Panels

A panel repeats one board in a grid on one fabrication panel, cut apart by V-cuts (ADR 0040). The board stays a stand-alone `board`: the panel only says how many copies there are and in what grid, and the board house's rules for such a panel come from std, as a board's process does. A panel is physical: it is the `.panel` member of the board's physical file ([P2](../spec/physical/02-the-physical-file.md) 4.6), and the circuit knows nothing of it.

```nsm solve
import std::mfg::jlcpcb::TwoLayer
import std::parts::connector::Header1x2
import std::parts::passive::{Led, Resistor}
import std::sources::Rail

board Tile {
    .process: TwoLayer {
        .stackup.thickness &= 1.6mm
        // Copper at least 0.4 mm from the edge, as a V-cut needs.
        .min_edge_clearance &= 0.4mm..
    }
    .supply: Rail { .voltage &= 5V +/- 5%; .pos.net &= "VCC" }
    .led: Led { .current &= 5mA..15mA }
    .r1: Resistor
    .power_in: Header1x2
    .supply.pos ~ .power_in.p1
    .supply.neg ~ .power_in.p2
    .supply.pos ~> .r1 ~> .led ~> .supply.neg
}
```

```nsm-physical
import std::mfg::jlcpcb::VCutPanel
import std::pcb::Outline

physical for Tile {
    case {
        .outline: Outline { .width &= 40mm; .height &= 30mm; .corner_radius &= 0mm }
    }

    /// Six tiles, three across and two down, with 5 mm rails.
    .panel: VCutPanel { .name &= "TilePanel"; .columns &= 3; .rows &= 2; .rail &= 5mm }
}
```

A V-cut runs straight across the panel, so the outline is a rectangle with square corners.

Rules.

- `.panel: VCutPanel { ... }` is the board house's V-cut panel (`std::mfg::jlcpcb::VCutPanel`), in the physical file of the board it repeats. `.columns` and `.rows` say the grid and have no default. `.rail` is the width of the handling rail round the grid, `0mm` for none; a rail carries the tooling holes and fiducials that assembly needs, and is 5 mm to 8 mm. The boards sit side by side with no space between them. Every other member is a limit of the board house with its source in `std/mfg/jlcpcb.nsm`.
- `.name` names the panel, in the paths of `fab` and in an order; with none it is the board's name followed by `Panel` (`TilePanel`).
- A panel repeats a board that is built alone, not a board a system places.
- `netsmith board fab` makes the board's own package in `fab/<Panel>/cell/<Board>/` and the panel's in `fab/<Panel>/`: one Gerber set for the whole panel (the boards' layers moved to their cells, one outline, the V-cut lines on `Edge.Cuts` marked "V-CUT", the drills merged, the tooling holes and fiducials of the rails), a bill of materials and a placement file for all the cells, `fab-notes.txt`, the panel as a `.kicad_pcb` (which KiCad can plot; `--cross-check` compares), and `panel.svg`. Designators in `bom.csv` and `cpl.csv` carry the cell (`R1_3` is `R1` of the third cell, counted along the rows from the top left).
- An order may name a panel, and its quantity then counts panels: `TilePanel = 3` in `[order.run.boards]` is three panels (_Orders_, in the chapter _Projects and netsmith.toml_).
- `fab` refuses a panel the board house would refuse, with the numbers: a panel outside 70 x 70 mm to 475 x 475 mm (250 x 250 mm if it is assembled), more than 25 lines along a side, lines closer than 2 mm, a board thinner than 0.6 mm, copper nearer the edge than 0.4 mm, an assembled panel without rails, a rail under 5 mm. (The copper rule is held to the board's `.min_edge_clearance`, which its own check enforced; the panel's `fab-notes.txt` also says, in a line `V-cut copper to edge:`, how far the board's nearest copper, a pour's fill among it, is from its edge, against the 0.4 mm and the 1.0 mm advised, with the source.) Rounded corners are refused too. The rails' fiducials are judged by the process's fiducial rules (_The process of a board_ in the chapter _Standard parts_): their copper is `.min_fiducial_edge` from the panel's edge (a V-cut line is not the edge), exposed, clear of other copper and the size the process recommends, and each assembled side has `.min_fiducials` of them; the first three are limits, the others warnings.
