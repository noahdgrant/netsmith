//! The layout file: where a person or a placer put things, kept apart from the source
//! (ADR 0020 item 7, ADR 0030 section f; the physical spec's P4).
//!
//! `<stem>.pcb.toml` sits beside the top-level `.nsm` file. It is optional, never needed to
//! build, and written by the layout commands, the editor and the KiCad import, not by the
//! language: the source holds no geometry. One table for each board of the file, keyed by the
//! board's name; inside it, the parts are keyed by their path in the design
//! (`stage.output_cap`), which a renumbered reference designator does not change. A board of a
//! system defined in another file has its table in the layout file beside that file (issue
//! #1327, `netsmith_fabricate::layout::board_file`).
//!
//! ```toml
//! version = 2
//!
//! [RegulatorExample]
//! seed = 3                  # the arrangement of the parts that have no entry; absent is 0
//!
//! [RegulatorExample.parts."stage.output_cap"]
//! at = [31.5, 22.0]         # mm from the outline's top left corner, y down
//! turn = 90.0               # degrees, counterclockwise on screen; absent is 0
//! side = "bottom"           # "top" or "bottom"; absent is "top"
//! lock = true               # the placer leaves it where it is; absent is false
//! label = { side = "below" }  # or { at = [dx, dy], turn = 90.0 }: the designator's text
//!
//! [RegulatorExample.keepouts.antenna]   # a keepout or cutout that states no `.x`, `.y`
//! at = [40.0, 0.0]
//!
//! [RegulatorExample.cutouts.slot]
//! at = [5.0, 4.0]
//! ```
//!
//! **Versions.** [`Layout::to_text`] writes version 2, its places to the nanometre and its turns
//! to the millionth of a degree ([`file_mm`], [`file_turn`]), the precision of a pose, so what
//! is read back is exactly what was written. [`Layout::parse`] reads version 2 and version 1,
//! whose keys were `rotation` (now `turn`), `text` and a `designator` table (now one `label`),
//! and `source`, which version 2 keeps only as `source = "import"` ([`IMPORT_SOURCE`]): the
//! other values said who wrote an entry and changed nothing. A file a tool writes again is
//! written as version 2; one whose layout it does not change keeps its text, version 1 or 2
//! ([`Layout::to_text_over`]).
//!
//! A keepout entry gives only `at`: it places a keepout whose physical file states its size and
//! not its place. A keepout of its own, which an earlier editor drew here whole (a `size`, and
//! `layers`, `tracks`, `vias`, `copper`, `parts`), is a requirement and goes in the physical
//! file (ADR 0048 decision 6; the editor writes the keepouts it draws there, issue #809). Such
//! an entry is an error, with no grace period (ADR 0001, issue #812), whose message gives the
//! `Keepout` to write there ([`keepout_declaration`]).
//!
//! **What the file holds, and what it does not** (ADR 0030). The file is tier 3 of three: the
//! decisions of this design (where a person put a part, a lock, a keepout the editor drew).
//! What the circuit implies is derived by the placer (tier 1), and a datasheet's fact about a
//! part belongs in the part with its source (tier 2, the `layout` block). A requirement the
//! case states goes to the physical file (ADR 0048), not here. Waivers, overrides of a
//! constraint and per-module seeds were sketched in ADR 0030; of them only the waiver of a
//! `layout` block's guideline is read (issue #994), and any other unknown key is an error:
//!
//! ```toml
//! [RegulatorExample.waive."reg.ic.input_cap"]
//! reason = "the input capacitor sits on the bottom, under the pin, with two vias"
//! ```
//!
//! A waiver names the part's path and the guideline's name; one for a guideline the board does
//! not have, or with no reason, is an error.
//!
//! The same table waives a finding of the design rules check that is a part's own footprint's
//! (issue #1196: two pads of one part nearer than the process asks, as the maker drew them),
//! under the part's path and the rule's name, with the source that says the land pattern is
//! right, and the pads (or the place, `at`, in mm from the outline's corner) of the finding:
//!
//! ```toml
//! [RegulatorExample.waive."reg.ic.pad_to_pad"]
//! reason = "the maker's land pattern: pads 0.1448 mm apart, under the 0.15 mm the process asks"
//! source = "maker's datasheet, Recommended land pattern, p.12"
//! pads = ["2", "3"]
//! ```
//!
//! A key whose name is not a guideline of the part and is a rule of the check
//! (`netsmith_geom::DrcRule`) is such a waiver; it needs a reason, a source and its pads or place,
//! and the pads are the part's. [`apply_layout`] puts it on the board ([`Placed::drc_waivers`](crate::stage::Placed::drc_waivers)),
//! and the check (`netsmith_geom`'s `waivers.rs`) moves the findings it covers to the waived ones,
//! and reports one that covers none. The routes ADR 0030 sketched are a file of their own beside this
//! one, the routes file `<stem>.routes.toml` ([`crate::Routes`], issue #599), which whatever
//! reads this file reads too. Regenerating one module (`netsmith layout regenerate`, issue #825)
//! writes the entries of the parts it placed again.
//!
//! [`apply_layout`] is the one place a layout reaches a board. A part with no entry stays
//! where the placer put it. An entry for a part the board does not have, and a table for a
//! board the source does not have, are read past with a note (P4 4.3, [`Layout::drop_stale_parts`],
//! [`Layout::drop_stale_boards`]); a renamed part whose match is certain takes its old entry
//! ([`Layout::carry_renames`]). An entry for a keepout or cutout that the board does not have
//! is an error that names it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use netsmith_core::Design;

use crate::board::{BoardKeepout, LayerId, PartAt, ReferenceSide, Side};
use crate::geometry::{Pt, Rect};
use crate::placement::{CarriedZone, FaceKeepout, Fixed, HeightZone, ORIGIN, PlaceOptions};

mod stale;
mod v2;

pub use stale::{PartFacts, PartsRecord, part_facts, rename_in_text};

/// The version of the file format this writes. It reads this and [`VERSION_1`].
pub(crate) const VERSION: u32 = 2;

/// The first version of the file, which this still reads (`rotation`, `text`, `designator`,
/// `source`).
const VERSION_1: u32 = 1;

/// A length in mm as the layout file writes it: to the nanometre, the precision of a pose, so
/// that reading it back gives the same pose (P4 4.1.3). A -0 is 0.
pub fn file_mm(v: f64) -> f64 {
    (v * 1e6).round() / 1e6 + 0.0
}

/// A turn in degrees as the layout file writes it: to the millionth of a degree, the precision
/// of a pose. A -0 is 0.
pub fn file_turn(v: f64) -> f64 {
    (v * 1e6).round() / 1e6 + 0.0
}

/// Which face of the board a part is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    #[default]
    Top,
    Bottom,
}

/// Which side of a part its reference text is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSide {
    #[default]
    Above,
    Below,
    Left,
    Right,
}

impl From<TextSide> for ReferenceSide {
    fn from(t: TextSide) -> Self {
        match t {
            TextSide::Above => ReferenceSide::Above,
            TextSide::Below => ReferenceSide::Below,
            TextSide::Left => ReferenceSide::Left,
            TextSide::Right => ReferenceSide::Right,
        }
    }
}

impl From<ReferenceSide> for TextSide {
    fn from(t: ReferenceSide) -> Self {
        match t {
            ReferenceSide::Above => TextSide::Above,
            ReferenceSide::Below => TextSide::Below,
            ReferenceSide::Left => TextSide::Left,
            ReferenceSide::Right => TextSide::Right,
        }
    }
}

/// Where one part is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartPlace {
    /// The footprint's origin, in mm from the outline's top left corner, y down.
    pub at: [f64; 2],
    /// Degrees, counterclockwise on screen: `turn` in version 2, `rotation` in version 1.
    #[serde(default, rename = "rotation")]
    pub turn: f64,
    #[serde(default)]
    pub side: Face,
    /// Which side of the part its reference designator is written on, when the entry says
    /// (`label = { side = "left" }`). With none, the placer chooses the side from what lies
    /// round the part (P4 4.5.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextSide>,
    /// Where its designator text is, when the entry says (issue #1506): `text` is then not
    /// read. With none, the text is on its `text` side, or on another side when that one would
    /// put it nearer the board edge than the silk to edge space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designator: Option<DesignatorEntry>,
    /// `label = { hidden = true }` (P4 4.5.1): no designator text is printed, and none takes
    /// room. Version 1 has no such key.
    #[serde(skip)]
    pub hidden: bool,
    /// The placer leaves a locked part where it is.
    #[serde(default)]
    pub lock: bool,
    /// `import` ([`IMPORT_SOURCE`]) when `netsmith routes import` wrote the entry: two parts
    /// placed by an import may share courtyard area. Version 1 also said `hand`, `auto` and
    /// `regen`, which changed nothing and are not kept when the file is read; a writer may set
    /// one, and it is not written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// The `designator` table of a part's entry (issue #1506): the centre of the designator's text
/// as an offset from the footprint's origin, in mm on the board (x right, y down, the frame of
/// `at`), and the turn of the text in degrees, counterclockwise on screen (0 is upright). A turn
/// of the part moves neither: they are the board's.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignatorEntry {
    pub at: [f64; 2],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl From<DesignatorEntry> for crate::board::DesignatorPlace {
    fn from(d: DesignatorEntry) -> Self {
        Self {
            at: Pt::new(d.at[0], d.at[1]),
            turn: d.turn,
        }
    }
}

impl From<crate::board::DesignatorPlace> for DesignatorEntry {
    fn from(d: crate::board::DesignatorPlace) -> Self {
        Self {
            at: [d.at.x, d.at.y],
            turn: d.turn,
        }
    }
}

/// The `source` of an entry that `netsmith routes import` wrote: the part stands where a KiCad
/// board has it. Two such parts may share courtyard area ([`Placed::imported`](crate::stage::Placed::imported)).
pub const IMPORT_SOURCE: &str = "import";

impl PartPlace {
    /// Whether the entry puts the part where an imported KiCad board has it.
    pub fn is_imported(&self) -> bool {
        self.source.as_deref() == Some(IMPORT_SOURCE)
    }

    /// Whether the entry says where the designator's text goes (a side, a place, or hidden):
    /// with none, the placer chooses its side (P4 4.5.2).
    pub fn has_label(&self) -> bool {
        self.text.is_some() || self.designator.is_some() || self.hidden
    }
}

/// Where a keepout or a cutout is, when its source does not say.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapePlace {
    /// The corner nearest the outline's top left corner, in mm from it.
    pub at: [f64; 2],
}

/// A keepout's entry: the place of one the physical file leaves to the layout file. The other
/// fields are of a keepout stated whole, which the layout file no longer holds: they are read
/// so that [`apply_layout`] can say where the keepout goes, and the editor describes a keepout
/// it draws in the physical file with them ([`keepout_declaration`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepoutPlace {
    /// The corner nearest the outline's top left corner, in mm from it.
    pub at: [f64; 2],
    /// Width and height; only a keepout stated whole has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    /// `all` or layer names separated by commas; only a keepout stated whole has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<String>,
    /// What it forbids, `forbid` or `allow`; a field left out forbids. Only a keepout stated
    /// whole has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracks: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copper: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<String>,
}

impl KeepoutPlace {
    /// The entry that only places a keepout the source sizes.
    pub fn at(x: f64, y: f64) -> Self {
        Self {
            at: [x, y],
            size: None,
            layers: None,
            tracks: None,
            vias: None,
            copper: None,
            parts: None,
        }
    }

    /// The fields beyond `at` that the entry gives, which only a keepout stated whole has.
    fn whole_fields(&self) -> Vec<&'static str> {
        [
            ("size", self.size.is_some()),
            ("layers", self.layers.is_some()),
            ("tracks", self.tracks.is_some()),
            ("vias", self.vias.is_some()),
            ("copper", self.copper.is_some()),
            ("parts", self.parts.is_some()),
        ]
        .into_iter()
        .filter_map(|(field, given)| given.then_some(field))
        .collect()
    }
}

/// A length as a declaration of the physical file states it, to the nanometre: `2mm`,
/// `2.5mm`, `-1mm`.
fn length(v: f64) -> String {
    format!("{}mm", file_mm(v))
}

/// The `Keepout` member of a board's physical file that states the keepout `place` describes
/// whole, at column 0, one field to a line: no field says what a keepout says by default.
/// `place` has a `size`.
pub fn keepout_declaration(name: &str, place: &KeepoutPlace) -> String {
    let [width, height] = place.size.expect("a keepout stated whole has a size");
    let mut text = format!(
        ".{name}: Keepout {{\n    .x &= {}\n    .y &= {}\n    .width &= {}\n    .height &= {}\n",
        length(place.at[0]),
        length(place.at[1]),
        length(width),
        length(height)
    );
    if let Some(layers) = &place.layers {
        text.push_str(&format!("    .layers &= \"{layers}\"\n"));
    }
    for (field, word) in [
        ("tracks", &place.tracks),
        ("vias", &place.vias),
        ("copper", &place.copper),
        ("parts", &place.parts),
    ] {
        if let Some(word) = word {
            text.push_str(&format!("    .{field} &= \"{word}\"\n"));
        }
    }
    text.push_str("}\n");
    text
}

/// What the file holds for one board.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardLayout {
    /// Which arrangement the placer finds for the parts the file does not place: the same
    /// seed always gives the same one. Absent is 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, PartPlace>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keepouts: BTreeMap<String, KeepoutPlace>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cutouts: BTreeMap<String, ShapePlace>,
    /// The guidelines of the parts' `layout` blocks that this design does not meet, on purpose
    /// (ADR 0030: a waived constraint with its reason is a decision of the design), keyed by
    /// the part's path and the guideline's name: `"reg.ic.input_cap"`. `fab` reports a
    /// waived guideline as waived, with its reason, and never as a warning or an error.
    #[serde(default, rename = "waive", skip_serializing_if = "BTreeMap::is_empty")]
    pub waivers: BTreeMap<String, Waiver>,
}

/// Why a guideline of a part's `layout` block is not met on this board, or why a finding of the
/// design rules check of the part's own footprint is accepted ([`BoardLayout::waivers`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waiver {
    /// The reason, in a sentence: what this design does instead, and why it is enough.
    pub reason: String,
    /// The document that says so (a datasheet's land pattern, with its page): needed by a waiver
    /// of a design rule (issue #1196).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The pads of the part whose findings among themselves a waiver of a design rule covers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<String>,
    /// The place of the finding a waiver of a design rule covers, in mm from the outline's top
    /// left corner, as a part's `at` (within 0.1 mm), for a finding that names no pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
}

/// A waiver of a finding of the design rules check of a part's own footprint, as
/// [`apply_layout`] read it from [`BoardLayout::waivers`] (issue #1196).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleWaiver {
    /// The part's path in the design.
    pub part: String,
    /// The rule's name, as the check names it (`pad_to_pad`).
    pub rule: String,
    pub pads: Vec<String>,
    /// In mm from the outline's top left corner.
    pub at: Option<[f64; 2]>,
    pub reason: String,
    pub source: String,
}

impl BoardLayout {
    /// The reason the guideline `name` of the part at `part` is waived, if it is.
    pub fn waiver(&self, part: &str, name: &str) -> Option<&str> {
        self.waivers
            .get(&format!("{part}.{name}"))
            .map(|w| w.reason.as_str())
    }
}

/// The table of `table` that is named `name`.
fn child<'a, 'i>(
    table: &'a toml::de::DeTable<'i>,
    name: &str,
) -> Option<&'a toml::de::DeTable<'i>> {
    table
        .iter()
        .find(|(k, _)| k.get_ref().as_ref() == name)
        .and_then(|(_, v)| v.get_ref().as_table())
}

/// A layout file: a table for each board.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub boards: BTreeMap<String, BoardLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayoutError {
    /// The file is not TOML of this shape.
    Parse { file: String, message: String },
    /// The file is of a version this does not read.
    Version { file: String, found: String },
    /// Entries for things the board does not have.
    Stale {
        file: String,
        board: String,
        /// `keepout`, `cutout` or `guideline` (a waiver's). A part's entry and a board's table
        /// that are stale are notes ([`Layout::drop_stale_parts`], [`Layout::drop_stale_boards`]).
        what: &'static str,
        names: Vec<String>,
        /// What the board has, for the message.
        known: Vec<String>,
    },
    /// A position that is not a finite number.
    NotFinite { part: String },
    /// A keepout entry that is wrong in itself: what it says and why.
    BadKeepout {
        file: String,
        name: String,
        why: String,
    },
    /// A waiver of a guideline that gives no reason.
    EmptyReason { file: String, name: String },
    /// A waiver that is wrong in itself (issue #1196): a guideline's that names pads, a design
    /// rule's with no source or no pads and no place, or pads the part does not have.
    BadWaiver {
        file: String,
        name: String,
        why: String,
    },
    /// A keepout or cutout whose source states `.x` and `.y` and whose place the file gives
    /// as well: a thing has one place.
    Twice {
        file: String,
        what: &'static str,
        name: String,
    },
}

/// What to say of an entry that names a capacitor of a bank in the old way (`bulk#2`, the second
/// capacitor; `bulk`, the first). A bank's capacitors are `bulk[0]`, `bulk[1]`, counted from 0 as
/// the members of `N x Kind` are (issue #685). Empty when no name is of the old form.
fn bank_renames(names: &[String], known: &[String]) -> String {
    let now: Vec<String> = names
        .iter()
        .filter_map(|name| {
            let new = match name.rsplit_once('#') {
                Some((base, n)) if !base.is_empty() && !n.is_empty() => {
                    let k: usize = n.parse().ok().filter(|k| *k >= 1)?;
                    format!("{base}[{}]", k - 1)
                }
                _ => format!("{name}[0]"),
            };
            known
                .contains(&new)
                .then(|| format!("`{name}` is now `{new}`"))
        })
        .collect();
    if now.is_empty() {
        String::new()
    } else {
        format!(
            " (the capacitors of a bank are `name[0]`, `name[1]`, ...: {})",
            now.join(", ")
        )
    }
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse { file, message } => write!(f, "{file}: {message}"),
            Self::Version { file, found } => write!(
                f,
                "{file}: `version` is {found}, and this reads versions {VERSION_1} and {VERSION}"
            ),
            Self::Stale {
                file,
                board,
                what,
                names,
                known,
            } => {
                let list = |v: &[String]| {
                    v.iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                write!(
                    f,
                    "{file}: the board `{board}` has no {what} {} (its {what}s: {}); the layout is out of date, remove the entr{} or rename {}{}",
                    list(names),
                    if known.is_empty() {
                        "none".to_string()
                    } else {
                        list(known)
                    },
                    if names.len() == 1 { "y" } else { "ies" },
                    if names.len() == 1 { "it" } else { "them" },
                    if *what == "guideline" {
                        // Issue #1196.
                        "; a waiver of a finding of the design rules check names a part's path and the rule, `part.pad_to_pad`"
                    } else {
                        ""
                    },
                )
            }
            Self::Twice { file, what, name } => write!(
                f,
                "{file}: the {what} `{name}` states `.x` and `.y` in the source, and the file places it as well: say it in one place, so remove the entry or the two statements"
            ),
            Self::EmptyReason { file, name } => write!(
                f,
                "{file}: the waiver of the guideline `{name}` gives no reason: say in `reason = \"...\"` what the design does instead and why that is enough"
            ),
            Self::BadKeepout { file, name, why } => {
                write!(f, "{file}: the keepout `{name}` {why}")
            }
            Self::BadWaiver { file, name, why } => {
                write!(f, "{file}: the waiver `{name}` {why}")
            }
            Self::NotFinite { part } => write!(
                f,
                "the layout gives `{part}` a position that is not a number"
            ),
        }
    }
}

impl std::error::Error for LayoutError {}

impl Layout {
    /// Read a layout file's text, of version 2 or 1. `file` names it in messages.
    pub fn parse(text: &str, file: &str) -> Result<Layout, LayoutError> {
        let parse_error = |message: String| LayoutError::Parse {
            file: file.to_string(),
            message,
        };
        let mut table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| parse_error(e.message().to_string()))?;
        let version = match table.remove("version") {
            Some(toml::Value::Integer(v)) if v == i64::from(VERSION) => VERSION,
            Some(toml::Value::Integer(v)) if v == i64::from(VERSION_1) => VERSION_1,
            Some(other) => {
                return Err(LayoutError::Version {
                    file: file.to_string(),
                    found: other.to_string(),
                });
            }
            None => {
                return Err(parse_error(format!(
                    "it has no `version`; write `version = {VERSION}`"
                )));
            }
        };
        let mut boards = BTreeMap::new();
        for (name, value) in table {
            let bad_seed = value.get("seed").filter(
                |seed| !matches!(seed, toml::Value::Integer(n) if u32::try_from(*n).is_ok()),
            );
            if let Some(seed) = bad_seed {
                return Err(parse_error(format!(
                    "[{name}]: `seed` is {seed}, and must be a whole number from 0 to {}",
                    u32::MAX
                )));
            }
            let board: BoardLayout = if version == VERSION_1 {
                let mut board: BoardLayout = value.try_into().map_err(|e: toml::de::Error| {
                    parse_error(format!("[{name}]: {}", e.message()))
                })?;
                // Who wrote an entry changed nothing but an import's overlap, so only that is
                // kept.
                for place in board.parts.values_mut() {
                    if !place.is_imported() {
                        place.source = None;
                    }
                }
                board
            } else {
                let read: v2::Board = value
                    .try_into()
                    .map_err(|e: toml::de::Error| v2::error(text, file, &name, e.message()))?;
                read.into_layout(text, file, &name)?
            };
            boards.insert(name, board);
        }
        Ok(Layout { boards })
    }

    /// The file's text, of version 2: `version`, then a table for each board, in name order,
    /// so the same layout is always the same text. A key that says what is meant when it is
    /// left out is left out (a turn of 0, the top face, no lock, the text above the part).
    pub fn to_text(&self) -> String {
        let mut out = format!("version = {VERSION}\n");
        for (name, board) in &self.boards {
            out.push_str(&v2::board_text(name, board));
        }
        out
    }

    /// The file's text as [`Self::to_text`] has it, with the comments of `old`, the file as it
    /// is now, carried into it (issue #827; [`crate::layout_notes`] says where each goes). A
    /// file that already says this layout is returned as it is, byte for byte, and one that
    /// is not TOML is written as `to_text` has it.
    pub fn to_text_over(&self, old: &str) -> String {
        if matches!(Layout::parse(old, ""), Ok(read) if read == *self) {
            return old.to_string();
        }
        crate::layout_notes::carry(old, &self.to_text())
    }

    /// The line, counted from 1, where each part entry of the board `board` is written in the
    /// layout file's `text`, by the part's path: the line of its table's header, or of its key
    /// where the table is written in another way. A text that is not TOML gives none.
    pub fn part_lines(text: &str, board: &str) -> BTreeMap<String, usize> {
        let Ok(document) = toml::de::DeTable::parse(text) else {
            return BTreeMap::new();
        };
        let line_of = |offset: usize| text[..offset.min(text.len())].matches('\n').count() + 1;
        let Some(parts) = child(document.get_ref(), board).and_then(|board| child(board, "parts"))
        else {
            return BTreeMap::new();
        };
        parts
            .iter()
            .map(|(k, _)| (k.get_ref().to_string(), line_of(k.span().start)))
            .collect()
    }

    /// Where every part of a board is now, as a layout that [`apply_layout`] puts back, to the
    /// nanometre. A part already in `keep` stays as it is there (its lock, its label, an
    /// import's source), with the position the board has; a part with no entry there gets no
    /// label, so the placer chooses its side again round the same parts.
    pub fn capture(board: &crate::stage::Placed, keep: Option<&BoardLayout>) -> BoardLayout {
        let mut out = BoardLayout {
            seed: keep.and_then(|k| k.seed),
            waivers: keep.map(|k| k.waivers.clone()).unwrap_or_default(),
            ..BoardLayout::default()
        };
        for part in board.parts() {
            let at = part.pose.at_mm() - board.designed.outline.min;
            let old = keep.and_then(|k| k.parts.get(&part.path));
            out.parts.insert(
                part.path.clone(),
                PartPlace {
                    at: [file_mm(at.x), file_mm(at.y)],
                    turn: file_turn(part.pose.rotation()),
                    side: if part.pose.side == Side::Back {
                        Face::Bottom
                    } else {
                        Face::Top
                    },
                    // A label is kept as the entry had it; with none, the side stays the
                    // placer's to choose (P4 4.5.2), from the same neighbours.
                    text: old.and_then(|o| o.text),
                    designator: old.and_then(|o| o.designator),
                    hidden: old.is_some_and(|o| o.hidden),
                    lock: old.is_some_and(|o| o.lock),
                    source: old.and_then(|o| o.source.clone()),
                },
            );
        }
        for k in board.designed.keepouts.iter().filter(|k| k.part.is_none()) {
            if let Some(at) = k.at {
                out.keepouts.insert(
                    k.name.clone(),
                    KeepoutPlace::at(file_mm(at.x), file_mm(at.y)),
                );
            }
        }
        for c in &board.designed.cutouts {
            if let Some(at) = c.at {
                out.cutouts.insert(
                    c.name.clone(),
                    ShapePlace {
                        at: [file_mm(at.x), file_mm(at.y)],
                    },
                );
            }
        }
        out
    }
}

/// The faces of the board whose parts a keepout keeps out, from its `.layers` (`all`, or
/// layer names separated by commas): `(front, back)`. A part stands on a face, so a keepout
/// whose layers are all inner ones keeps out no part.
fn faces_of(layers: &[String]) -> (bool, bool) {
    let on = |name: &str| layers.iter().any(|l| l == name);
    (on("top"), on("bottom"))
}

/// The keepouts that forbid parts, wherever the source or the layout file puts them, with the
/// faces whose parts each keeps out: its name, its box and `(front, back)`. A keepout a part
/// carries moves with the part and is left out; so is one that keeps out no face.
fn forbidding(design: &Design, layout: Option<&Layout>) -> Vec<(String, Rect, (bool, bool))> {
    let entries = layout.and_then(|l| l.boards.get(&design.name));
    let rect = |at: (f64, f64), size: (f64, f64)| {
        let min = ORIGIN + Pt::new(at.0, at.1);
        Rect::new(min, Pt::new(min.x + size.0, min.y + size.1))
    };
    let mut found: Vec<(String, Rect, (bool, bool))> = design
        .features
        .keepouts
        .iter()
        .filter(|k| k.part.is_none() && k.parts)
        .filter_map(|k| {
            let at = k.at.or_else(|| {
                let p = entries?.keepouts.get(&k.name)?;
                Some((p.at[0], p.at[1]))
            })?;
            Some((k.name.clone(), rect(at, k.size), faces_of(&k.layers)))
        })
        .collect();
    found.retain(|(_, _, (front, back))| *front || *back);
    found
}

/// The boxes the placer keeps the rows of parts clear of: every cutout and every keepout that
/// forbids parts on both faces, wherever the source or the layout file puts it (the source
/// wins; a layout entry for one the source places is an error that [`apply_layout`]
/// reports). A keepout a part carries moves with the part and is left out. One that forbids
/// parts on a single face is in [`face_keepouts`].
pub(crate) fn clear_of(design: &Design, layout: Option<&Layout>) -> Vec<Rect> {
    let both = forbidding(design, layout)
        .into_iter()
        .filter(|(_, _, (front, back))| *front && *back)
        .map(|(_, rect, _)| rect);
    cutouts_of(design, layout).into_iter().chain(both).collect()
}

/// The keepouts that forbid parts on one face of the board only (`.layers &= "bottom"`,
/// issue #767), wherever the source or the layout file puts them, for the placer.
pub(crate) fn face_keepouts(design: &Design, layout: Option<&Layout>) -> Vec<FaceKeepout> {
    forbidding(design, layout)
        .into_iter()
        .filter(|(_, _, (front, back))| front != back)
        .map(|(name, rect, (front, back))| FaceKeepout {
            name,
            rect,
            front,
            back,
        })
        .collect()
}

/// The areas that limit how tall a part may stand (a keepout with a `max_height`), wherever
/// the source or the layout file puts them, in the placer's coordinates. A keepout a part
/// carries moves with the part and is left out, as in [`clear_of`]: the placement check
/// still measures it.
pub(crate) fn height_zones(design: &Design, layout: Option<&Layout>) -> Vec<HeightZone> {
    let entries = layout.and_then(|l| l.boards.get(&design.name));
    design
        .features
        .keepouts
        .iter()
        .filter(|k| k.part.is_none())
        .filter_map(|k| {
            let limit = k.max_height?;
            let at = k.at.or_else(|| {
                let p = entries?.keepouts.get(&k.name)?;
                Some((p.at[0], p.at[1]))
            })?;
            let min = ORIGIN + Pt::new(at.0, at.1);
            let on = |layer: &str| k.layers.iter().any(|l| l == layer);
            Some(HeightZone {
                name: k.name.clone(),
                rect: Rect::new(min, Pt::new(min.x + k.size.0, min.y + k.size.1)),
                front: on("top"),
                back: on("bottom"),
                limit,
            })
        })
        .collect()
}

/// The keepouts that parts carry, each in its part's own frame: they move and turn with the
/// part, so the placer keeps the other parts out of them where the part is (ADR 0045
/// section 11). One that has no `at` has no place and is left out (the check names it).
pub(crate) fn carried_zones(design: &Design) -> Vec<CarriedZone> {
    design
        .features
        .keepouts
        .iter()
        .filter_map(|k| {
            let part = k.part.clone()?;
            let at = k.at?;
            let on = |layer: &str| k.layers.iter().any(|l| l == layer);
            Some(CarriedZone {
                name: k.name.clone(),
                part,
                local: Rect::new(
                    Pt::new(at.0, at.1),
                    Pt::new(at.0 + k.size.0, at.1 + k.size.1),
                ),
                parts: k.parts,
                front: on("top"),
                back: on("bottom"),
                limit: k.max_height,
                on_carrier_face: k.on_carrier_face,
            })
        })
        .collect()
}

/// The part of a polygon outline's box that is outside the polygon, as boxes with the sides of
/// the box each piece of it touches (`PlaceOptions::outside`).
fn outside_of(design: &Design) -> Vec<(Rect, crate::Edges)> {
    design
        .features
        .outline
        .as_ref()
        .and_then(|o| crate::polygon::of_outline(o).ok().flatten())
        .map(|p| p.translated(ORIGIN).outside_pieces())
        .unwrap_or_default()
        .into_iter()
        .flat_map(|(boxes, sides)| boxes.into_iter().map(move |b| (b, sides)))
        .collect()
}

/// The boxes of the cutouts that have a place, wherever the source or the layout file puts
/// them: the part of [`clear_of`] to which a pad keeps the process's distance from copper to
/// an edge as well as the courtyards keeping out. The part of a polygon outline's box that
/// is outside the polygon (issue #57) is among them: board edge, as a cutout's is.
pub(crate) fn cutouts_of(design: &Design, layout: Option<&Layout>) -> Vec<Rect> {
    let entries = layout.and_then(|l| l.boards.get(&design.name));
    let outside = design
        .features
        .outline
        .as_ref()
        .and_then(|o| crate::polygon::of_outline(o).ok().flatten())
        .map(|p| p.translated(ORIGIN).outside_boxes())
        .unwrap_or_default();
    design
        .features
        .cutouts
        .iter()
        .filter_map(|c| {
            let at = c.at.or_else(|| {
                let p = entries?.cutouts.get(&c.name)?;
                Some((p.at[0], p.at[1]))
            })?;
            let min = ORIGIN + Pt::new(at.0, at.1);
            Some(Rect::new(min, Pt::new(min.x + c.size.0, min.y + c.size.1)))
        })
        .chain(outside)
        .collect()
}

/// Whether a `tracks`, `vias`, `copper` or `parts` field forbids: it does unless it says
/// `allow`.
fn forbids(word: Option<&str>) -> Result<bool, String> {
    match word {
        None | Some("forbid") => Ok(true),
        Some("allow") => Ok(false),
        Some(other) => Err(format!("is \"{other}\"; say \"forbid\" or \"allow\"")),
    }
}

/// What the placer is told by the design and the layout file: the face of every part the
/// layout puts on one, the parts it locks (placed round), the designators it hides, its seed, and the boxes to keep clear of. The size comes from the
/// design's outline, which the board reads itself. The layout's positions are put on the board
/// afterwards by [`apply_layout`] as well, with the labels.
pub fn place_options(design: &Design, layout: Option<&Layout>) -> PlaceOptions {
    let mut options = PlaceOptions {
        keepouts: clear_of(design, layout),
        face_keepouts: face_keepouts(design, layout),
        cutouts: cutouts_of(design, layout),
        outside: outside_of(design),
        height_zones: height_zones(design, layout),
        carried: carried_zones(design),
        ..PlaceOptions::default()
    };
    if let Some(entries) = layout.and_then(|l| l.boards.get(&design.name)) {
        options.seed = u64::from(entries.seed.unwrap_or(0));
        for part in &design.parts {
            if let Some(place) = entries.parts.get(&part.path) {
                let side = match place.side {
                    Face::Top => Side::Front,
                    Face::Bottom => Side::Back,
                };
                options.sides.insert(part.refdes.clone(), side);
                // A part moved by hand is put where it was moved afterwards, and the
                // findings say what it overlaps; only a locked part is placed round. That every
                // entry is an obstacle (P4 4.2.1) waits for the placed-board cache (P5 §4),
                // without which the parts with no entry would move at every move of another.
                if place.lock && place.is_imported() {
                    options.imported.insert(part.refdes.clone());
                }
                if place.hidden {
                    options.hidden.insert(part.refdes.clone());
                }
                if place.lock {
                    options.fixed.insert(
                        part.refdes.clone(),
                        Fixed {
                            at: Pt::new(place.at[0], place.at[1]),
                            rotation: place.turn,
                            side,
                            text: place.text.map(Into::into),
                            designator: place.designator.map(Into::into),
                        },
                    );
                }
            }
        }
    }
    options
}

/// The copper layers of a board by name, top first: `top`, `inner1`..., `bottom`.
pub fn copper_layers(board: &crate::stage::Designed) -> Vec<String> {
    board
        .copper_layers()
        .into_iter()
        .map(|l| l.word().to_string())
        .collect()
}

/// Why a keepout the editor draws is wrong, if it is, in the words of a mistake after its name
/// (``the keepout `k` has the size 0 by 3 mm; ...``). The editor checks a keepout it draws with
/// this before it writes it to the physical file. `layers` are the board's copper layers.
pub fn check_drawn_keepout(
    name: &str,
    place: &KeepoutPlace,
    layers: &[String],
) -> Result<(), String> {
    if place.size.is_none() {
        return Err(format!("the keepout `{name}` has no size"));
    }
    drawn_keepout(name, place, layers)
        .map(|_| ())
        .map_err(|why| format!("the keepout `{name}` {why}"))
}

/// The keepout a drawn one makes, or why it is wrong. `layers` are the board's.
fn drawn_keepout(
    name: &str,
    place: &KeepoutPlace,
    layers: &[String],
) -> Result<BoardKeepout, String> {
    let size = place.size.expect("a drawn keepout has a size");
    if !place.at.iter().chain(&size).all(|v| v.is_finite()) {
        return Err("has a position or size that is not a number".to_string());
    }
    if size[0] <= 0.0 || size[1] <= 0.0 {
        return Err(format!(
            "has the size {} by {} mm; a keepout is wider and higher than nothing",
            size[0], size[1]
        ));
    }
    let word = |field: &str, value: &Option<String>| {
        forbids(value.as_deref()).map_err(|why| format!("has `{field}` that {why}"))
    };
    let (tracks, vias, copper, parts) = (
        word("tracks", &place.tracks)?,
        word("vias", &place.vias)?,
        word("copper", &place.copper)?,
        word("parts", &place.parts)?,
    );
    if !(tracks || vias || copper || parts) {
        return Err(
            "forbids nothing: forbid at least one of tracks, vias, copper and parts".into(),
        );
    }
    let listed = place.layers.as_deref().unwrap_or("all");
    let chosen: Vec<String> = if listed.trim() == "all" {
        layers.to_vec()
    } else {
        let mut chosen = Vec::new();
        for word in listed.split(',').map(str::trim) {
            if !layers.iter().any(|l| l == word) {
                return Err(format!(
                    "names the layer \"{word}\", and this {}-layer board has {}",
                    layers.len(),
                    layers
                        .iter()
                        .map(|l| format!("\"{l}\""))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if !chosen.iter().any(|c| c == word) {
                chosen.push(word.to_string());
            }
        }
        chosen.sort_by_key(|c| layers.iter().position(|l| l == c));
        chosen
    };
    Ok(BoardKeepout {
        name: name.to_string(),
        part: None,
        at: Some(Pt::new(place.at[0], place.at[1])),
        size: (size[0], size[1]),
        // Each is one of `layers`, the board's own.
        layers: chosen.iter().filter_map(|w| LayerId::of_word(w)).collect(),
        tracks,
        vias,
        copper,
        parts,
        max_height: None,
        on_carrier_face: false,
        polygon: None,
    })
}

/// The part's path and the design rule of a waiver's key (`reg.ic.pad_to_pad`), when the key
/// waives a finding of the design rules check (issue #1196): its part is one of `parts`, its name
/// is a rule of the check, and it is not a guideline of the part, whose waiver it is then.
fn rule_waiver_of<'k>(
    key: &'k str,
    parts: &[String],
    guidelines: &[String],
) -> Option<(&'k str, netsmith_geom::DrcRule)> {
    let (part, name) = key.rsplit_once('.')?;
    if guidelines.iter().any(|g| g == key) || !parts.iter().any(|p| p == part) {
        return None;
    }
    Some((part, netsmith_geom::DrcRule::from_id(name)?))
}

/// Put a layout on a board: each part with an entry takes its place, and each keepout and
/// cutout that the source gives no position takes the file's. The board's own table is
/// `layout.boards[board.name]`; a layout with none changes nothing.
///
/// An entry for a part the board does not have is read past (P4 4.3.1): the build says it as a
/// note ([`Layout::drop_stale_parts`]). Nothing is changed if an entry is wrong: a keepout or
/// cutout that the board does not have, or a position that is not a number. `file` names the
/// layout file in the messages.
pub fn apply_layout(
    board: &mut crate::stage::Placed,
    layout: &Layout,
    file: &str,
) -> Result<(), LayoutError> {
    let Some(entries) = layout.boards.get(&board.designed.name) else {
        return Ok(());
    };
    let bad_keepout = |name: &str, why: &str| LayoutError::BadKeepout {
        file: file.to_string(),
        name: name.to_string(),
        why: why.to_string(),
    };
    let stale = |what: &'static str, names: Vec<String>, known: Vec<String>| {
        (!names.is_empty()).then(|| LayoutError::Stale {
            file: file.to_string(),
            board: board.designed.name.clone(),
            what,
            names,
            known,
        })
    };
    let missing = |keys: Vec<&String>, have: Vec<String>| -> Vec<String> {
        keys.into_iter()
            .filter(|k| !have.contains(k))
            .cloned()
            .collect()
    };
    let parts: Vec<String> = board.parts().map(|p| p.path.clone()).collect();
    let keepouts: Vec<String> = board
        .designed
        .keepouts
        .iter()
        .filter(|k| k.part.is_none())
        .map(|k| k.name.clone())
        .collect();
    let cutouts: Vec<String> = board
        .designed
        .cutouts
        .iter()
        .map(|c| c.name.clone())
        .collect();
    let guidelines: Vec<String> = board
        .parts()
        .flat_map(|p| {
            p.part
                .layout
                .iter()
                .map(move |g| format!("{}.{}", p.path, g.rule.name))
        })
        .collect();
    // A keepout stated whole is a requirement, and the layout file holds none (ADR 0048
    // decision 6, issue #812): the entry is refused with the member to write in the physical
    // file, before what it names is looked for.
    for (name, place) in &entries.keepouts {
        let fields = place.whole_fields();
        if fields.is_empty() {
            continue;
        }
        let physical = file.strip_suffix(".pcb.toml").map_or_else(
            || "the board's physical file".to_string(),
            |stem| format!("`{stem}.physical.nsm`"),
        );
        let why = if place.size.is_some() {
            // On one line, its fields separated by `;`.
            let declaration = keepout_declaration(name, place);
            let lines: Vec<&str> = declaration.trim_end().lines().collect();
            let fields: Vec<&str> = lines[1..lines.len() - 1].iter().map(|l| l.trim()).collect();
            let declaration = format!("{} {} }}", lines[0], fields.join("; "));
            format!(
                "is stated whole here (it gives `size`): a keepout of its own is a requirement, and it goes in the physical file (ADR 0048). Remove the entry and write `{declaration}` in `physical for {} {{ }}` of {physical}",
                board.designed.name
            )
        } else {
            format!(
                "gives `{}`: what a keepout forbids and its layers are stated in {physical}, and its entry here gives only `at`",
                fields.join("`, `")
            )
        };
        return Err(bad_keepout(name, &why));
    }
    let placed_keepouts: Vec<&String> = entries.keepouts.keys().collect();
    let errors = [
        stale(
            "keepout",
            missing(placed_keepouts.clone(), keepouts.clone()),
            keepouts,
        ),
        stale(
            "cutout",
            missing(entries.cutouts.keys().collect(), cutouts.clone()),
            cutouts,
        ),
        stale(
            "guideline",
            missing(
                entries
                    .waivers
                    .keys()
                    .filter(|k| rule_waiver_of(k, &parts, &guidelines).is_none())
                    .collect(),
                guidelines.clone(),
            ),
            guidelines.clone(),
        ),
    ];
    if let Some((name, _)) = entries
        .waivers
        .iter()
        .find(|(_, w)| w.reason.trim().is_empty())
    {
        return Err(LayoutError::EmptyReason {
            file: file.to_string(),
            name: name.clone(),
        });
    }
    if let Some(error) = errors.into_iter().flatten().next() {
        return Err(error);
    }
    let mut drc_waivers = Vec::new();
    for (name, waiver) in &entries.waivers {
        let bad = |why: String| LayoutError::BadWaiver {
            file: file.to_string(),
            name: name.clone(),
            why,
        };
        let Some((part, rule)) = rule_waiver_of(name, &parts, &guidelines) else {
            if !waiver.pads.is_empty() || waiver.at.is_some() {
                return Err(bad(
                    "is of a guideline of the part's `layout` block, and gives `pads` or `at`, which only a waiver of a design rule gives: remove them".to_string(),
                ));
            }
            continue;
        };
        if !rule.may_be_waived() {
            return Err(bad(format!(
                "names the rule `{}`, which no waiver covers{}",
                rule.id(),
                if rule == netsmith_geom::DrcRule::Constraint {
                    ": a requirement of the physical file is met, changed there, or made a warning with `constraints = \"warn\"`"
                } else {
                    ""
                }
            )));
        }
        let source = waiver.source.as_deref().map(str::trim).unwrap_or("");
        if source.is_empty() {
            return Err(bad(format!(
                "waives the design rule `{}` and gives no source: say in `source = \"...\"` which document shows the footprint is right for the part (a datasheet's land pattern, with its page)",
                rule.id()
            )));
        }
        if waiver.pads.is_empty() && waiver.at.is_none() {
            return Err(bad(format!(
                "waives the design rule `{}` and names no finding: give the part's pads it is between, `pads = [\"1\", \"2\"]`, or its place, `at = [x, y]` in mm from the outline's corner",
                rule.id()
            )));
        }
        if waiver
            .at
            .is_some_and(|at| !at.iter().all(|v| v.is_finite()))
        {
            return Err(LayoutError::NotFinite { part: name.clone() });
        }
        let placed = board
            .parts()
            .find(|p| p.path == part)
            .expect("a waiver's part is one of the board's");
        let known: Vec<&str> = placed
            .footprint
            .pads
            .iter()
            .map(|p| p.number.as_str())
            .collect();
        let unknown: Vec<&str> = waiver
            .pads
            .iter()
            .map(String::as_str)
            .filter(|p| !known.contains(p))
            .collect();
        if !unknown.is_empty() {
            let mut pads = known.clone();
            pads.dedup();
            return Err(bad(format!(
                "names the pad{} {} of `{part}` ({}, {}), which has the pads {}",
                if unknown.len() == 1 { "" } else { "s" },
                unknown.join(", "),
                placed.refdes,
                placed.footprint.name,
                pads.join(", ")
            )));
        }
        drc_waivers.push(RuleWaiver {
            part: part.to_string(),
            rule: rule.id().to_string(),
            pads: waiver.pads.clone(),
            at: waiver.at,
            reason: waiver.reason.trim().to_string(),
            source: source.to_string(),
        });
    }
    for (what, names, stated) in [
        (
            "keepout",
            placed_keepouts,
            board
                .designed
                .keepouts
                .iter()
                .filter(|k| k.part.is_none() && k.at.is_some())
                .map(|k| &k.name)
                .collect::<Vec<_>>(),
        ),
        (
            "cutout",
            entries.cutouts.keys().collect(),
            board
                .designed
                .cutouts
                .iter()
                .filter(|c| c.at.is_some())
                .map(|c| &c.name)
                .collect(),
        ),
    ] {
        if let Some(name) = names.into_iter().find(|n| stated.contains(n)) {
            return Err(LayoutError::Twice {
                file: file.to_string(),
                what,
                name: name.clone(),
            });
        }
    }
    for (path, place) in &entries.parts {
        let designator = place.designator.map(|d| [d.at[0], d.at[1], d.turn]);
        if !place
            .at
            .iter()
            .chain([&place.turn])
            .chain(designator.iter().flatten())
            .all(|v| v.is_finite())
        {
            return Err(LayoutError::NotFinite { part: path.clone() });
        }
    }

    let origin = board.designed.outline.min;
    board.drc_waivers = drc_waivers;
    board.imported.clear();
    for (part, pose) in board.designed.parts.iter().zip(&mut board.poses) {
        if let Some(place) = entries.parts.get(&part.path) {
            if place.is_imported() {
                board.imported.insert(part.refdes.clone());
            }
            pose.set_at_mm(origin + Pt::new(place.at[0], place.at[1]));
            pose.set_rotation(place.turn);
            // With no label, the side is the placer's (P4 4.5.2): what it chose stays.
            if let Some(text) = place.text {
                pose.reference_side = text.into();
            }
            pose.designator = place.designator.map(Into::into);
            pose.side = match place.side {
                Face::Top => Side::Front,
                Face::Bottom => Side::Back,
            };
        }
    }
    // A designator the entry hides is not printed (P4 4.5.1), as on the board the placer
    // was given ([`PlaceOptions::hidden`]).
    for part in &mut board.designed.parts {
        if entries.parts.get(&part.path).is_some_and(|p| p.hidden)
            && part.silk == crate::board::Silk::Designator
        {
            part.silk = crate::board::Silk::Nothing;
        }
    }
    // A text the entry does not place keeps off the edge, also after the entry turned the
    // part (issue #1506).
    let (edge, rules) = (board.designed().edge(), board.designed.rules.clone());
    for (part, pose) in board.designed.parts.iter().zip(&mut board.poses) {
        if entries.parts.contains_key(&part.path) {
            pose.reference_side = PartAt::new(part, *pose).text_side_off_edge(&edge, &rules);
        }
    }
    for k in board
        .designed
        .keepouts
        .iter_mut()
        .filter(|k| k.part.is_none())
    {
        if let Some(place) = entries.keepouts.get(&k.name) {
            k.at = Some(Pt::new(place.at[0], place.at[1]));
        }
    }
    for c in &mut board.designed.cutouts {
        if let Some(place) = entries.cutouts.get(&c.name) {
            c.at = Some(Pt::new(place.at[0], place.at[1]));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"version = 1

[Demo.parts."stage.output_cap"]
at = [31.5, 22.0]
rotation = 90.0
side = "top"
lock = true
source = "hand"

[Demo.keepouts.antenna]
at = [40.0, 0.0]

[Demo.cutouts.slot]
at = [5.0, 4.0]
"#;

    #[test]
    fn a_keepout_a_part_carries_goes_to_the_placer_in_the_parts_frame_and_not_as_a_fixed_box() {
        // ADR 0045 section 11 (issue 28): a carried keepout moves with its part, so it is not
        // one of the boxes the placer keeps clear of, nor a height zone; it is a carried zone.
        let keepout =
            |name: &str, part: Option<&str>, parts: bool, max_height| netsmith_core::Keepout {
                on_carrier_face: false,
                polygon: None,
                name: name.into(),
                part: part.map(Into::into),
                at: Some((2.0, -5.0)),
                size: (8.0, 10.0),
                layers: vec!["top".into()],
                tracks: false,
                vias: false,
                copper: false,
                parts,
                max_height,
            };
        let mut design = Design {
            modules: Vec::new(),
            name: "Demo".into(),
            process: None,
            features: Default::default(),
            interfaces: Vec::new(),
            notes: Vec::new(),
            parts: Vec::new(),
            nets: Vec::new(),
        };
        design.features.keepouts = vec![
            keepout("radio.clear", Some("radio"), true, None),
            keepout("radio.lid", Some("radio"), false, Some(3.0)),
            keepout("lid", None, false, Some(3.0)),
        ];
        let options = place_options(&design, None);
        assert!(options.keepouts.is_empty());
        assert_eq!(options.height_zones.len(), 1, "only the board's own zone");
        assert_eq!(options.carried.len(), 2);
        let (clear, lid) = (&options.carried[0], &options.carried[1]);
        assert_eq!(
            (clear.name.as_str(), clear.part.as_str()),
            ("radio.clear", "radio")
        );
        assert_eq!(
            clear.local,
            Rect::new(Pt::new(2.0, -5.0), Pt::new(10.0, 5.0))
        );
        assert!(clear.parts && clear.limit.is_none() && clear.front && !clear.back);
        assert!(!lid.parts && lid.limit == Some(3.0));
    }

    #[test]
    fn the_line_of_each_part_entry_is_found() {
        let text = "version = 1\n\n[Demo]\nseed = 1\n\n[Demo.parts.\"bulk[1]\"]\nat = [1.0, 2.0]\n\n[Demo.parts.led]\nat = [3.0, 4.0]\n\n[Other.parts.led]\nat = [5.0, 6.0]\n";
        let lines = Layout::part_lines(text, "Demo");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines["bulk[1]"], 6);
        assert_eq!(lines["led"], 9);
        assert_eq!(Layout::part_lines(text, "Other")["led"], 12);
        assert!(Layout::part_lines(text, "Missing").is_empty());
        assert!(Layout::part_lines("not toml [", "Demo").is_empty());
    }

    #[test]
    fn a_layout_is_read_and_written_back_the_same() {
        let layout = Layout::parse(FILE, "demo.pcb.toml").unwrap();
        let board = &layout.boards["Demo"];
        let place = &board.parts["stage.output_cap"];
        assert_eq!(place.at, [31.5, 22.0]);
        assert_eq!(place.turn, 90.0);
        assert!(place.lock);
        // Who wrote an entry is kept only for an import.
        assert_eq!(place.source, None);
        assert_eq!(board.keepouts["antenna"].at, [40.0, 0.0]);
        assert_eq!(board.cutouts["slot"].at, [5.0, 4.0]);
        let text = layout.to_text();
        assert_eq!(Layout::parse(&text, "x").unwrap(), layout);
        assert!(text.starts_with("version = 2\n"), "{text}");
        assert!(
            text.contains("turn = 90.0") && !text.contains("rotation"),
            "{text}"
        );
        // Version 2 keeps `source` only as "import".
        assert!(!text.contains("source"), "{text}");
    }

    /// A layout file a person has commented.
    const COMMENTED: &str = "# The demo board's layout: kept by hand.\nversion = 1\n\n# the board\n[Demo]\nseed = 3   # tried a few\n\n# the bulk capacitor, near the connector\n[Demo.parts.bulk]\nat = [1.0, 2.0]   # mm from the corner\nlock = true   # do not move\n\n# the LED stays\n[Demo.parts.led]\nat = [3.0, 4.0]\n\n[Demo.waive.\"led.input_cap\"]\nreason = \"hand#1\"   # a # in a string is no comment\n\n# last words\n";

    fn moved(text: &str, part: &str, at: [f64; 2]) -> String {
        let mut layout = Layout::parse(text, "demo.pcb.toml").unwrap();
        layout
            .boards
            .get_mut("Demo")
            .unwrap()
            .parts
            .get_mut(part)
            .unwrap()
            .at = at;
        layout.to_text_over(text)
    }

    #[test]
    fn the_comments_of_a_file_stay_when_a_part_is_moved() {
        let out = moved(COMMENTED, "led", [9.0, 8.0]);
        for kept in [
            "# The demo board's layout: kept by hand.\nversion = 2",
            "# the board\n[Demo]\nseed = 3   # tried a few",
            "# the bulk capacitor, near the connector\n[Demo.parts.bulk]\nat = [1.0, 2.0]   # mm from the corner",
            "lock = true   # do not move",
            "# the LED stays\n[Demo.parts.led]\nat = [9.0, 8.0]",
            "reason = \"hand#1\"   # a # in a string is no comment",
        ] {
            assert!(out.contains(kept), "{kept:?} is gone from\n{out}");
        }
        assert!(out.trim_end().ends_with("# last words"), "{out}");
        let again = Layout::parse(&out, "demo.pcb.toml").unwrap();
        assert_eq!(again.boards["Demo"].parts["led"].at, [9.0, 8.0]);
        assert_eq!(again.boards["Demo"].parts["bulk"].at, [1.0, 2.0]);
        // A second write of the same layout changes nothing.
        assert_eq!(again.to_text_over(&out), out);
    }

    #[test]
    fn a_file_that_says_the_layout_is_returned_as_it_is() {
        let spaced = "version=1\n\n\n[Demo.parts.led]   # hand spacing\nat = [3,   4]\n";
        let layout = Layout::parse(spaced, "demo.pcb.toml").unwrap();
        assert_eq!(layout.to_text_over(spaced), spaced);
    }

    #[test]
    fn the_comments_of_an_entry_that_is_removed_go_with_it() {
        let mut layout = Layout::parse(COMMENTED, "demo.pcb.toml").unwrap();
        layout.boards.get_mut("Demo").unwrap().parts.remove("bulk");
        let out = layout.to_text_over(COMMENTED);
        assert!(!out.contains("bulk"), "{out}");
        assert!(!out.contains("do not move"), "{out}");
        assert!(out.contains("# the LED stays\n[Demo.parts.led]"), "{out}");
        assert!(out.contains("# the board\n[Demo]"), "{out}");
    }

    #[test]
    fn the_comment_of_a_key_that_is_not_written_any_more_goes_above_its_table() {
        let mut layout = Layout::parse(COMMENTED, "demo.pcb.toml").unwrap();
        layout
            .boards
            .get_mut("Demo")
            .unwrap()
            .parts
            .get_mut("bulk")
            .unwrap()
            .lock = false;
        let out = layout.to_text_over(COMMENTED);
        assert!(
            out.contains(
                "# the bulk capacitor, near the connector\n# do not move\n[Demo.parts.bulk]"
            ),
            "{out}"
        );
    }

    #[test]
    fn the_comment_of_a_board_header_the_text_does_not_write_goes_above_what_is_left() {
        let text =
            "version = 1\n\n# the demo\n[Demo]\nseed = 5\n\n[Demo.parts.led]\nat = [3.0, 4.0]\n";
        let mut layout = Layout::parse(text, "demo.pcb.toml").unwrap();
        layout.boards.get_mut("Demo").unwrap().seed = None;
        let out = layout.to_text_over(text);
        assert!(out.contains("# the demo\n[Demo.parts.led]"), "{out}");
        assert!(!out.contains("seed"), "{out}");
    }

    #[test]
    fn a_file_that_is_not_toml_is_written_as_to_text_has_it() {
        let layout = Layout::parse(COMMENTED, "demo.pcb.toml").unwrap();
        assert_eq!(layout.to_text_over("not toml ["), layout.to_text());
    }

    #[test]
    fn a_banks_capacitors_are_keyed_by_their_index_and_the_old_form_is_said_with_the_new_one() {
        // The capacitors of a bank of two or more are `bulk[0]`, `bulk[1]` (issue #685); TOML
        // quotes the key.
        let layout = Layout::parse(
            "version = 1\n[Demo.parts.\"bulk[1]\"]\nat = [1, 2]\n",
            "demo.pcb.toml",
        )
        .unwrap();
        assert!(layout.boards["Demo"].parts.contains_key("bulk[1]"));
        assert!(layout.to_text().contains("[Demo.parts.\"bulk[1]\"]"));
        // A stale entry in the old form is said with its new one (`Layout::drop_stale_parts`).
        let known: Vec<String> = vec!["bulk[0]".into(), "bulk[1]".into(), "r1".into()];
        let text = bank_renames(&["bulk#2".into(), "bulk".into()], &known);
        assert!(
            text.contains("`bulk#2` is now `bulk[1]`") && text.contains("`bulk` is now `bulk[0]`"),
            "{text}"
        );
        assert!(bank_renames(&["r2".into()], &known).is_empty());
    }

    #[test]
    fn what_is_left_out_has_a_default() {
        let layout = Layout::parse(
            "version = 1\n[Demo.parts.r1]\nat = [1, 2]\n",
            "demo.pcb.toml",
        )
        .unwrap();
        let place = &layout.boards["Demo"].parts["r1"];
        assert_eq!(
            (place.turn, place.side, place.lock, place.source.clone()),
            (0.0, Face::Top, false, None)
        );
    }

    #[test]
    fn a_wrong_version_or_a_missing_one_or_an_unknown_key_is_refused_by_name() {
        let e = |text: &str| {
            Layout::parse(text, "demo.pcb.toml")
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            e("version = 3\n"),
            "demo.pcb.toml: `version` is 3, and this reads versions 1 and 2"
        );
        assert!(e("[Demo.parts.r1]\nat = [1, 2]\n").contains("it has no `version`"));
        let unknown = e("version = 1\n[Demo.parts.r1]\nat = [1, 2]\nspin = 3\n");
        assert!(
            unknown.contains("demo.pcb.toml: [Demo]") && unknown.contains("unknown field `spin`"),
            "{unknown}"
        );
        assert!(e("version = 1\n[Demo.parts.r1]\nrotation = 3\n").contains("missing field `at`"));
        assert!(e("version = 2\n[Demo.parts.r1]\nturn = 3\n").contains("missing field `at`"));
        assert!(e("not toml [").starts_with("demo.pcb.toml: "));
    }

    #[test]
    fn a_table_for_a_board_the_source_lacks_is_a_note_and_is_left_out() {
        let mut layout =
            Layout::parse("version = 1\n[Old.parts.r1]\nat = [1, 2]\n", "d.pcb.toml").unwrap();
        assert_eq!(
            layout.clone().drop_stale_boards(&["Old"], "d.pcb.toml"),
            None
        );
        let note = layout
            .drop_stale_boards(&["Demo", "Other"], "d.pcb.toml")
            .unwrap();
        assert!(
            note.contains("`Old`, which this source does not have"),
            "{note}"
        );
        assert!(layout.boards.is_empty());
    }

    #[test]
    fn a_hidden_label_prints_no_designator() {
        let mut board = crate::board::tests::led_board();
        let path = board.placed.designed.parts[0].path.clone();
        let name = board.placed.designed.name.clone();
        let text = format!(
            "version = 2\n[{name}.parts.\"{path}\"]\nat = [5.0, 5.0]\nlabel = {{ hidden = true }}\n"
        );
        let layout = Layout::parse(&text, "led.pcb.toml").unwrap();
        apply_layout(&mut board.placed, &layout, "led.pcb.toml").unwrap();
        let part = board.placed.parts().find(|p| p.path == path).unwrap();
        assert_eq!(part.silk, crate::board::Silk::Nothing);
        assert!(part.text_rect(&board.placed.designed.rules).is_none());
    }

    #[test]
    fn a_hidden_label_is_read_and_written_and_no_label_is_the_placers() {
        let text = "version = 2\n\n[Demo.parts.a]\nat = [1.0, 2.0]\nlabel = { hidden = true }\n\n[Demo.parts.b]\nat = [3.0, 4.0]\nlabel = { side = \"above\" }\n\n[Demo.parts.c]\nat = [5.0, 6.0]\n";
        let layout = Layout::parse(text, "demo.pcb.toml").unwrap();
        let parts = &layout.boards["Demo"].parts;
        assert!(parts["a"].hidden && parts["a"].has_label());
        // A side given as above is kept as given, and none is none.
        assert_eq!(parts["b"].text, Some(TextSide::Above));
        assert!(!parts["c"].has_label());
        assert_eq!(layout.to_text(), text);
        // `hidden = false` is no label.
        let shown = Layout::parse(
            "version = 2\n[Demo.parts.a]\nat = [1.0, 2.0]\nlabel = { hidden = false }\n",
            "demo.pcb.toml",
        )
        .unwrap();
        assert!(!shown.boards["Demo"].parts["a"].has_label());
        // The placer is told which designators are hidden; no entry is locked, so none is fixed.
        let mut design = led_with_paths();
        design.name = "Demo".into();
        for (part, path) in design.parts.iter_mut().zip(["a", "b", "c"]) {
            part.path = path.into();
        }
        let options = place_options(&design, Some(&layout));
        assert_eq!(options.fixed.len(), 0);
        assert_eq!(options.hidden.len(), 1);
    }

    fn led_with_paths() -> Design {
        let mut design = crate::board::tests::led_design();
        for p in &mut design.parts {
            p.path = p.refdes.to_lowercase();
        }
        design
    }

    const SEEDED: &str = r#"version = 1

[LedExample]
seed = 7

[LedExample.parts.r1]
at = [5.0, 4.0]
rotation = 90.0
lock = true

[LedExample.parts.d1]
at = [12.0, 6.0]
side = "bottom"
"#;

    #[test]
    fn a_seed_is_read_written_back_and_kept_when_the_layout_is_captured() {
        let layout = Layout::parse(SEEDED, "led.pcb.toml").unwrap();
        assert_eq!(layout.boards["LedExample"].seed, Some(7));
        let text = layout.to_text();
        assert!(text.contains("seed = 7"), "{text}");
        assert_eq!(Layout::parse(&text, "x").unwrap(), layout);
        let board = crate::board::tests::led_board();
        let captured = Layout::capture(&board.placed, layout.boards.get("LedExample"));
        assert_eq!(captured.seed, Some(7));
        assert_eq!(Layout::capture(&board.placed, None).seed, None);
    }

    #[test]
    fn a_seed_that_is_not_a_whole_number_is_refused_by_name() {
        let e = |text: &str| Layout::parse(text, "led.pcb.toml").unwrap_err().to_string();
        let message = e("version = 1\n[LedExample]\nseed = \"seven\"\n");
        assert_eq!(
            message,
            "led.pcb.toml: [LedExample]: `seed` is \"seven\", and must be a whole number from 0 to 4294967295"
        );
        let negative = e("version = 1\n[LedExample]\nseed = -1\n");
        assert!(
            negative.contains("`seed` is -1, and must be a whole number"),
            "{negative}"
        );
    }

    #[test]
    fn the_placer_is_told_the_seed_the_faces_and_every_part_the_layout_places() {
        let layout = Layout::parse(SEEDED, "led.pcb.toml").unwrap();
        let design = led_with_paths();
        let options = place_options(&design, Some(&layout));
        assert_eq!(options.seed, 7);
        assert_eq!(
            options.fixed["R1"],
            Fixed {
                at: Pt::new(5.0, 4.0),
                rotation: 90.0,
                side: Side::Front,
                text: None,
                designator: None,
            }
        );
        // D1 is on the back but not locked: the placer is told its face and nothing else.
        assert_eq!(options.sides["D1"], Side::Back);
        assert!(!options.fixed.contains_key("D1") && !options.fixed.contains_key("J1"));
        // (The placer puts them there: `netsmith-placer`'s `board::tests`.)
        // With no layout there is nothing fixed and the seed is 0.
        let none = place_options(&design, None);
        assert_eq!((none.seed, none.fixed.len()), (0, 0));
    }

    #[test]
    fn the_seed_and_the_text_side_survive_a_round_trip_through_the_file() {
        // The editor rewrites the file with `to_text`: what it does not edit must stay.
        let text = "version = 1\n[Demo]\nseed = 9\n[Demo.parts.r1]\nat = [1.0, 2.0]\ntext = \"left\"\nlock = true\n";
        let layout = Layout::parse(text, "demo.pcb.toml").unwrap();
        assert_eq!(layout.boards["Demo"].seed, Some(9));
        assert_eq!(layout.boards["Demo"].parts["r1"].text, Some(TextSide::Left));
        let again = Layout::parse(&layout.to_text(), "demo.pcb.toml").unwrap();
        assert_eq!(again, layout);
        assert!(
            layout.to_text().contains("seed = 9"),
            "{}",
            layout.to_text()
        );
        assert!(
            layout.to_text().contains("label = { side = \"left\" }"),
            "{}",
            layout.to_text()
        );
    }

    #[test]
    fn a_designator_table_survives_a_round_trip_and_keeps_the_comments_round_it() {
        let text = "version = 1\n\n[Demo.parts.r1]\nat = [1.0, 2.0]\n\n# the text clears the screw\n[Demo.parts.r1.designator]\nat = [-1.5, 0.0]\nturn = 90.0\n";
        let layout = Layout::parse(text, "demo.pcb.toml").unwrap();
        assert_eq!(
            layout.boards["Demo"].parts["r1"].designator,
            Some(DesignatorEntry {
                at: [-1.5, 0.0],
                turn: 90.0
            })
        );
        let out = layout.to_text();
        assert!(
            out.contains("label = { at = [-1.5, 0.0], turn = 90.0 }"),
            "{out}"
        );
        assert_eq!(Layout::parse(&out, "x").unwrap(), layout);
        // A turn of 0 is left out, and an unknown key is refused.
        let mut moved = layout.clone();
        moved
            .boards
            .get_mut("Demo")
            .unwrap()
            .parts
            .get_mut("r1")
            .unwrap()
            .designator = Some(DesignatorEntry {
            at: [0.0, 2.0],
            turn: 0.0,
        });
        let over = moved.to_text_over(text);
        assert!(over.contains("# the text clears the screw"), "{over}");
        assert!(!over.contains("turn ="), "{over}");
        assert_eq!(Layout::part_lines(&over, "Demo")["r1"], 3);
        let wrong = Layout::parse(
            "version = 1\n[Demo.parts.r1]\nat = [1.0, 2.0]\ndesignator = { at = [0.0, 1.0], side = \"left\" }\n",
            "demo.pcb.toml",
        );
        assert!(wrong.is_err());
    }

    /// The LED board with its first part laid out by `place`: its path, and the board after.
    fn laid_out(
        place: impl Fn(&crate::stage::Routed, &crate::PartAt) -> PartPlace,
    ) -> (String, crate::stage::Routed) {
        let mut board = crate::board::tests::led_board();
        let part = board.placed.part_at(0);
        let path = part.path.clone();
        let mut layout = Layout::default();
        layout
            .boards
            .entry(board.placed.designed.name.clone())
            .or_default()
            .parts
            .insert(path.clone(), place(&board, &part));
        apply_layout(&mut board.placed, &layout, "led.pcb.toml").unwrap();
        (path, board)
    }

    /// An entry that puts the part's courtyard 0.1 mm below the top edge, in the middle, with
    /// the text above it (the default) and the part turned `turn`.
    fn at_the_top(board: &crate::stage::Routed, part: &crate::PartAt, turn: f64) -> PartPlace {
        let mut probe = *part;
        probe.pose.set_at_mm(Pt::new(0.0, 0.0));
        probe.pose.set_rotation(turn);
        let court = probe.courtyard();
        PartPlace {
            at: [
                board.placed.designed.outline.width() / 2.0,
                0.1 - court.min.y,
            ],
            turn,
            side: Face::Top,
            text: Some(TextSide::Above),
            designator: None,
            hidden: false,
            lock: false,
            source: Some("hand".to_string()),
        }
    }

    #[test]
    fn a_designator_above_a_part_at_the_top_edge_goes_where_it_keeps_off_the_edge_also_after_a_turn()
     {
        for turn in [0.0, 90.0, 180.0, 270.0] {
            let (path, board) = laid_out(|b, p| at_the_top(b, p, turn));
            let part = board.placed.parts().find(|p| p.path == path).unwrap();
            assert_ne!(
                part.pose.reference_side,
                ReferenceSide::Above,
                "turn {turn}"
            );
            let text = part.text_rect(&board.placed.designed.rules).unwrap();
            let depth = board.designed().edge().box_depth(&text);
            assert!(
                depth >= board.placed.designed.rules.silk_to_silk,
                "turn {turn}: the text is {depth} mm inside the edge"
            );
            // A capture leaves the side of a part with no entry to the placer (P4 4.5.2).
            let captured = Layout::capture(&board.placed, None);
            assert_eq!(captured.parts[&path].text, None);
        }
    }

    #[test]
    fn a_designator_the_entry_places_is_where_it_says_whatever_the_turn_of_the_part() {
        for turn in [0.0, 90.0, 180.0] {
            let (path, board) = laid_out(|b, p| PartPlace {
                designator: Some(DesignatorEntry {
                    at: [0.0, -2.0],
                    turn: 90.0,
                }),
                ..at_the_top(b, p, turn)
            });
            let part = board.placed.parts().find(|p| p.path == path).unwrap();
            // The entry's place stands, even off the board: it is the entry's to say.
            assert_eq!(part.pose.reference_side, ReferenceSide::Above);
            let text = part.text_rect(&board.placed.designed.rules).unwrap();
            let centre = text.centre();
            assert!(
                (centre.x - part.pose.at_mm().x).abs() < 1e-9,
                "turn {turn}: {centre:?}"
            );
            assert!(
                (centre.y - (part.pose.at_mm().y - 2.0)).abs() < 1e-9,
                "turn {turn}: {centre:?}"
            );
            // Turned a quarter, the text is taller than it is wide.
            assert!(text.height() > text.width(), "{text:?}");
            assert_eq!(part.text_turn(), 90.0);
            // A capture keeps it.
            let captured = Layout::capture(
                &board.placed,
                Some(&BoardLayout {
                    parts: [(path.clone(), at_the_top(&board, &part, turn))]
                        .into_iter()
                        .map(|(k, mut v)| {
                            v.designator = Some(DesignatorEntry {
                                at: [0.0, -2.0],
                                turn: 90.0,
                            });
                            (k, v)
                        })
                        .collect(),
                    ..BoardLayout::default()
                }),
            );
            assert_eq!(
                captured.parts[&path].designator,
                Some(DesignatorEntry {
                    at: [0.0, -2.0],
                    turn: 90.0
                })
            );
        }
    }

    /// The same layout in both versions: the parts' places, turns, faces, locks and labels.
    const BOTH_V1: &str = "version = 1\n\n[Demo]\nseed = 2\n\n[Demo.parts.r1]\nat = [1.25, 2.0]\nrotation = 90.0\nside = \"bottom\"\nlock = true\nsource = \"hand\"\ntext = \"left\"\n\n[Demo.parts.\"bulk[0]\"]\nat = [3.0, 4.000001]\nrotation = 0\nsource = \"import\"\n\n[Demo.parts.\"bulk[0]\".designator]\nat = [-1.5, 0.0]\nturn = 90.0\n\n[Demo.parts.led]\nat = [5.0, 6.0]\nsource = \"auto\"\n";
    const BOTH_V2: &str = "version = 2\n\n[Demo]\nseed = 2\n\n[Demo.parts.\"bulk[0]\"]\nat = [3.0, 4.000001]\nlabel = { at = [-1.5, 0.0], turn = 90.0 }\nsource = \"import\"\n\n[Demo.parts.led]\nat = [5.0, 6.0]\n\n[Demo.parts.r1]\nat = [1.25, 2.0]\nturn = 90.0\nside = \"bottom\"\nlock = true\nlabel = { side = \"left\" }\n";

    /// What an entry says of where a part stands: its path, place, turn, face, lock, label
    /// side and label place, and whether an import wrote it.
    type Pose = (
        String,
        [f64; 2],
        f64,
        Face,
        bool,
        Option<TextSide>,
        Option<DesignatorEntry>,
        bool,
    );

    fn poses(layout: &Layout) -> Vec<Pose> {
        layout.boards["Demo"]
            .parts
            .iter()
            .map(|(k, p)| {
                (
                    k.clone(),
                    p.at,
                    p.turn,
                    p.side,
                    p.lock,
                    p.text,
                    p.designator,
                    p.is_imported(),
                )
            })
            .collect()
    }

    #[test]
    fn a_file_of_version_1_reads_as_the_same_file_of_version_2_and_is_written_as_it() {
        let one = Layout::parse(BOTH_V1, "demo.pcb.toml").unwrap();
        let two = Layout::parse(BOTH_V2, "demo.pcb.toml").unwrap();
        assert_eq!(poses(&one), poses(&two));
        assert_eq!(one.boards["Demo"].seed, two.boards["Demo"].seed);
        // A tool's write of the version 1 file is the version 2 file, and moves no part.
        assert_eq!(one.to_text(), BOTH_V2);
        assert_eq!(two.to_text(), BOTH_V2);
        let again = Layout::parse(&one.to_text(), "demo.pcb.toml").unwrap();
        assert_eq!(poses(&again), poses(&one));
        // A file whose layout a write does not change keeps its text, of either version.
        assert_eq!(one.to_text_over(BOTH_V1), BOTH_V1);
        assert_eq!(two.to_text_over(BOTH_V2), BOTH_V2);
    }

    #[test]
    fn a_place_is_written_to_the_nanometre_and_read_back_as_written() {
        let mut board = crate::board::tests::led_board();
        for p in &mut board.placed.designed.parts {
            p.path = p.refdes.to_lowercase();
        }
        let origin = board.placed.designed.outline.min;
        board.placed.poses[0].set_at_mm(origin + Pt::new(12.345_678_9, 3.000_000_4));
        board.placed.poses[0].set_rotation(12.345_678_9);
        let captured = Layout::capture(&board.placed, None);
        let path = board.placed.part_at(0).path.clone();
        let entry = &captured.parts[&path];
        assert_eq!(entry.at, [12.345_679, 3.0]);
        assert_eq!(entry.turn, 12.345_679);
        let mut layout = Layout::default();
        layout
            .boards
            .insert(board.placed.designed.name.clone(), captured);
        let text = layout.to_text();
        assert!(
            text.contains("at = [12.345679, 3.0]") && text.contains("turn = 12.345679"),
            "{text}"
        );
        let read = Layout::parse(&text, "led.pcb.toml").unwrap();
        assert_eq!(read, layout);
        // Put back on the board, the pose is the one captured.
        let before = board.placed.poses[0];
        apply_layout(&mut board.placed, &read, "led.pcb.toml").unwrap();
        assert_eq!(board.placed.poses[0].at, before.at);
        assert_eq!(board.placed.poses[0].turn, before.turn);
        assert_eq!(file_mm(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(file_mm(-1e-12).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn version_2_refuses_an_unknown_key_by_its_line_and_names_the_keys() {
        let e = |text: &str| {
            Layout::parse(text, "main.pcb.toml")
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            e("version = 2\n\n[Node.parts.usb]\nat = [1.0, 2.0]\n\n\nrotate = 90\n"),
            "main.pcb.toml:7: unknown key `rotate`; an entry has at, turn, side, lock, label"
        );
        assert_eq!(
            e("version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\nrotation = 90\n"),
            "main.pcb.toml:4: unknown key `rotation`; an entry has at, turn, side, lock, label; version 2 calls `rotation` `turn`"
        );
        assert!(
            e("version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\ntext = \"left\"\n")
                .contains("`label = { side = \"left\" }`")
        );
        assert_eq!(
            e("version = 2\n[Node]\nseeds = 1\n"),
            "main.pcb.toml:3: unknown key `seeds`; a board's table has seed, parts, keepouts, cutouts, waive"
        );
        assert_eq!(
            e(
                "version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\nlabel = { side = \"below\", at = [1, 0] }\n"
            ),
            "main.pcb.toml:2: [Node.parts.usb]: a label is a side, a place, or hidden: give one"
        );
        assert!(
            e("version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\nlabel = { hidden = true, side = \"left\" }\n")
                .contains("a label is a side, a place, or hidden: give one")
        );
        assert!(
            e("version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\nlabel = { turn = 90 }\n")
                .contains("a `turn` and no `at`")
        );
        assert!(
            e("version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\nlabel = { size = 1 }\n")
                .contains("unknown key `size`; a label has")
        );
        assert_eq!(
            e("version = 2\n[Node.parts.usb]\nat = [1.0, 2.0]\nsource = \"hand\"\n"),
            "main.pcb.toml:2: [Node.parts.usb]: `source` is \"hand\", and version 2 keeps `source` only as \"import\", which `netsmith routes import` writes: remove it"
        );
    }

    #[test]
    fn the_spec_example_is_read() {
        let text = "version = 2\n\n[Node]\nseed = 0\n\n[Node.parts.usb]\nat = [25.0, 5.0]\nturn = 180\nlock = true\n\n[Node.parts.\"power.reg\"]\nat = [40.12, 18.5]\nturn = 90\n\n[Node.parts.\"decoupling[2]\"]\nat = [12.25, 8.0]\nlabel = { side = \"below\" }\n";
        let layout = Layout::parse(text, "main.pcb.toml").unwrap();
        let node = &layout.boards["Node"];
        assert_eq!(node.seed, Some(0));
        assert_eq!(
            (node.parts["usb"].turn, node.parts["usb"].lock),
            (180.0, true)
        );
        assert_eq!(node.parts["decoupling[2]"].text, Some(TextSide::Below));
        assert!(!node.parts["power.reg"].lock);
    }

    #[test]
    fn the_comment_of_a_version_1_key_stays_with_its_version_2_key() {
        let text =
            "version = 1\n\n[Demo.parts.r1]\nat = [1.0, 2.0]\nrotation = 90.0   # faces the edge\n";
        let mut layout = Layout::parse(text, "demo.pcb.toml").unwrap();
        layout
            .boards
            .get_mut("Demo")
            .unwrap()
            .parts
            .get_mut("r1")
            .unwrap()
            .at = [1.5, 2.0];
        let out = layout.to_text_over(text);
        assert!(out.contains("turn = 90.0   # faces the edge"), "{out}");
    }
}
