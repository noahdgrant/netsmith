//! A part of a board: its footprint and the physical facts the design states of it, with no place.

use super::*;

/// What a part's silkscreen prints, where the library draws its reference text (the
/// `.silk` and `.silk_text` of the physical file). The designator stays in the BOM, the
/// placement file and on the fabrication layer whatever is printed here.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Silk {
    /// The part's reference designator.
    #[default]
    Designator,
    /// Nothing: no text, no room for one and no finding about one.
    Nothing,
    /// This text, in the place and at the size the designator would have.
    Text(String),
}

impl Silk {
    /// Whether this is the default, which a serialized part leaves out.
    pub fn is_designator(&self) -> bool {
        *self == Silk::Designator
    }
}

/// A part of the board: its footprint and the physical facts the design states of it, with no
/// place. Its place is its [`Pose`], one for each part of a placed board
/// ([`crate::stage::Placed::poses`]), and [`PartAt`] is the two together, which is what a
/// question about where the part's pads, courtyard or text are asks.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub refdes: String,
    /// The part's path in the design (`stage.output_cap`), which a layout file keys it by.
    pub path: String,
    pub kind: String,
    /// The generics the part's definition provides (ADR 0068), by name, as the design has
    /// them: a provider of `Capacitor` is a capacitor to the placer whatever its own name.
    pub provides: Vec<String>,
    /// What the tools treat the part as, as the design has it (ADR 0125): a part of the kind
    /// `capacitor` is a capacitor to the placer whatever its own name.
    pub declared_kind: Option<netsmith_core::PartKind>,
    pub value: String,
    /// `Resistor_SMD:R_0402_1005Metric`
    pub library_id: String,
    pub footprint: Footprint,
    /// The numbers of the pads that belong to pins the part's pin table calls `power`
    /// (ADR 0016). The placer reads them to find which capacitor decouples which part, and which
    /// nets are supply nets; a part whose pins are not called `power` is found from the nets
    /// (`decoupling_pairs`).
    pub power_pads: Vec<String>,
    /// What its silkscreen prints in place of its designator, if the design says.
    pub silk: Silk,
    /// How tall the body stands above its face of the board, in mm, as the design states it
    /// (`.height`, ADR 0045 "Height limits"). `None` is unknown, never zero.
    pub height: Option<f64>,
    /// How high the underside of the body is above its face of the board, in mm, as the design
    /// states it (`.standoff`, issue #775): a body that stands on pins. Zero, as for every
    /// ordinary part, when the design states none. The body stands from here up to `height`.
    pub standoff: f64,
    /// How much the body may grow in height over its life, in mm, as the design states it
    /// (`.height_growth`, issue #1263): a cell or a supercapacitor that swells. Zero when the
    /// design states none. A height limit is checked against `height` plus this
    /// ([`Part::grown_height`]).
    pub height_growth: f64,
    /// The room for routing kept round its courtyard, in mm, as the design states it
    /// (`.routing_margin`, the part's own or the board's, issue #1313). Zero when the design
    /// states none. The placer and `layout fit` grow the courtyard by it on every side against
    /// other parts' courtyards ([`PartAt::margin_short`]); the edge, keepouts and cutouts are
    /// measured against the courtyard itself, and `fab`'s placement check does not read it.
    pub routing_margin: f64,
    /// The distance other parts are asked to keep from its courtyard, in mm, as the physical
    /// file states it (`soft margin 3mm round .u1`, issue 1310). Zero when it states none. The
    /// placer pays for a courtyard inside it, and a courtyard that is still inside it on the
    /// placed board is a warning ([`PartAt::soft_short`]), an error when strict.
    pub soft_margin: f64,
    /// The line that states `soft_margin` (`widget.physical.nsm:14`), for a message.
    pub soft_margin_source: String,
    /// The other parts it keeps a distance from, courtyard to courtyard, as the `keep`
    /// statements of the physical file ask (issue 1277): a requirement the placer keeps as hard
    /// as an overlap, and [`Placed::kept_apart_broken`](crate::stage::Placed::kept_apart_broken) says where it is not met.
    pub apart: Vec<crate::PartApart>,
    /// How far its pins protrude out of the opposite face
    /// (`.pin_protrusion`, ADR 0045 section 15). `None` is unknown: the pads are an obstacle.
    pub protrusion: Option<crate::protrusion::Protrusion>,
    /// Whether the board house leaves it to be fitted by hand (or not at all), so that it
    /// can be put over cut pins. False when the design does not say.
    pub hand_fitted: bool,
    /// Where its symbol is in the schematic the build writes ([`netsmith_kicad::Hierarchy`]),
    /// so that KiCad's update of the board from the schematic finds the footprint of each
    /// symbol. `None` for a label, which has no symbol.
    pub symbol: Option<netsmith_kicad::SymbolLink>,
    /// The guidelines of the part's `layout` block, with the pads of the pins they name
    /// (ADR 0030, issues #829 and #994). Empty for a part whose definition states none.
    pub layout: Vec<crate::part_layout::PartGuideline>,
    /// Where the contacts of its pads are that are not at the pads' centres, by pad number: the
    /// offset from the centre of the copper, in the footprint's frame, in mm (a part's `pads`
    /// block, issue #1321). A pad not listed has its contact at its centre ([`Part::contact`]).
    pub contacts: Vec<(String, Pt)>,
}

impl Part {
    /// Whether the part is board artwork, a label or a logo, by its kind
    /// ([`netsmith_core::PartKind::is_artwork`]).
    pub fn is_artwork(&self) -> bool {
        self.declared_kind
            .is_some_and(netsmith_core::PartKind::is_artwork)
    }

    /// Where the contact of `pad` is, in the footprint's frame: the centre of its copper moved by
    /// the offset the part states for its number, if any (issue #1321).
    pub fn contact(&self, pad: &crate::Pad) -> Pt {
        match self.contacts.iter().find(|(n, _)| *n == pad.number) {
            Some((_, d)) => Pt {
                x: pad.at.x + d.x,
                y: pad.at.y + d.y,
            },
            None => pad.at,
        }
    }

    /// The height a height limit is checked against, in mm: the part's `height` plus its
    /// `height_growth` (issue #1263). `None` when the height is unknown: a growth alone says
    /// nothing of how tall the part is.
    pub fn grown_height(&self) -> Option<f64> {
        self.height.map(|h| h + self.height_growth)
    }

    /// The _Standard height_ of the part's footprint (ADR 0106,
    /// [`crate::standard_height`]), when the part has no height of its own: `None` when the
    /// design or the catalog row gives one, which always wins, and for a footprint the table has
    /// no row for.
    pub fn standard_height(&self) -> Option<&'static crate::standard_height::StandardHeight> {
        if self.height.is_some() || self.is_artwork() {
            return None;
        }
        crate::standard_height::of(&self.library_id)
    }

    /// The name of the limit a standoff makes (`standoff of J1`), and the word the messages use
    /// to say a limit is a body's and not a keepout's.
    pub const STANDOFF_ZONE: &'static str = "standoff of ";

    /// The height of the text the silkscreen prints, in mm: what the library draws for the
    /// reference, or the process's smallest if that is more.
    pub fn text_height(&self, rules: &Rules) -> f64 {
        self.footprint.reference_size.max(rules.min_text_height)
    }

    /// The width of the text the silkscreen prints, in mm: about one text height for each
    /// letter.
    pub fn text_width(&self, rules: &Rules) -> f64 {
        self.silk_text().map_or(0, |t| t.chars().count()) as f64 * self.text_height(rules) * 0.95
            + rules.min_text_thickness
    }

    /// The text the silkscreen prints for the part: its designator, or the text the design
    /// gives in its place; `None` when it prints nothing.
    pub fn silk_text(&self) -> Option<&str> {
        match &self.silk {
            Silk::Designator => Some(&self.refdes),
            Silk::Nothing => None,
            Silk::Text(t) => Some(t),
        }
    }

    /// Whether the footprint has a drilled hole, which takes room on both faces.
    pub fn has_hole(&self) -> bool {
        self.footprint.pads.iter().any(|p| p.drill.is_some())
    }

    /// Whether the part is surface mount or through hole.
    pub fn mount(&self) -> Mount {
        self.footprint.mount
    }
}

#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct PadRef {
    pub refdes: String,
    /// The pad number its footprint uses. Every pad of the footprint with this number is
    /// meant.
    pub number: String,
}

impl std::fmt::Display for PadRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.refdes, self.number)
    }
}
