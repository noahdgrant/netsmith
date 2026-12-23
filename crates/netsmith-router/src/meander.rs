//! Length-matching meanders for diff pairs (issue #431, S11): the shorter net of a pair is
//! lengthened with a serpentine on one of its straight runs until the two nets' track lengths
//! differ by no more than the pair's skew limit, its `.skew` or [`SKEW_TARGET`] (issue #1234).
//! A net's track length is measured as `board nets` measures it, each leg into a pad of the net
//! to the pad's centre (issue #1670, `netsmith_geom::leg_length`), so the router matches by the
//! numbers the report and the design rules check's `pair_skew` read.
//! The nets of a group matched in length (a `LengthGroup`, issue #1234) are lengthened so too,
//! each shorter net towards the group's longest, until the group's spread is within its
//! tolerance; a net of a group has no partner of its own, so its meander may go anywhere along
//! it (unless it is also a net of a pair).
//!
//! **The shape.** A meander is a row of bumps on one side of a straight track, each bump a
//! trapezoid with 45 degree corners: out along a diagonal, a leg straight out, a diagonal to
//! the top, the top, and the same back down to the track. The legs of a bump and of the next are
//! one pitch `g` apart, centre to centre: the track's width and an edge gap of
//! [`SPACING_WIDTHS`] (3) widths or the net's clearance if larger, so that a meander's own turns
//! do not couple to each other. A corner is cut [`CHAMFER`] (a quarter) of the pitch from the
//! square, which leaves the top and the track between two bumps half a pitch long. A bump lower
//! than half a pitch has no leg, only its diagonals and its top, so a small skew takes a low
//! bump. All the bumps of a meander are as high as each other, at most [`MAX_AMPLITUDE`], and the
//! fewest of them that keep under it are tried first (the shortest meander along the track); then
//! more and lower ones, and the place along the run, and the side, away from the partner first.
//!
//! **Where.** On a straight track of the shorter net, the longest first, no nearer than one pitch
//! to its ends, on an interval of it that runs no nearer than the scorecard's coupled distance
//! (`netsmith_geom::COUPLED`, 0.5 mm) to the partner's track on its layer, or for a pair with an
//! impedance target (a `PairImpedance`) no nearer than twice its spacing, edge to edge, so the
//! pair's coupled run is left as it was. What those runs cannot take, a pair with no impedance
//! target takes on its coupled runs too, in a second pass, with the bumps on the side away from
//! the partner only (issue #1223): since every pair is routed at one pitch, most of a pair is
//! coupled, and a pair whose pads leave it 4 mm of skew kept it all before. A pair with an
//! impedance target keeps its coupled run whole. The meander's copper keeps every space the design rules check
//! asks of a track from the other nets' copper, holes, the edge, mask openings and rule areas
//! (`netsmith_geom::Room`, the teardrops' room), and the pitch's gap from its own net's pads,
//! vias and other tracks. A run that cannot take all the length takes what it can (three
//! quarters, a half, a quarter) and the next run the rest. No other net moves and no connection
//! changes: the meander replaces the middle of one track with a longer path between the same two
//! points.
//!
//! **The target.** The pair's `.skew`, else [`SKEW_TARGET`] 0.1 mm, the router's grid: a
//! meander is sized to add the whole skew, so a pair that has the room ends within a few µm. USB 2.0 high speed asks for a
//! skew of a few mm at most (100 ps), so 0.1 mm leaves margin everywhere netsmith's pairs go
//! (decided by the implementing agent under the owner's delegation, 2026-11-13). A pair with
//! no room keeps the skew it has, and [`add`] says what each pair was left with.
//!
//! The router draws them (`netsmith_router::route::route_with`) once the board is routed,
//! before the vias beside vias, the stitching of pours, the teardrops and the arcs at bends, so
//! those are drawn round the meander and its turns are rounded; it measures an arc along its
//! curve and draws meanders on straight tracks only, so it can top a pair up after the arcs. The
//! same board gives the same meanders: pairs, runs and places are taken in a fixed order.

use netsmith_geom::{DrcShape, LegPad, Pt as FPt, Room, leg_length, shape_gap};

use netsmith_pcb::stage::Routed;
use netsmith_pcb::{Pt, Track};

/// The skew a diff pair is matched to when its design states none, in mm: a pair whose nets'
/// track lengths differ by more gets a meander on its shorter net. A pair's own `.skew`
/// replaces it (issue #1234, `netsmith_pcb::stage::Routed::pair_skew`).
pub const SKEW_TARGET: f64 = netsmith_pcb::DEFAULT_SKEW;
pub const SPACING_WIDTHS: f64 = 3.0;
/// The highest a meander's bump stands off its track, centre to centre, in mm.
pub const MAX_AMPLITUDE: f64 = 2.0;
/// How far from the square a meander's corner is cut, as a share of the pitch between legs.
pub const CHAMFER: f64 = 0.25;
/// The shares of the length still wanted that a run is asked for, in turn, when it has no room
/// for all of it.
const SHARES: [f64; 4] = [1.0, 0.75, 0.5, 0.25];
/// The least length a meander adds, in mm: below it, nothing is drawn.
const LEAST: f64 = 0.02;
/// Where along a run a meander is tried, at most: evenly spread over the room it has.
const PLACES: usize = 24;

/// A diff pair and its skew before and after the meanders.
#[derive(Debug, Clone, PartialEq)]
pub struct Matched {
    /// The two nets, the positive first (`dp` then `dm`, a `DiffPair`'s `.p` then `.n`).
    pub p: String,
    pub n: String,
    /// The skew the pair is matched to, in mm (`netsmith_pcb::stage::Routed::pair_skew`).
    pub limit: f64,
    /// The difference of the two nets' track lengths before, in mm.
    pub before: f64,
    /// The same after.
    pub after: f64,
}

/// A group of nets matched in length (issue #1234) and its spread before and after the
/// meanders: the longest net's track length less the shortest's.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchedGroup {
    /// The path of the member that states the group.
    pub path: String,
    /// The group's routed nets, in the order of its lines.
    pub nets: Vec<String>,
    /// The spread the group is matched to, in mm.
    pub tolerance: f64,
    pub before: f64,
    pub after: f64,
}

/// What [`add`] matched: each diff pair and each group of nets matched in length.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lengths {
    pub pairs: Vec<Matched>,
    pub groups: Vec<MatchedGroup>,
}

impl Lengths {
    /// Whether the meanders changed nothing: every pair and group is left as it was.
    pub fn unchanged(&self) -> bool {
        self.pairs.iter().all(|m| m.after == m.before)
            && self.groups.iter().all(|g| g.after == g.before)
    }
}

/// The diff pairs of the board's routed nets ([`Designed::diff_pairs`](netsmith_pcb::stage::Designed::diff_pairs)): two nets whose names
/// differ only in a suffix pair of `netsmith_geom::PAIR_SUFFIXES`, in the order of their first
/// net's name, then the pairs the design states (a `PairImpedance`, a `DiffPair` or the lines of a
/// std bus such as `Can`, issue #1193), each with the skew it is matched to.
fn pairs(board: &netsmith_pcb::stage::Routed) -> Vec<(String, String, f64)> {
    let routed = |net: &str| board.tracks.iter().any(|t| t.net == net);
    board
        .designed()
        .diff_pairs_with_skew()
        .into_iter()
        .filter(|(p, n, _)| routed(p) && routed(n))
        .collect()
}

/// The groups of nets matched in length (issue #1234), each with its routed nets, in the order
/// the design states them; a group with fewer than two routed nets has nothing to match.
fn groups(board: &netsmith_pcb::stage::Routed) -> Vec<(String, Vec<String>, f64)> {
    let routed = |net: &str| board.tracks.iter().any(|t| t.net == net);
    board
        .designed()
        .intent()
        .length_groups
        .iter()
        .map(|g| {
            let nets: Vec<String> = g.nets.iter().filter(|n| routed(n)).cloned().collect();
            (g.path.clone(), nets, g.tolerance)
        })
        .filter(|(_, nets, _)| nets.len() >= 2)
        .collect()
}

/// The copper and the centre of each pad of the board, with its net: what a net's length is
/// measured to (issue #1670). The pads do not move while the meanders are drawn.
struct Pads(Vec<(Option<String>, Vec<DrcShape>, FPt)>);

impl Pads {
    fn of(board: &Routed) -> Pads {
        let pads = board
            .artwork()
            .map(|art| {
                art.pads
                    .iter()
                    .filter(|p| p.is_terminal())
                    .map(|p| (p.net.clone(), netsmith_geom::pad_copper(p), p.at))
                    .collect()
            })
            .unwrap_or_default();
        Pads(pads)
    }

    /// The pad of `net` that holds `p`.
    fn at(&self, net: &str, p: FPt) -> Option<LegPad<'_>> {
        self.0
            .iter()
            .filter(|(n, ..)| n.as_deref() == Some(net))
            .map(|(_, copper, centre)| LegPad {
                copper,
                centre: *centre,
            })
            .find(|pad| pad.holds(p))
    }
}

/// The length of `net`'s tracks, in mm, each leg into a pad of the net measured to the pad's
/// centre, as `board nets` measures it (issue #1670, `netsmith_geom::leg_length`): a track's
/// copper inside the pad its end is in does not count, and the straight distance from where it
/// enters the pad to the pad's centre does.
fn length(board: &netsmith_pcb::stage::Routed, pads: &Pads, net: &str) -> f64 {
    board
        .tracks
        .iter()
        .filter(|t| t.net == net)
        .map(|t| track_length(t, pads))
        .sum()
}

/// The length of a track's centre line, an arc's along its chords of at most 2 µm error,
/// measured to the centres of the pads of its net its ends are in.
fn track_length(t: &Track, pads: &Pads) -> f64 {
    let line: Vec<FPt> = t.centre_line().into_iter().map(fpt).collect();
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
        return 0.0;
    };
    leg_length(&line, pads.at(&t.net, first), pads.at(&t.net, last))
}

/// The longest less the shortest of the track lengths of `nets`, in mm.
fn spread(board: &netsmith_pcb::stage::Routed, pads: &Pads, nets: &[String]) -> f64 {
    let lengths: Vec<f64> = nets.iter().map(|n| length(board, pads, n)).collect();
    let most = lengths.iter().copied().fold(f64::MIN, f64::max);
    let least = lengths.iter().copied().fold(f64::MAX, f64::min);
    if lengths.is_empty() {
        0.0
    } else {
        most - least
    }
}

/// The skew of each diff pair of the board and the spread of each group of nets matched in
/// length, in mm, in the order [`add`] takes them.
pub fn skews(board: &Routed) -> (Vec<f64>, Vec<f64>) {
    let pads = Pads::of(board);
    let pairs = pairs(board)
        .iter()
        .map(|(p, n, _)| (length(board, &pads, p) - length(board, &pads, n)).abs())
        .collect();
    let groups = groups(board)
        .iter()
        .map(|(_, nets, _)| spread(board, &pads, nets))
        .collect();
    (pairs, groups)
}

/// Lengthen the shorter nets of each group of nets matched in length towards its longest, and
/// then the shorter net of each diff pair, with meanders where they have room, and say what
/// spread and skew each is left with. The groups go first: a pair in a group (a strobe of a byte
/// lane) is matched within itself after its nets have their group's length.
pub fn add(board: &mut Routed) -> Lengths {
    let pads = Pads::of(board);
    let mut out = Lengths::default();
    for (path, nets, tolerance) in groups(board) {
        let before = spread(board, &pads, &nets);
        if before > tolerance {
            let longest = nets
                .iter()
                .map(|n| length(board, &pads, n))
                .fold(f64::MIN, f64::max);
            for net in &nets {
                let want = longest - length(board, &pads, net);
                // A net a routes file locks gets no copper (`netsmith_pcb::Routes`).
                if want > tolerance && !board.fixed.is_locked(net) {
                    let partner = board.designed().diff_partner(net);
                    lengthen(board, net, partner.as_deref(), want, tolerance);
                }
            }
        }
        let after = spread(board, &pads, &nets);
        out.groups.push(MatchedGroup {
            path,
            nets,
            tolerance,
            before,
            after,
        });
    }
    for (p, n, limit) in pairs(board) {
        let (lp, ln) = (length(board, &pads, &p), length(board, &pads, &n));
        let before = (lp - ln).abs();
        let (short, other) = if lp < ln { (&p, &n) } else { (&n, &p) };
        if before > limit && !board.fixed.is_locked(short) {
            lengthen(board, short, Some(other), before, limit);
        }
        let after = (length(board, &pads, &p) - length(board, &pads, &n)).abs();
        out.pairs.push(Matched {
            p,
            n,
            limit,
            before,
            after,
        });
    }
    out
}

fn fpt(p: Pt) -> FPt {
    FPt::new(p.x, p.y)
}

/// A meander planned on a track: the points that replace the track's middle, from where it
/// leaves the track to where it comes back, and the length it adds.
struct Plan {
    points: Vec<Pt>,
    added: f64,
}

/// Add up to `want` mm of track to `net` with meanders on its straight runs, stopping within
/// `limit` of it; `partner` is the other net of its diff pair, whose coupled run a meander keeps
/// clear of.
fn lengthen(board: &mut Routed, net: &str, partner: Option<&str>, want: f64, limit: f64) {
    let Ok(art) = board.artwork() else {
        return;
    };
    let rules = board.designed().check_rules();
    let extras = crate::teardrop::extras(board);
    let room = Room::new(&art, &rules, &extras);
    // The copper a routes file fixed (the first tracks) is never changed.
    let mut runs: Vec<usize> = (board.fixed.tracks..board.tracks.len())
        .filter(|&i| board.tracks[i].net == net && board.tracks[i].mid.is_none())
        .collect();
    runs.sort_by(|&a, &b| {
        let len = |i: usize| board.tracks[i].from.distance(board.tracks[i].to);
        len(b).total_cmp(&len(a)).then(a.cmp(&b))
    });
    let partner_tracks: Vec<Track> = board
        .tracks
        .iter()
        .filter(|t| Some(t.net.as_str()) == partner)
        .cloned()
        .collect();
    // The spacing of a pair with an impedance target (issue #1025), which its coupled run keeps.
    let spacing = board.designed().pair_spacing(net).map(|(_, s)| s);
    // The meanders drawn so far on this net, which later ones keep their gap from.
    let mut drawn: Vec<(usize, DrcShape)> = Vec::new();
    let mut left = want;
    // What replaces each track that gets a meander.
    let mut replaced: Vec<(usize, Vec<Pt>)> = Vec::new();
    // First where the track runs apart from its partner; then, for what is left, on its coupled
    // runs too, with the bumps on the side away from the partner (issue #1223). A pair with an
    // impedance target keeps its coupled run whole: the impedance is stated for it.
    let passes: &[bool] = if spacing.is_some() || partner.is_none() {
        &[false]
    } else {
        &[false, true]
    };
    for &in_pair in passes {
        for &i in &runs {
            if left <= limit / 2.0 {
                break;
            }
            if replaced.iter().any(|r| r.0 == i) {
                continue;
            }
            let track = board.tracks[i].clone();
            let Some(layer) = room.layer(track.layer.name()) else {
                continue;
            };
            let beside = Near {
                partner: &partner_tracks,
                spacing,
                in_pair,
            };
            let plan = SHARES.iter().find_map(|share| {
                let ask = left * share;
                (ask >= LEAST)
                    .then(|| plan(&room, &track, layer, ask, &beside, &drawn))
                    .flatten()
            });
            if let Some(plan) = plan {
                let shape = DrcShape::stroke(
                    plan.points.iter().map(|&p| fpt(p)).collect(),
                    track.width / 2.0,
                );
                drawn.push((layer, shape));
                left -= plan.added;
                replaced.push((i, plan.points));
            }
        }
    }
    // Each track with a meander becomes the track to the meander, the meander, and the track on.
    replaced.sort_by_key(|r| std::cmp::Reverse(r.0));
    for (i, points) in replaced {
        let t = board.tracks.remove(i);
        let mut path = vec![t.from];
        path.extend(points);
        path.push(t.to);
        let pieces: Vec<Track> = path
            .windows(2)
            .filter(|w| w[0].distance(w[1]) > 1e-9)
            .map(|w| Track::straight(&t.net, t.layer, w[0], w[1], t.width))
            .collect();
        board.tracks.splice(i..i, pieces);
    }
}

/// The least distance from `p` to a track of `tracks` on `layer`, centre line to centre line.
fn distance_to(tracks: &[Track], layer: netsmith_pcb::LayerId, p: Pt) -> f64 {
    tracks
        .iter()
        .filter(|t| t.layer == layer)
        .map(|t| t.distance_to(p))
        .fold(f64::INFINITY, f64::min)
}

/// The length one bump of height `a` adds, with legs `g` apart: its two diagonals of each
/// corner and two legs, less the run of track they stand over.
fn bump_adds(a: f64, g: f64) -> f64 {
    let c = (CHAMFER * g).min(a / 2.0);
    2.0 * a - 4.0 * c * (2.0 - std::f64::consts::SQRT_2)
}

/// The height of a bump that adds `len`, the inverse of [`bump_adds`].
fn bump_height(len: f64, g: f64) -> f64 {
    let low = 2.0 * CHAMFER * g;
    if len <= bump_adds(low, g) {
        // No leg: the two diagonals of each side add (2 sqrt 2 - 2) of the height.
        len / (2.0 * std::f64::consts::SQRT_2 - 2.0)
    } else {
        (len + 4.0 * CHAMFER * g * (2.0 - std::f64::consts::SQRT_2)) / 2.0
    }
}

/// The points of `count` bumps of height `a`, legs `g` apart, along `u` from `start` on the
/// side `v`: from the first point that leaves the track to the last that comes back.
fn bumps(start: Pt, u: Pt, v: Pt, count: usize, a: f64, g: f64) -> Vec<Pt> {
    let c = (CHAMFER * g).min(a / 2.0);
    let top = g - 2.0 * CHAMFER * g;
    let at = |x: f64, y: f64| Pt::new(start.x + u.x * x + v.x * y, start.y + u.y * x + v.y * y);
    let mut pts = Vec::new();
    let mut x = 0.0;
    for k in 0..count {
        if k > 0 {
            x += top;
        }
        // A bump with no leg is one diagonal each way, with no joint along it.
        let leg = a - 2.0 * c > 1e-9;
        pts.push(at(x, 0.0));
        if leg {
            pts.push(at(x + c, c));
            pts.push(at(x + c, a - c));
        }
        pts.push(at(x + 2.0 * c, a));
        pts.push(at(x + 2.0 * c + top, a));
        if leg {
            pts.push(at(x + 3.0 * c + top, a - c));
            pts.push(at(x + 3.0 * c + top, c));
        }
        x += 4.0 * c + top;
        pts.push(at(x, 0.0));
    }
    pts
}

/// The length along the track that `count` bumps of height `a` take.
fn span(count: usize, a: f64, g: f64) -> f64 {
    let c = (CHAMFER * g).min(a / 2.0);
    let top = g - 2.0 * CHAMFER * g;
    count as f64 * (4.0 * c + top) + count.saturating_sub(1) as f64 * top
}

/// The partner of the net a meander lengthens, and where the meander may go beside it.
struct Near<'a> {
    /// The partner's tracks.
    partner: &'a [Track],
    /// The pair's stated spacing, edge to edge, if it has an impedance target.
    spacing: Option<f64>,
    /// Whether the meander may stand on a run of the track coupled to the partner, its bumps on
    /// the side away from it; else only where the track runs apart from it.
    in_pair: bool,
}

/// A meander on `track` that adds `want` mm, where it keeps every space, or `None`.
fn plan(
    room: &Room<'_>,
    track: &Track,
    layer: usize,
    want: f64,
    beside: &Near<'_>,
    drawn: &[(usize, DrcShape)],
) -> Option<Plan> {
    let Near {
        partner,
        spacing,
        in_pair,
    } = *beside;
    let w = track.width;
    // How near the partner's centre line runs for the track to be coupled: the scorecard's
    // distance, or for a pair with an impedance target out to twice its spacing, edge to edge,
    // where the router's pass for pairs keeps it (a gap the target's tolerance still takes).
    let near = netsmith_geom::COUPLED.max(spacing.map_or(0.0, |s| 2.0 * s + w));
    let gap = (SPACING_WIDTHS * w).max(room.clearance(&track.net));
    let g = w + gap;
    let length = track.from.distance(track.to);
    let usable = length - 2.0 * g;
    if usable <= 0.0 {
        return None;
    }
    let u = Pt::new(
        (track.to.x - track.from.x) / length,
        (track.to.y - track.from.y) / length,
    );
    // The side away from the partner first.
    let normal = Pt::new(-u.y, u.x);
    let mid = Pt::new(
        (track.from.x + track.to.x) / 2.0,
        (track.from.y + track.to.y) / 2.0,
    );
    let toward = |v: Pt| distance_to(partner, track.layer, Pt::new(mid.x + v.x, mid.y + v.y));
    let flip = Pt::new(-normal.x, -normal.y);
    let sides = if toward(normal) >= toward(flip) {
        [normal, flip]
    } else {
        [flip, normal]
    };
    // On a coupled run, only the side away from the partner.
    let sides = if in_pair { &sides[..1] } else { &sides[..] };
    let along = |x: f64| Pt::new(track.from.x + u.x * x, track.from.y + u.y * x);
    // Whether the track between `x0` and `x1` runs coupled to the partner.
    let coupled = |x0: f64, x1: f64| {
        let steps = ((x1 - x0) / 0.05).ceil().max(1.0) as usize;
        (0..=steps).any(|k| {
            let p = along(x0 + (x1 - x0) * k as f64 / steps as f64);
            distance_to(partner, track.layer, p) <= near
        })
    };
    let most = (usable / (2.0 * g)).floor() as usize + 1;
    for count in 1..=most {
        let a = bump_height(want / count as f64, g);
        if a > MAX_AMPLITUDE {
            continue;
        }
        let s = span(count, a, g);
        if s > usable {
            break;
        }
        let slack = usable - s;
        let places = ((slack / (g / 2.0)).floor() as usize + 1).min(PLACES);
        // From the middle of the run outwards.
        let mut offsets: Vec<f64> = (0..places)
            .map(|k| {
                if places == 1 {
                    slack / 2.0
                } else {
                    slack * k as f64 / (places - 1) as f64
                }
            })
            .collect();
        offsets.sort_by(|x, y| {
            (x - slack / 2.0)
                .abs()
                .total_cmp(&(y - slack / 2.0).abs())
                .then(x.total_cmp(y))
        });
        for x0 in offsets {
            let x0 = g + x0;
            if !in_pair && coupled(x0, x0 + s) {
                continue;
            }
            for &v in sides {
                let points = bumps(along(x0), u, v, count, a, g);
                let path: Vec<FPt> = points.iter().map(|&p| fpt(p)).collect();
                let shape = DrcShape::stroke(path.clone(), w / 2.0);
                if !room.fits(&shape, &track.net, layer, false) {
                    continue;
                }
                // Off the baseline, the bumps keep the pitch's gap from the net's own copper.
                let raised: Vec<FPt> = path
                    .iter()
                    .copied()
                    .filter(|p| {
                        let d = FPt::new(p.x - track.from.x, p.y - track.from.y);
                        (d.x * v.x + d.y * v.y).abs() > 1e-9
                    })
                    .collect();
                let own = DrcShape::stroke(raised, w / 2.0);
                let from = fpt(track.from);
                let to = fpt(track.to);
                let same = |a: FPt, b: FPt| {
                    (a.dist(from) < 1e-4 && b.dist(to) < 1e-4)
                        || (a.dist(to) < 1e-4 && b.dist(from) < 1e-4)
                };
                if room.own_gap(&own, &track.net, layer, same) < gap {
                    continue;
                }
                if drawn
                    .iter()
                    .any(|(l, d)| *l == layer && shape_gap(&own, d).d < gap)
                {
                    continue;
                }
                let added = count as f64 * bump_adds(a, g);
                return Some(Plan { points, added });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsmith_geom::{DrcRule, drc_check_artwork};
    use netsmith_pcb::{BoardNet, LayerId, Rect};

    /// The LED board grown to the right, with the nets `usb.dp` and `usb.dm` and no tracks.
    fn board() -> Routed {
        let mut board = netsmith_pcb::stage::Routed::unrouted(
            crate::board_from_design(
                &crate::testlib::led_design(),
                &netsmith_kicad::Mapping::standard(),
                &crate::testlib::fixtures(),
            )
            .unwrap(),
        );
        board.placed.designed.outline = Rect {
            min: board.placed.designed.outline.min,
            max: Pt::new(
                board.placed.designed.outline.max.x + 40.0,
                board.placed.designed.outline.max.y + 20.0,
            ),
        };
        for name in ["usb.dp", "usb.dm"] {
            board.placed.designed.nets.push(BoardNet {
                name: name.into(),
                pads: Vec::new(),
            });
        }
        board.tracks.clear();
        board
    }

    fn track(net: &str, from: (f64, f64), to: (f64, f64), width: f64) -> Track {
        Track::straight(
            net,
            LayerId::Top,
            Pt::new(from.0, from.1),
            Pt::new(to.0, to.1),
            width,
        )
    }

    /// A path of tracks of `net` through `points`.
    fn path(board: &mut netsmith_pcb::stage::Routed, net: &str, points: &[(f64, f64)]) {
        let w = board.placed.designed.rules.track_width;
        for p in points.windows(2) {
            board.tracks.push(track(net, p[0], p[1], w));
        }
    }

    /// The check's findings on the pair's copper, as rule and message, but for the ends that
    /// touch nothing (these tracks join no pads).
    fn findings(board: &Routed) -> Vec<String> {
        let art = board.artwork().unwrap();
        let rules = board.designed().check_rules();
        let mut extras = crate::teardrop::extras(board);
        extras.track_angle = true;
        drc_check_artwork(&art, &rules, &extras, false)
            .findings
            .iter()
            .filter(|f| f.rule != DrcRule::TrackDangling)
            .filter(|f| {
                f.items
                    .iter()
                    .any(|i| i.net.as_deref().is_some_and(|n| n.starts_with("usb")))
            })
            .map(|f| format!("{:?}: {}", f.rule, f.message))
            .collect()
    }

    /// `usb.dp` straight; `usb.dm` beside it, then out `jog` mm and back on 45 degree jogs,
    /// which makes it 0.83 `jog` longer.
    fn skewed_pair(board: &mut netsmith_pcb::stage::Routed, jog: f64) {
        let (x, y) = (
            board.placed.designed.outline.max.x - 30.0,
            board.placed.designed.outline.max.y - 10.0,
        );
        let gap =
            board.placed.designed.rules.track_width + board.placed.designed.rules.clearance + 0.05;
        path(board, "usb.dp", &[(x, y), (x + 20.0, y)]);
        path(
            board,
            "usb.dm",
            &[
                (x, y - gap),
                (x + 5.0, y - gap),
                (x + 5.0 + jog, y - gap - jog),
                (x + 15.0 - jog, y - gap - jog),
                (x + 15.0, y - gap),
                (x + 20.0, y - gap),
            ],
        );
    }

    #[test]
    fn the_shorter_net_of_a_skewed_pair_gets_a_meander_that_matches_it_and_keeps_every_space() {
        let mut board = board();
        skewed_pair(&mut board, 2.0);
        let before = findings(&board);
        let matched = add(&mut board).pairs;
        assert_eq!(matched.len(), 1, "{matched:?}");
        let m = &matched[0];
        assert_eq!((m.p.as_str(), m.n.as_str()), ("usb.dp", "usb.dm"));
        assert!(
            (m.before - 4.0 * (2.0f64.sqrt() - 1.0)).abs() < 1e-6,
            "{m:?}"
        );
        assert!(m.after <= SKEW_TARGET, "{m:?}");
        // The meander is on the shorter net, below it (away from its partner), and between the
        // coupled runs.
        let dp: Vec<&Track> = board.tracks.iter().filter(|t| t.net == "usb.dp").collect();
        assert!(dp.len() > 3, "{dp:?}");
        let y = dp[0].from.y;
        assert!(
            dp.iter()
                .all(|t| t.from.y >= y - 1e-9 && t.to.y >= y - 1e-9)
        );
        let x0 = dp[0].from.x;
        assert!(
            dp.iter()
                .filter(|t| (t.from.y - y).abs() > 1e-9 || (t.to.y - y).abs() > 1e-9)
                .all(|t| t.from.x > x0 + 5.5 && t.to.x < x0 + 14.5)
        );
        assert_eq!(findings(&board), before);
    }

    #[test]
    fn a_track_from_a_pads_edge_and_one_from_its_centre_measure_the_same() {
        // The meanders match by `board nets`'s measure (issue #1670): a leg into a pad is
        // measured to the pad's centre, whatever copper it has inside the pad.
        let mut board = board();
        let art = board.artwork().unwrap();
        let pads = Pads::of(&board);
        let w = board.placed.designed.rules.track_width;
        let pad = art
            .pads
            .iter()
            .find(|p| {
                let net = p.net.as_deref().unwrap_or_default();
                let out = FPt::new(p.at.x + 5.0, p.at.y);
                !net.is_empty() && p.angle % 180.0 == 0.0 && pads.at(net, out).is_none()
            })
            .expect("a pad of a net");
        let net = pad.net.clone().unwrap();
        let (c, half) = (pad.at, pad.size.0 / 2.0);
        board
            .tracks
            .push(track(&net, (c.x, c.y), (c.x + 5.0, c.y), w));
        let from_centre = length(&board, &pads, &net);
        board.tracks.clear();
        board
            .tracks
            .push(track(&net, (c.x + half, c.y), (c.x + 5.0, c.y), w));
        let from_edge = length(&board, &pads, &net);
        assert!((from_centre - 5.0).abs() < 1e-6, "{from_centre}");
        assert!((from_edge - 5.0).abs() < 1e-6, "{from_edge}");
    }

    #[test]
    fn a_small_skew_takes_low_bumps_with_no_straight_joint() {
        let mut board = board();
        skewed_pair(&mut board, 0.3);
        let m = &add(&mut board).pairs[0];
        assert!(m.before > SKEW_TARGET && m.after <= SKEW_TARGET, "{m:?}");
        let dp: Vec<&Track> = board.tracks.iter().filter(|t| t.net == "usb.dp").collect();
        assert!(dp.len() > 3, "{dp:?}");
        for w in dp.windows(2) {
            let (a, b) = (w[0].to - w[0].from, w[1].to - w[1].from);
            assert!((a.x * b.y - a.y * b.x).abs() > 1e-9, "{dp:?}");
        }
    }

    #[test]
    fn a_pair_whose_shorter_net_has_no_room_is_left_as_it_was() {
        let mut board = board();
        let (x, y) = (
            board.placed.designed.outline.max.x - 30.0,
            board.placed.designed.outline.max.y - 10.0,
        );
        // `usb.dp` straight between two tracks of another net, as near as the rules allow;
        // `usb.dm` 2 mm longer, far off.
        let gap =
            board.placed.designed.rules.track_width + board.placed.designed.rules.clearance + 0.01;
        path(&mut board, "usb.dp", &[(x, y), (x + 20.0, y)]);
        path(
            &mut board,
            "GND",
            &[(x - 1.0, y + gap), (x + 21.0, y + gap)],
        );
        path(
            &mut board,
            "GND",
            &[(x - 1.0, y - gap), (x + 21.0, y - gap)],
        );
        path(&mut board, "usb.dm", &[(x, y - 6.0), (x + 22.0, y - 6.0)]);
        let tracks = board.tracks.clone();
        let matched = add(&mut board).pairs;
        assert_eq!(matched.len(), 1);
        assert!((matched[0].before - 2.0).abs() < 1e-9);
        assert_eq!(matched[0].after, matched[0].before);
        assert_eq!(board.tracks, tracks);
    }
}
