//! A board whose parts are not placed yet.

use super::*;

/// A board whose parts are not placed yet: what [`Board::unplaced`] makes of a design, and what
/// the placer places.
#[derive(Debug, Clone)]
pub struct Unplaced {
    pub process: Process,
    pub rules: Rules,
    /// What the layout file and the caller said, before the requirements were turned into
    /// places.
    pub base: PlaceOptions,
    /// `base` with the requirements' fixed parts, wants, offsets, faces and overhangs: what the
    /// placer keeps to.
    pub placement: PlaceOptions,
    /// The footprints, on the faces they were given, where the placer is to place them.
    pub parts: Vec<Placed>,
    pub nets: Vec<BoardNet>,
    pub planes: Vec<Plane>,
    /// The parts that may hang over an edge, as [`Board::overhang`].
    pub overhang: BTreeMap<String, Overhang>,
    /// The parts the requirements pin, as [`Board::pinned`].
    pub pinned: std::collections::BTreeSet<String>,
    /// The design's polygon outline on the sheet, as [`Board::polygon`]: the placer keeps
    /// the parts inside it.
    pub polygon: Option<crate::polygon::Polygon>,
}

impl Unplaced {
    /// The board, with the parts where the placer left them in an outline of `outline`: the
    /// placed stage, which the placer hands on.
    pub fn into_board(
        self,
        design: &Design,
        outline: Rect,
        corner_radius: f64,
    ) -> crate::stage::Placed {
        let Unplaced {
            process,
            rules,
            parts,
            nets,
            planes,
            overhang,
            pinned,
            polygon,
            ..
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
        crate::stage::Placed::from_board(Board {
            name: design.name.clone(),
            outline,
            corner_radius,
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
                    // The design names only the board's layers (`netsmith-design`'s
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
            tracks: Vec::new(),
            vias: Vec::new(),
            teardrops: Vec::new(),
            net_widths: design.features.net_widths.clone(),
            net_clearances: design.features.net_clearances.clone(),
            rail_nets: design.features.rail_nets.clone(),
            impedance_widths,
            impedance_targets: design.features.impedance_targets.clone(),
            pairs: design.features.pairs.clone(),
            length_groups: design.features.length_groups.clone(),
            track_paths: design.features.track_paths.clone(),
            corner: design.features.corner,
            net_routes: design.features.net_routes.clone(),
            net_currents: design.features.net_currents.clone(),
            branch_currents: design.features.branch_currents.clone(),
            pin_currents: design.features.pin_currents.clone(),
            pad_pours: design.features.pad_pours.clone(),
            not_fitted: design
                .features
                .not_fitted
                .iter()
                .map(|n| n.refdes.clone())
                .collect(),
            overhang,
            pinned,
            imported: Default::default(),
            fixed: FixedCopper::default(),
            zones: Vec::new(),
            drc_waivers: Vec::new(),
            labels: Vec::new(),
            switching_regulators: netsmith_core::switching_regulators(design),
        })
    }
}
