//! The board model: footprints from a tool-independent `Design`, the board before and after
//! placing, what the placer is told and answers ([`placement`]), the requirements and their
//! checks, a ratsnest, how good a placement is ([`quality`]), and export to KiCad and SVG. The
//! placer is in `netsmith-placer`, the router in `netsmith-router`, and the 3D scene and its
//! glTF, STEP and PNG writers in `netsmith-3d`; all three depend on this crate.
//!
//! ```text
//! Design --ToPlace::of--> stage::ToPlace --(the placer)--> stage::Placed
//!   --Routed::seed--> stage::Routed --(the router)--> stage::Routed (with tracks and vias)
//!
//! Routed: kicad_pcb / svg::render / ratsnest; Designed: kicad_pro
//! ```
//!
//! # What a fabrication step reads
//!
//! Everything it needs is public data on the stages of [`stage`], in mm, with the origin at
//! the sheet's top left and y growing downward, as KiCad has it:
//!
//! - [`stage::Designed::parts`], one [`Part`] per part: `refdes`, `kind`, `value`,
//!   `library_id` (the KiCad footprint, such as `Resistor_SMD:R_0402_1005Metric`), and
//!   [`Part::mount`], which says [`Mount::Smd`] or [`Mount::ThroughHole`]. The pads are
//!   `part.footprint.pads`.
//! - [`stage::Placed::poses`], one [`Pose`] per part in the same order: [`Pose::at_mm`] (the
//!   footprint origin; `at` holds it in whole nanometres), [`Pose::rotation`] (degrees,
//!   counterclockwise on screen; `turn` holds it in millionths of a degree) and `side`
//!   ([`Side`]).
//!   [`stage::Placed::parts`] gives each part with its pose ([`PartAt`]), and
//!   [`PartAt::pad_centre`] puts a pad on the board.
//! - [`stage::Designed::nets`]: each net's name and [`PadRef`]s (reference and pad number).
//! - [`stage::Designed::outline`]: the board edge, a rectangle.
//! - [`stage::Routed::tracks`] and [`stage::Routed::vias`]: the routed copper.
//! - [`stage::Designed::planes`]: the inner layers of a four-layer board, each poured on one
//!   net.
//! - [`stage::Designed::rules`]: the [`Rules`] the board is made to.
//!
//! A footprint's origin is where KiCad puts it, which is not always the centre of the part
//! as a pick-and-place file wants it; use [`Footprint::courtyard`] for the centre.
//!
//! The modules are private; this root lists the crate's API. A name that would be too general
//! at the root carries what it belongs to (`BodyMaterial`, `copper_of`, `render_svg`).

#![cfg_attr(not(test), warn(unreachable_pub))]

mod artwork;
mod board;
mod body3d;
mod conflict;
mod constraints;
mod copper;
mod copper_areas;
mod explain;
mod export;
mod fill_islands;
mod fill_islands_compare;
mod fill_report;
mod fit_report;
mod footprint;
mod footprint_hash;
mod generate;
mod geometry;
mod impedance;
mod keep_apart;
mod kelvin;
mod labels;
mod laid_out;
mod layout;
pub mod layout_notes;
mod live;
mod miss;
mod modules;
mod origin;
mod overhang;
mod package_check;
mod part_fit;
mod part_geometry;
mod part_layout;
mod picture;
mod pin_distance;
mod placement;
mod polygon;
pub mod prose;
mod protrusion;
mod quality;
mod ratsnest;
mod room;
mod routes;
mod rules;
mod shape;
mod simplify;
mod soft_margin;
mod stackup;
pub mod stage;
mod standard_height;
mod stitching;
mod summary;
mod svg;
mod track_drop;
mod validate;
mod walled;

pub use board::{
    BoardCutout, BoardDesign, BoardError, BoardKeepout, BoardNet, BoardPour, BoardZone,
    DEFAULT_SKEW, DesignatorPlace, FixedCopper, Hang, HeightUnchecked, HeightUnknown,
    HoleNeighbour, KeepoutArea, LayerId, Loaded as LoadedBoard, NmPt, PadRef, PairCoupling, Part,
    PartAt, PlacementProblem, Plane, Pose, ReferenceSide, Side, Silk, StandardPass, TEXT_EDGE_PAD,
    Teardrop, Track, Trim, UnknownUnder, Via, ViaOffer, ViaSpan, ViasInPads, ZoneIslands, ZonePads,
    diff_pairs_of, heights_unknown_warning, member as board_member, micro_degrees, nm, outline_box,
    rect_distance, span_depth, via_offers,
};
pub use body3d::{
    Axis as BodyAxis, Material as BodyMaterial, Primitive as BodyPrimitive, Solid as BodySolid,
    header_of_file, package_of, package_shape, pin_tails,
};
pub use conflict::{
    Conflict, ConflictArea, ConflictLine, ConflictOutline, EdgePast, PartBox, PlacementFault, Span,
    Turn,
};
pub use constraints::{
    PartWindow, PlanOffset, RIGHT, Reach, Want, axis_of as constraint_axis_of,
    locked_breaks as constraint_locked_breaks, offset as constraint_offset, part_windows,
    plan as constraint_plan, quarter as constraint_quarter,
};
pub use copper::{Area, Copper, CopperError, LayerPours, Pour, SilkInk, ZoneFill};
pub use copper_areas::{
    AreaKind, AreaLayer, AreaPour, AreaTeardropLayer, AreaTeardrops, AreaZone, CopperAreas,
};
pub use explain::{
    Fault, Precheck, RequirementReport, before_placing, explain as explain_requirements,
};
pub use export::{FilledPcb, PATH_PROPERTY};
pub use fill_islands::{
    FillRegion, FillRegions, IslandsReport, RegionBound, RegionBoundKind, RegionPad, RegionVia,
};
pub use fill_islands_compare::{IslandsComparison, RegionChanged, RegionOfFill};
pub use fill_report::{
    ClearedPad, FillArea, FillIsland, FillPad, FillPolygon, FillReport, FillSource, JoinCounts,
    JoinKind, RegulatorFill, RegulatorGround, StarvedPad, UnjoinablePad,
};
pub use fit_report::{FitReport, PartRef, Size};
pub use footprint::{
    Drill, Footprint, FootprintError, FootprintKeepout, FootprintLibrary, Graphic, Layer, Mount,
    Pad, PadKind, PadShape, Shape, SilkText,
};
pub use generate::{
    HOLE_DRILL, generate as generated_footprint, generate_spec as generate_footprint_spec,
    names as generated_footprint_names, own_files as own_footprint_files,
};
pub use geometry::{Pt, Rect, TURNED_STRIP, TURNED_STRIPS, is_right_angle};
pub use impedance::{
    COPPER_CONDUCTIVITY, Line as ImpedanceLine, OutOfRange, Pair as ImpedancePair, TEST_TOLERANCE,
    TargetLayer, TargetWidth, TrackDielectric, TrackLoss, coated_coupled_microstrip,
    coated_microstrip, coupled_microstrip, coupled_stripline, hertz, impedance_at, impedance_notes,
    loss_per_mm, microstrip, microstrip_loss, skin_depth, stripline, stripline_loss,
    surface_resistance, target_layers, target_notes, target_widths, width_for,
};
pub use keep_apart::{ApartBroken, PartApart};
pub use kelvin::{
    KelvinSense, SenseCarve, SenseCopper, SensedPad, kelvin_findings, kelvin_senses, net_is_poured,
    sense_carves, sense_copper,
};
pub use labels::{LabelPlace, labels_note, side_word};
pub use layout::{
    BoardLayout, DesignatorEntry, Face as LayoutFace, IMPORT_SOURCE, KeepoutPlace, Layout,
    LayoutError, PartPlace, RuleWaiver, Waiver, apply_layout, check_drawn_keepout, copper_layers,
    file_mm, file_turn, keepout_declaration, place_options,
};
pub use live::{Glimpse, GlimpsePart, glimpses_watched, show_glimpse, watching_glimpses};
pub use miss::RequirementMiss;
pub use modules::{
    MODULE_COLOURS, MODULE_COLOURS_DARK, MODULE_COLOURS_LIGHT, in_module, module_colour,
    module_paths_of, rgb_of,
};
pub use origin::{ORIGINS_HEAD, PartOrigin, mm as mm_text, origins_text, origins_text_moved};
pub use overhang::{
    Edge, Edges, Overhang, clip as clip_to_outline, needs as overhang_needs,
    reached as overhang_reached,
};
pub use package_check::{PackageCheck, check_package, package_body};
pub use part_fit::{FIT_STEP, FitNear, FitPlace, FitTarget, MarginShort, PartFit};
pub use part_geometry::{NoEntry, PadGeometry, PartFrame, PartGeometries, PartGeometry};
pub use part_layout::{
    LayoutFinding, Limit, LoopPair, Measure, NearPair, PartGuideline, away_pairs, edge_parts,
    layout_findings, loop_pairs, measures, near_findings, near_pairs, pins_of,
};
pub use picture::{
    BACKGROUND as PICTURE_BACKGROUND, COPPER as PICTURE_COPPER, Island as PictureIsland,
    Layers as PictureLayers, Lit, MARGIN as PICTURE_MARGIN, Marker, Picture as PictureOptions,
    RuleArea as PictureRuleArea, STITCHING as PICTURE_STITCHING, picture as picture_svg,
    whole as picture_whole,
};
pub use pin_distance::PinNear;
pub use placement::{
    CarriedZone, DESCRIBED, DoesNotFit, ESCAPE_ROOM, Ended, FaceKeepout, Fixed, HeightZone, ORIGIN,
    OutsideAt, OverlapAt, Oversize, PartState, PlaceOptions, ROUTING_OBJECTIVE,
    inside as fit_inside, is_mechanical, oversize as check_oversize, short as short_mm,
};
pub use polygon::{BoardEdge, Polygon};
pub use protrusion::{Cover, Protrusion, Verdict, judge as judge_protrusion, may_be_covered};
pub use quality::{
    DecouplingDistance, DecouplingPair, PairNet, Quality, crossings, decoupling_pairs,
    segments_cross, termination_pairs,
};
pub use ratsnest::{
    Node as RatNode, OpenCopper, OpenEnd, PadPiece, Ratline, Ratsnest,
    nodes_of as ratsnest_nodes_of, on_pad as ratsnest_on_pad,
};
pub use room::{FreeRoom, NoRoom, RoomCheck, parts_without_room};
pub use routes::{
    BoardRoutes, NetRoutes, OpenShape, RouteTrack, RouteVia, RouteZone, Routes, RoutesError,
    RoutesNote, VERSION as ROUTES_VERSION, apply_routes, pad_hash, record_of, routes_path,
};
pub use rules::{HDI_SIX_BUILD_UP, NetClass, Rules};
pub use shape::{Edge as ShapeEdge, RoundRect};
pub use simplify::{distance_to_segment, simplify_ring};
pub use soft_margin::SoftMarginBroken;
pub use stackup::{
    LayerKind, StackLayer, layers as stackup_layers, round as round_nm, thickness_tolerance,
};
pub use standard_height::StandardHeight;
pub use stitching::{is_stitching_via, stitch_grid, stitched_pours};
pub use summary::{
    DecouplingSummary, FaceSummary, GuidelineSummary, ModuleSummary, Moved, Neighbour, Neighbours,
    NetSummary, Place, PlacementComparison, RatsnestLine, Summary, SummaryBox, Totals,
};
pub use svg::{render as render_svg, render_view as render_svg_view};
pub use track_drop::{
    COPPER_RESISTIVITY, DEFAULT_DROP_BUDGET, DropCopper, DropPiece, DropRun, DropUnmeasured,
    NEAR_DROP_BUDGET, PinDraw, TrackDrop, drop_of as track_drop_of,
};
pub use validate::{Subject, footprint_pitch, validate_pinout, validate_table};
pub use walled::{WallPart, WalledPad};
