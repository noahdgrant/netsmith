//! What fabrication needs to know about the parts of a board, from its [`Artwork`]: for every
//! part its designator, footprint, side, how it is soldered, its properties and where it sits.

use netsmith_geom::{Artwork, ArtworkFootprint, ArtworkPadKind};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
}

/// How a part gets onto the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Surface mount: JLCPCB places it.
    Assembled,
    /// Through hole: soldered by hand.
    HandSolder,
    /// Marked "do not populate".
    NotFitted,
    /// JLCPCB places it, and the owner ships the part to JLCPCB (a consigned part): it is in
    /// the BOM and the placement file and needs no LCSC part number.
    Consigned,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoardPart {
    pub designator: String,
    pub value: String,
    /// `Library:Name`, as the footprint is written in the file.
    pub footprint: String,
    pub side: Side,
    pub fit: Fit,
    pub properties: BTreeMap<String, String>,
    /// The footprint's origin on the board, in KiCad's frame (y down), before the drill/place
    /// origin is taken off.
    pub at: (f64, f64),
    /// The footprint's turn in degrees, as the file has it.
    pub rotation: f64,
}

impl BoardPart {
    /// The footprint's name without its library: `R_0603_1608Metric`.
    pub fn footprint_name(&self) -> &str {
        footprint_name(&self.footprint)
    }
}

/// `Resistor_SMD:R_0603_1608Metric` -> `R_0603_1608Metric`.
pub(crate) fn footprint_name(footprint: &str) -> &str {
    footprint.rsplit_once(':').map_or(footprint, |(_, n)| n)
}

/// The parts of `art` that appear in the bill of materials, in the file's order. Footprints that
/// are not parts (fiducials, mounting holes, logos: excluded from the BOM, on the board only, or
/// with no designator) are left out.
pub fn parts(art: &Artwork) -> Vec<BoardPart> {
    art.footprints
        .iter()
        .filter_map(|fp| part(art, fp))
        .collect()
}

/// The drill/place origin of `art`, if the board sets one: every output uses it; without one,
/// coordinates are relative to the page corner.
pub(crate) fn origin(art: &Artwork) -> Option<(f64, f64)> {
    art.origin_set.then_some((art.origin.x, art.origin.y))
}

fn part(art: &Artwork, fp: &ArtworkFootprint) -> Option<BoardPart> {
    let designator = fp.properties.get("Reference")?.clone();
    if designator.is_empty() || fp.exclude_from_bom || fp.board_only {
        return None;
    }
    // A footprint whose `attr` names no type is through hole if it has a through-hole pad.
    let through_hole_pads = || {
        art.pads
            .iter()
            .any(|p| p.part == fp.part && p.kind == ArtworkPadKind::Thru)
    };
    let fit = if fp.not_fitted {
        Fit::NotFitted
    } else if fp.through_hole || (!fp.smd && through_hole_pads()) {
        Fit::HandSolder
    } else {
        Fit::Assembled
    };
    Some(BoardPart {
        designator,
        value: fp.properties.get("Value").cloned().unwrap_or_default(),
        footprint: fp.footprint.clone(),
        side: if fp.back { Side::Bottom } else { Side::Top },
        fit,
        properties: fp.properties.clone(),
        at: (fp.at.x, fp.at.y),
        rotation: fp.angle,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small board in the shape KiCad 9 writes: two resistors (one on the back), a pin
    /// header, a fiducial and a do-not-populate LED.
    pub(crate) const SAMPLE: &str = r#"(kicad_pcb
	(version 20241229)
	(layers
		(0 "F.Cu" signal)
		(2 "B.Cu" signal)
		(5 "F.SilkS" user "F.Silkscreen")
		(25 "Edge.Cuts" user)
	)
	(setup
		(aux_axis_origin 100 200)
	)
	(gr_rect (start 90 180) (end 150 210) (stroke (width 0.05) (type default)) (fill no) (layer "Edge.Cuts"))
	(footprint "Resistor_SMD:R_0603_1608Metric"
		(layer "F.Cu")
		(at 110 190 -90)
		(property "Reference" "R1" (at 0 0 0) (layer "F.SilkS"))
		(property "Value" "10k" (at 0 0 0) (layer "F.Fab"))
		(property "LCSC Part #" "C25804" (at 0 0 0) (layer "F.Fab"))
		(attr smd)
		(pad "1" smd roundrect (at -0.8 0) (size 1 1) (layers "F.Cu"))
	)
	(footprint "Resistor_SMD:R_0603_1608Metric"
		(layer "B.Cu")
		(at 120 190 90)
		(property "Reference" "R2" (at 0 0 0) (layer "B.SilkS"))
		(property "Value" "10k" (at 0 0 0) (layer "B.Fab"))
		(attr smd)
	)
	(footprint "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical"
		(layer "F.Cu")
		(at 130 190)
		(property "Reference" "J1" (at 0 0 0) (layer "F.SilkS"))
		(property "Value" "Conn_01x02" (at 0 0 0) (layer "F.Fab"))
		(attr through_hole)
		(pad "1" thru_hole rect (at 0 0) (size 1.7 1.7) (drill 1) (layers "*.Cu" "*.Mask"))
	)
	(footprint "Fiducial:Fiducial_1mm_Mask2mm"
		(layer "F.Cu")
		(at 105 195)
		(property "Reference" "FID1" (at 0 0 0) (layer "F.SilkS"))
		(property "Value" "Fiducial" (at 0 0 0) (layer "F.Fab"))
		(attr smd exclude_from_bom)
	)
	(footprint "LED_SMD:LED_0603_1608Metric"
		(layer "F.Cu")
		(at 140 190)
		(property "Reference" "D1" (at 0 0 0) (layer "F.SilkS"))
		(property "Value" "red" (at 0 0 0) (layer "F.Fab"))
		(attr smd dnp)
	)
)"#;

    /// The artwork of [`SAMPLE`].
    pub(crate) fn sample() -> Artwork {
        Artwork::parse(SAMPLE).unwrap()
    }

    /// The parts of [`SAMPLE`].
    pub(crate) fn sample_parts() -> Vec<BoardPart> {
        parts(&sample())
    }

    #[test]
    fn reads_the_origin_and_the_parts() {
        let art = sample();
        assert_eq!(art.copper, ["F.Cu", "B.Cu"]);
        assert_eq!(origin(&art), Some((100.0, 200.0)));
        let refs: Vec<_> = parts(&art).into_iter().map(|p| p.designator).collect();
        assert_eq!(refs, ["R1", "R2", "J1", "D1"]);
    }

    #[test]
    fn a_board_with_no_origin_has_none() {
        let art = Artwork::parse("(kicad_pcb)").unwrap();
        assert_eq!(origin(&art), None);
    }

    #[test]
    fn classifies_parts() {
        let parts = sample_parts();
        let fit: Vec<_> = parts.iter().map(|p| (p.side, p.fit)).collect();
        assert_eq!(
            fit,
            [
                (Side::Top, Fit::Assembled),
                (Side::Bottom, Fit::Assembled),
                (Side::Top, Fit::HandSolder),
                (Side::Top, Fit::NotFitted),
            ]
        );
        assert_eq!(parts[0].footprint_name(), "R_0603_1608Metric");
        assert_eq!(parts[0].properties["LCSC Part #"], "C25804");
        assert_eq!(parts[0].value, "10k");
        assert_eq!((parts[0].at, parts[0].rotation), ((110.0, 190.0), -90.0));
    }

    #[test]
    fn a_footprint_without_a_type_is_through_hole_if_it_has_a_through_hole_pad() {
        let src = r#"(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
            (footprint "L:X" (layer "F.Cu") (property "Reference" "J1")
              (pad "1" thru_hole circle (at 0 0) (size 1 1) (drill 0.5) (layers "*.Cu"))))"#;
        let art = Artwork::parse(src).unwrap();
        assert_eq!(parts(&art)[0].fit, Fit::HandSolder);
    }
}
