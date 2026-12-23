//! [`Board`]'s methods, each delegating to the stage that holds it (step c1 of
//! `docs/research/staged-board-design.md`): a caller that holds a [`Board`] compiles unchanged
//! until it takes the stage (steps c2 to c6), and these go with [`Board`] (step f).
//!
//! The call is by the stage's path, never a method call: a method missing from the stage is then
//! an error, not a call that dereferences back to the board and delegates again.

use super::*;
use crate::conflict::PlacementFault;
use crate::keep_apart::ApartBroken;
use crate::origin::PartOrigin;
use crate::part_fit::{FitNear, PartFit};
use crate::ratsnest::Ratline;
use crate::soft_margin::SoftMarginBroken;
use crate::stage::Designed;
use crate::track_drop::{DropUnmeasured, PinDraw, TrackDrop};
use crate::walled::WalledPad;

/// One delegate on [`Board`] for each method listed, to the stage of `crate::stage` named, which
/// the board is read as by the stage's `of_board`.
macro_rules! delegate {
    ($stage:ident {
        $(fn $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty)?;)*
    }) => {
        impl Board {$(
            #[doc = concat!(
                "[`", stringify!($stage), "::", stringify!($name), "`](crate::stage::",
                stringify!($stage), "::", stringify!($name), "), on this board."
            )]
            pub fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
                crate::stage::$stage::$name(crate::stage::$stage::of_board(self) $(, $arg)*)
            }
        )*}
    };
}

delegate!(Designed {
    fn design(&self) -> &Design;
    fn intent(&self) -> &netsmith_core::Features;
    fn not_fitted(&self, refdes: &str) -> bool;
    fn regulators(&self) -> &[netsmith_core::SwitchingRegulator];
    fn pair_skew(&self, p: &str, n: &str) -> f64;
    fn diff_partner(&self, net: &str) -> Option<String>;
    fn diff_pairs_with_skew(&self) -> Vec<(String, String, f64)>;
    fn diff_pairs(&self) -> Vec<(String, String)>;
    fn diff_partners(&self) -> Vec<Option<usize>>;
    fn track_width(&self, net: &str) -> f64;
    fn track_width_on(&self, net: &str, layer: LayerId) -> f64;
    fn branch_of(&self, net: &str, pad: &PadRef) -> Option<&netsmith_core::BranchCurrent>;
    fn pad_pour(&self, refdes: &str, number: &str) -> Option<&netsmith_core::PadPour>;
    fn line_branch(&self, line: &Ratline) -> Option<&netsmith_core::BranchCurrent>;
    fn line_width_on(&self, line: &Ratline, layer: LayerId) -> f64;
    fn line_least_width_on(&self, line: &Ratline, layer: LayerId) -> f64;
    fn line_vias(&self, line: &Ratline) -> usize;
    fn target_width(&self, net: &str, layer: LayerId) -> Option<f64>;
    fn mitered(&self, net: &str) -> bool;
    fn mitered_with(&self, net: &str, corner: netsmith_core::TrackCorner) -> bool;
    fn pair_spacing(&self, net: &str) -> Option<(&str, f64)>;
    fn least_width_on(&self, net: &str, layer: LayerId) -> f64;
    fn rf_nets(&self) -> Vec<String>;
    fn one_layer_nets(&self) -> Vec<String>;
    fn keeps_outside(&self, net: &str) -> bool;
    fn clearance(&self, net: &str) -> f64;
    fn clearance_between(&self, a: &str, b: &str) -> f64;
    fn widest_clearance(&self) -> f64;
    fn least_width(&self, net: &str) -> f64;
    fn via_counts(&self) -> Vec<(String, usize)>;
    fn least_widths(&self) -> Vec<(String, f64)>;
    fn inner_least_widths(&self) -> Vec<(String, f64)>;
    fn net_classes(&self) -> Vec<NetClass>;
    fn inner_layers(&self) -> Vec<LayerId>;
    fn copper_layers(&self) -> Vec<LayerId>;
    fn signal_layers(&self) -> Vec<LayerId>;
    fn fence_ground(&self, layer: LayerId) -> Option<String>;
    fn part(&self, refdes: &str) -> Option<&Placed>;
    fn outline_shape(&self) -> RoundRect;
    fn edge(&self) -> crate::polygon::BoardEdge;
    fn outside_boxes(&self) -> Vec<Rect>;
    fn cutout_shapes(&self) -> Vec<(&BoardCutout, RoundRect)>;
    fn carried_zones(&self) -> Vec<crate::placement::CarriedZone>;
    fn edge_distance(&self, r: &Rect) -> f64;
    fn net_of(&self, refdes: &str, number: &str) -> Option<&BoardNet>;
    fn copper_count(&self) -> u32;
    fn via_offers(&self) -> Vec<ViaOffer>;
    fn has_spans(&self) -> bool;
    fn via_between(&self, a: LayerId, b: LayerId) -> ViaOffer;
    fn via_layers(&self, via: &Via) -> Vec<LayerId>;
    fn via_depth(&self, via: &Via) -> f64;
    fn impedance_findings(&self) -> Vec<String>;
    fn target_track_widths(&self) -> Vec<(String, String, f64)>;
    fn draw_of(&self, net: &str, pad: &PadRef) -> Option<PinDraw>;
});

delegate!(Placed {
    fn drc_waivers(&self) -> Vec<netsmith_geom::DrcWaiver>;
    fn check_placement(&self) -> Vec<PlacementProblem>;
    fn placement_problems_of(&self, refdes: &str) -> Vec<PlacementProblem>;
    fn imported_overlaps(&self) -> Vec<PlacementProblem>;
    fn neck_box(&self, refdes: &str) -> Option<Rect>;
    fn keepout_areas(&self) -> Vec<KeepoutArea>;
    fn footprint_keepouts(&self) -> Vec<KeepoutArea>;
    fn copper_keepouts(&self) -> Vec<KeepoutArea>;
    fn standoff_areas(&self) -> Vec<KeepoutArea>;
    fn height_areas(&self) -> Vec<KeepoutArea>;
    fn height_zones(&self) -> Vec<crate::placement::HeightZone>;
    fn face_keepouts(&self) -> Vec<crate::placement::FaceKeepout>;
    fn explain_requirements(&self, design: &Design, options: &PlaceOptions) -> Option<crate::explain::RequirementReport>;
    fn hangs(&self) -> Vec<Hang>;
    fn trims(&self) -> Vec<Trim>;
    fn excused_courtyards(&self) -> Vec<(String, String)>;
    fn heights_unchecked(&self) -> Vec<HeightUnchecked>;
    fn heights_unknown(&self) -> Vec<HeightUnknown>;
    fn standard_passes(&self) -> Vec<StandardPass>;
    fn walled_pads(&self) -> Vec<WalledPad>;
    fn fit_part(&self, design: &Design, name: &str, near: &FitNear, step: f64, face: Option<Side>) -> Result<PartFit, String>;
    fn fit_part_ranked(&self, design: &Design, name: &str, near: &FitNear, step: f64, face: Option<Side>, count: Option<usize>) -> Result<PartFit, String>;
    fn shared_courtyard(&self, a: &str, b: &str) -> Option<Rect>;
    fn placement_faults(&self) -> Vec<PlacementFault>;
    fn fault_of(&self, problem: &PlacementProblem) -> PlacementFault;
    fn origins(&self) -> Vec<PartOrigin>;
    fn kept_apart_broken(&self) -> Vec<ApartBroken>;
    fn soft_margins_broken(&self) -> Vec<SoftMarginBroken>;
});

delegate!(Routed {
    fn chamfered(&self) -> Option<Board>;
    fn process_note(&self) -> String;
    fn track_widths_on(&self, layer: LayerId) -> Vec<(f64, usize)>;
    fn vias_in_pads(&self) -> Vec<(usize, PadRef)>;
    fn vias_touching_pads(&self) -> Vec<(usize, PadRef)>;
    fn vias_near_pads(&self, reach: f64) -> Vec<(usize, PadRef)>;
    fn filled_vias_in_pads(&self) -> ViasInPads;
    fn drilled_vias_touching_pads(&self) -> ViasInPads;
    fn process_extras(&self) -> Vec<String>;
    fn track_path_length(&self, path: &netsmith_core::TrackPath) -> f64;
    fn track_path_loss(&self, path: &netsmith_core::TrackPath) -> Option<Result<f64, String>>;
    fn track_path_lines(&self) -> Vec<String>;
    fn zoned(&self, layer: LayerId) -> bool;
    fn replaced(&self, layer: LayerId, net: &str) -> bool;
    fn cut_by(&self, layer: LayerId, net: &str) -> &'static str;
    fn zone_lift(&self) -> u32;
    fn pair_couplings(&self) -> Vec<PairCoupling>;
    fn track_drops(&self) -> Vec<TrackDrop>;
    fn track_drops_unmeasured(&self) -> Vec<DropUnmeasured>;
});
impl Board {
    /// The design's net intent to change ([`BoardDesign::intent_mut`]): what a test, or a run
    /// that states other intent, writes in place of the design's.
    pub fn intent_mut(&mut self) -> &mut netsmith_core::Features {
        self.design.intent_mut()
    }

    /// The design's regulators to change ([`BoardDesign::regulators_mut`]), for a test.
    pub fn regulators_mut(&mut self) -> &mut Vec<netsmith_core::SwitchingRegulator> {
        self.design.regulators_mut()
    }

    /// [`Designed::set_impedance_targets`], on this board.
    pub fn set_impedance_targets(&mut self, targets: Vec<netsmith_core::ImpedanceTarget>) {
        Designed::set_impedance_targets(Designed::of_board_mut(self), targets)
    }
}
