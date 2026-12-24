//! The process seam (P9 5 and 6, `docs/spec/physical/09-the-process.md`): the board's process
//! member, found by its type (06 4.6.2), read into the [`Process`] every stage after the design
//! reads.
//!
//! - **Each member is read at the end its kind says** (P9 3.1): a lower limit at its low end,
//!   an upper limit (`.via_in_pad`) at its high end, an offer, a fact and a threshold as the
//!   one value they have. A member that is not optional and is not stated is an error that
//!   names it and the process, at the board's process member.
//! - **A length is in millimetres,** rounded to a nanometre; an `Angle` is in degrees and a
//!   `TemperatureDifference` in kelvin, the core's units.
//! - **A choice:** `.stackup.thickness` keeps its two ends, as the core does. `.finish` and
//!   `.stackup.mask_colour` must be one variant, since the core holds one word; the seam writes
//!   today's word for it, so the files are unchanged (P9 5).
//! - **The thresholds with a figure in Rust** (`.via_hole_pad_reach`, `.via_ring_pad_reach`,
//!   `.switch_node_keepout`) are `None` when they are that figure, which the core reads as
//!   the same number, so a design file of a board that says nothing of them is unchanged.
//! - **An HDI process** is one whose type provides `HdiProcess` (P9 3.5).
//! - **More than two layers** need the areas (P9 4.8) for the use of each inner layer, which
//!   the reset road does not build yet: such a process is an error (P9 5). [`read_process`]
//!   reads it all the same, with its build-up and no inner layer's use, for the tests that hold
//!   std's processes to the old road's.

use netsmith_core::{
    DielectricLayer, DielectricPly, Hdi, InnerLayers, Process, SolderMask, Stackup,
};
use netsmith_elaborate::model::{InstId, Slotted};
use netsmith_resolve::{Resolved, Settled};
use netsmith_semantics::ids::DefId;
use netsmith_semantics::ir::{Program, Ty};
use netsmith_semantics::query::provides;
use netsmith_semantics::{At, Checked, Diagnostic};

/// A member of the process that is not stated.
pub const NOT_STATED: &str = "P9-not-stated";
/// A member the core holds one value of that is still several.
pub const NOT_ONE: &str = "P9-not-one-value";
/// A process the reset road cannot build yet (more than two layers, before the areas).
pub const NOT_YET: &str = "P9-not-built";

/// The board's process member: its member's index in the board's definition and the type it
/// is declared with (`TwoLayer`), when the board has one.
pub fn process_member(program: &Program, board: DefId) -> Option<(usize, DefId)> {
    let process = program.builtins.process?;
    program
        .def(board)
        .members
        .iter()
        .enumerate()
        .find_map(|(i, m)| match &m.ty {
            Ty::Inst { def, .. } if *def == process || provides(program, *def, process) => {
                Some((i, *def))
            }
            _ => None,
        })
}

/// The process of the board `root` of `resolved` (its own instance, `InstId::BOARD` for a
/// board): `Ok(None)` when it has no process member (P9 4.7).
pub fn process_of(
    checked: &Checked,
    resolved: &Resolved,
    root: InstId,
) -> Result<Option<Process>, Vec<Diagnostic>> {
    read(checked, resolved, root, false)
}

/// The process of the board `root` as [`process_of`] reads it, but a process of more than two
/// layers too: its build-up is read, and its inner layers have no use (`InnerLayers::layers` is
/// empty) until the seam reads the board's areas (P9 4.8).
pub fn read_process(
    checked: &Checked,
    resolved: &Resolved,
    root: InstId,
) -> Result<Option<Process>, Vec<Diagnostic>> {
    read(checked, resolved, root, true)
}

fn read(
    checked: &Checked,
    resolved: &Resolved,
    root: InstId,
    inner: bool,
) -> Result<Option<Process>, Vec<Diagnostic>> {
    let program = &checked.program;
    let tree = &resolved.elaborated.board;
    let board = tree.inst(root);
    let Some((member, ty)) = process_member(program, board.def) else {
        return Ok(None);
    };
    let Some(Slotted::Inst(inst)) = board.members.get(member) else {
        return Err(vec![Diagnostic::error(
            NOT_STATED,
            board.declared,
            format!(
                "{}'s process is not elaborated",
                program.def(board.def).name
            ),
        )]);
    };
    let mut r = Reader {
        program,
        resolved,
        name: program.def(ty).name.clone(),
        at: tree.inst(*inst).declared,
        inner,
        errors: Vec::new(),
    };
    let process = r.process(*inst);
    if r.errors.is_empty() {
        Ok(Some(process))
    } else {
        Err(r.errors)
    }
}

/// What reads one process: its name and the place an error points at, and the errors found.
struct Reader<'a> {
    program: &'a Program,
    resolved: &'a Resolved,
    /// The type the board wrote (`TwoLayer`): `Process::name`, and what a message names.
    name: String,
    at: At,
    /// Whether a process of more than two layers is read ([`read_process`]), not refused.
    inner: bool,
    errors: Vec<Diagnostic>,
}

/// The core's figure of a threshold that a design file leaves out when it is that.
const VIA_HOLE_PAD_REACH: f64 = netsmith_core::DEFAULT_VIA_HOLE_PAD_REACH;
const VIA_RING_PAD_REACH: f64 = netsmith_core::DEFAULT_VIA_RING_PAD_REACH;
/// `netsmith_fab::power_stage::DEFAULT_SWITCH_NODE_KEEPOUT`, which the pipeline does not
/// depend on.
const SWITCH_NODE_KEEPOUT: f64 = 1.0;

impl Reader<'_> {
    fn process(&mut self, p: InstId) -> Process {
        let stackup = self.inst(p, "stackup");
        let stackup = match stackup {
            Some(s) => {
                let mut stackup = self.stackup(s);
                if stackup.layers > 2 {
                    stackup.inner = Some(self.inner(p, s));
                }
                stackup
            }
            None => Stackup {
                layers: 2,
                thickness: (0.0, 0.0),
                copper_weight: 0.0,
                inner: None,
                mask_colour: None,
            },
        };
        let hdi = self.is_hdi(p).then(|| self.hdi(p));
        let low = |r: &mut Self, name: &str| r.mm(p, name, End::Low);
        Process {
            name: self.name.clone(),
            fabricator: self.text(p, "fabricator").unwrap_or_default(),
            source: self.text(p, "source").unwrap_or_default(),
            fictional: self.bool(p, "fictional").unwrap_or(false),
            min_track: low(self, "min_track"),
            min_clearance: low(self, "min_clearance"),
            min_drill: low(self, "min_drill"),
            min_via_diameter: low(self, "min_via_diameter"),
            min_annular_ring: low(self, "min_annular_ring"),
            min_via_ring: low(self, "min_via_ring"),
            min_hole_clearance: low(self, "min_hole_clearance"),
            min_plated_hole_clearance: low(self, "min_plated_hole_clearance"),
            min_pad_to_pad: low(self, "min_pad_to_pad"),
            min_mask_to_track: low(self, "min_mask_to_track"),
            min_npth_drill: low(self, "min_npth_drill"),
            min_plated_slot: low(self, "min_plated_slot"),
            min_npth_slot: low(self, "min_npth_slot"),
            via_drill: self.mm(p, "via_drill", End::One),
            via_diameter: self.mm(p, "via_diameter", End::One),
            min_hole_to_hole: low(self, "min_hole_to_hole"),
            min_via_hole_to_hole: low(self, "min_via_hole_to_hole"),
            min_edge_clearance: low(self, "min_edge_clearance"),
            min_silk_width: low(self, "min_silk_width"),
            min_text_height: low(self, "min_text_height"),
            min_silk_to_pad: low(self, "min_silk_to_pad"),
            min_silk_to_silk: low(self, "min_silk_to_silk"),
            min_mask_bridge: low(self, "min_mask_bridge"),
            min_fiducials: self.number(p, "min_fiducials", End::Low),
            fiducial_diameter: self.mm(p, "fiducial_diameter", End::One),
            fiducial_mask_ratio: self.number(p, "fiducial_mask_ratio", End::Low),
            min_fiducial_edge: low(self, "min_fiducial_edge"),
            min_test_point_pad: low(self, "min_test_point_pad"),
            min_test_point_pitch: low(self, "min_test_point_pitch"),
            min_test_point_body: low(self, "min_test_point_body"),
            min_test_point_edge: low(self, "min_test_point_edge"),
            min_power_test_point_pad: low(self, "min_power_test_point_pad"),
            tall_part_height: self.mm(p, "tall_part_height", End::One),
            min_test_point_tall_body: low(self, "min_test_point_tall_body"),
            // An `Angle` is in degrees, the core's unit.
            fiducial_round_angle: self.number(p, "fiducial_round_angle", End::One),
            rule_area_reach: self.mm(p, "rule_area_reach", End::One),
            fine_pitch: self.mm(p, "fine_pitch", End::One),
            via_in_pad: self.mm(p, "via_in_pad", End::High),
            max_temperature_rise: self.given_number(p, "max_temperature_rise", End::High),
            min_round_track_angle: self.given_number(p, "min_round_track_angle", End::Low),
            via_group_gap: self.given_mm(p, "via_group_gap", End::High),
            switch_node_keepout: self.threshold(p, "switch_node_keepout", SWITCH_NODE_KEEPOUT),
            via_hole_pad_reach: self.threshold(p, "via_hole_pad_reach", VIA_HOLE_PAD_REACH),
            via_ring_pad_reach: self.threshold(p, "via_ring_pad_reach", VIA_RING_PAD_REACH),
            min_single_sided_assembly_size: self.given_mm(
                p,
                "min_single_sided_assembly_size",
                End::Low,
            ),
            min_double_sided_assembly_size: self.given_mm(
                p,
                "min_double_sided_assembly_size",
                End::Low,
            ),
            assembly_size_source: self.text(p, "assembly_size_source"),
            min_v_cut_edge_clearance: self.given_mm(p, "min_v_cut_edge_clearance", End::Low),
            v_cut_edge_clearance_source: self.text(p, "v_cut_edge_clearance_source"),
            track_width_tolerance: self.number(p, "track_width_tolerance", End::One),
            hole_plating: self.mm(p, "hole_plating", End::One),
            finish: self
                .variant(p, "finish", true)
                .map(finish_word)
                .unwrap_or_default(),
            stackup,
            hdi,
        }
    }

    fn stackup(&mut self, s: InstId) -> Stackup {
        let layers = self.number(s, "layers", End::One);
        let thickness = match self.range(s, "thickness") {
            Some((lo, hi)) => (round_mm(lo * 1000.0), round_mm(hi * 1000.0)),
            None => (0.0, 0.0),
        };
        if layers > 2.0 && !self.inner {
            self.errors.push(Diagnostic::error(
                NOT_YET,
                self.at,
                format!(
                    "{} has {layers} copper layers, and the reset road builds a board of more than two only once it reads the board's areas (P9 4.8)",
                    self.name
                ),
            ));
        }
        Stackup {
            layers: layers.max(0.0) as u32,
            thickness,
            copper_weight: self.number(s, "copper_weight", End::One),
            inner: None,
            mask_colour: self
                .variant(s, "mask_colour", false)
                .map(|(_, v)| v.to_string()),
        }
    }

    fn hdi(&mut self, p: InstId) -> Hdi {
        let mm = |r: &mut Self, name: &str, end| r.mm(p, name, end);
        Hdi {
            order: self.number(p, "hdi_order", End::One).max(0.0) as u32,
            buried: self.bool(p, "buried_vias").unwrap_or(false),
            laser_drill: mm(self, "laser_drill", End::One),
            laser_via_diameter: mm(self, "laser_via_diameter", End::One),
            min_laser_drill: mm(self, "min_laser_drill", End::Low),
            max_laser_drill: mm(self, "max_laser_drill", End::High),
            min_ring: mm(self, "min_hdi_via_ring", End::Low),
            max_laser_aspect: self.number(p, "max_laser_aspect", End::High),
            max_drill_aspect: self.number(p, "max_drill_aspect", End::High),
            min_laser_dielectric: mm(self, "min_laser_dielectric", End::Low),
            max_laser_dielectric: mm(self, "max_laser_dielectric", End::High),
            min_buried_core: mm(self, "min_buried_core", End::Low),
            max_buried_drill: mm(self, "max_buried_drill", End::High),
        }
    }

    /// The build-up of a process of more than two layers (P9 3.4, 5), with no inner layer's use.
    fn inner(&mut self, p: InstId, s: InstId) -> InnerLayers {
        let dielectrics = self
            .members(s, "dielectrics")
            .into_iter()
            .map(|d| {
                let plies = self
                    .members(d, "plies")
                    .into_iter()
                    .map(|ply| DielectricPly {
                        core: self.variant(ply, "kind", true).map(|(_, v)| v) == Some("Core"),
                        glass: self.text(ply, "glass").unwrap_or_default(),
                        thickness: self.mm(ply, "thickness", End::One),
                        epsilon: self.number(ply, "epsilon", End::One),
                    })
                    .collect();
                DielectricLayer::of_plies(plies)
            })
            .collect();
        let mask = match (
            self.given_mm(s, "mask_thickness", End::One),
            self.given_number(s, "mask_epsilon", End::One),
        ) {
            (Some(thickness), Some(epsilon)) => Some(SolderMask { thickness, epsilon }),
            _ => None,
        };
        InnerLayers {
            layers: Vec::new(),
            copper: self
                .given_mm(s, "inner_copper", End::One)
                .unwrap_or_default(),
            dielectrics,
            build: self.text(s, "build").unwrap_or_default(),
            hole_clearance: self
                .given_mm(p, "min_plane_hole_clearance", End::Low)
                .unwrap_or_default(),
            mask,
            outer_copper: self.given_mm(s, "outer_copper_thickness", End::One),
            loss_tangent: self.given_number(s, "loss_tangent", End::One),
        }
    }

    /// The instances of a group of interfaces of `inst` (`.stackup.dielectrics`), in order.
    fn members(&self, inst: InstId, name: &str) -> Vec<InstId> {
        let tree = &self.resolved.elaborated.board;
        let i = tree.inst(inst);
        let Some(m) = self
            .program
            .def(i.def)
            .members
            .iter()
            .position(|m| m.name == name)
        else {
            return Vec::new();
        };
        match i.members.get(m) {
            Some(Slotted::Group(g)) => g
                .explicit
                .iter()
                .filter_map(|s| match s {
                    Slotted::Inst(child) => Some(*child),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Whether the process instance's definition provides `HdiProcess`.
    fn is_hdi(&self, p: InstId) -> bool {
        let def = self.resolved.elaborated.board.inst(p).def;
        self.program
            .builtins
            .hdi_process
            .is_some_and(|h| def == h || provides(self.program, def, h))
    }

    /// The member `name` of the instance `inst`, as the solved board settles it.
    fn settled(&self, inst: InstId, name: &str) -> Option<Settled> {
        let tree = &self.resolved.elaborated.board;
        let i = tree.inst(inst);
        let m = self
            .program
            .def(i.def)
            .members
            .iter()
            .position(|m| m.name == name)?;
        match i.members.get(m)? {
            Slotted::Value(slot) => Some(self.resolved.settled(self.program, *slot)),
            _ => None,
        }
    }

    /// The instance a member of `inst` is (`.stackup`).
    fn inst(&self, inst: InstId, name: &str) -> Option<InstId> {
        let tree = &self.resolved.elaborated.board;
        let i = tree.inst(inst);
        let m = self
            .program
            .def(i.def)
            .members
            .iter()
            .position(|m| m.name == name)?;
        match i.members.get(m)? {
            Slotted::Inst(child) => Some(*child),
            _ => None,
        }
    }

    /// A member's path as a message writes it: `.stackup.layers` for the stackup's.
    fn path(&self, inst: InstId, name: &str) -> String {
        let tree = &self.resolved.elaborated.board;
        let stackup = matches!(
            tree.inst(inst).parent,
            Some((parent, _)) if self.inst(parent, "stackup") == Some(inst)
        );
        if stackup {
            format!(".stackup.{name}")
        } else {
            format!(".{name}")
        }
    }

    fn not_stated(&mut self, inst: InstId, name: &str) {
        let path = self.path(inst, name);
        self.errors.push(Diagnostic::error(
            NOT_STATED,
            self.at,
            format!("{} states no `{path}`", self.name),
        ));
    }

    fn not_one(&mut self, inst: InstId, name: &str, shown: &str) {
        let path = self.path(inst, name);
        self.errors.push(Diagnostic::error(
            NOT_ONE,
            self.at,
            format!(
                "`.process{path}` is {shown}, and a board's process needs one: choose one, as `.process{path} &= ...`"
            ),
        ));
    }

    /// A quantity's two ends in base units, when it is stated.
    fn ends(&self, inst: InstId, name: &str) -> Option<(f64, f64)> {
        match self.settled(inst, name)? {
            Settled::Num(b) if b.outer.lo.is_finite() || b.outer.hi.is_finite() => {
                Some((b.outer.lo, b.outer.hi))
            }
            _ => None,
        }
    }

    /// A required quantity at `end`, in base units: 0 and an error when it is not stated or
    /// has no value at that end.
    fn base(&mut self, inst: InstId, name: &str, end: End) -> f64 {
        match self.ends(inst, name).and_then(|e| end.of(e)) {
            Some(x) => x,
            None => {
                self.not_stated(inst, name);
                0.0
            }
        }
    }

    fn mm(&mut self, inst: InstId, name: &str, end: End) -> f64 {
        round_mm(self.base(inst, name, end) * 1000.0)
    }

    fn number(&mut self, inst: InstId, name: &str, end: End) -> f64 {
        self.base(inst, name, end)
    }

    /// An optional quantity at `end`, in base units, `None` when it is not given.
    fn given_number(&self, inst: InstId, name: &str, end: End) -> Option<f64> {
        self.ends(inst, name).and_then(|e| end.of(e))
    }

    fn given_mm(&self, inst: InstId, name: &str, end: End) -> Option<f64> {
        self.given_number(inst, name, end)
            .map(|x| round_mm(x * 1000.0))
    }

    /// A threshold with a figure in Rust: `None` when it is that figure.
    fn threshold(&mut self, inst: InstId, name: &str, figure: f64) -> Option<f64> {
        let mm = self.mm(inst, name, End::One);
        (mm != figure).then_some(mm)
    }

    /// A choice's two ends (`.stackup.thickness`), in base units.
    fn range(&mut self, inst: InstId, name: &str) -> Option<(f64, f64)> {
        match self.ends(inst, name) {
            Some((lo, hi)) if lo.is_finite() && hi.is_finite() => Some((lo, hi)),
            _ => {
                self.not_stated(inst, name);
                None
            }
        }
    }

    fn text(&self, inst: InstId, name: &str) -> Option<String> {
        self.settled(inst, name)?.text().map(str::to_string)
    }

    fn bool(&self, inst: InstId, name: &str) -> Option<bool> {
        self.settled(inst, name)?.bool()
    }

    /// A variant's enum and its name: an error when it is several, and when it is not stated
    /// and `required`.
    fn variant(&mut self, inst: InstId, name: &str, required: bool) -> Option<(&str, &str)> {
        let settled = self.settled(inst, name);
        match settled {
            Some(Settled::Variant(e, v)) => {
                let e = self.program.enum_(e);
                Some((e.name.as_str(), e.variants[v.index()].name.as_str()))
            }
            Some(Settled::Either) => {
                self.not_one(inst, name, "several variants");
                None
            }
            _ => {
                if required {
                    self.not_stated(inst, name);
                }
                None
            }
        }
    }
}

/// Which end of a range a member's kind reads (P9 3.1).
#[derive(Clone, Copy)]
enum End {
    /// A lower limit, or a guideline written as one.
    Low,
    /// An upper limit.
    High,
    /// An offer, a fact or a threshold: its one value. A range left wider is read at its low
    /// end, as a lower limit.
    One,
}

impl End {
    fn of(self, (lo, hi): (f64, f64)) -> Option<f64> {
        let x = match self {
            End::Low | End::One => lo,
            End::High => hi,
        };
        x.is_finite().then_some(x)
    }
}

/// A length in millimetres rounded to a nanometre, as the design stage rounds one.
fn round_mm(mm: f64) -> f64 {
    (mm * 1e6).round() / 1e6
}

/// The house's word for a `Finish` variant (P9 5), which today's files write.
fn finish_word((_, variant): (&str, &str)) -> String {
    match variant {
        "HaslLeaded" => "HASL leaded",
        "HaslLeadFree" => "HASL lead-free",
        "Enig" => "ENIG",
        "Enepig" => "ENEPIG",
        "Osp" => "OSP",
        "ImmersionSilver" => "Immersion silver",
        "ImmersionTin" => "Immersion tin",
        "HardGold" => "Hard gold",
        other => other,
    }
    .to_string()
}
