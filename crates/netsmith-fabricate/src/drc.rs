//! `netsmith board drc` (issue #1095): netsmith's own design rules check (ADR 0037) of a board
//! as it stands, with nothing routed and no package written.
//!
//! It is the check `fab` runs after routing, called alone: the same artwork and rules of the
//! board (`Routed::artwork`, `Designed::check_rules`, what the `.kicad_pcb` and `.kicad_pro`
//! that `fab` writes hold), the same extras ([`crate::fab::drc_extras`]) and the same
//! requirements of the design on where parts go ([`netsmith_pipeline::constraints::of_design`]),
//! through [`netsmith_fab::check_artwork`], which `netsmith_fab::package` calls too. The board
//! is the placed one with the routes file's copper on it ([`crate::routes::apply_beside`]), as
//! `fab` has it before the router: a connection the file does not make is a finding, as it is
//! for `fab` when the router leaves it.

use std::path::Path;

use netsmith_fab::{Checked, Options};
use netsmith_geom::{Constraints, DrcBoardRules, DrcRuleArea};
use netsmith_pcb::stage::Routed;

/// The check of `board` as it is, with the design's `constraints` (`None` when it states none).
/// With `strict_guidelines` (`guidelines = "error"` in netsmith.toml), a guideline of the check
/// that `fab --strict` makes an error is one here too (`pad_island_cut`, issue #1509).
pub fn of_board(
    board: &Routed,
    constraints: Option<Constraints>,
    strict_guidelines: bool,
) -> Result<Checked, String> {
    let mut options = options_of(board, constraints);
    options.drc.strict_guidelines = strict_guidelines;
    let art = board.artwork().map_err(|e| e.to_string())?;
    let rules = board.drc_rules(&board.designed().check_rules());
    Ok(netsmith_fab::check_artwork(&art, &rules, false, &options))
}

/// The options [`of_board`] checks `board` with.
fn options_of(board: &Routed, constraints: Option<Constraints>) -> Options {
    Options {
        drc: crate::fab::drc_extras(board),
        constraints,
        pairs: board.designed().diff_pairs_with_skew(),
        length_groups: board.designed().intent().length_groups.clone(),
        track_paths: board.designed().intent().track_paths.clone(),
        track_path_losses: board
            .designed()
            .intent()
            .track_paths
            .iter()
            .map(|p| board.track_path_loss(p))
            .collect(),
        regulators: board.designed().regulators().to_vec(),
        switch_node_keepout: board.placed.designed.process.switch_node_keepout,
        replaced_pours: replaced_pours(board),
        ..Options::default()
    }
}

/// The pours and planes of `board`'s process that a zone of the routes file replaces on their
/// layer (issue #1612, [`netsmith_pcb::stage::Routed::replaced`]), each with the zones that do (a patch of the pour,
/// issue #1608, does not): what `board drc` and
/// `fab` note as `pour_replaced`. The board file holds the zone and no pour, so the check is
/// told.
pub fn replaced_pours(board: &Routed) -> Vec<netsmith_fab::replaced_pour::ReplacedPour> {
    use netsmith_fab::replaced_pour::ReplacedPour;
    let number = |v: f64| {
        let text = format!("{v:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let pours = board
        .placed
        .designed
        .pours
        .iter()
        .map(|p| (p.layer, p.net.clone(), "pour"));
    let planes = board
        .placed
        .designed
        .planes
        .iter()
        .map(|p| (p.layer, p.net.clone(), "plane"));
    pours
        .chain(planes)
        .filter(|(layer, net, _)| board.replaced(*layer, net))
        .map(|(layer, net, kind)| {
            let zones: Vec<&netsmith_pcb::BoardZone> = board
                .zones
                .iter()
                .filter(|z| !z.patch && z.net == net && z.layers.contains(&layer))
                .collect();
            let describe = |z: &netsmith_pcb::BoardZone| {
                let (mut lo, mut hi) = (z.outline[0], z.outline[0]);
                for p in &z.outline {
                    (lo.x, lo.y) = (lo.x.min(p.x), lo.y.min(p.y));
                    (hi.x, hi.y) = (hi.x.max(p.x), hi.y.max(p.y));
                }
                let (x, y) = (
                    lo.x - board.placed.designed.outline.min.x,
                    lo.y - board.placed.designed.outline.min.y,
                );
                format!(
                    "{},{},{},{}",
                    number(x),
                    number(y),
                    number(hi.x - lo.x),
                    number(hi.y - lo.y),
                )
            };
            ReplacedPour {
                at: {
                    let p = zones
                        .first()
                        .and_then(|z| z.outline.first().copied())
                        .unwrap_or(board.placed.designed.outline.min);
                    netsmith_geom::Pt::new(p.x, p.y)
                },
                zones: zones.iter().map(|z| describe(z)).collect(),
                layer: layer.name().to_string(),
                net,
                kind,
            }
        })
        .collect()
}

/// The rules [`of_board`] holds `board` to, as data (`netsmith board rules`, issue #1513): of the
/// same artwork, rules and extras, by the function the check reads them with
/// ([`DrcBoardRules::of`]).
pub fn rules_of_board(board: &Routed) -> Result<DrcBoardRules, String> {
    let options = options_of(board, None);
    let art = board.artwork().map_err(|e| e.to_string())?;
    let rules = board.drc_rules(&board.designed().check_rules());
    Ok(DrcBoardRules::of(&art, &rules, &options.drc, false))
}

/// The rule areas of `board` that a picture of it draws (issue #1543, `netsmith view pcb` and
/// the editor's Rule areas layer): the `rule_areas` of [`rules_of_board`], the footprints' (a
/// library's keep-out, an RF module's antenna area) and the board's, less the keepouts of the
/// physical file and of the parts, which the picture and the 2D view already draw as keepouts.
/// A rule area is such a keepout when it has the name of one of [`netsmith_pcb::stage::Routed::keepout_areas`] that
/// forbids something, and the same owner: none for the board's, the footprint of the part that
/// carries it for a part's (the board file has it in that footprint, issue #1745).
pub fn rule_areas_to_draw(board: &Routed) -> Result<Vec<DrcRuleArea>, String> {
    let refdes = |path: &str| {
        board
            .placed
            .designed
            .parts
            .iter()
            .find(|p| p.path == path)
            .map(|p| p.refdes.clone())
    };
    let keepouts: Vec<(String, Option<String>)> = board
        .placed()
        .keepout_areas()
        .into_iter()
        .filter(|k| k.forbids_anything())
        .map(|k| {
            let owner = k.carrier.as_deref().and_then(refdes);
            (k.name, owner)
        })
        .collect();
    Ok(rules_of_board(board)?
        .rule_areas
        .into_iter()
        .filter(|a| !keepouts.contains(&(a.name.clone(), a.part.clone())))
        .collect())
}

/// The rules [`of_kicad_pcb`] holds the KiCad board `pcb` to, as data.
pub fn rules_of_kicad_pcb(pcb: &Path) -> Result<DrcBoardRules, String> {
    let (src, options) = kicad_options(pcb)?;
    netsmith_geom::drc_rules_of(
        &src,
        netsmith_geom::drc_project_of(pcb).as_deref(),
        &options.drc,
    )
    .map_err(|e| format!("{}: {e}", pcb.display()))
}

/// The text of the KiCad board `pcb` and the options it is checked with: the rules of the
/// `.kicad_dru` beside it.
fn kicad_options(pcb: &Path) -> Result<(String, Options), String> {
    let src =
        std::fs::read_to_string(pcb).map_err(|e| format!("cannot read {}: {e}", pcb.display()))?;
    let mut options = Options::default();
    if let Some(text) = netsmith_geom::drc_rules_file_of(pcb) {
        options.drc = options.drc.with_rules_file(&text);
    }
    Ok((src, options))
}

/// The check of the KiCad board `pcb`, with the `.kicad_pro` beside it when there is one, and
/// the process's rules of the `.kicad_dru` that `fab` writes beside it (issue #1185: the space
/// between surface-mount pads, from holes to tracks, between pad holes, the least non-plated
/// hole and slot, the copper round a plated hole). The board says nothing else of the process it
/// was made for, so none of `fab`'s other extras (the via rules, the fiducials, the stackup) and
/// no requirement of a design.
pub fn of_kicad_pcb(pcb: &Path) -> Result<Checked, String> {
    let (src, options) = kicad_options(pcb)?;
    netsmith_fab::check(
        &src,
        netsmith_geom::drc_project_of(pcb).as_deref(),
        &options,
    )
    .map_err(|e| format!("{}: {e}", pcb.display()))
}
