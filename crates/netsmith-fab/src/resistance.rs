//! The DC resistance of a net's copper between two pads or groups of pads (issue #1703), the drop
//! at a current and the heat of each piece of copper the current passes, as `netsmith board
//! resistance` prints them.
//!
//! The copper is the net's network (`netsmith_geom::Network`, the one model of current that
//! `track_current`, `via_current` and the track drop read): its tracks split where other copper
//! joins them, joined where the design rules check joins them, each leg into a pad measured to
//! the pad's centre (issue #1670, [`netsmith_geom::leg_length`]), each via a place on each of its
//! layers joined through its barrel. It is solved by its node voltages
//! (`netsmith_geom::Network::currents`), so the current divides between parallel ways as copper
//! divides it.
//!
//! # What is modelled (decided by the agent under the owner's delegation, issue #1703)
//!
//! - **A track** is `rho * length / (width * thickness)`, the resistance the track drop measures
//!   it at ([`COPPER_RESISTIVITY`], annealed copper at 20 °C, at the drawn width): in the outer
//!   copper on an outer layer and in the inner copper on an inner one; an arc by its length. Its
//!   length is the leg's (issue #1670): the copper inside a pad is the pad's.
//! - **A via** is its barrel between the copper layers, `rho * height / (pi * ((r + t)^2 - r^2))`
//!   for its finished hole of radius `r` plated `t` mm thick (the process's hole plating), the
//!   height the board's stackup puts between the two layers (or its thickness shared evenly
//!   between them when the board file has no stackup).
//! - **A pad** has no resistance: every copper end in it on a layer it has is joined at its
//!   centre. A group of pads (`R1`, every pad of the part on the net, or several named) is one
//!   terminal: the current enters or leaves by all its pads at one voltage.
//! - **Not modelled**: a pour, a plane or a zone of the routes file (its copper is an area, and
//!   no line of it is a track: the figure is of the net's tracks and vias alone, an upper bound
//!   where a pour also joins the pads, and [`Resistance::left_out`] names it), a teardrop (the
//!   copper it joins is joined, at no resistance), the resistance a track's own heat adds and
//!   the fabricator's width tolerance (the drop is the drawn copper's, as the track drop's is).
//! - **The heat** of each piece at its share of the current is IPC-2221's (ADR 0036,
//!   [`netsmith_geom::ipc2221`]), the rule of `track_current` and `via_current`: a track's rise
//!   at the narrowest finished track the tolerance allows and the width it needs at the board's
//!   allowed rise ([`TrackSizing::least_width_on`]), a via's rise and the current one carries at
//!   that rise, by its own hole.

use netsmith_geom::ipc2221::TrackSizing;
use netsmith_geom::{
    Artwork, ArtworkPad, ConductorKind, Connectivity, CopperThickness, CurrentDraw as Draw,
    CurrentFlow as Flow,
};

/// The resistivity of annealed copper at 20 °C, in ohm millimetres: the network's
/// (`netsmith_geom::COPPER_RESISTIVITY`), the track drop's.
pub use netsmith_geom::COPPER_RESISTIVITY;

/// The least share of the current counted as flowing in a piece of copper.
const SHARE_EPS: f64 = 1e-9;

/// The least share of the current a piece carries to be on the paths the current takes: listed,
/// and counted for the narrowest track and the vias. A choice of this tool's (issue #1703): a
/// loop of copper off the way carries a trickle that says nothing of the way.
pub const LISTED_SHARE: f64 = 0.01;

/// The copper of a board, as the resistance reads it: the thickness of its outer and inner
/// layers and of the plating of its holes, in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Copper {
    pub outer: f64,
    pub inner: f64,
    pub plating: f64,
}

/// What [`of`] measures: the net, its two terminals (each a list of pads, `R1.1`, or parts,
/// `R1`, every pad of the part on the net), the current (amperes, when it is known) and how the
/// board sizes copper for a current (`None` when it sizes none: then no heat is said).
#[derive(Debug, Clone)]
pub struct Ask<'a> {
    pub net: &'a str,
    pub from: &'a [String],
    pub to: &'a [String],
    pub current: Option<f64>,
    /// The current that heats the copper, in amperes, where it is less than `current`: the
    /// net's rms current (issue #1690), which the heat is judged at while the drop stays at
    /// `current`.
    pub heating: Option<f64>,
    pub copper: Copper,
    pub sizing: Option<TrackSizing>,
}

/// What a piece of copper is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Track,
    Via,
}

/// One piece of copper the current passes: a track between two joins, or a via.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Segment {
    pub kind: Kind,
    /// A track's layer; a via's top and bottom layers, joined by `-`.
    pub layer: String,
    /// A track's ends, the way the current flows; a via's place twice.
    pub from: (f64, f64),
    pub to: (f64, f64),
    /// A track's drawn width, or a via's finished hole, in mm.
    pub width: f64,
    /// A track's length, or a via's barrel between the layers the current passes, in mm.
    pub length: f64,
    /// Its resistance, in ohms.
    pub resistance: f64,
    /// The share of the current it carries.
    pub share: f64,
    /// The current, in amperes, and what it drops, in volts, when the current is known; its
    /// rise is at its share of the heating current where the net has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop: Option<f64>,
    /// Its temperature rise by IPC-2221, in kelvin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rise: Option<f64>,
    /// A track's least width for its current at the allowed rise, in mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<f64>,
    /// The most current a via carries at the allowed rise, in amperes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carries: Option<f64>,
    /// Whether it rises more than the board allows: the track is narrower than it needs, or the
    /// via carries more than it can.
    pub over: bool,
}

/// The narrowest track the current passes.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Narrowest {
    pub width: f64,
    pub layer: String,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub share: f64,
}

/// The resistance of a net's copper between two terminals, and what the current does in it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Resistance {
    pub net: String,
    /// The pads of each terminal, as `R1.1`.
    pub from: Vec<String>,
    pub to: Vec<String>,
    /// In ohms.
    pub resistance: f64,
    /// The current, in amperes, and the voltage it drops, in volts, when it is known.
    pub current: Option<f64>,
    pub drop: Option<f64>,
    /// The rms current the heat is judged at, in amperes, where it is less than `current`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heating: Option<f64>,
    /// The temperature rise the board allows, in kelvin: what `over` is judged against.
    pub allowed_rise: Option<f64>,
    /// The narrowest track on the paths the current takes, if it passes any.
    pub narrowest: Option<Narrowest>,
    /// The vias on the paths the current takes.
    pub vias: usize,
    /// The pieces that carry [`LISTED_SHARE`] of the current or more, the hottest first (the
    /// largest share first where the heat is not known).
    pub segments: Vec<Segment>,
    /// The copper of the net the resistance leaves out: each pour, plane or zone, by its layers.
    pub left_out: Vec<String>,
    /// The work of the solve, a count ([`netsmith_geom::Currents::work`]): the places of the
    /// loops solved directly and the iterations of those solved by conjugate gradients.
    pub iterations: usize,
}

/// The pads of `art` on `net` that `names` name: `R1.1` the pads numbered 1 of R1, `R1` every
/// pad of R1 on the net. An error names one that names none.
fn terminal(pads: &[&ArtworkPad], net: &str, names: &[String]) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for name in names {
        let (part, number) = match name.split_once('.') {
            Some((p, n)) => (p, Some(n)),
            None => (name.as_str(), None),
        };
        let found: Vec<usize> = (0..pads.len())
            .filter(|&d| pads[d].part == part && number.is_none_or(|n| pads[d].number == n))
            .collect();
        if found.is_empty() {
            return Err(format!("{name} is no pad of net {net}"));
        }
        for d in found {
            if !out.contains(&d) {
                out.push(d);
            }
        }
    }
    Ok(out)
}

/// The resistance of `ask.net`'s copper between `ask.from` and `ask.to`, as the header says.
/// An error when a terminal names no pad of the net, when the two share a pad, or when no copper
/// of the net joins them.
pub fn of(art: &Artwork, ask: &Ask<'_>) -> Result<Resistance, String> {
    let net = ask.net;
    let pads: Vec<usize> = (0..art.pads.len())
        .filter(|&i| art.pads[i].is_terminal() && art.pads[i].net.as_deref() == Some(net))
        .collect();
    if pads.is_empty() {
        return Err(format!("the board has no pad on net {net}"));
    }
    let named: Vec<&ArtworkPad> = pads.iter().map(|&i| &art.pads[i]).collect();
    let a = terminal(&named, net, ask.from)?;
    let b = terminal(&named, net, ask.to)?;
    if let Some(&d) = a.iter().find(|d| b.contains(d)) {
        return Err(format!(
            "{}.{} is in both ends: they must be two pads, or groups, apart",
            named[d].part, named[d].number
        ));
    }
    let name = |d: &usize| format!("{}.{}", named[*d].part, named[*d].number);
    let names = |set: &[usize]| set.iter().map(name).collect::<Vec<_>>();
    let apart = || {
        format!(
            "no track or via of net {net} joins {} to {}",
            names(&a).join(","),
            names(&b).join(",")
        )
    };
    // The net's copper as the one network (the fills left out: see the header).
    let conn = Connectivity::with_fills(art, &[]);
    let network = conn.network(net);
    let places = |set: &[usize]| -> Vec<usize> {
        set.iter()
            .filter_map(|&d| conn.pad_node(pads[d]))
            .filter_map(|node| network.place(node))
            .collect()
    };
    let (from, to) = (places(&a), places(&b));
    if from.is_empty() || to.is_empty() {
        return Err(apart());
    }
    if from.iter().any(|p| to.contains(p)) {
        return Err(format!(
            "{} and {} are joined by pad copper alone: no track or via is between them",
            names(&a).join(","),
            names(&b).join(",")
        ));
    }
    let copper = CopperThickness {
        outer: ask.copper.outer,
        inner: ask.copper.inner,
        plating: ask.copper.plating,
    };
    let ohms = network.resistances(art, &copper);
    let conductance: Vec<f64> = ohms
        .iter()
        .map(|&r| if r > 0.0 { 1.0 / r } else { f64::INFINITY })
        .collect();
    // One ampere drawn at `to` and given at `from`.
    let solved = network.currents(
        &[Draw {
            places: to.clone(),
            current: 1.0,
        }],
        std::slice::from_ref(&from),
        &conductance,
    );
    let share = |k: usize| match &solved.flows[k] {
        Flow::Measured(c) => c[0],
        _ => 0.0,
    };
    // `to` is reached from `from` when the conductors at it carry the ampere in.
    let into: f64 = network
        .conductors
        .iter()
        .enumerate()
        .filter(|(_, c)| to.contains(&c.from) != to.contains(&c.to))
        .map(|(k, _)| share(k).abs())
        .sum();
    if into < 0.5 {
        return Err(apart());
    }
    // The power one ampere spends in the copper is its resistance.
    let resistance: f64 = (0..ohms.len()).map(|k| ohms[k] * share(k).powi(2)).sum();
    let rise_allowed = ask.sizing.map(|s| s.rise);
    let heights = art.copper_heights();
    // Each piece at its share, a via at the most any piece of its barrel carries.
    let mut segments: Vec<Segment> = Vec::new();
    let mut barrels: Vec<Option<(f64, usize, usize, f64)>> = vec![None; art.vias.len()];
    for (k, c) in network.conductors.iter().enumerate() {
        let flow = share(k);
        if flow.abs() <= SHARE_EPS {
            continue;
        }
        match c.kind {
            ConductorKind::Track {
                length,
                width,
                layer,
                ends,
            } => {
                // The current flows from the conductor's `from` when positive.
                let (f, t) = if flow >= 0.0 {
                    (ends[0], ends[1])
                } else {
                    (ends[1], ends[0])
                };
                segments.push(Segment {
                    kind: Kind::Track,
                    layer: art.copper[layer].clone(),
                    from: (f.x, f.y),
                    to: (t.x, t.y),
                    width,
                    length,
                    resistance: ohms[k],
                    share: flow.abs(),
                    current: None,
                    drop: None,
                    rise: None,
                    needs: None,
                    carries: None,
                    over: false,
                });
            }
            ConductorKind::Barrel { via, top, bottom } => {
                let (r, lo, hi, most) = barrels[via].get_or_insert((0.0, top, bottom, 0.0));
                *lo = (*lo).min(top);
                *hi = (*hi).max(bottom);
                *r += ohms[k];
                *most = most.max(flow.abs());
            }
        }
    }
    for (v, b) in barrels.iter().enumerate() {
        let Some((r, top, bottom, share)) = *b else {
            continue;
        };
        let via = &art.vias[v];
        segments.push(Segment {
            kind: Kind::Via,
            layer: format!("{}-{}", art.copper[top], art.copper[bottom]),
            from: (via.at.x, via.at.y),
            to: (via.at.x, via.at.y),
            width: via.drill,
            length: (heights[bottom] - heights[top]).abs(),
            resistance: r,
            share,
            current: None,
            drop: None,
            rise: None,
            needs: None,
            carries: None,
            over: false,
        });
    }
    segments.retain(|s| s.share >= LISTED_SHARE);
    for s in &mut segments {
        let Some(amps) = ask.current else { continue };
        let i = amps * s.share;
        s.current = Some(i);
        s.drop = Some(i * s.resistance);
        let Some(sizing) = ask.sizing else { continue };
        let i = ask.heating.map_or(i, |h| h * s.share);
        match s.kind {
            Kind::Track => {
                let inner = s.layer.starts_with("In");
                let rise = sizing.track_rise(i, s.width, inner);
                let needs = sizing.least_width_on(i, inner);
                s.rise = Some(rise);
                s.needs = Some(needs);
                s.over = s.width < needs - 1e-9;
            }
            Kind::Via => {
                let carries = sizing.via_capacity(s.width);
                s.rise = Some(netsmith_geom::ipc2221::via_rise(
                    i,
                    s.width,
                    sizing.via_plating,
                ));
                s.carries = Some(carries);
                s.over = i > carries * (1.0 + 1e-9);
            }
        }
    }
    segments.sort_by(|x, y| {
        let rise = |s: &Segment| s.rise.unwrap_or(0.0);
        rise(y)
            .total_cmp(&rise(x))
            .then(y.share.total_cmp(&x.share))
    });
    let narrowest = segments
        .iter()
        .filter(|s| s.kind == Kind::Track)
        .min_by(|x, y| {
            x.width
                .total_cmp(&y.width)
                .then(y.share.total_cmp(&x.share))
        })
        .map(|s| Narrowest {
            width: s.width,
            layer: s.layer.clone(),
            from: s.from,
            to: s.to,
            share: s.share,
        });
    let mut left_out: Vec<String> = art
        .zones
        .iter()
        .filter(|z| z.net.as_deref() == Some(net) && !z.outlines.is_empty())
        .map(|z| z.layers.join(","))
        .collect();
    left_out.sort();
    left_out.dedup();
    Ok(Resistance {
        net: net.to_string(),
        from: names(&a),
        to: names(&b),
        resistance,
        current: ask.current,
        drop: ask.current.map(|i| i * resistance),
        heating: ask.heating,
        allowed_rise: rise_allowed,
        narrowest,
        vias: segments.iter().filter(|s| s.kind == Kind::Via).count(),
        segments,
        left_out,
        iterations: solved.work,
    })
}

/// A number of mm to three decimals, as the tables say it.
fn mm(x: f64) -> String {
    format!("{x:.3}")
}

/// A resistance for a person: in mΩ below an ohm.
fn ohms(r: f64) -> String {
    if r < 1.0 {
        format!("{:.3} m\u{3a9}", r * 1e3)
    } else {
        format!("{r:.4} \u{3a9}")
    }
}

/// A current for a person, in A.
fn amps(i: f64) -> String {
    format!("{i:.3} A")
}

impl Resistance {
    /// The text `board resistance` prints, its places moved by `(dx, dy)` mm from the board
    /// file's frame (`--frame`).
    pub fn text_moved(&self, (dx, dy): (f64, f64)) -> String {
        use std::fmt::Write as _;
        let at = |p: (f64, f64)| format!("({}, {})", mm(p.0 + dx), mm(p.1 + dy));
        let mut out = String::new();
        let _ = writeln!(
            out,
            "net {} from {} to {}: {}",
            self.net,
            self.from.join(","),
            self.to.join(","),
            ohms(self.resistance)
        );
        match (self.current, self.drop) {
            (Some(i), Some(v)) => {
                let _ = writeln!(out, "  at {}: {:.3} mV", amps(i), v * 1e3);
                if let Some(h) = self.heating {
                    let _ = writeln!(out, "  the heat at the net's rms current, {}", amps(h));
                }
            }
            _ => {
                let _ = writeln!(
                    out,
                    "  the net's current is not known: give --amps for the drop and the heat"
                );
            }
        }
        match &self.narrowest {
            Some(n) => {
                let _ = writeln!(
                    out,
                    "  narrowest track: {} mm on {}, {} to {}, {:.1} % of the current",
                    mm(n.width),
                    n.layer,
                    at(n.from),
                    at(n.to),
                    n.share * 100.0
                );
            }
            None => {
                let _ = writeln!(out, "  no track carries the current");
            }
        }
        let _ = writeln!(out, "  vias the current passes: {}", self.vias);
        for l in &self.left_out {
            let _ = writeln!(
                out,
                "  not modelled: the net's copper area (a pour, a plane or a zone) on {l}: the figure is of its tracks and vias alone, an upper bound where the area joins the ends"
            );
        }
        let _ = writeln!(
            out,
            "  the copper the current passes ({} % of it or more), {}:",
            LISTED_SHARE * 100.0,
            match self.allowed_rise {
                Some(r) if self.current.is_some() =>
                    format!("the hottest first (IPC-2221, {r} K allowed)"),
                _ => "the largest share first".to_string(),
            }
        );
        for s in &self.segments {
            let place = match s.kind {
                Kind::Track => format!(
                    "track {} to {} on {}, {} mm wide, {} mm long",
                    at(s.from),
                    at(s.to),
                    s.layer,
                    mm(s.width),
                    mm(s.length)
                ),
                Kind::Via => format!(
                    "via at {} {}, a {} mm hole",
                    at(s.from),
                    s.layer,
                    mm(s.width)
                ),
            };
            let mut line = format!(
                "    {place}: {}, {:.1} %",
                ohms(s.resistance),
                s.share * 100.0
            );
            if let (Some(i), Some(v)) = (s.current, s.drop) {
                let _ = write!(line, ", {}, {:.3} mV", amps(i), v * 1e3);
            }
            if let Some(r) = s.rise {
                let _ = write!(line, ", rises {r:.2} K");
            }
            if let Some(w) = s.needs {
                let _ = write!(line, ", needs {} mm", mm(w));
            }
            if let Some(c) = s.carries {
                let _ = write!(line, ", carries {}", amps(c));
            }
            if s.over {
                line.push_str(", over");
            }
            let _ = writeln!(out, "{line}");
        }
        out
    }
}
