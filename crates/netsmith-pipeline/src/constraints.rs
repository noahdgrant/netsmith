//! The design's requirements on where parts go (ADR 0045) as the design rules check wants
//! them: which footprints each is about, what it measures and the range it allows.
//!
//! **What was built and decided for the requirements** (ADR 0045 sections 8 and 9; the owner
//! decided on 2026-11-02). A violated requirement is an error that blocks `fab`, with its own
//! key `constraints = "error" | "warn"` under `[project]` in `netsmith.toml` and `fab
//! --constraints warn|error` for one run (both exist, the flag wins over the key, `build`
//! measures nothing). It is not a guideline: `guidelines` and `--strict` do not govern it,
//! because the user wrote it (ADR 0030 decision 3). There is no waiver: `--allow-drc-violations`
//! never lets one through, `package` refuses with `Error::Constraints`, which says that only
//! `constraints = "warn"` or `--constraints warn` relaxes it, and to relax a requirement a
//! person edits the range, which is in the diff. The notes of a package say how many of the
//! requirements are satisfied and, with `warn`, how many are not and that they are warnings. An
//! unchecked height is always a warning unless constraints are strict (`heights.rs`).
//!
//! `build` checks only what needs no placement (an empty intersection of bounds, a side that
//! is not `"top"` or `"bottom"`, a bound that uses
//! `outline.width` or `outline.height` when the outline does not state that size as one value,
//! a window outside a fixed outline); satisfaction is measured where a placement exists. The
//! measurement is one rule on the board file (`netsmith_geom::Constraints`), so `fab`, the
//! editor's findings and the cross-check share it. The tolerance is half a micrometre, as for
//! the rest of the check.

use netsmith_core::{Design, PlaceField};
use netsmith_geom::{
    Constraint, ConstraintMeasure, ConstraintRelation, ConstraintRelationEnd, Constraints,
    DrcSeverity, OneLayerRule, PinDistanceRule, SideRule,
};

fn measure(field: PlaceField) -> ConstraintMeasure {
    match field {
        PlaceField::X => ConstraintMeasure::X,
        PlaceField::Y => ConstraintMeasure::Y,
        PlaceField::Left => ConstraintMeasure::Left,
        PlaceField::Right => ConstraintMeasure::Right,
        PlaceField::Top => ConstraintMeasure::Top,
        PlaceField::Bottom => ConstraintMeasure::Bottom,
        PlaceField::Rotation => ConstraintMeasure::Rotation,
    }
}

/// The requirements of `design` for the check, if it has any. A violation is a warning when
/// `warn` is set (`constraints = "warn"`), else an error.
pub fn of_design(design: &Design, warn: bool) -> Option<Constraints> {
    let one_layer_nets = design.features.one_layer_nets();
    if design.features.constraints.is_empty()
        && design.features.offsets.is_empty()
        && design.features.pin_distances.is_empty()
        && one_layer_nets.is_empty()
    {
        return None;
    }
    let mut list = Vec::new();
    let mut sides = Vec::new();
    for p in &design.features.constraints {
        // A part is itself; a module is every part inside it.
        let prefix = format!("{}.", p.path);
        let parts: Vec<String> = design
            .parts
            .iter()
            .filter(|part| {
                if p.module {
                    part.path.starts_with(&prefix)
                } else {
                    part.path == p.path
                }
            })
            .map(|part| part.refdes.clone())
            .collect();
        for b in &p.bounds {
            list.push(Constraint {
                id: format!("{}.place.{}", p.path, b.field.word()),
                source: b.source.clone(),
                parts: parts.clone(),
                measure: measure(b.field),
                lo: b.lo,
                hi: b.hi,
            });
        }
        if let (Some(side), Some(part)) = (&p.side, parts.first()) {
            sides.push(SideRule {
                id: format!("{}.place.side", p.path),
                source: p.side_source.clone(),
                part: part.clone(),
                side: side.clone(),
            });
        }
    }
    // A relation between two parts names both by designator and by path.
    let end = |path: &str, field: PlaceField| {
        design
            .parts
            .iter()
            .find(|part| part.path == path)
            .map(|part| ConstraintRelationEnd {
                part: part.refdes.clone(),
                path: path.to_string(),
                measure: measure(field),
            })
    };
    let relations = design
        .features
        .offsets
        .iter()
        .filter_map(|o| {
            Some(ConstraintRelation {
                id: format!(
                    "{}.place.{} - {}.place.{}",
                    o.b.path,
                    o.b.field.word(),
                    o.a.path,
                    o.a.field.word()
                ),
                source: o.source.clone(),
                a: end(&o.a.path, o.a.field)?,
                b: end(&o.b.path, o.b.field)?,
                lo: o.lo,
                hi: o.hi,
            })
        })
        .collect();
    // A part within a distance of a pin, and the nets on one layer (issue #1274).
    let distances = netsmith_pcb::PinNear::of_design(design)
        .into_iter()
        .map(|d| PinDistanceRule {
            id: d.id,
            source: d.source,
            part: d.part,
            pads: d.pads,
            to: d.to,
            to_pads: d.to_pads,
            within: d.within,
        })
        .collect();
    let one_layer = one_layer_nets
        .into_iter()
        .map(|net| {
            let stated = design
                .features
                .net_routes
                .iter()
                .find(|r| r.net == net && r.one_layer);
            match stated {
                Some(r) => OneLayerRule {
                    id: format!("{} route one_layer", r.pin),
                    source: r.source.clone(),
                    net,
                },
                // An RF net's default: named after the member that states its impedance.
                None => {
                    let path = design
                        .features
                        .impedance_targets
                        .iter()
                        .find(|t| t.nets == [net.clone()])
                        .map_or(net.clone(), |t| t.path.clone());
                    OneLayerRule {
                        id: format!(
                            "{path} route one_layer (an RF net: its impedance is stated; `route any_layer` lets it change layers)"
                        ),
                        source: String::new(),
                        net,
                    }
                }
            }
        })
        .collect();
    Some(Constraints {
        list,
        sides,
        relations,
        distances,
        one_layer,
        severity: if warn {
            DrcSeverity::Warning
        } else {
            DrcSeverity::Error
        },
    })
}
