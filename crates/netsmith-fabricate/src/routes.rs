//! The routes file beside a source file (ADR 0030, decision 2): `<stem>.routes.toml`, beside the
//! layout file `<stem>.pcb.toml`. Its format and what its copper does are in the header of
//! the routes module of `netsmith-pcb` (`netsmith_pcb::Routes`); this module finds it, reads it and puts it on a placed board, for
//! `fab`, the editor's PCB view and the `netsmith routes` commands. The import of a KiCad
//! board's copper is `netsmith_tools::routes_import`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub mod batch;
pub(crate) mod near;

use netsmith_pcb::stage::{Designed, Placed, Routed};
use netsmith_pcb::{
    NetRoutes, Pt, RouteTrack, RouteVia, RouteZone, Routes, ZonePads, apply_routes,
};

/// The routes file of a source file: `led.nsm` has `led.routes.toml`.
pub fn routes_path(source: &Path) -> PathBuf {
    netsmith_pcb::routes_path(source)
}

/// The routes file beside a layout file: `led.pcb.toml` has `led.routes.toml`. Whatever reads
/// a source's layout file reads its routes file too.
pub fn beside_layout(layout: &Path) -> PathBuf {
    let name = layout
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let stem = name.strip_suffix(".pcb.toml").unwrap_or(name);
    layout.with_file_name(format!("{stem}.routes.toml"))
}

/// The routes in the file at `file`, with the name to quote it by, or `None` if there is no
/// such file. `boards` are the names of all the boards of the source file, so that a table for
/// a board that is gone is found. A file that cannot be read or is wrong is an error naming it.
pub fn read(file: &Path, boards: &[String]) -> Result<Option<(Routes, String)>, String> {
    let name = file.display().to_string();
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{name}: {e}")),
    };
    let routes = Routes::parse(&text, &name).map_err(|e| e.to_string())?;
    let known: Vec<&str> = boards.iter().map(String::as_str).collect();
    routes
        .check_boards(&name, &known)
        .map_err(|e| e.to_string())?;
    Ok(Some((routes, name)))
}

/// Put the routes file beside the layout file `layout` (if there is one) on the placed `board`,
/// and return what of it was not used as written, as warnings (the routes module of `netsmith-pcb` (`netsmith_pcb::Routes`)).
pub fn apply_beside(
    board: &mut netsmith_pcb::stage::Routed,
    layout: Option<&Path>,
) -> Result<Vec<String>, String> {
    let Some(layout) = layout else {
        return Ok(Vec::new());
    };
    apply_file(board, &beside_layout(layout))
}

/// [`apply_beside`] with the routes file at `file` in place of the one beside the layout file
/// (`board nets --compare`, issue #1629): nothing when there is no such file.
pub fn apply_file(
    board: &mut netsmith_pcb::stage::Routed,
    file: &Path,
) -> Result<Vec<String>, String> {
    let Some((routes, name)) = read_unchecked(file)? else {
        return Ok(Vec::new());
    };
    let notes = apply_routes(board, &routes, &name).map_err(|e| e.to_string())?;
    Ok(notes.iter().map(|n| format!("{name}: {n}")).collect())
}

/// [`read`] without the check of the boards' names, which `fab` makes once for the source: a
/// file with the tables of several boards is applied to each board in turn.
fn read_unchecked(file: &Path) -> Result<Option<(Routes, String)>, String> {
    let name = file.display().to_string();
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some((
            Routes::parse(&text, &name).map_err(|e| e.to_string())?,
            name,
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

/// The routes file at `file`, or none when there is none.
pub fn load(file: &Path) -> Result<Routes, String> {
    Ok(read_unchecked(file)?.map(|(r, _)| r).unwrap_or_default())
}

/// The copper areas of `design` (issue #1085): its planes and pours, and the zones of the routes
/// file beside the layout file `layout`, with no placing and no routing. `netsmith board copper`
/// and the editor's PCB summary tab both ask this, so they cannot differ. A routes file that
/// cannot be read is an error naming it.
pub fn copper_areas(
    design: &netsmith_core::Design,
    layout: &Path,
) -> Result<netsmith_pcb::CopperAreas, String> {
    let routes = load(&beside_layout(layout))?;
    netsmith_pcb::CopperAreas::of(design, Some(&routes))
}

/// Write `routes` to `file`, or remove the file when it holds no record. The text is written to a
/// temporary file beside it and renamed into place, so the editor, which reads the file whenever
/// it changes, never reads half of it (a half file is a parse error, an empty one no copper).
pub fn save(file: &Path, routes: &Routes) -> Result<(), String> {
    let empty = routes.boards.values().all(|b| b.nets.is_empty());
    let result = if empty {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        write_atomic(file, &routes.to_text())
    };
    result.map_err(|e| format!("{}: {e}", file.display()))
}

/// Write `text` over `file` as a temporary file in the same folder renamed into place.
pub(crate) fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    let name = file
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let temporary = file.with_file_name(format!(".{name}.netsmith-save"));
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, file))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&temporary);
        })
}

/// `board` with `routes` on it, as `fab` would route it, and what of the file was not used.
pub fn with_routes(board: &Placed, routes: &Routes) -> Result<(Routed, Vec<String>), String> {
    let mut board = Routed::seed(board.clone());
    let notes = apply_routes(&mut board, routes, "the routes file").map_err(|e| e.to_string())?;
    Ok((board, notes.iter().map(ToString::to_string).collect()))
}

/// The errors of netsmith's design rules check of `board` as it is, each as a line, less those of
/// copper not yet drawn: the connections left (the router makes them) and a track or via end that
/// touches nothing (a route is drawn one shape at a time, so its first shape ends in the open
/// until the next is added; `fab`'s check still finds an end left so). The place of each is in
/// the routes file's frame (mm from the outline's top left corner, y down), the frame the
/// commands that edit the file take their places in, not KiCad's page.
pub fn drc_errors(board: &Routed) -> Result<Vec<String>, String> {
    Ok(drc_findings(board)?
        .iter()
        .map(ToString::to_string)
        .collect())
}

/// [`drc_errors`] as findings, each with its place in the routes file's frame.
fn drc_findings(board: &Routed) -> Result<Vec<netsmith_geom::DrcFinding>, String> {
    drc_findings_with(
        board,
        &board.designed().check_rules(),
        &crate::fab::drc_extras(board),
        false,
    )
}

/// [`drc_findings`] of `board` to the rules of `project` and `extras` (the whole board's, for a
/// board cut to a neighbourhood). With `cuts`, a `pad_island_cut` warning too (issue #1509): the
/// check of an edit refuses a track that cuts a pad's piece of a fill off from the rest of it.
pub(crate) fn drc_findings_with(
    board: &Routed,
    rules: &netsmith_geom::DrcRules,
    extras: &netsmith_geom::DrcExtras,
    cuts: bool,
) -> Result<Vec<netsmith_geom::DrcFinding>, String> {
    let report = board
        .drc(rules, extras)
        .map_err(|e| format!("the design rules check: {e}"))?;
    Ok(report
        .findings
        .iter()
        .filter(|f| {
            f.severity == netsmith_geom::DrcSeverity::Error
                || cuts && f.rule == netsmith_geom::DrcRule::PadIslandCut
        })
        .filter(|f| {
            !matches!(
                f.rule,
                netsmith_geom::DrcRule::UnconnectedItems
                    | netsmith_geom::DrcRule::TrackDangling
                    | netsmith_geom::DrcRule::ViaDangling
            )
        })
        .map(|f| {
            let mut f = f.clone();
            f.at = netsmith_geom::Pt {
                x: f.at.x - board.placed.designed.outline.min.x,
                y: f.at.y - board.placed.designed.outline.min.y,
            };
            f
        })
        .collect())
}

/// Whether `item` of a finding is a track, a via or a zone of `net` (not a pad of a part): the
/// net's own copper.
fn is_own_copper(item: &netsmith_geom::DrcItem, net: &str) -> bool {
    item.part.is_none()
        && item.net.as_deref() == Some(net)
        && ["Track", "Via", "Zone"]
            .iter()
            .any(|k| item.what.starts_with(k))
}

/// The errors of [`drc_errors`] of `board` (placed, with the routes file's copper and no
/// router's) that `routes lock` of `net`, whose record's pads moved, refuses for (issues #1328
/// and #1507): those of the record's own copper where it ran to a pad that moved. Where it ran
/// is where [`Routed::open_ends`](netsmith_pcb::stage::Routed::open_ends) finds it open (a track end or via that runs into nothing
/// of the net, the far end of a piece that reaches one pad or none), and a finding is of it when
/// it names a track, via or zone of the net and lies within the board's largest space between
/// copper and copper or a hole and half the diagonal of the pad named there (the moved pad, as large where
/// it was as where it is) of such an end. A finding of the net's copper elsewhere (two of its
/// tracks far from the moved pad, another net's track crossing it at its other end) is the
/// design rules check's to report and does not stop the lock: what the lock vouches for, by
/// writing the pads again, is the copper at the pads that moved.
fn moved_copper_errors(board: &Routed, net: &str) -> Result<Vec<String>, String> {
    let tracks: Vec<usize> = (0..board.tracks.len())
        .filter(|&i| board.tracks[i].net == net)
        .collect();
    let vias: Vec<usize> = (0..board.vias.len())
        .filter(|&i| board.vias[i].net == net)
        .collect();
    let r = &board.placed.designed.rules;
    let reach = [
        r.clearance,
        r.hole_clearance,
        r.plated_hole_clearance,
        r.pad_to_pad,
        r.mask_to_track,
    ]
    .into_iter()
    .chain(
        board
            .designed()
            .intent()
            .net_clearances
            .iter()
            .map(|(_, c)| *c),
    )
    .filter(|v| v.is_finite())
    .fold(0.0, f64::max)
        + 0.01;
    let ends: Vec<(Pt, f64)> = board
        .open_ends(net, &tracks, &vias)
        .into_iter()
        .map(|o| {
            let size = o
                .pad
                .as_ref()
                .and_then(|r| {
                    let part = board.designed().part(&r.refdes)?;
                    part.footprint
                        .pads_numbered(&r.number)
                        .map(|p| p.width.hypot(p.height) / 2.0)
                        .reduce(f64::max)
                })
                .unwrap_or(0.0);
            (o.at, reach + size)
        })
        .collect();
    if ends.is_empty() {
        return Ok(Vec::new());
    }
    Ok(drc_findings(board)?
        .iter()
        .filter(|f| {
            // A finding's place is in the routes file's frame ([`drc_findings`]).
            let at = Pt::new(f.at.x, f.at.y) + board.placed.designed.outline.min;
            ends.iter().any(|(end, within)| end.distance(at) <= *within)
                && f.items.iter().any(|i| is_own_copper(i, net))
        })
        .map(ToString::to_string)
        .collect())
}

/// The errors of [`drc_errors`] of `board` (placed, with the routes file's copper) by the nets
/// whose own copper they name (a track, a via or a zone of the net, as [`is_own_copper`]
/// reads them): what `routes import --format json` says of each net it took (issue #1472). A
/// finding of two nets' copper (a short) is under each.
pub fn own_copper_findings(
    board: &Routed,
) -> Result<std::collections::BTreeMap<String, Vec<batch::Found>>, String> {
    let mut out: std::collections::BTreeMap<String, Vec<batch::Found>> = Default::default();
    for f in drc_findings(board)? {
        let mut nets: Vec<&str> = f
            .items
            .iter()
            .filter_map(|i| i.net.as_deref().filter(|net| is_own_copper(i, net)))
            .collect();
        nets.sort_unstable();
        nets.dedup();
        for net in nets {
            out.entry(net.to_string())
                .or_default()
                .push(batch::Found::of(&f));
        }
    }
    Ok(out)
}

/// The errors of the design rules check that `after` has and `before` does not: what a change
/// to the routes file broke. A finding is the same finding when its text is.
pub fn new_errors(before: &Routed, after: &Routed) -> Result<Vec<String>, String> {
    let mut old = drc_errors(before)?;
    let mut new = Vec::new();
    for e in drc_errors(after)? {
        match old.iter().position(|o| *o == e) {
            Some(k) => {
                old.swap_remove(k);
            }
            None => new.push(e),
        }
    }
    Ok(new)
}

/// The board's own outline as a zone's outline, in the routes file's places: the corners of a
/// polygon outline, or the rectangle drawn in by the least space to the edge (and as far as a
/// rounded corner needs, so that its corners stay on the board). The fill keeps the edge's space
/// whatever the outline. Places are to 0.000001 mm, as the file keeps them.
pub fn board_outline(board: &Designed) -> Vec<[f64; 2]> {
    let corners: Vec<Pt> = match &board.polygon {
        Some(p) => p.corners(),
        None => {
            let round = board.corner_radius * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
            board
                .outline
                .expanded(-board.rules.copper_to_edge.max(round))
                .corners()
                .to_vec()
        }
    };
    corners
        .iter()
        .map(|c| {
            let c = *c - board.outline.min;
            let to_um = |v: f64| (v * 1e6).round() / 1e6;
            [to_um(c.x), to_um(c.y)]
        })
        .collect()
}

/// One shape of a net's record, numbered from 1 as `netsmith routes show` lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Track(usize),
    Via(usize),
    Zone(usize),
}

/// One change to the routes file: what `netsmith routes add-track`, `add-via`, `add-zone`,
/// `delete`, `lock` and `unlock` do, and the editor's PCB view with them. [`edit`] is the one implementation.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// A track of `net` on an outer layer or an inner signal layer (issue #833); `width` `None`
    /// is the net's own width on that layer.
    AddTrack {
        net: String,
        layer: netsmith_pcb::LayerId,
        width: Option<f64>,
        from: [f64; 2],
        mid: Option<[f64; 2]>,
        to: [f64; 2],
        lock: bool,
    },
    /// A via of `net`; `None` is the process's via. `layers` are the two layers a blind or a
    /// buried via ends on (issue #1071), which must be a via the process makes
    /// ([`netsmith_pcb::stage::Routed::via_offers`]), and its size is then that via's; `None`, or the top
    /// and the bottom, is a through via.
    AddVia {
        net: String,
        at: [f64; 2],
        diameter: Option<f64>,
        drill: Option<f64>,
        layers: Option<[netsmith_pcb::LayerId; 2]>,
        lock: bool,
    },
    /// A zone of `net` on `layers` (`top`, `bottom`, `inner1`, ...) inside the polygon
    /// `outline`, in the routes file's places. A setting that is `None` is the design's own
    /// plane's ([`RouteZone::new`]). A zone is refused when it is wrong in itself, off the
    /// board, or brings an error of the design rules check.
    AddZone {
        net: String,
        layers: Vec<String>,
        outline: Vec<[f64; 2]>,
        clearance: Option<f64>,
        min_width: Option<f64>,
        thermal_gap: Option<f64>,
        spoke_width: Option<f64>,
        priority: u32,
        pads: ZonePads,
        /// A patch of the pour or plane of `net` on a layer (issue #1608, [`RouteZone::patch`]):
        /// the pour is kept and the zone's settings hold inside its outline.
        patch: bool,
        lock: bool,
    },
    /// The net's whole record (`shape` `None`), or one shape of it. A locked one is refused.
    Delete { net: String, shape: Option<Shape> },
    /// Lock (`on`) or unlock the net (`shape` `None`) or one shape. Locking a net writes its
    /// record again with its pads as they are now.
    Lock {
        net: String,
        shape: Option<Shape>,
        on: bool,
    },
    /// Track `track` of the net (numbered from 1) with its ends at `from` and `to`: what the
    /// editor's drag of a track's end makes. An arc is moved with its middle, `mid` (a shove
    /// moves one whole, issue 1009); an arc given no `mid`, a straight track given one, and a
    /// locked track are refused.
    MoveTrack {
        net: String,
        track: usize,
        from: [f64; 2],
        mid: Option<[f64; 2]>,
        to: [f64; 2],
    },
    /// Via `via` of the net (numbered from 1) at `at`. A locked via is refused.
    MoveVia {
        net: String,
        via: usize,
        at: [f64; 2],
    },
    /// The net's record as `after` (`None`: no record), refused unless the file has `before`
    /// now: the editor's undo and redo of an edit, which put back the record it changed. A
    /// lock does not refuse it, as it puts back what the person had.
    Restore {
        net: String,
        before: Option<NetRoutes>,
        after: Option<NetRoutes>,
    },
}

impl Edit {
    /// The net the edit changes.
    pub fn net(&self) -> &str {
        match self {
            Edit::AddTrack { net, .. }
            | Edit::AddVia { net, .. }
            | Edit::AddZone { net, .. }
            | Edit::Delete { net, .. }
            | Edit::Lock { net, .. }
            | Edit::MoveTrack { net, .. }
            | Edit::MoveVia { net, .. }
            | Edit::Restore { net, .. } => net,
        }
    }
}

/// Why [`edit`] did not change the file.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// The edit is refused, and why: a shape that breaks the design rules, a locked shape, a net
    /// or shape the board or the file does not have. The file is as it was.
    Refused(String),
    /// It could not be tried: the file or the board could not be read.
    Failed(String),
}

impl From<String> for Refusal {
    fn from(e: String) -> Self {
        Refusal::Failed(e)
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Refused(e) | Refusal::Failed(e) => f.write_str(e),
        }
    }
}

/// Make `change` to `routes` for `board` (placed, with no routes on it), or refuse it and leave
/// `routes` as it was. An added or moved shape and a record put back are refused when the board
/// with it has an error of the design rules check that it did not have before, checked where the
/// board changes ([`new_errors_near`], issue #1471); a lock (which writes the record again with
/// its pads as they are) of a record whose pads moved when the board has an error of that
/// record's own copper where it ran to a pad that moved ([`moved_copper_errors`]), whatever
/// other errors the net or the board has (issues #1328 and #1507). Says what it did.
pub fn edit(board: &Placed, routes: &mut Routes, change: &Edit) -> Result<String, Refusal> {
    edit_all(board, routes, std::slice::from_ref(change))
}

/// [`edit`] of several changes at once (a track drawn in several segments, the tracks that meet
/// at a corner moved together, a track drawn with the copper of other nets shoved out of its way
/// in the editor): all are made, or none. The changes may be of several nets, each made to its
/// own net's record in the order given. The design rules check is made once, on the board with
/// all of them, in the neighbourhoods of what they change.
pub fn edit_all(board: &Placed, routes: &mut Routes, changes: &[Edit]) -> Result<String, Refusal> {
    edit_all_counted(board, routes, changes).0
}

/// The work of the check of an edit ([`edit_all_counted`]): the design rules checks it made and
/// the items they looked at (tracks, vias, zones and pads).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditCounts {
    pub checks: usize,
    pub items: usize,
}

impl EditCounts {
    pub(crate) fn count(&mut self, board: &Routed) {
        self.checks += 1;
        self.items += board.tracks.len()
            + board.vias.len()
            + board.zones.len()
            + board
                .placed
                .designed
                .parts
                .iter()
                .map(|p| p.footprint.pads.len())
                .sum::<usize>();
    }
}

/// [`edit_all`], and the work its check did.
pub fn edit_all_counted(
    board: &Placed,
    routes: &mut Routes,
    changes: &[Edit],
) -> (Result<String, Refusal>, EditCounts) {
    let mut counts = EditCounts::default();
    let result = edit_all_with(
        board,
        routes,
        changes,
        &mut Checking {
            counts: &mut counts,
            before: None,
            found: Vec::new(),
        },
    )
    .map(|said| summary(&said));
    (result, counts)
}

/// What [`edit_all_with`] (which says what it did, a sentence for each change) keeps between
/// the edits of a batch ([`batch`], issue #1472): the work
/// of the checks, the board with the routes as they are now (so that the next edit does not put
/// the whole file on the board again for its `before`), and the findings that refused the edit.
pub(crate) struct Checking<'a> {
    pub counts: &'a mut EditCounts,
    /// `board` with the routes of the file as they are before the edit, when it is known.
    pub before: Option<Routed>,
    /// The new errors of the design rules check that refused the last edit, in the routes
    /// file's frame.
    pub found: Vec<netsmith_geom::DrcFinding>,
}

pub(crate) fn edit_all_with(
    board: &Placed,
    routes: &mut Routes,
    changes: &[Edit],
    checking: &mut Checking,
) -> Result<Vec<String>, Refusal> {
    checking.found.clear();
    if changes.is_empty() {
        return Err(Refusal::Refused("no change to make".to_string()));
    }
    let mut hashes: HashMap<&str, String> = HashMap::new();
    // The nets of the changes that the board has no more, whose records are deleted.
    let mut gone: HashSet<&str> = HashSet::new();
    for change in changes {
        let net = change.net();
        if hashes.contains_key(net) || gone.contains(net) {
            continue;
        }
        let Some(hash) = netsmith_pcb::pad_hash(board, net) else {
            // A record of a net the board no longer has can only be deleted, whole (issue
            // #1329): nothing of it is drawn, and `fab` and the note of `routes show` tell the
            // person to delete it.
            let record = routes
                .boards
                .get(&board.designed.name)
                .and_then(|t| t.nets.get(net));
            let deletes = changes
                .iter()
                .filter(|c| c.net() == net)
                .all(|c| matches!(c, Edit::Delete { shape: None, .. }));
            match record {
                Some(_) if deletes => {
                    gone.insert(net);
                    continue;
                }
                Some(_) => {
                    return Err(Refusal::Refused(format!(
                        "the board {} has no net `{net}`, so its record in the routes file can only be deleted whole: `netsmith routes delete --net {net}`",
                        board.designed.name
                    )));
                }
                None => {
                    return Err(Refusal::Refused(format!(
                        "the board {} has no net `{net}`",
                        board.designed.name
                    )));
                }
            }
        };
        hashes.insert(net, hash);
    }
    let check = changes.iter().any(|c| {
        matches!(
            c,
            Edit::AddTrack { .. }
                | Edit::AddVia { .. }
                | Edit::AddZone { .. }
                | Edit::MoveTrack { .. }
                | Edit::MoveVia { .. }
                | Edit::Restore { .. }
        )
    });
    // The nets whose records' pads moved that a lock writes again: refused only for errors of
    // the records' own copper where it ran to a pad that moved, which the board has whether or
    // not they are locked (issues #1328 and #1507). A record whose pads did not move has nothing
    // a lock vouches for: its errors are the design rules check's to report.
    let stale = |net: &str| {
        routes
            .boards
            .get(&board.designed.name)
            .and_then(|t| t.nets.get(net))
            .is_some_and(|r| hashes.get(net).is_some_and(|h| *h != r.pads))
    };
    let mut locking: Vec<&str> = changes
        .iter()
        .filter_map(|c| match c {
            Edit::Lock { net, on: true, .. } if stale(net) => Some(net.as_str()),
            _ => None,
        })
        .collect();
    locking.sort_unstable();
    locking.dedup();
    let mut next = routes.clone();
    let zoned = next
        .boards
        .get(&board.designed.name)
        .map(zoned_layers)
        .unwrap_or_default();
    let table = next.boards.entry(board.designed.name.clone()).or_default();
    let mut said: Vec<String> = Vec::new();
    for change in changes {
        let net = change.net();
        if gone.contains(net) {
            // Whatever is locked in it: the net is not on the board, so it cannot be unlocked
            // (`routes unlock` needs the net), and none of its copper is drawn.
            let record = table.nets.remove(net).unwrap_or_default();
            let locked = record.lock
                || record.tracks.iter().any(|t| t.lock)
                || record.vias.iter().any(|v| v.lock)
                || record.zones.iter().any(|z| z.lock);
            let mut text = format!(
                "deleted net {net}'s record ({} shape(s)), a net the board does not have",
                record.shapes()
            );
            if locked {
                text.push_str(" (it, or a shape of it, was locked)");
            }
            said.push(text);
            continue;
        }
        let hash = &hashes[net];
        if let Edit::Restore { before, after, .. } = change {
            let now = record_text(&board.designed.name, net, table.nets.get(net));
            if now != record_text(&board.designed.name, net, before.as_ref()) {
                return Err(Refusal::Refused(format!(
                    "net {net}'s record in the routes file changed since that edit: it is not put back"
                )));
            }
            match after {
                Some(record) => table.nets.insert(net.to_string(), record.clone()),
                None => table.nets.remove(net),
            };
            said.push(format!("put back net {net}'s record"));
            continue;
        }
        let record = table
            .nets
            .entry(net.to_string())
            .or_insert_with(|| NetRoutes {
                pads: hash.clone(),
                ..NetRoutes::default()
            });
        said.push(change_record(board.designed(), record, change, &zoned)?);
        if matches!(change, Edit::Lock { on: true, .. }) {
            record.pads = hash.clone();
        }
        if record.shapes() == 0 && !record.lock {
            table.nets.remove(net);
        }
    }
    if table.nets.is_empty() {
        next.boards.remove(&board.designed.name);
    }
    let mut checked = None;
    if check || !locking.is_empty() {
        let before = match checking.before.take() {
            Some(b) => b,
            None => with_routes(board, routes)?.0,
        };
        let after = with_routes(board, &next)?.0;
        let refused = |checking: &mut Checking, before: Routed, e: String| {
            checking.before = Some(before);
            Err(Refusal::Refused(e))
        };
        if let Some(e) = new_zone_error(&before, &after) {
            return refused(
                checking,
                before,
                format!("refused: {e}, and the routes file is not changed"),
            );
        }
        if check {
            let new = new_errors_near(&before, &after, checking.counts)?;
            if !new.is_empty() {
                let text = format!(
                    "refused: the design rules check finds {} new error(s) with it, and the routes file is not changed:\n  {}",
                    new.len(),
                    new.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("\n  ")
                );
                checking.found = new;
                return refused(checking, before, text);
            }
        }
        for net in locking {
            let own = moved_copper_errors(&after, net)?;
            if !own.is_empty() {
                checking.before = Some(before);
                return Err(Refusal::Refused(format!(
                    "refused: the design rules check finds {} error(s) of net {net}'s own copper where it ran to a pad that moved; move or delete those shapes (`netsmith routes delete --net {net} --track N`) and lock again, and the routes file is not changed:\n  {}",
                    own.len(),
                    own.join("\n  ")
                )));
            }
        }
        checked = Some(after);
    }
    // The board with the routes as they are now, for the next edit of a batch.
    checking.before = checked;
    *routes = next;
    // One sentence for each change.
    Ok(said)
}

/// How far round a changed track the check of an edit looks for a piece of a fill it cut off
/// (`pad_island_cut`, issue #1509), in mm: the reach of `routes join-pad`'s tries, so a pad that
/// command could join is in view.
const CUT_REACH: f64 = 5.0;

/// The errors of the design rules check that `after` has and `before` does not, as
/// [`new_errors`] finds them, checked where the boards differ (issue #1471, [`near`]): the
/// tracks, vias and zones one has and the other does not, their boxes grown by the board's
/// largest space, and the findings with a place there, of the check of each board cut to those
/// boxes grown once more. The rest of the board is the same on both and is not looked at, so an
/// edit costs what its neighbourhood holds, not the board. A rule whose finding can lie far from
/// the copper that makes it (a fill's island, the current of a branch of a net) is left to the
/// check of the whole board, `board drc` and `fab`, as the ends left open are ([`drc_errors`]).
/// A piece of a fill with pads of its net that the edit's track cuts off from the rest of the
/// fill (`pad_island_cut`, a warning, issue #1509), or that the edit's via cuts off (issue
/// #1524), is refused too, when the piece lies wholly within [`CUT_REACH`] of the changed tracks
/// and vias: what would otherwise only `fab`'s router see, and join.
fn new_errors_near(
    before: &Routed,
    after: &Routed,
    counts: &mut EditCounts,
) -> Result<Vec<netsmith_geom::DrcFinding>, String> {
    let mut changed: Vec<netsmith_pcb::Rect> = Vec::new();
    changed.extend(differ(&before.tracks, &after.tracks).map(near::track_box));
    changed.extend(differ(&before.vias, &after.vias).map(near::via_box));
    changed.extend(
        differ(&before.zones, &after.zones)
            .filter_map(|z| netsmith_pcb::Rect::around(z.outline.iter().copied())),
    );
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let reach = near::reach(before).max(near::reach(after));
    let hoods: Vec<netsmith_pcb::Rect> = changed.iter().map(|r| r.expanded(reach)).collect();
    let wides = near::clusters(hoods.iter().map(|h| h.expanded(reach)).collect());
    let in_hood = |f: &netsmith_geom::DrcFinding| {
        // A finding's place is in the routes file's frame ([`drc_findings`]).
        let at = Pt::new(f.at.x, f.at.y) + before.placed.designed.outline.min;
        hoods.iter().any(|h| near::holds(h, at))
    };
    // A track that cuts a pad's piece of a fill off from the rest of it (`pad_island_cut`, issue
    // #1509), or a via that does (issue #1524), is judged on the board cut wider, [`CUT_REACH`]
    // round the changed tracks and vias, since the piece reaches further than the space round
    // them; a piece that reaches the edge of those boxes may go on outside them, and is not
    // judged (`DrcExtras::open`).
    // Only a track over a fill of another net on its layer, or a via over one, can cut one.
    let fills = near::zones_of(after);
    let over_fill = |t: &&netsmith_pcb::Track| {
        let r = near::track_box(t);
        fills.iter().any(|z| {
            z.net != t.net
                && z.layers.contains(&t.layer)
                && netsmith_pcb::Rect::around(z.outline.iter().copied())
                    .is_some_and(|o| near::meets(&o, &r))
        })
    };
    // A via of another net over a fill can cut one too, as a pad can (issue #1524).
    let via_over_fill = |v: &&netsmith_pcb::Via| {
        let r = near::via_box(v);
        fills.iter().any(|z| {
            z.net != v.net
                && netsmith_pcb::Rect::around(z.outline.iter().copied())
                    .is_some_and(|o| near::meets(&o, &r))
        })
    };
    let tracks: Vec<netsmith_pcb::Rect> = differ(&before.tracks, &after.tracks)
        .filter(over_fill)
        .map(near::track_box)
        .chain(
            differ(&before.vias, &after.vias)
                .filter(via_over_fill)
                .map(near::via_box),
        )
        .map(|r| r.expanded(CUT_REACH + reach))
        .collect();
    let cut_wides = near::clusters(tracks.iter().map(|h| h.expanded(reach)).collect());
    let errors = |whole: &Routed, counts: &mut EditCounts| -> Result<Vec<_>, String> {
        let local = near::local(whole, &near::zones_of(whole), &wides);
        counts.count(&local);
        let mut found: Vec<(String, netsmith_geom::DrcFinding)> = drc_findings_with(
            &local,
            &whole.designed().check_rules(),
            &crate::fab::drc_extras(whole),
            false,
        )?
        .into_iter()
        .filter(|f| in_hood(f))
        .map(|f| (f.to_string(), f))
        .collect();
        if !cut_wides.is_empty() {
            let local = near::local(whole, &near::zones_of(whole), &cut_wides);
            // Its items are counted with the edit's check; it is not a check of shapes of its
            // own.
            let checks = counts.checks;
            counts.count(&local);
            counts.checks = checks;
            let extras = netsmith_geom::DrcExtras {
                open: cut_wides
                    .iter()
                    .map(|w| netsmith_geom::Bounds {
                        min: netsmith_geom::Pt::new(w.min.x, w.min.y),
                        max: netsmith_geom::Pt::new(w.max.x, w.max.y),
                    })
                    .collect(),
                ..crate::fab::drc_extras(whole)
            };
            found.extend(
                drc_findings_with(&local, &whole.designed().check_rules(), &extras, true)?
                    .into_iter()
                    // The finding's place is what cut the piece, which can be copper the edit
                    // did not change (a pad that the new track closes the gap to, issue #1524);
                    // `open` already keeps the pieces to the boxes round the change.
                    .filter(|f| f.rule == netsmith_geom::DrcRule::PadIslandCut)
                    .map(|f| (f.to_string(), f)),
            );
        }
        Ok(found)
    };
    let mut old: Vec<String> = errors(before, counts)?
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    let mut new = Vec::new();
    for (text, e) in errors(after, counts)? {
        match old.iter().position(|o| *o == text) {
            Some(k) => {
                old.swap_remove(k);
            }
            None => new.push(e),
        }
    }
    Ok(new)
}

/// The items of `a` that `b` does not have and of `b` that `a` does not have, each as many
/// times as it is missing.
fn differ<'a, T: std::fmt::Debug + PartialEq>(
    a: &'a [T],
    b: &'a [T],
) -> impl Iterator<Item = &'a T> {
    // The items the two share at the start and at the end are the same: an edit adds a shape or
    // a few to one net's record, and the rest of the board is as it was, so only what lies
    // between is compared by its text (a batch of edits, issue #1472, makes this the most of a
    // check's own work).
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[head..], &b[head..]);
    let tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    // An item is the same item when everything it holds is (its text, as the routes file
    // keeps places to 0.000001 mm).
    let mut left: HashMap<String, Vec<&'a T>> = HashMap::new();
    for t in a {
        left.entry(format!("{t:?}")).or_default().push(t);
    }
    let mut added = Vec::new();
    for t in b {
        match left.get_mut(&format!("{t:?}")).and_then(Vec::pop) {
            Some(_) => {}
            None => added.push(t),
        }
    }
    left.into_values().flatten().chain(added)
}

/// What stops the zones of `after` being filled (two zones of different nets with the same
/// priority that overlap, say), when it did not stop those of `before`: the design rules check
/// does not fill them, and `fab` stops on it. What stops a fill is the zones alone (their
/// outlines, nets and priorities), so boards with the same zones are not filled (issue #1471).
/// What a changed zone stops lies where it is: each board is filled with the zones whose boxes
/// meet a changed zone's (grown by the board's largest space) and the copper there alone, so a
/// zone added to a board of many costs its neighbours, not every zone's fill (issue #1472).
fn new_zone_error(before: &Routed, after: &Routed) -> Option<String> {
    if before.zones == after.zones {
        return None;
    }
    let reach = near::reach(before).max(near::reach(after));
    let boxes: Vec<netsmith_pcb::Rect> = near::clusters(
        differ(&before.zones, &after.zones)
            .filter_map(|z| netsmith_pcb::Rect::around(z.outline.iter().copied()))
            .map(|r| r.expanded(reach))
            .collect(),
    );
    let error = |whole: &Routed| {
        let meets = |z: &&netsmith_pcb::BoardZone| {
            netsmith_pcb::Rect::around(z.outline.iter().copied())
                .is_some_and(|r| boxes.iter().any(|b| near::meets(&r, b)))
        };
        let zones: Vec<_> = whole.zones.iter().filter(meets).cloned().collect();
        if zones.is_empty() {
            return None;
        }
        let mut b = near::local(whole, &[], &boxes);
        b.zones = zones;
        b.placed.designed.planes = whole.placed.designed.planes.clone();
        b.placed.designed.pours = whole.placed.designed.pours.clone();
        b.zone_fills()
            .err()
            .map(|e| e.0.trim_start_matches("the board's copper: ").to_string())
    };
    let new = error(after)?;
    (error(before).as_ref() != Some(&new)).then_some(new)
}

/// What several changes did, in a line: each thing said once, with how many times.
pub(crate) fn summary(said: &[String]) -> String {
    let mut out: Vec<(&str, usize)> = Vec::new();
    for s in said {
        match out.iter_mut().find(|(t, _)| t == s) {
            Some((_, n)) => *n += 1,
            None => out.push((s, 1)),
        }
    }
    out.into_iter()
        .map(|(s, n)| {
            if n == 1 {
                s.to_string()
            } else {
                format!("{s} ({n} times)")
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// [`edit`] of the routes file at `file`, written when the edit is made. Says what it did and
/// the file it wrote.
pub fn edit_file(board: &Placed, file: &Path, change: &Edit) -> Result<String, Refusal> {
    edit_file_all(board, file, std::slice::from_ref(change))
}

/// [`edit_all`] of the routes file at `file`, written when the edits are made.
pub fn edit_file_all(board: &Placed, file: &Path, changes: &[Edit]) -> Result<String, Refusal> {
    let mut routes = load(file)?;
    let said = edit_all(board, &mut routes, changes)?;
    save(file, &routes)?;
    Ok(format!("{said}; wrote {}", file.display()))
}

/// [`edit_file_all`], and the new islands the vias the changes add cut a pour, a plane or a zone
/// into ([`crate::via_pockets`], issue #1668): what `routes add-via` notes, which does not refuse
/// the change.
pub fn edit_file_all_noting(
    board: &Placed,
    file: &Path,
    changes: &[Edit],
) -> Result<(String, Vec<crate::via_pockets::Pocket>), Refusal> {
    let mut routes = load(file)?;
    let before = routes.clone();
    let said = edit_all(board, &mut routes, changes)?;
    save(file, &routes)?;
    let places: Vec<Pt> = changes
        .iter()
        .filter_map(|c| match c {
            Edit::AddVia { at, .. } => Some(Pt::new(at[0], at[1]) + board.designed.outline.min),
            _ => None,
        })
        .collect();
    let pockets = if places.is_empty() {
        Vec::new()
    } else {
        let after = with_routes(board, &routes)?.0;
        let diameter = after
            .vias
            .iter()
            .filter(|v| places.iter().any(|p| p.distance(v.at) < 1e-6))
            .map(|v| v.diameter)
            .fold(0.0, f64::max);
        crate::via_pockets::Pockets::new().of_change_at(
            &with_routes(board, &before)?.0,
            &after,
            &places,
            diameter,
        )?
    };
    Ok((format!("{said}; wrote {}", file.display()), pockets))
}

/// The most vias a group of `routes add-via` may have (`--count`): a row longer than this is a
/// slip of the hand, and the design rules check of every via is made once for all of them.
pub const MOST_VIAS_IN_A_GROUP: usize = 64;

/// The places of a row of `count` vias side by side, `pitch` mm between centres, along x and
/// centred on `at` (issue #1114: `netsmith routes add-via --count N --pitch MM --at X,Y`). A
/// row of one is `at` itself. Places are rounded to the 0.000001 mm the routes file keeps.
pub fn via_row(at: [f64; 2], count: usize, pitch: f64) -> Result<Vec<[f64; 2]>, Refusal> {
    if count == 0 || count > MOST_VIAS_IN_A_GROUP {
        return Err(Refusal::Refused(format!(
            "a group has 1 to {MOST_VIAS_IN_A_GROUP} vias, not {count}"
        )));
    }
    if !(pitch.is_finite() && pitch > 0.0) {
        return Err(Refusal::Refused(format!(
            "the pitch of a group of vias must be above 0 mm, not {pitch}"
        )));
    }
    let to_um = |v: f64| (v * 1e6).round() / 1e6;
    let first = at[0] - pitch * (count - 1) as f64 / 2.0;
    Ok((0..count)
        .map(|i| [to_um(first + pitch * i as f64), to_um(at[1])])
        .collect())
}

/// The via of the process that ends on `layers` (issue #1071): the through via for `None` or
/// for the top and the bottom, else the blind or the buried via of that span the process makes
/// ([`netsmith_pcb::stage::Routed::via_offers`]), refused with the spans it does make when it makes
/// none.
pub fn via_offer(
    board: &Designed,
    layers: Option<&[netsmith_pcb::LayerId; 2]>,
) -> Result<netsmith_pcb::ViaOffer, Refusal> {
    let offers = board.via_offers();
    let through = *offers.last().expect("every process makes a through via");
    let Some(&[a, b]) = layers else {
        return Ok(through);
    };
    let n = board.copper_count();
    let span = netsmith_pcb::ViaSpan::between(a, b, n);
    let (top, bottom) = span.positions(n);
    if a != b && top == 0 && bottom + 1 == n as usize {
        return Ok(through);
    }
    if let Some(o) = offers.iter().find(|o| o.span == Some(span)) {
        return Ok(*o);
    }
    let made: Vec<String> = offers
        .iter()
        .map(|o| match o.span {
            Some(s) => format!("{},{}", s.from.word(), s.to.word()),
            None => "top,bottom (the through via)".to_string(),
        })
        .collect();
    Err(Refusal::Refused(format!(
        "the process makes no via from `{}` to `{}`: the vias it makes end on {}",
        a.word(),
        b.word(),
        made.join(", ")
    )))
}

/// The text of one net's record as the routes file writes it, or `None` for no record: what the
/// editor keeps to undo an edit and hands back to put the record back ([`Edit::Restore`]). Two
/// records are the same when their texts are, to the 0.000001 mm the file keeps.
pub fn record_text(board: &str, net: &str, record: Option<&NetRoutes>) -> Option<String> {
    let record = record?;
    let mut routes = Routes::default();
    routes
        .boards
        .entry(board.to_string())
        .or_default()
        .nets
        .insert(net.to_string(), record.clone());
    Some(routes.to_text())
}

/// The record a [`record_text`] holds, or `None` for none.
pub fn record_of_text(
    board: &str,
    net: &str,
    text: Option<&str>,
) -> Result<Option<NetRoutes>, String> {
    let Some(text) = text else {
        return Ok(None);
    };
    let mut routes = Routes::parse(text, "the record").map_err(|e| e.to_string())?;
    routes
        .boards
        .remove(board)
        .and_then(|mut b| b.nets.remove(net))
        .map(Some)
        .ok_or_else(|| format!("the text holds no record of net {net} of {board}"))
}

/// `board`'s layers that a zone of the routes file's table is on, each with the zone's net,
/// of the zones that are not patches (a patch restates no pour, issue #1608).
fn zoned_layers(table: &netsmith_pcb::BoardRoutes) -> Vec<(netsmith_pcb::LayerId, String)> {
    table
        .nets
        .iter()
        .flat_map(|(net, r)| {
            r.zones
                .iter()
                .filter(|z| !z.patch)
                .flat_map(|z| z.layers.iter())
                .filter_map(|l| netsmith_pcb::LayerId::of_word(l))
                .map(move |l| (l, net.clone()))
        })
        .collect()
}

fn change_record(
    board: &Designed,
    record: &mut NetRoutes,
    change: &Edit,
    zoned: &[(netsmith_pcb::LayerId, String)],
) -> Result<String, Refusal> {
    let missing = |net: &str, what: &str, n: usize, have: usize| {
        Refusal::Refused(format!(
            "net {net} has no {what} {n} in the routes file (it has {have}; `netsmith routes show` numbers them)"
        ))
    };
    match change {
        Edit::AddTrack {
            net,
            layer,
            width,
            from,
            mid,
            to,
            lock,
        } => {
            if !layer.is_outer() && !board.signal_layers().contains(layer) {
                return Err(Refusal::Refused(format!(
                    "`{}` is not a signal layer of the board: a track is drawn on `top`, `bottom` or an inner layer the process declares a signal layer (`.process.{}.use &= \"signal\"`)",
                    layer.word(),
                    layer.word()
                )));
            }
            record.tracks.push(RouteTrack {
                layer: *layer,
                width: width.unwrap_or_else(|| board.track_width_on(net, *layer)),
                from: *from,
                mid: *mid,
                to: *to,
                lock: *lock,
            });
            Ok(format!("added a track to net {net}"))
        }
        Edit::AddVia {
            net,
            at,
            diameter,
            drill,
            layers,
            lock,
        } => {
            let offer = via_offer(board, layers.as_ref())?;
            record.vias.push(RouteVia {
                at: *at,
                diameter: diameter.unwrap_or(offer.diameter),
                drill: drill.unwrap_or(offer.drill),
                layers: offer
                    .span
                    .map(|s| vec![s.from.word().to_string(), s.to.word().to_string()])
                    .unwrap_or_default(),
                lock: *lock,
            });
            Ok(match offer.span {
                Some(s) => format!(
                    "added a {} via from {} to {} to net {net}",
                    if s.is_blind() { "blind" } else { "buried" },
                    s.from.word(),
                    s.to.word()
                ),
                None => format!("added a via to net {net}"),
            })
        }
        Edit::AddZone {
            net,
            layers,
            outline,
            clearance,
            min_width,
            thermal_gap,
            spoke_width,
            priority,
            pads,
            patch,
            lock,
        } => {
            let mut zone = RouteZone::new(board, layers.clone(), outline.clone());
            zone.patch = *patch;
            zone.clearance = clearance.unwrap_or(zone.clearance);
            zone.min_width = min_width.unwrap_or(zone.min_width);
            zone.thermal_gap = thermal_gap.unwrap_or(zone.thermal_gap);
            zone.spoke_width = spoke_width.unwrap_or(zone.spoke_width);
            zone.priority = *priority;
            zone.pads = *pads;
            zone.lock = *lock;
            zone.check(board).map_err(Refusal::Refused)?;
            if zone.clearance < board.rules.clearance {
                return Err(Refusal::Refused(format!(
                    "the zone's clearance {} mm is less than the process's space between copper, {} mm",
                    zone.clearance, board.rules.clearance
                )));
            }
            if zone.min_width < board.rules.min_track_width {
                return Err(Refusal::Refused(format!(
                    "the zone's minimum width {} mm is less than the narrowest track the process makes, {} mm",
                    zone.min_width, board.rules.min_track_width
                )));
            }
            let edge = board.edge();
            if let Some(p) = zone
                .outline
                .iter()
                .find(|p| !edge.contains(board.outline.min + Pt::new(p[0], p[1])))
            {
                return Err(Refusal::Refused(format!(
                    "the zone's corner ({}, {}) is off the board (the places are mm from the outline's top left corner, which is (0, 0); the board is {} by {} mm)",
                    p[0],
                    p[1],
                    board.outline.width(),
                    board.outline.height()
                )));
            }
            let words = layers.join(" and ");
            record.zones.push(zone);
            // A zone of the pour's or the plane's own net restates it, unless it is a patch of it
            // (issue #1608); one of another net cuts it (issue #1314).
            let mut replaced: Vec<String> = Vec::new();
            let mut patched: Vec<String> = Vec::new();
            let mut cut: Vec<String> = Vec::new();
            // The layers where `patch` changes nothing: no pour or plane of the zone's net.
            let mut idle: Vec<String> = Vec::new();
            for l in layers.iter() {
                let Some(layer) = netsmith_pcb::LayerId::of_word(l) else {
                    continue;
                };
                let process = board
                    .pours
                    .iter()
                    .filter(|p| p.layer == layer)
                    .map(|p| p.net.as_str())
                    .chain(
                        board
                            .planes
                            .iter()
                            .filter(|p| p.layer == layer)
                            .map(|p| p.net.as_str()),
                    )
                    .next();
                let Some(theirs) = process else {
                    if *patch {
                        idle.push(l.clone());
                    }
                    continue;
                };
                let restated = zoned.iter().any(|(k, n)| *k == layer && n == theirs);
                if theirs == net.as_str() {
                    if *patch {
                        patched.push(l.clone());
                    } else if !restated {
                        replaced.push(l.clone());
                    }
                } else {
                    if *patch {
                        idle.push(l.clone());
                    }
                    if !restated {
                        cut.push(format!("{l} ({theirs})"));
                    }
                }
            }
            let mut said = format!("added a zone to net {net} on {words}");
            if !replaced.is_empty() {
                said.push_str(&format!(
                    "; the design's pour or plane on {} is not drawn now: a zone of its own net restates it",
                    replaced.join(" and ")
                ));
            }
            if !patched.is_empty() {
                said.push_str(&format!(
                    "; it patches the design's pour or plane on {}: the pour is kept, and the zone's settings hold inside its outline",
                    patched.join(" and ")
                ));
            }
            if !cut.is_empty() {
                said.push_str(&format!(
                    "; the design's pour or plane on {} is drawn round it: the zone has the area it covers",
                    cut.join(" and ")
                ));
            }
            if !idle.is_empty() {
                said.push_str(&format!(
                    "; `patch` changes nothing on {}: no pour or plane of net {net} is there",
                    idle.join(" and ")
                ));
            }
            Ok(said)
        }
        Edit::Delete { net, shape: None } => {
            let locked = record.lock
                || record.tracks.iter().any(|t| t.lock)
                || record.vias.iter().any(|v| v.lock)
                || record.zones.iter().any(|z| z.lock);
            if locked {
                return Err(Refusal::Refused(format!(
                    "net {net} or a shape of it is locked: unlock it first (`netsmith routes unlock`)"
                )));
            }
            let n = record.shapes();
            record.tracks.clear();
            record.vias.clear();
            record.zones.clear();
            Ok(format!("deleted net {net}'s record ({n} shape(s))"))
        }
        Edit::Delete {
            net,
            shape: Some(Shape::Track(n)),
        } => {
            let have = record.tracks.len();
            let t = record
                .tracks
                .get(n.wrapping_sub(1))
                .ok_or_else(|| missing(net, "track", *n, have))?;
            if t.lock {
                return Err(Refusal::Refused(format!(
                    "track {n} of net {net} is locked: unlock it first"
                )));
            }
            record.tracks.remove(n - 1);
            Ok(format!("deleted track {n} of net {net}"))
        }
        Edit::Delete {
            net,
            shape: Some(Shape::Via(n)),
        } => {
            let have = record.vias.len();
            let v = record
                .vias
                .get(n.wrapping_sub(1))
                .ok_or_else(|| missing(net, "via", *n, have))?;
            if v.lock {
                return Err(Refusal::Refused(format!(
                    "via {n} of net {net} is locked: unlock it first"
                )));
            }
            record.vias.remove(n - 1);
            Ok(format!("deleted via {n} of net {net}"))
        }
        Edit::Delete {
            net,
            shape: Some(Shape::Zone(n)),
        } => {
            let have = record.zones.len();
            let z = record
                .zones
                .get(n.wrapping_sub(1))
                .ok_or_else(|| missing(net, "zone", *n, have))?;
            if z.lock {
                return Err(Refusal::Refused(format!(
                    "zone {n} of net {net} is locked: unlock it first"
                )));
            }
            record.zones.remove(n - 1);
            Ok(format!("deleted zone {n} of net {net}"))
        }
        Edit::Lock {
            net,
            shape: None,
            on,
        } => {
            record.lock = *on;
            Ok(format!(
                "{} net {net}",
                if *on { "locked" } else { "unlocked" }
            ))
        }
        Edit::Lock {
            net,
            shape: Some(shape),
            on,
        } => {
            let word = if *on { "locked" } else { "unlocked" };
            match *shape {
                Shape::Track(n) => {
                    let have = record.tracks.len();
                    record
                        .tracks
                        .get_mut(n.wrapping_sub(1))
                        .ok_or_else(|| missing(net, "track", n, have))?
                        .lock = *on;
                    Ok(format!("{word} track {n} of net {net}"))
                }
                Shape::Via(n) => {
                    let have = record.vias.len();
                    record
                        .vias
                        .get_mut(n.wrapping_sub(1))
                        .ok_or_else(|| missing(net, "via", n, have))?
                        .lock = *on;
                    Ok(format!("{word} via {n} of net {net}"))
                }
                Shape::Zone(n) => {
                    let have = record.zones.len();
                    record
                        .zones
                        .get_mut(n.wrapping_sub(1))
                        .ok_or_else(|| missing(net, "zone", n, have))?
                        .lock = *on;
                    Ok(format!("{word} zone {n} of net {net}"))
                }
            }
        }
        Edit::MoveTrack {
            net,
            track: n,
            from,
            mid,
            to,
        } => {
            let have = record.tracks.len();
            let t = record
                .tracks
                .get_mut(n.wrapping_sub(1))
                .ok_or_else(|| missing(net, "track", *n, have))?;
            if t.lock {
                return Err(Refusal::Refused(format!(
                    "track {n} of net {net} is locked: unlock it first"
                )));
            }
            match (t.mid.is_some(), mid.is_some()) {
                (true, false) => {
                    return Err(Refusal::Refused(format!(
                        "track {n} of net {net} is an arc, whose ends are not moved alone: delete it and draw it again"
                    )));
                }
                (false, true) => {
                    return Err(Refusal::Refused(format!(
                        "track {n} of net {net} is straight: it has no middle to move"
                    )));
                }
                _ => {}
            }
            t.from = *from;
            t.mid = *mid;
            t.to = *to;
            Ok(format!("moved track {n} of net {net}"))
        }
        Edit::MoveVia { net, via: n, at } => {
            let have = record.vias.len();
            let v = record
                .vias
                .get_mut(n.wrapping_sub(1))
                .ok_or_else(|| missing(net, "via", *n, have))?;
            if v.lock {
                return Err(Refusal::Refused(format!(
                    "via {n} of net {net} is locked: unlock it first"
                )));
            }
            v.at = *at;
            Ok(format!("moved via {n} of net {net}"))
        }
        Edit::Restore { .. } => Err(Refusal::Failed(
            "a record put back is made by edit_all".to_string(),
        )),
    }
}

/// What `netsmith routes show` says of a board: each record, what of the file is not used, and
/// the connections left once the file's copper is on the board.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Shown {
    pub board: String,
    pub nets: Vec<ShownNet>,
    /// What of the file is not used as written.
    pub notes: Vec<String>,
    /// The connections the router would route.
    pub to_route: Vec<String>,
    /// The connections of locked nets that no copper of the file makes: left unrouted.
    pub locked_left: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ShownNet {
    pub net: String,
    pub lock: bool,
    pub tracks: Vec<RouteTrack>,
    pub vias: Vec<RouteVia>,
    pub zones: Vec<netsmith_pcb::RouteZone>,
    /// The stitching vias `fab` lays on the net's pours that the file does not have
    /// ([`netsmith_router::stitching_vias`] of the board with the file's copper, issue #1583):
    /// the file's vias and these are the net's vias on the board, whether the net is locked
    /// (the import keeps its stitching vias, and `fab` lays none) or not (the import leaves them
    /// out, and `fab` lays them again).
    pub stitching: usize,
}

impl ShownNet {
    /// How many shapes of the file the net has (its stitching vias are none of them).
    pub fn shapes(&self) -> usize {
        self.tracks.len() + self.vias.len() + self.zones.len()
    }
}

/// [`Shown`] of `board` (placed, with no routes) and `routes`.
pub fn show(board: &Placed, routes: &Routes) -> Result<Shown, String> {
    let (fixed, notes) = with_routes(board, routes)?;
    let mut stitching: std::collections::BTreeMap<String, usize> = Default::default();
    for via in netsmith_router::stitching_vias(&fixed) {
        *stitching.entry(via.net).or_default() += 1;
    }
    let mut nets: Vec<ShownNet> = routes
        .boards
        .get(&board.designed.name)
        .map(|t| {
            t.nets
                .iter()
                .map(|(net, r)| ShownNet {
                    net: net.clone(),
                    lock: r.lock,
                    tracks: r.tracks.clone(),
                    vias: r.vias.clone(),
                    zones: r.zones.clone(),
                    stitching: stitching.remove(net).unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    // A stitched net the file has no record of: its stitching vias are on the board all the same.
    for (net, count) in stitching {
        nets.push(ShownNet {
            net,
            lock: false,
            tracks: Vec::new(),
            vias: Vec::new(),
            zones: Vec::new(),
            stitching: count,
        });
    }
    nets.sort_by(|a, b| a.net.cmp(&b.net));
    let (mut to_route, mut locked_left) = (Vec::new(), Vec::new());
    for line in fixed.ratsnest().lines {
        if fixed.fixed.is_locked(&line.net) {
            locked_left.push(line.to_string());
        } else {
            to_route.push(line.to_string());
        }
    }
    Ok(Shown {
        board: board.designed.name.clone(),
        nets,
        notes,
        to_route,
        locked_left,
    })
}

impl Shown {
    /// The text for a person: each net's record with its shapes numbered from 1, as `routes
    /// delete`, `lock` and `unlock` name them.
    pub fn text(&self) -> String {
        self.text_moved([0.0, 0.0])
    }

    /// [`Shown::text`] with its places moved by `by`, mm (into another frame than the file's).
    pub fn text_moved(&self, by: [f64; 2]) -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        // To a micrometre, so that a moved place is said as the file would say it.
        let um = |v: f64| {
            let r = (v * 1e6).round() / 1e6;
            if r == 0.0 { 0.0 } else { r }
        };
        let pt = |p: [f64; 2]| format!("({}, {})", um(p[0] + by[0]), um(p[1] + by[1]));
        for n in &self.nets {
            let _ = writeln!(
                s,
                "net {}{}: {} track(s), {} via(s){}",
                n.net,
                if n.lock { " (locked)" } else { "" },
                n.tracks.len(),
                n.vias.len(),
                if n.zones.is_empty() {
                    String::new()
                } else {
                    format!(", {} zone(s)", n.zones.len())
                }
            );
            if n.stitching > 0 {
                let _ = writeln!(
                    s,
                    "  and {} stitching via(s) `fab` lays on the pour's grid, not in the file: {} via(s) on the board",
                    n.stitching,
                    n.vias.len() + n.stitching
                );
            }
            for (i, t) in n.tracks.iter().enumerate() {
                let layer = t.layer.word();
                let mid = t
                    .mid
                    .map(|m| format!(" through {}", pt(m)))
                    .unwrap_or_default();
                let _ = writeln!(
                    s,
                    "  track {}: {layer}, {} mm, {}{mid} to {}{}",
                    i + 1,
                    t.width,
                    pt(t.from),
                    pt(t.to),
                    if t.lock { " (locked)" } else { "" }
                );
            }
            for (i, v) in n.vias.iter().enumerate() {
                let _ = writeln!(
                    s,
                    "  via {}: {}, {} mm, drill {} mm{}",
                    i + 1,
                    pt(v.at),
                    v.diameter,
                    v.drill,
                    if v.lock { " (locked)" } else { "" }
                );
            }
            for (i, z) in n.zones.iter().enumerate() {
                let _ = writeln!(
                    s,
                    "  zone {}: {}, priority {}, {} corners from {}, {} hole(s){}{}",
                    i + 1,
                    z.layers.join(" and "),
                    z.priority,
                    z.outline.len(),
                    pt(z.outline.first().copied().unwrap_or_default()),
                    z.holes.len(),
                    if z.patch { ", a patch of the pour" } else { "" },
                    if z.lock { " (locked)" } else { "" }
                );
            }
        }
        if self.nets.iter().all(|n| n.shapes() == 0) {
            let _ = writeln!(s, "{}: the routes file fixes no copper", self.board);
        }
        for note in &self.notes {
            let _ = writeln!(s, "warning: {note}");
        }
        let _ = writeln!(
            s,
            "the router would route {} connection(s):",
            self.to_route.len()
        );
        for l in &self.to_route {
            let _ = writeln!(s, "  {l}");
        }
        if !self.locked_left.is_empty() {
            let _ = writeln!(
                s,
                "{} connection(s) of locked nets have no copper, and stay unrouted:",
                self.locked_left.len()
            );
            for l in &self.locked_left {
                let _ = writeln!(s, "  {l}");
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routes_file_is_beside_the_layout_file() {
        assert_eq!(
            beside_layout(Path::new("src/main.pcb.toml")),
            PathBuf::from("src/main.routes.toml")
        );
        assert_eq!(
            routes_path(Path::new("src/main.nsm")),
            PathBuf::from("src/main.routes.toml")
        );
    }

    /// The LED example placed, a fixture of `netsmith-pcb` (15 by 7 mm; nets GND, VCC and
    /// `net-led.anode`).
    fn led() -> netsmith_pcb::stage::Routed {
        serde_json::from_str(include_str!(
            "../../netsmith-pcb/tests/fixtures/led.board.json"
        ))
        .expect("a fixture is the JSON of a routed board")
    }

    fn zone(net: &str, outline: Vec<[f64; 2]>, priority: u32) -> Edit {
        Edit::AddZone {
            net: net.into(),
            layers: vec!["top".into()],
            outline,
            clearance: None,
            min_width: None,
            thermal_gap: None,
            spoke_width: None,
            priority,
            pads: ZonePads::Thermal,
            patch: false,
            lock: false,
        }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }

    fn refusal(r: Result<String, Refusal>) -> String {
        match r {
            Err(Refusal::Refused(e)) => e,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn a_zone_takes_the_designs_plane_settings_and_the_nets_record_is_made() {
        let board = led();
        let mut routes = Routes::default();
        let said = edit(
            &board.placed,
            &mut routes,
            &zone("GND", board_outline(&board.placed.designed), 0),
        )
        .unwrap();
        assert_eq!(said, "added a zone to net GND on top");
        let record = &routes.boards[&board.placed.designed.name].nets["GND"];
        assert_eq!(
            record.pads,
            netsmith_pcb::pad_hash(&board.placed, "GND").unwrap()
        );
        let z = &record.zones[0];
        assert_eq!(z.layers, ["top"]);
        assert_eq!(z.clearance, board.placed.designed.rules.plane_clearance);
        assert_eq!(
            (z.min_width, z.thermal_gap, z.spoke_width),
            (0.25, 0.5, 0.5)
        );
        // The board's outline is drawn in by the least space to the edge.
        let e = board.placed.designed.rules.copper_to_edge;
        assert_eq!(z.outline[0], [e, e]);
        assert_eq!(
            z.outline[2],
            [
                board.placed.designed.outline.width() - e,
                board.placed.designed.outline.height() - e
            ]
        );
    }

    #[test]
    fn an_arc_is_moved_whole_with_its_middle_and_never_by_its_ends_alone() {
        // Issue 1009: a shove moves an arc whole.
        let board = led();
        let mut routes = Routes::default();
        let track = |from: [f64; 2], mid: Option<[f64; 2]>, to: [f64; 2]| Edit::AddTrack {
            net: "GND".into(),
            layer: netsmith_pcb::LayerId::Bottom,
            width: Some(0.2),
            from,
            mid,
            to,
            lock: false,
        };
        edit(
            &board.placed,
            &mut routes,
            &track([7.0, 1.6], Some([8.0, 1.1]), [9.0, 1.6]),
        )
        .unwrap();
        edit(
            &board.placed,
            &mut routes,
            &track([11.0, 1.4], None, [12.0, 1.4]),
        )
        .unwrap();
        let mv = |n: usize, from: [f64; 2], mid: Option<[f64; 2]>, to: [f64; 2]| Edit::MoveTrack {
            net: "GND".into(),
            track: n,
            from,
            mid,
            to,
        };
        let said = edit(
            &board.placed,
            &mut routes,
            &mv(1, [7.0, 1.8], Some([8.0, 1.3]), [9.0, 1.8]),
        )
        .unwrap();
        assert_eq!(said, "moved track 1 of net GND");
        let arc = &routes.boards[&board.placed.designed.name].nets["GND"].tracks[0];
        assert_eq!(
            (arc.from, arc.mid, arc.to),
            ([7.0, 1.8], Some([8.0, 1.3]), [9.0, 1.8])
        );
        let before = routes.clone();
        let alone = refusal(edit(
            &board.placed,
            &mut routes,
            &mv(1, [7.0, 2.0], None, [9.0, 2.0]),
        ));
        assert!(alone.contains("is an arc"), "{alone}");
        let straight = refusal(edit(
            &board.placed,
            &mut routes,
            &mv(2, [11.0, 1.6], Some([11.5, 1.7]), [12.0, 1.6]),
        ));
        assert!(straight.contains("is straight"), "{straight}");
        assert_eq!(routes, before);
    }

    #[test]
    fn a_zone_is_numbered_locked_and_deleted_like_a_track() {
        let board = led();
        let mut routes = Routes::default();
        let add = |routes: &mut Routes, x| {
            edit(
                &board.placed,
                routes,
                &zone("GND", rect(x, 1.0, 3.0, 3.0), 0),
            )
            .unwrap()
        };
        add(&mut routes, 1.0);
        add(&mut routes, 5.0);
        let lock = |on| Edit::Lock {
            net: "GND".into(),
            shape: Some(Shape::Zone(2)),
            on,
        };
        let delete = |n| Edit::Delete {
            net: "GND".into(),
            shape: Some(Shape::Zone(n)),
        };
        edit(&board.placed, &mut routes, &lock(true)).unwrap();
        let before = routes.clone();
        let said = refusal(edit(&board.placed, &mut routes, &delete(2)));
        assert!(said.contains("zone 2 of net GND is locked"), "{said}");
        // A locked zone keeps the record from being deleted whole.
        let whole = Edit::Delete {
            net: "GND".into(),
            shape: None,
        };
        let said = refusal(edit(&board.placed, &mut routes, &whole));
        assert!(said.contains("is locked"), "{said}");
        assert_eq!(routes, before);
        // A zone the record does not have is refused, with how many it has.
        let said = refusal(edit(&board.placed, &mut routes, &delete(3)));
        assert!(
            said.contains("has no zone 3 in the routes file (it has 2"),
            "{said}"
        );
        edit(&board.placed, &mut routes, &lock(false)).unwrap();
        edit(&board.placed, &mut routes, &delete(2)).unwrap();
        assert_eq!(
            routes.boards[&board.placed.designed.name].nets["GND"]
                .zones
                .len(),
            1
        );
        // Delete of the record takes its zones, and the board's table with it.
        edit(&board.placed, &mut routes, &whole).unwrap();
        assert!(routes.boards.is_empty(), "{routes:?}");
    }

    #[test]
    fn lock_is_refused_only_for_errors_of_the_records_own_copper() {
        // Issue #1328: two records whose pads moved since they were written. GND's track runs
        // over a pad of VCC, a short of GND's own copper; VCC's track lies inside its other pad.
        let mut board = led();
        board.tracks.clear();
        board.vias.clear();
        let o = board.placed.designed.outline.min;
        let pad = |net: &str, k: usize| {
            let r = &board
                .placed
                .designed
                .nets
                .iter()
                .find(|n| n.name == net)
                .unwrap()
                .pads[k];
            let part = board.designed().part(&r.refdes).unwrap();
            let c = part.pad_centre(part.footprint.pads_numbered(&r.number).next().unwrap());
            [c.x - o.x, c.y - o.y]
        };
        let (vcc, other, layer) = (pad("VCC", 0), pad("VCC", 1), netsmith_pcb::LayerId::Top);
        let track = |from: [f64; 2], to: [f64; 2]| netsmith_pcb::RouteTrack {
            layer,
            width: 0.2,
            from,
            mid: None,
            to,
            lock: false,
        };
        let stale = |t| NetRoutes {
            pads: "0000000000000000".into(),
            tracks: vec![t],
            ..NetRoutes::default()
        };
        let mut routes = Routes::default();
        let table = routes
            .boards
            .entry(board.placed.designed.name.clone())
            .or_default();
        table.nets.insert(
            "GND".into(),
            stale(track([vcc[0] - 1.0, vcc[1]], [vcc[0] + 1.0, vcc[1]])),
        );
        table.nets.insert(
            "VCC".into(),
            stale(track(other, [other[0], other[1] + 0.05])),
        );
        let lock = |net: &str| Edit::Lock {
            net: net.into(),
            shape: None,
            on: true,
        };

        // GND's own copper shorts: refused, and the error listed.
        let before = routes.clone();
        let said = refusal(edit(&board.placed, &mut routes, &lock("GND")));
        assert!(said.contains("of net GND's own copper"), "{said}");
        assert_eq!(routes, before);

        // VCC is locked although the board has GND's error, which names a pad of VCC.
        let said = edit(&board.placed, &mut routes, &lock("VCC")).unwrap();
        assert!(said.contains("VCC"), "{said}");
        let record = &routes.boards[&board.placed.designed.name].nets["VCC"];
        assert!(record.lock);
        assert_eq!(
            Some(&record.pads),
            netsmith_pcb::pad_hash(&board.placed, "VCC").as_ref()
        );
        assert!(
            !drc_errors(&with_routes(&board.placed, &routes).unwrap().0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn lock_is_refused_only_for_errors_where_the_record_ran_to_a_pad_that_moved() {
        // Issue #1507: GND's record, whose pads moved, runs from J1.2 round the parts to D1.1,
        // with a spur up from J1.2 that runs into nothing, where a pad was. VCC tracks crossing
        // GND's copper far from that end (the spur near J1.2, the path to D1.1) are the design
        // rules check's to report and do not stop the lock; one crossing the open end does, and
        // is the error the refusal names.
        let mut board = led();
        board.tracks.clear();
        board.vias.clear();
        let o = board.placed.designed.outline.min;
        let pad = |net: &str, k: usize| {
            let r = &board
                .placed
                .designed
                .nets
                .iter()
                .find(|n| n.name == net)
                .unwrap()
                .pads[k];
            let part = board.designed().part(&r.refdes).unwrap();
            let c = part.pad_centre(part.footprint.pads_numbered(&r.number).next().unwrap());
            [c.x - o.x, c.y - o.y]
        };
        let (j1, d1) = (pad("GND", 1), pad("GND", 0));
        let track = |from: [f64; 2], to: [f64; 2]| netsmith_pcb::RouteTrack {
            layer: netsmith_pcb::LayerId::Top,
            width: 0.2,
            from,
            mid: None,
            to,
            lock: false,
        };
        let low = 6.3;
        let gnd = NetRoutes {
            pads: "0000000000000000".into(),
            tracks: vec![
                track(j1, [j1[0], low]),
                track([j1[0], low], [d1[0], low]),
                track([d1[0], low], d1),
                track(j1, [j1[0], 0.8]),
            ],
            ..NetRoutes::default()
        };
        let far = vec![
            track([8.0, low - 0.5], [8.0, low + 0.4]),
            track([j1[0] - 0.4, j1[1] - 1.4], [j1[0] + 0.4, j1[1] - 1.4]),
        ];
        let at_the_end = track([j1[0] - 0.4, 1.0], [j1[0] + 0.4, 1.0]);
        let vcc = |tracks| NetRoutes {
            pads: netsmith_pcb::pad_hash(&board.placed, "VCC").unwrap(),
            tracks,
            ..NetRoutes::default()
        };
        let mut routes = Routes::default();
        let table = routes
            .boards
            .entry(board.placed.designed.name.clone())
            .or_default();
        table.nets.insert("GND".into(), gnd);
        table
            .nets
            .insert("VCC".into(), vcc([far.clone(), vec![at_the_end]].concat()));
        let lock = Edit::Lock {
            net: "GND".into(),
            shape: None,
            on: true,
        };
        let crossings = |routes: &Routes| {
            drc_errors(&with_routes(&board.placed, routes).unwrap().0)
                .unwrap()
                .into_iter()
                .filter(|e| e.contains("[tracks_crossing]"))
                .count()
        };
        assert_eq!(crossings(&routes), 3);

        // The crossing at the open end refuses, and is the one error named.
        let before = routes.clone();
        let said = refusal(edit(&board.placed, &mut routes, &lock));
        assert!(
            said.contains(
                "finds 1 error(s) of net GND's own copper where it ran to a pad that moved"
            ),
            "{said}"
        );
        let end = format!("at ({:.3}, 1.000)", j1[0]);
        assert!(said.contains(&end), "{end}: {said}");
        assert_eq!(routes, before);

        // With it gone, the crossing far from the moved pad does not stop the lock.
        routes
            .boards
            .get_mut(&board.placed.designed.name)
            .unwrap()
            .nets
            .insert("VCC".into(), vcc(far));
        edit(&board.placed, &mut routes, &lock).unwrap();
        let record = &routes.boards[&board.placed.designed.name].nets["GND"];
        assert!(record.lock);
        assert_eq!(
            Some(&record.pads),
            netsmith_pcb::pad_hash(&board.placed, "GND").as_ref()
        );
        assert_eq!(crossings(&routes), 2);
    }

    #[test]
    fn a_record_of_a_net_the_board_has_not_is_deleted_whole() {
        // Issue #1329.
        let board = led();
        let mut routes = Routes::default();
        edit(
            &board.placed,
            &mut routes,
            &zone("GND", rect(1.0, 1.0, 3.0, 3.0), 0),
        )
        .unwrap();
        edit(
            &board.placed,
            &mut routes,
            &zone("VCC", rect(6.0, 1.0, 3.0, 3.0), 0),
        )
        .unwrap();
        let table = routes.boards.get_mut(&board.placed.designed.name).unwrap();
        let mut old = table.nets.remove("GND").unwrap();
        old.zones[0].lock = true;
        table.nets.insert("OLD".into(), old);
        let delete = |shape| Edit::Delete {
            net: "OLD".into(),
            shape,
        };
        // A shape of it cannot be named, and the file is as it was.
        let before = routes.clone();
        let said = refusal(edit(
            &board.placed,
            &mut routes,
            &delete(Some(Shape::Zone(1))),
        ));
        assert!(
            said.contains("has no net `OLD`") && said.contains("deleted whole"),
            "{said}"
        );
        assert_eq!(routes, before);
        // The record goes, locked or not, and the others stay.
        let said = edit(&board.placed, &mut routes, &delete(None)).unwrap();
        assert_eq!(
            said,
            "deleted net OLD's record (1 shape(s)), a net the board does not have (it, or a shape of it, was locked)"
        );
        let nets: Vec<_> = routes.boards[&board.placed.designed.name]
            .nets
            .keys()
            .collect();
        assert_eq!(nets, ["VCC"]);
        // Nothing of it left: refused as any net the board has not.
        let said = refusal(edit(&board.placed, &mut routes, &delete(None)));
        assert!(said.contains("has no net `OLD`"), "{said}");
    }

    #[test]
    fn a_zone_off_the_board_or_against_another_nets_is_refused_and_the_file_kept() {
        let board = led();
        let mut routes = Routes::default();
        edit(
            &board.placed,
            &mut routes,
            &zone("GND", rect(1.0, 1.0, 6.0, 5.0), 0),
        )
        .unwrap();
        let before = routes.clone();
        let mut refused = |change: Edit| {
            let said = refusal(edit(&board.placed, &mut routes, &change));
            assert_eq!(routes, before, "{said}");
            said
        };

        // A corner past the board's edge, quoted in the routes file's places.
        let said = refused(zone("VCC", rect(10.0, 1.0, 6.0, 2.0), 0));
        assert!(said.contains("corner (16, 1) is off the board"), "{said}");
        // Two zones of different nets with the same priority that overlap: KiCad would choose.
        let said = refused(zone("VCC", rect(5.0, 2.0, 5.0, 3.0), 0));
        assert!(said.contains("have the same priority (0)"), "{said}");
        assert!(said.contains("the routes file is not changed"), "{said}");
        // A clearance the process does not make.
        let mut thin = zone("VCC", rect(8.0, 2.0, 2.0, 2.0), 0);
        if let Edit::AddZone { clearance, .. } = &mut thin {
            *clearance = Some(0.01);
        }
        let said = refused(thin);
        assert!(
            said.contains("less than the process's space between copper"),
            "{said}"
        );
        // A layer the board does not have, a zone of two corners, a net it does not have.
        let mut inner = zone("VCC", rect(8.0, 2.0, 2.0, 2.0), 0);
        if let Edit::AddZone { layers, .. } = &mut inner {
            *layers = vec!["inner1".into()];
        }
        assert!(refused(inner).contains("`inner1`"));
        assert!(refused(zone("VCC", vec![[1.0, 1.0], [2.0, 2.0]], 0)).contains("three or more"));
        let said = refused(zone("NOPE", rect(1.0, 1.0, 1.0, 1.0), 0));
        assert!(said.contains("has no net `NOPE`"), "{said}");

        // With the higher priority the zone has the area, and is added.
        edit(
            &board.placed,
            &mut routes,
            &zone("VCC", rect(5.0, 2.0, 5.0, 3.0), 1),
        )
        .unwrap();
        assert_eq!(
            routes.boards[&board.placed.designed.name].nets["VCC"].zones[0].priority,
            1
        );
    }

    #[test]
    fn a_zone_that_takes_the_place_of_a_pour_says_so() {
        let mut board = led();
        board.placed.designed.pours.push(netsmith_pcb::BoardPour {
            layer: netsmith_pcb::LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        let mut routes = Routes::default();
        let said = edit(
            &board.placed,
            &mut routes,
            &zone("GND", rect(1.0, 1.0, 3.0, 3.0), 0),
        )
        .unwrap();
        assert!(
            said.contains("the design's pour or plane on top is not drawn now"),
            "{said}"
        );
        // Once the file has a zone there, the next says nothing of it.
        let said = edit(
            &board.placed,
            &mut routes,
            &zone("GND", rect(5.0, 1.0, 3.0, 3.0), 0),
        )
        .unwrap();
        assert_eq!(said, "added a zone to net GND on top");
    }

    #[test]
    fn a_track_that_cuts_a_pads_piece_of_a_zone_off_from_its_via_is_refused() {
        // Issue #1509: a GND zone round D1's GND pad (D1.1 at 11.8, 4.2) with a GND via above
        // it; a VCC track across the zone between the two cuts the pad's piece off from the via,
        // which the check's connectivity (a pad joined by the zone's outline) does not see.
        let board = led();
        let mut routes = Routes::default();
        edit_all(
            &board.placed,
            &mut routes,
            &[
                zone("GND", rect(10.4, 1.0, 3.4, 5.5), 0),
                Edit::AddVia {
                    net: "GND".into(),
                    at: [13.3, 1.8],
                    diameter: None,
                    drill: None,
                    layers: None,
                    lock: false,
                },
            ],
        )
        .unwrap();
        let track = |to: f64| Edit::AddTrack {
            net: "VCC".into(),
            layer: netsmith_pcb::LayerId::Top,
            width: Some(0.2),
            from: [10.0, 3.0],
            mid: None,
            to: [to, 3.0],
            lock: false,
        };
        let kept = routes.clone();
        let e = refusal(edit(&board.placed, &mut routes, &track(14.2)));
        assert!(
            e.contains("[pad_island_cut]")
                && e.contains("a track of VCC cuts a piece of the pour of GND")
                && e.contains("nothing else joins D1.1 on it to the net"),
            "{e}"
        );
        assert_eq!(routes, kept, "a refused edit leaves the file as it was");
        // A track that goes only part of the way across leaves the via and the pad on one piece.
        let mut routes = kept;
        edit(&board.placed, &mut routes, &track(11.5)).unwrap();
    }

    #[test]
    fn a_via_that_cuts_a_pads_piece_of_a_zone_off_from_its_via_is_refused() {
        // Issue #1524: the board of the test before, with a VCC track that goes part of the way
        // across the GND zone; a VCC via in the gap left closes it.
        let board = led();
        let mut routes = Routes::default();
        let track = Edit::AddTrack {
            net: "VCC".into(),
            layer: netsmith_pcb::LayerId::Top,
            width: Some(0.2),
            from: [10.0, 3.0],
            mid: None,
            to: [11.5, 3.0],
            lock: false,
        };
        let via = |net: &str, at: [f64; 2]| Edit::AddVia {
            net: net.into(),
            at,
            diameter: None,
            drill: None,
            layers: None,
            lock: false,
        };
        edit_all(
            &board.placed,
            &mut routes,
            &[
                zone("GND", rect(10.4, 1.0, 3.4, 5.5), 0),
                via("GND", [13.3, 1.8]),
            ],
        )
        .unwrap();
        edit(&board.placed, &mut routes, &track).unwrap();
        let kept = routes.clone();
        let e = refusal(edit(&board.placed, &mut routes, &via("VCC", [12.2, 3.0])));
        assert!(
            e.contains("[pad_island_cut]")
                && e.contains("cuts a piece of the pour of GND")
                && e.contains("nothing else joins D1.1 on it to the net"),
            "{e}"
        );
        assert_eq!(routes, kept, "a refused edit leaves the file as it was");
        // A via of VCC away from the gap leaves the via and the pad on one piece.
        let mut routes = kept;
        edit(&board.placed, &mut routes, &via("VCC", [11.0, 6.0])).unwrap();
    }

    #[test]
    fn a_zone_of_another_net_on_a_pour_cuts_it_and_says_so() {
        let mut board = led();
        board.placed.designed.pours.push(netsmith_pcb::BoardPour {
            layer: netsmith_pcb::LayerId::Top,
            net: "GND".into(),
            stitch_pitch: None,
            thermal_gap: None,
            spoke_width: None,
            clearance: None,
            min_width: None,
            pads: None,
        });
        let mut routes = Routes::default();
        // At priority 0, as the pour is: the zone is still raised above it (issue #1314).
        let said = edit(
            &board.placed,
            &mut routes,
            &zone("VCC", rect(1.0, 1.0, 3.0, 3.0), 0),
        )
        .unwrap();
        assert!(
            said.contains("the design's pour or plane on top (GND) is drawn round it"),
            "{said}"
        );
        assert!(!said.contains("not drawn"), "{said}");
    }
}
