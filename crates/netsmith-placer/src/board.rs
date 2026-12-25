//! A board from a design: the board model loads the footprints and turns the requirements of
//! the physical file into what the placer is told ([`ToPlace::of`](netsmith_pcb::stage::ToPlace::of)), the placer places the
//! parts, and the board is made of them ([`ToPlace::into_placed`](netsmith_pcb::stage::ToPlace::into_placed)). These were
//! `Board::from_design`, `Board::from_design_placed` and `Board::precheck` of `netsmith-pcb`
//! before the placer had a crate of its own (issue #518).

use netsmith_core::Design;
use netsmith_kicad::Mapping;
use netsmith_pcb::{
    BoardError, DoesNotFit, FootprintLibrary, ORIGIN, PartAt, PlaceOptions, Pose, Precheck, Pt,
    Rect, Rules,
};

use crate::{fit, place};

/// Choose a footprint for each part, place them, and keep the nets. The same design
/// always gives the same board. The design must say how it is made (its `process`), and
/// the board must have chosen a thickness for it. The mapping says which footprint each
/// part has and the library holds it.
pub fn board_from_design(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
) -> Result<netsmith_pcb::stage::Placed, BoardError> {
    board_from_design_placed(design, mapping, library, &PlaceOptions::default())
}

/// What the requirements of `design` prove about where its parts can go, before any
/// placing: the same proofs [`board_from_design_placed`] makes first (and fails with
/// [`BoardError::Unplaceable`]), with the warnings for what is only suspicious. It takes
/// milliseconds. `Err` is a design the placer could not start on either.
pub fn precheck(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
    placement: &PlaceOptions,
) -> Result<Precheck, BoardError> {
    let loaded = netsmith_pcb::LoadedBoard::of(design, mapping, library, placement)?;
    let (rules, placement, parts) = (&loaded.rules, &loaded.placement, loaded.parts_at());
    let plan = netsmith_pcb::constraint_plan(design, &parts, placement, rules.clearance)
        .map_err(BoardError::Constraints)?;
    let found = netsmith_pcb::before_placing(
        design,
        &parts,
        placement,
        &plan,
        rules,
        netsmith_pcb::outline_box(design),
    );
    Ok(if placement.lines_warn {
        found.lines_as_warnings()
    } else {
        found
    })
}

/// [`board_from_design`], with what is known about where the parts go: the face each is on,
/// and the size the board must be. The board model makes the board before placing
/// ([`ToPlace::of`](netsmith_pcb::stage::ToPlace::of), which refuses what is wrong with the design), the placer places the
/// parts, and the board is made of them ([`ToPlace::into_placed`](netsmith_pcb::stage::ToPlace::into_placed)).
pub fn board_from_design_placed(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
    placement: &PlaceOptions,
) -> Result<netsmith_pcb::stage::Placed, BoardError> {
    board_from_design_arranged(design, mapping, library, placement).map(|(board, _)| board)
}

/// What the placer gives a board before its designators are settled: the outline and the pose
/// of each part, in the order of the design's parts. [`board_from_arranged`] makes the same board
/// of it again with no placing, which is what the placed-board cache keeps
/// (`docs/spec/physical/05-the-routes-file.md` §4).
#[derive(Debug, Clone, PartialEq)]
pub struct Arranged {
    pub outline: Rect,
    pub corner_radius: f64,
    pub poses: Vec<Pose>,
}

/// [`board_from_design_placed`], with what the placer gave before the designators were settled.
pub fn board_from_design_arranged(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
    placement: &PlaceOptions,
) -> Result<(netsmith_pcb::stage::Placed, Arranged), BoardError> {
    let u = netsmith_pcb::stage::ToPlace::of(design, mapping, library, placement)?;
    // The parts the placer moves: each one's facts, and its pose from where it starts.
    let start = u.start();
    let mut parts: Vec<PartAt<'_>> = u
        .designed
        .parts
        .iter()
        .zip(start)
        .map(|(p, pose)| PartAt::new(p, pose))
        .collect();
    // A board that states no outline is as big as its parts need, as ever.
    let plane_nets: Vec<String> = u.designed.planes.iter().map(|p| p.net.clone()).collect();
    // The outer layers and each inner layer that no plane takes.
    let inner = u.designed.process.stackup.layers.saturating_sub(2) as usize;
    let planes_inner = (1..=inner)
        .filter(|&n| {
            u.designed
                .planes
                .iter()
                .any(|p| p.layer == netsmith_pcb::LayerId::Inner(n as u8))
        })
        .count();
    let signal_layers = 2 + inner - planes_inner;
    // The diff pairs, whose terminations the placer pulls to their connectors (issue #1193).
    let pairs = netsmith_pcb::diff_pairs_of(
        &u.designed.nets,
        &design.features.impedance_targets,
        &design.features.pairs,
    );
    let (outline, corner_radius) = match &design.features.outline {
        None => (
            place::arrange_best(
                &mut parts,
                &u.designed.nets,
                &u.placement,
                &place::Context {
                    rules: &u.designed.rules,
                    planes: &plane_nets,
                    corner_radius: 0.0,
                    pours: !design.features.pours.is_empty(),
                    signal_layers,
                    pairs: &pairs,
                },
            )
            .map_err(|e| {
                BoardError::DoesNotFit(explained(e, design, &parts, &u.base, &u.designed.rules))
            })?,
            0.0,
        ),
        Some(wanted) => (
            fit::fit(
                &mut parts,
                &u.designed.nets,
                wanted,
                u.designed.polygon.as_ref(),
                &u.designed.rules,
                &u.placement,
                &plane_nets,
                !design.features.pours.is_empty(),
                signal_layers,
                &pairs,
            )
            .map_err(|e| {
                BoardError::DoesNotFit(explained(e, design, &parts, &u.base, &u.designed.rules))
            })?,
            wanted.corner_radius,
        ),
    };
    let arranged = Arranged {
        outline,
        corner_radius,
        poses: parts.iter().map(|p| p.pose).collect(),
    };
    Ok((finish(u, arranged.clone()), arranged))
}

/// A fault of `board`, which the placer placed from `design` with `placement`, that holds
/// wherever the layout file and the requirements let its parts be, so that no seed of the
/// placer avoids it (issue #1891): the sentence, and the parts it is about by reference
/// designator. `None` when no such fault is proved, when the design does not load, and for a
/// board whose outline another seed may make larger (a range, or none). For a board the placer
/// gave with a fault, whose seeds a caller tries in turn (the seed search of
/// `netsmith-fabricate`); a refusal says the same in [`netsmith_pcb::Ended::lasting`].
pub fn lasting_fault(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
    placement: &PlaceOptions,
    board: &netsmith_pcb::stage::Placed,
) -> Option<(String, Vec<String>)> {
    let outline = design.features.outline.as_ref()?;
    let size = board.designed.outline;
    if !fit::largest(outline, (size.width(), size.height())) {
        return None;
    }
    let u = netsmith_pcb::stage::ToPlace::of(design, mapping, library, placement).ok()?;
    place::lasting_on(board, &u.placement)
}

/// The board [`board_from_design_arranged`] gave with `arranged`, made again with no placing:
/// the same design, libraries and options give the same board, byte for byte. `None` when
/// `arranged` does not hold one pose for each part of the board.
pub fn board_from_arranged(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
    placement: &PlaceOptions,
    arranged: &Arranged,
) -> Result<Option<netsmith_pcb::stage::Placed>, BoardError> {
    let u = netsmith_pcb::stage::ToPlace::of(design, mapping, library, placement)?;
    if u.designed.parts.len() != arranged.poses.len() {
        return Ok(None);
    }
    Ok(Some(finish(u, arranged.clone())))
}

/// The placed board of `u` with the placer's `arranged`, and its designators settled.
fn finish(u: netsmith_pcb::stage::ToPlace, arranged: Arranged) -> netsmith_pcb::stage::Placed {
    // The texts the layout file does not place are placed from their own neighbourhood
    // (issue #1729): a part whose entry gives a label (a side or a place) keeps it; one whose
    // entry gives none (P4 4.5.2), and one a requirement pins, is the placer's.
    let kept: std::collections::BTreeSet<String> = u
        .placement
        .fixed
        .iter()
        .filter(|(r, f)| {
            (f.text.is_some() || f.designator.is_some()) && !u.designed.pinned.contains(*r)
        })
        .map(|(r, _)| r.clone())
        .collect();
    let mut board = u.into_placed(arranged.outline, arranged.corner_radius, arranged.poses);
    crate::labels::settle_labels(&mut board, |p| !kept.contains(&p.refdes));
    board
}

/// The board as the placer ended with it when it refused with `error` (the parts do not fit,
/// or a seed's closest try): every part where [`DoesNotFit::parts`] says it ended, in the outline
/// it was given. Nothing is placed again. A caller that shows a layout file's conflicts (the
/// editor, `dev board3d`, issue #779) shows this board with the placement check's findings instead of
/// no board; `fab` still refuses it.
pub fn board_where_ended(
    design: &Design,
    mapping: &Mapping,
    library: &FootprintLibrary,
    placement: &PlaceOptions,
    error: &DoesNotFit,
) -> Result<netsmith_pcb::stage::Placed, BoardError> {
    let u = netsmith_pcb::stage::ToPlace::of(design, mapping, library, placement)?;
    let mut poses = u.start();
    for (p, pose) in u.designed.parts.iter().zip(&mut poses) {
        if let Some(state) = error.parts.iter().find(|s| s.part == p.refdes) {
            pose.set_at_mm(ORIGIN + Pt::new(state.at.0, state.at.1));
            pose.set_rotation(state.rotation);
            pose.side = state.side;
        }
    }
    let outline = Rect::new(
        ORIGIN,
        Pt::new(ORIGIN.x + error.outline.0, ORIGIN.y + error.outline.1),
    );
    let corner_radius = design
        .features
        .outline
        .as_ref()
        .map_or(0.0, |o| o.corner_radius);
    Ok(u.into_placed(outline, corner_radius, poses))
}

/// The refusal with the requirements of the physical file that are not met where the placer
/// ended with the parts, and the lines that cannot all hold (ADR 0045).
/// `base` is what the layout file and the caller said, before the requirements were turned
/// into places.
fn explained(
    mut error: DoesNotFit,
    design: &Design,
    parts: &[PartAt<'_>],
    base: &PlaceOptions,
    rules: &Rules,
) -> DoesNotFit {
    // The parts as the refusal lists them: where the placer ended, not where they started.
    let ended: Vec<PartAt> = parts
        .iter()
        .map(|p| {
            let mut q = *p;
            if let Some(state) = error.parts.iter().find(|s| s.part == p.refdes) {
                q.pose.set_at_mm(ORIGIN + Pt::new(state.at.0, state.at.1));
                q.pose.set_rotation(state.rotation);
                q.pose.side = state.side;
            }
            q
        })
        .collect();
    let outline = Rect::new(
        ORIGIN,
        Pt::new(ORIGIN.x + error.outline.0, ORIGIN.y + error.outline.1),
    );
    error.requirements =
        netsmith_pcb::explain_requirements(design, &ended, outline, base, rules).map(Box::new);
    error
}

#[cfg(test)]
mod tests {
    use netsmith_pcb::{Layout, Side, place_options};

    use super::*;
    use crate::testlib::{fixtures, led_design};

    fn placed(design: &Design) -> netsmith_pcb::stage::Placed {
        board_from_design(design, &Mapping::standard(), &fixtures()).unwrap()
    }

    #[test]
    fn placement_is_valid_and_the_same_every_time() {
        let board = placed(&led_design());
        assert_eq!(board.check_placement(), vec![]);
        assert_eq!(board, placed(&led_design()));
    }

    /// The LED board with each part's path its designator in lower case, as a layout names them.
    fn led_with_paths() -> Design {
        let mut design = led_design();
        for p in &mut design.parts {
            p.path = p.refdes.to_lowercase();
        }
        design
    }

    #[test]
    fn a_layout_puts_the_parts_it_locks_where_it_says_and_the_others_go_round_them() {
        let layout = Layout::parse(
            "version = 1\n[LedExample]\nseed = 7\n[LedExample.parts.r1]\nat = [5.0, 4.0]\nrotation = 90.0\nlock = true\n[LedExample.parts.d1]\nat = [12.0, 6.0]\nside = \"bottom\"\n",
            "led.pcb.toml",
        )
        .unwrap();
        let design = led_with_paths();
        let options = place_options(&design, Some(&layout));
        let board =
            board_from_design_placed(&design, &Mapping::standard(), &fixtures(), &options).unwrap();
        let r1 = board.part("R1").unwrap();
        assert_eq!(
            (r1.pose.at_mm(), r1.pose.rotation()),
            (ORIGIN + Pt::new(5.0, 4.0), 90.0)
        );
        assert_eq!(board.part("D1").unwrap().pose.side, Side::Back);
        assert_eq!(board.check_placement(), vec![]);
    }
}
