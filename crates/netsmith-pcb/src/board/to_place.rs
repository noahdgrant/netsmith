//! The board of a design before its parts are placed.

use super::*;
use crate::stage::Designed;

/// What a board holds before any part is placed, for [`ToPlace::of`](crate::stage::ToPlace::of).
pub(super) struct Before {
    pub process: Process,
    pub rules: Rules,
    pub parts: Vec<Part>,
    pub nets: Vec<BoardNet>,
    pub planes: Vec<Plane>,
    pub overhang: BTreeMap<String, Overhang>,
    pub pinned: std::collections::BTreeSet<String>,
    pub polygon: Option<crate::polygon::Polygon>,
}

impl Before {
    /// The board of `design` with these parts, in an outline of no size: the placer gives it
    /// its outline.
    pub(super) fn designed(self, design: &Design) -> Designed {
        let Before {
            process,
            rules,
            parts,
            nets,
            planes,
            overhang,
            pinned,
            polygon,
        } = self;
        // The widths the design's impedance targets give, solved once (issue #1025).
        let impedance_widths =
            crate::impedance::target_widths(&process.stackup, &design.features.impedance_targets);
        let cutouts = design
            .features
            .cutouts
            .iter()
            .map(|c| BoardCutout {
                name: c.name.clone(),
                at: c.at.map(|(x, y)| Pt::new(x, y)),
                size: c.size,
                radius: c.corner_radius,
            })
            .collect();
        let pours = design
            .features
            .pours
            .iter()
            .map(|p| BoardPour {
                layer: if p.layer == "top" {
                    LayerId::Top
                } else {
                    LayerId::Bottom
                },
                net: p.net.clone(),
                stitch_pitch: p.stitch_pitch,
                thermal_gap: p.thermal_gap,
                spoke_width: p.spoke_width,
                clearance: p.clearance,
                min_width: p.min_width,
                pads: p.pads,
            })
            .collect();
        Designed {
            // The board reads the design's net intent and does not copy it (step d).
            design: BoardDesign::new(std::sync::Arc::new(design.clone())),
            name: design.name.clone(),
            outline: Rect::new(ORIGIN, ORIGIN),
            corner_radius: design
                .features
                .outline
                .as_ref()
                .map_or(0.0, |o| o.corner_radius),
            polygon,
            cutouts,
            pours,
            keepouts: design
                .features
                .keepouts
                .iter()
                .map(|k| BoardKeepout {
                    name: k.name.clone(),
                    part: k.part.clone(),
                    at: k.at.map(|(x, y)| Pt::new(x, y)),
                    size: k.size,
                    // The design names only the board's layers (the old design stage's
                    // `layers_of`).
                    layers: k
                        .layers
                        .iter()
                        .filter_map(|w| LayerId::of_word(w))
                        .collect(),
                    tracks: k.tracks,
                    vias: k.vias,
                    copper: k.copper,
                    parts: k.parts,
                    max_height: k.max_height,
                    on_carrier_face: k.on_carrier_face,
                    polygon: k.polygon.clone(),
                })
                .collect(),
            parts,
            nets,
            rules,
            process,
            planes,
            impedance_widths,
            overhang,
            pinned,
        }
    }
}
