//! The copper of a branch (issue #1113): the current a track or a via cluster carries when it
//! only feeds the pins of parts that state the current of their branch.
//!
//! A pin that states `.current` (a converter's bias pin, a feedback divider's top) says that the
//! copper between its pads and the rest of its net carries at most that, and the router draws
//! that copper for it, narrower than the net's and with fewer vias. The `track_current` and
//! `via_current` rules hold such copper to the current it carries: take it out of its net's
//! copper, and the rest falls apart into pieces. When at most one piece holds a pad of no branch
//! or a pour (the trunk, which may carry the net's whole current), what flows through the copper
//! taken out is what the other pieces' branches draw, each pin counted once however many pads
//! it has. With no such piece (a net of branches only) it is all of them but the largest piece's.
//! Copper whose removal leaves one piece (it closes a loop) or two pieces of trunk is the net's,
//! and is held to the net's current as before.
//!
//! A pin need not state its current to be such a branch (issue #1333): a pin whose current the
//! model knows and is less than its net's (the design's `pin_currents`: what the rails and the
//! parts that pass a current through it carry, as a buck's feedback divider takes microamps
//! from its output) counts as one, with that current, and so does an `input` pin that nothing
//! carries a current through (an enable pin tied to a converter's input, issue #1504), with
//! none. A pad of a pin whose current is not
//! known (a capacitor's, a connector's that no rail names) is of the trunk, so the copper is
//! sized by the sum of the known currents of the pins past it and never by a guess. That sum is
//! never more than the net's own current where the net's current is known in full (issue
//! #1584): copper that would carry as much is held to the net's current, as its other copper is.
//!
//! The rules read the net's currents on its network first (issue #1767,
//! [`crate::current`]): the pins above are its draws, its other pads its supplies, and each
//! track is held to what flows in it, a loop's share by the copper's resistance (the barrels of
//! its vias among it), each via group to what flows through its barrels ([`track_held`],
//! [`vias_held`]). The pieces rule above
//! ([`current_through`]) stands in where the network does not measure the copper, and the
//! finding says why.

use std::collections::HashSet;

use super::connect::net_graph;
use super::model::{Kind, Model};

/// What copper that only feeds branches carries (issue 1373): the most, in amperes, and the
/// pins of the branches it feeds, by their paths in the design, each once.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Through {
    pub current: f64,
    pub pins: Vec<String>,
}

/// The most the copper of `removed` (indices into the model's items, all of `net`) carries, in
/// amperes, when it only feeds branches, as the header says; `None` when it may carry the net's
/// current.
pub(crate) fn current_through(m: &Model<'_>, net: &str, removed: &[usize]) -> Option<Through> {
    // The stated branches first, so that a pad of a pin in both is the stated branch's.
    let branches: Vec<&super::Branch> = (m.extras.branches.iter())
        .chain(&m.extras.pin_currents)
        .filter(|b| b.net == net)
        .collect();
    if branches.is_empty() {
        return None;
    }
    let graph = net_graph(m, net);
    let gone: HashSet<usize> = graph
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| removed.contains(i))
        .map(|(k, _)| k)
        .collect();
    if gone.len() != removed.len() {
        return None;
    }
    // The pieces round the removed copper: what its neighbours reach without it.
    let mut piece_of: Vec<Option<usize>> = vec![None; graph.adj.len()];
    let mut pieces: Vec<Vec<usize>> = Vec::new();
    for &g in &gone {
        for &start in &graph.adj[g] {
            if gone.contains(&start) || piece_of[start].is_some() {
                continue;
            }
            let id = pieces.len();
            let mut members = vec![start];
            piece_of[start] = Some(id);
            let mut k = 0;
            while k < members.len() {
                for &next in &graph.adj[members[k]] {
                    if !gone.contains(&next) && piece_of[next].is_none() {
                        piece_of[next] = Some(id);
                        members.push(next);
                    }
                }
                k += 1;
            }
            pieces.push(members);
        }
    }
    if pieces.len() < 2 {
        return None;
    }
    // Each piece: whether it is trunk, and what its branches draw.
    let mut trunks = 0;
    let mut drawn: Vec<f64> = Vec::new();
    let mut named: Vec<Vec<usize>> = Vec::new();
    for piece in &pieces {
        let mut trunk = false;
        let mut pins: HashSet<usize> = HashSet::new();
        for &node in piece {
            let Some(&item) = graph.items.get(node) else {
                // A pour of the net.
                trunk = true;
                continue;
            };
            let Kind::Pad(p) = m.items[item].kind else {
                continue;
            };
            let pad = &m.art.pads[p];
            match branches
                .iter()
                .position(|b| b.part == pad.part && b.pads.contains(&pad.number))
            {
                Some(b) => {
                    pins.insert(b);
                }
                None => trunk = true,
            }
        }
        if trunk {
            trunks += 1;
            drawn.push(f64::INFINITY);
            named.push(Vec::new());
        } else {
            drawn.push(pins.iter().map(|&b| branches[b].current).sum());
            named.push(pins.iter().copied().collect());
        }
    }
    let (current, counted): (f64, Vec<usize>) = match trunks {
        0 => {
            let largest = drawn.iter().copied().fold(0.0, f64::max);
            let skip = drawn.iter().position(|&d| d == largest);
            (
                drawn.iter().sum::<f64>() - largest,
                (0..drawn.len()).filter(|&k| Some(k) != skip).collect(),
            )
        }
        1 => (
            drawn.iter().filter(|d| d.is_finite()).sum(),
            (0..drawn.len()).filter(|&k| drawn[k].is_finite()).collect(),
        ),
        _ => return None,
    };
    let mut pins: Vec<usize> = counted
        .into_iter()
        .flat_map(|k| named[k].iter().copied())
        .collect();
    pins.sort_unstable();
    pins.dedup();
    // The pins' own currents are each at most what they carry, and several can add up to more
    // than the whole net carries (pins that state ratings, issue #1584). Copper of a net whose
    // current is known in full carries no more than that: it is held to the net's one current,
    // the number its other copper is held to.
    if let Some(whole) = m.extras.net_currents.iter().find(|c| c.net == net)
        && !whole.lower_bound
        && current >= whole.current
    {
        return None;
    }
    Some(Through {
        current,
        pins: pins.into_iter().map(|b| branches[b].path.clone()).collect(),
    })
}

/// How copper is held to a branch's current: what the words of its finding say.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum How {
    /// It only feeds the branches: all that they draw flows through it.
    Feeds,
    /// It shares what the branches draw with other copper of the net, by its resistance.
    Share,
    /// It lies in a loop through a fill whose resistance is not modelled, so it is held to all
    /// that the loop feeds: the words say which fill.
    NotMeasured(String),
}

/// What copper is held to (issue #1767): a current of its own, with the pins that draw it and
/// how it was found, or its net's; and, where the net's current model could not measure it and
/// today's rule ([`current_through`]) stands in, why, in words.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Held {
    Branch {
        through: Through,
        how: How,
        note: Option<String>,
    },
    Net {
        note: Option<String>,
    },
}

/// The currents of one net's copper on its network (issue #1767), with what the findings name.
pub(crate) struct NetFlows {
    network: crate::connectivity::Network,
    currents: crate::current::Currents,
    /// The pin of each draw, by its path in the design.
    paths: Vec<String>,
    /// The conductors of each track and via node: a track's pieces, a via's barrels.
    conductor_of: std::collections::HashMap<usize, Vec<usize>>,
}

/// The net's copper as a network, its currents solved with each pin whose current is known as a
/// draw and each other pad as a supply; `None` where the net has no such pin, as today's rule
/// reads none either.
pub(crate) fn net_flows(m: &Model<'_>, net: &str) -> Option<NetFlows> {
    let branches: Vec<&super::Branch> = (m.extras.branches.iter())
        .chain(&m.extras.pin_currents)
        .filter(|b| b.net == net)
        .collect();
    if branches.is_empty() {
        return None;
    }
    let conn = m.connectivity();
    let network = conn.network(net);
    let place_of: std::collections::HashMap<usize, usize> =
        network.place_of.iter().copied().collect();
    let mut draws: Vec<Option<crate::current::Draw>> = vec![None; branches.len()];
    let mut supplies: std::collections::BTreeMap<(String, String), Vec<usize>> = Default::default();
    for (node, n) in conn.nodes().iter().enumerate() {
        let crate::connectivity::NodeKind::Pad(p) = n.kind else {
            continue;
        };
        if n.net.as_deref() != Some(net) {
            continue;
        }
        let Some(&place) = place_of.get(&node) else {
            continue;
        };
        let pad = &m.art.pads[p];
        match branches
            .iter()
            .position(|b| b.part == pad.part && b.pads.contains(&pad.number))
        {
            Some(b) => draws[b]
                .get_or_insert_with(|| crate::current::Draw {
                    places: Vec::new(),
                    current: branches[b].current,
                })
                .places
                .push(place),
            None => supplies
                .entry((pad.part.clone(), pad.number.clone()))
                .or_default()
                .push(place),
        }
    }
    let (paths, draws): (Vec<String>, Vec<crate::current::Draw>) = draws
        .into_iter()
        .zip(&branches)
        .filter_map(|(d, b)| d.map(|d| (b.path.clone(), d)))
        .unzip();
    let supplies: Vec<Vec<usize>> = supplies.into_values().collect();
    // The copper the conductors are measured in: the sizing's, else one ounce and the via
    // sizing's usual plating (only the ratios count).
    let copper = match m.extras.sizing.as_ref() {
        Some(s) => crate::connectivity::CopperThickness {
            outer: s.copper,
            inner: s.inner_copper.unwrap_or(s.copper),
            plating: s.via_plating,
        },
        None => crate::connectivity::CopperThickness {
            outer: 0.035,
            inner: 0.035,
            plating: 0.018,
        },
    };
    let conductance: Vec<f64> = network
        .resistances(m.art, &copper)
        .into_iter()
        .map(|r| if r > 0.0 { 1.0 / r } else { f64::INFINITY })
        .collect();
    let currents = network.currents(&draws, &supplies, &conductance);
    let mut conductor_of: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for (k, c) in network.conductors.iter().enumerate() {
        conductor_of.entry(c.node).or_default().push(k);
    }
    Some(NetFlows {
        network,
        currents,
        paths,
        conductor_of,
    })
}

/// The words for fills, by their nodes: `the fill of zone 2 on F.Cu`.
fn fill_words(m: &Model<'_>, fills: &[usize]) -> String {
    let conn = m.connectivity();
    let mut words: Vec<String> = fills
        .iter()
        .filter_map(|&f| match conn.nodes()[f].kind {
            crate::connectivity::NodeKind::Fill { zone, layer } => {
                let on = m.layers.get(layer).map_or("?", String::as_str);
                Some(match zone {
                    Some(z) => format!("the fill of zone {z} on {on}"),
                    None => format!("a fill on {on}"),
                })
            }
            _ => None,
        })
        .collect();
    words.sort();
    words.dedup();
    words.join(", ")
}

/// Why the network could not measure the copper, in the words of a finding.
fn unknown_words(m: &Model<'_>, u: &crate::current::Unknown) -> String {
    use crate::current::Unknown;
    match u {
        Unknown::BetweenSupplies => "not measured: it lies between pads whose current is not known, so how they share the current is not known".to_string(),
        Unknown::NoSupply => "not measured: no pad whose current is not known feeds its copper".to_string(),
        Unknown::Shorted { fills } if !fills.is_empty() => format!(
            "not measured: zone: {} holds both its ends, and a fill's resistance is not modelled",
            fill_words(m, fills)
        ),
        Unknown::Shorted { .. } => "not measured: both its ends are joined to one place".to_string(),
        Unknown::LeadsNowhere => "not measured: it leads to no pad".to_string(),
    }
}

/// Today's rule for copper the network does not measure, with why.
fn fallback(m: &Model<'_>, net: &str, removed: &[usize], note: String) -> Held {
    match current_through(m, net, removed) {
        Some(through) => Held::Branch {
            through,
            how: How::Feeds,
            note: Some(note),
        },
        None => Held::Net { note: Some(note) },
    }
}

/// A current of the copper's own, unless the net's current is known in full and is no more
/// (issue #1584): then the net's.
fn own(
    m: &Model<'_>,
    net: &str,
    flows: &NetFlows,
    current: f64,
    draws: Vec<usize>,
    how: How,
) -> Held {
    if let Some(whole) = m.extras.net_currents.iter().find(|c| c.net == net)
        && !whole.lower_bound
        && current >= whole.current
    {
        return Held::Net { note: None };
    }
    let mut pins: Vec<String> = draws.iter().map(|&d| flows.paths[d].clone()).collect();
    pins.sort();
    pins.dedup();
    Held::Branch {
        through: Through { current, pins },
        how,
        note: None,
    }
}

/// What the track `item` of `net` is held to (issue #1767): the most the network finds in any
/// piece of it (a track that a branch leaves part way is pieces), else today's rule, saying why.
pub(crate) fn track_held(m: &Model<'_>, flows: Option<&NetFlows>, net: &str, item: usize) -> Held {
    let Some(flows) = flows else {
        return fallback_quiet(m, net, &[item]);
    };
    let Some(pieces) = flows.conductor_of.get(&item) else {
        return fallback_quiet(m, net, &[item]);
    };
    use crate::current::Flow;
    // A piece the network does not measure leaves the track to today's rule.
    if let Some(u) = pieces.iter().find_map(|&k| match &flows.currents.flows[k] {
        Flow::Unknown(u) => Some(u),
        _ => None,
    }) {
        return fallback(m, net, &[item], unknown_words(m, u));
    }
    let worst = |k: usize| flows.currents.worst(k).unwrap_or(0.0);
    let k = pieces
        .iter()
        .copied()
        .max_by(|&x, &y| worst(x).total_cmp(&worst(y)))
        .expect("a track has a piece");
    match &flows.currents.flows[k] {
        Flow::Measured(c) => {
            let draws = flows.currents.draws_through(k);
            let feeds = c
                .iter()
                .all(|s| s.abs() <= crate::current::SHARE_EPS || (s.abs() - 1.0).abs() <= 1e-9);
            own(
                m,
                net,
                flows,
                worst(k),
                draws,
                if feeds { How::Feeds } else { How::Share },
            )
        }
        Flow::NotMeasured { fills, draws } => {
            let words = format!(
                "not measured: zone: its loop meets {}, whose resistance is not modelled",
                fill_words(m, fills)
            );
            own(
                m,
                net,
                flows,
                worst(k),
                draws.clone(),
                How::NotMeasured(words),
            )
        }
        Flow::Unknown(u) => fallback(m, net, &[item], unknown_words(m, u)),
    }
}

/// Today's rule with nothing to say: where the net has no pin of known current.
fn fallback_quiet(m: &Model<'_>, net: &str, removed: &[usize]) -> Held {
    match current_through(m, net, removed) {
        Some(through) => Held::Branch {
            through,
            how: How::Feeds,
            note: None,
        },
        None => Held::Net { note: None },
    }
}

/// What the cluster of vias `items` (model items, side by side) of `net` is held to (issue
/// #1767): what flows through their barrels, each barrel a conductor of the network, the worst
/// cut between two layers counting, else today's rule, saying why. A via whose barrel a pad
/// shorts (it stands in a pad on two layers) is not measured.
pub(crate) fn vias_held(
    m: &Model<'_>,
    flows: Option<&NetFlows>,
    net: &str,
    items: &[usize],
) -> Held {
    let Some(flows) = flows else {
        return fallback_quiet(m, net, items);
    };
    use crate::connectivity::ConductorKind;
    use crate::current::{Flow, Unknown};
    let barrels: Vec<usize> = items
        .iter()
        .flat_map(|i| flows.conductor_of.get(i).into_iter().flatten().copied())
        .collect();
    if barrels.is_empty() {
        return fallback_quiet(m, net, items);
    }
    let flow = |k: usize| &flows.currents.flows[k];
    // A barrel past which no copper of the net leads carries nothing; when every barrel is so,
    // the via is met on fewer than two layers.
    let carrying: Vec<usize> = barrels
        .iter()
        .copied()
        .filter(|&k| !matches!(flow(k), Flow::Unknown(Unknown::LeadsNowhere)))
        .collect();
    if carrying.is_empty() {
        return fallback(
            m,
            net,
            items,
            "not measured: copper of its net meets it on fewer than two layers".to_string(),
        );
    }
    for &k in &carrying {
        match flow(k) {
            Flow::Unknown(Unknown::Shorted { fills }) if fills.is_empty() => {
                return fallback(
                    m,
                    net,
                    items,
                    "not measured: it stands in a pad, which also carries current between layers"
                        .to_string(),
                );
            }
            Flow::Unknown(u) => return fallback(m, net, items, unknown_words(m, u)),
            Flow::NotMeasured { fills, .. } => {
                let worst = carrying
                    .iter()
                    .map(|&k| flows.currents.worst(k).unwrap_or(0.0))
                    .fold(0.0, f64::max);
                let mut draws: Vec<usize> = carrying
                    .iter()
                    .flat_map(|&k| flows.currents.draws_through(k))
                    .collect();
                draws.sort_unstable();
                draws.dedup();
                let words = format!(
                    "not measured: zone: its loop meets {}, whose resistance is not modelled",
                    fill_words(m, fills)
                );
                return own(m, net, flows, worst, draws, How::NotMeasured(words));
            }
            Flow::Measured(_) => {}
        }
    }
    // Each cut between two copper layers carries what the group's barrels across it carry, a
    // draw's shares added with their signs (from the upper layer down); the worst cut counts.
    let ndraws = flows.currents.draws.len();
    let span = |k: usize| match flows.network.conductors[k].kind {
        ConductorKind::Barrel { top, bottom, .. } => (top, bottom),
        ConductorKind::Track { layer, .. } => (layer, layer),
    };
    let mut cuts: Vec<usize> = carrying.iter().map(|&k| span(k).0).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut worst = 0.0f64;
    let mut through: Vec<usize> = Vec::new();
    let mut feeds = true;
    for &cut in &cuts {
        let mut per = vec![0.0; ndraws];
        for &k in &carrying {
            let (top, bottom) = span(k);
            if top <= cut
                && cut < bottom
                && let Flow::Measured(s) = flow(k)
            {
                for (d, x) in s.iter().enumerate() {
                    per[d] += x;
                }
            }
        }
        let current: f64 = per
            .iter()
            .zip(&flows.currents.draws)
            .map(|(x, i)| x.abs() * i.abs())
            .sum();
        worst = worst.max(current);
        for (d, x) in per.iter().enumerate() {
            if x.abs() > crate::current::SHARE_EPS {
                through.push(d);
                feeds &= (x.abs() - 1.0).abs() <= 1e-9;
            }
        }
    }
    through.sort_unstable();
    through.dedup();
    own(
        m,
        net,
        flows,
        worst,
        through,
        if feeds { How::Feeds } else { How::Share },
    )
}
