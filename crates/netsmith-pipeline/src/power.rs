//! The power tree (ADR 0007, ADR 0014): a node for each net that a rail draws from, the
//! currents on it, and what the part that supplies it can give.
//!
//! A node is a net that a rail draws from through `pos`, with the voltage the rails there agree
//! on; the draws on it, each with its range and the part it belongs to; their sum, the demand
//! (with the worst few of a group of loads that take turns, issue #806, and not all of them);
//! and the capacity, the current rating of the part whose rail supplies the net, where it has
//! one, issue 1316. An edge joins the input rail's net of a part (or a module) to its output
//! rail's net, labelled with the part, and a join in a system joins two ports' nets. A node has
//! an issue when the demand's top is above the capacity, and says the numbers. The tree is read
//! from the resolve ([`reset`]) and not from text (ADR 0019); the page lays the cards out (a rail
//! one column right of the rails that feed it, a column of many cards cut into lanes, loads
//! heaviest first). This file holds what the tree's numbers and issues are made of.

use netsmith_editor::api::{
    Budget, Draw, Edge, Location, PowerIssue, PowerNode, PowerTree, Range, Severity, Stage,
};

use quantity::{Dimension, Quantity};

mod quantity;
pub mod reset;

/// A location of the build as the editor's API has it.
pub fn api_location(l: crate::Location) -> Location {
    Location {
        file: l.file,
        line: l.line as u32,
        column: l.column as u32,
        end_line: l.end_line as u32,
        end_column: l.end_column as u32,
    }
}

fn node_id(prefix: Option<&str>, net: &str) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}:{net}"),
        None => net.to_string(),
    }
}

/// Amperes below which an end of a current range is residue of the arithmetic, not a current:
/// a supply whose load can be nothing has a range that ends at zero, and the solver's end of it
/// can be a hair above (`5e-324`), which must not turn the supply into a load.
const NEGLIGIBLE: f64 = 1e-12;

/// Whether a current range is a supply's: it ends at zero or below and starts below it.
fn supplies(q: &Quantity) -> bool {
    q.hi() <= NEGLIGIBLE && q.lo() < -NEGLIGIBLE
}

/// Whether a current range is a draw's: it starts at zero or above and ends above it.
fn draws(q: &Quantity) -> bool {
    q.lo() >= -NEGLIGIBLE && q.hi() > NEGLIGIBLE
}

fn range_of(q: &Quantity) -> Range {
    // An open end (`lo..`) is the largest number there is, so the JSON stays numbers; `text`
    // shows it as it is written.
    Range {
        lo: q.lo().max(f64::MIN),
        hi: q.hi().min(f64::MAX),
        text: q.to_string(),
    }
}

fn sum(dim: Dimension, ranges: impl Iterator<Item = (f64, f64)>) -> Option<Quantity> {
    let (lo, hi) = ranges.fold((0.0, 0.0), |(a, b), (l, h)| (a + l, b + h));
    Quantity::interval(dim, lo, hi)
}

/// Fill each node's demand and say whether the supply can give it. `grouped` is the demand of
/// each node with a group of loads on it, by the node's id, which the sum of its loads is not.
fn classify(tree: &mut PowerTree, grouped: &[(String, Quantity)]) {
    for node in &mut tree.nodes {
        let known = node.loads.iter().all(|d| d.range.is_some());
        let group = grouped.iter().find(|(id, _)| *id == node.id).map(|g| g.1);
        node.demand = known
            .then(|| {
                sum(
                    Dimension::CURRENT,
                    node.loads
                        .iter()
                        .filter_map(|d| d.range.as_ref())
                        .map(|r| (r.lo, r.hi)),
                )
            })
            .flatten()
            .map(|q| group.unwrap_or(q))
            .map(|q| range_of(&q));
        node.budget = match (&node.demand, &node.capacity) {
            (None, _) => Budget::Unknown,
            (Some(_), None) => Budget::Unlimited,
            (Some(d), Some(c)) if d.hi <= c.hi * (1.0 + 1e-9) => Budget::Within,
            (Some(_), Some(_)) => Budget::Over,
        };
    }
}

/// An amount of current as the editor writes it: the biggest unit it is at least one of, three
/// significant digits, no trailing zeros (`84 mA`, `2.5 A`, `0 A`).
pub fn amps_text(x: f64) -> String {
    if !x.is_finite() {
        return "?".to_string();
    }
    let a = x.abs();
    if a <= NEGLIGIBLE {
        return "0 A".to_string();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    // Rounding to three digits can carry into the next unit (999.6 mA is 1 A).
    for (unit, per) in [("A", 1.0), ("mA", 1e-3), ("uA", 1e-6), ("nA", 1e-9)] {
        let v = a / per;
        if v >= 0.9995 || unit == "nA" {
            let rounded: f64 = format!("{v:.2e}").parse().unwrap_or(v);
            return format!("{sign}{rounded} {unit}");
        }
    }
    "0 A".to_string()
}

/// The name of a converter in an edge's label (`ldo (LdoStage)` is `ldo`).
fn stage_name(label: &str) -> &str {
    match label.find(" (") {
        Some(open) if label.ends_with(')') => &label[..open],
        _ => label,
    }
}

/// The rails and converters with trouble, worst first, then in name order: a rail that can
/// draw more than its supply can give (an error), a rail nothing supplies, a rail with a load
/// whose current the solver did not settle, and a converter with an efficiency it did not
/// settle (notes). The page draws these; it does not work them out.
pub fn issues_of(tree: &PowerTree) -> Vec<PowerIssue> {
    use std::collections::{BTreeMap, BTreeSet};

    let known: BTreeSet<&str> = tree.nodes.iter().map(|n| n.id.as_str()).collect();
    let info: BTreeMap<&str, &Stage> = tree.stages.iter().map(|s| (s.label.as_str(), s)).collect();
    // One stage for each label: a converter with two outputs is one box.
    struct One<'a> {
        name: &'a str,
        from: Vec<&'a str>,
        at: Option<Location>,
        unsettled: bool,
    }
    let mut edges: Vec<&Edge> = tree
        .edges
        .iter()
        .filter(|e| known.contains(e.from.as_str()) && known.contains(e.to.as_str()))
        .collect();
    edges.sort_by(|a, b| (&a.label, &a.from, &a.to).cmp(&(&b.label, &b.from, &b.to)));
    let mut stages: BTreeMap<&str, One> = BTreeMap::new();
    let mut supplied: BTreeSet<&str> = BTreeSet::new();
    for e in edges {
        let one = stages.entry(e.label.as_str()).or_insert_with(|| {
            let stage = info.get(e.label.as_str());
            One {
                name: stage_name(&e.label),
                from: Vec::new(),
                at: stage.and_then(|s| s.at.clone()).or_else(|| e.at.clone()),
                unsettled: stage.is_some_and(|s| s.efficiency_unsettled),
            }
        });
        if !one.from.contains(&e.from.as_str()) {
            one.from.push(e.from.as_str());
        }
        supplied.insert(e.to.as_str());
    }

    let mut out: Vec<PowerIssue> = Vec::new();
    let mut nodes: Vec<&PowerNode> = tree.nodes.iter().collect();
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    for n in nodes {
        // The converters this rail feeds draw from it, and are not loads of its own.
        let feeds: BTreeSet<&str> = stages
            .values()
            .filter(|s| s.from.contains(&n.id.as_str()))
            .map(|s| s.name)
            .collect();
        let is_feed = |who: &str| {
            who.rfind('.')
                .is_some_and(|dot| dot > 0 && feeds.contains(&who[..dot]))
        };
        let loads: Vec<&Draw> = n.loads.iter().filter(|d| !is_feed(&d.who)).collect();
        let unknowns = loads.iter().filter(|d| d.range.is_none()).count();
        let sourced = !n.supplies.is_empty() || supplied.contains(n.id.as_str());
        // The node's place; a node with none has its first draw's.
        let at =
            n.at.clone()
                .or_else(|| n.supplies.iter().find_map(|d| d.at.clone()))
                .or_else(|| loads.iter().find_map(|d| d.at.clone()));
        let mut issue = |severity: Severity, text: String| {
            out.push(PowerIssue {
                id: n.id.clone(),
                severity,
                subject: n.net.clone(),
                text,
                at: at.clone(),
                board: n.board.clone(),
            });
        };
        if let (Budget::Over, Some(demand), Some(capacity)) = (n.budget, &n.demand, &n.capacity) {
            issue(
                Severity::Error,
                format!(
                    "can draw up to {}, more than the {} its supply can give",
                    amps_text(demand.hi),
                    amps_text(capacity.hi)
                ),
            );
        }
        if !sourced {
            issue(
                Severity::Note,
                "has no source: nothing supplies it".to_string(),
            );
        }
        if n.budget == Budget::Unknown || unknowns > 0 {
            let loads = match unknowns.max(1) {
                1 => "a load".to_string(),
                k => format!("{k} loads"),
            };
            issue(
                Severity::Note,
                format!("has {loads} with a current the solver has not settled"),
            );
        }
    }
    for (label, s) in &stages {
        if s.unsettled {
            let board = s
                .from
                .first()
                .and_then(|r| tree.nodes.iter().find(|n| n.id == *r))
                .and_then(|n| n.board.clone());
            out.push(PowerIssue {
                id: format!("stage:{label}"),
                severity: Severity::Note,
                subject: s.name.to_string(),
                text: "has an efficiency the solver has not settled".to_string(),
                at: s.at.clone(),
                board,
            });
        }
    }
    let rank = |s: Severity| if s == Severity::Error { 0 } else { 1 };
    out.sort_by(|a, b| {
        (rank(a.severity), &a.subject, &a.text).cmp(&(rank(b.severity), &b.subject, &b.text))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsmith_editor::api::EdgeKind;

    fn range(lo: f64, hi: f64) -> Range {
        Range {
            lo,
            hi,
            text: format!("{lo}..{hi}"),
        }
    }

    fn draw(who: &str, lo: f64, hi: f64) -> Draw {
        Draw {
            who: who.into(),
            kind: "rail".into(),
            range: Some(range(lo, hi)),
            at: None,
        }
    }

    fn node(loads: Vec<Draw>, capacity: Option<Range>) -> PowerNode {
        PowerNode {
            id: "n".into(),
            net: "n".into(),
            board: None,
            voltage: None,
            loads,
            supplies: Vec::new(),
            demand: None,
            capacity,
            capacity_from: None,
            budget: Budget::Unknown,
            at: None,
        }
    }

    fn budget(n: PowerNode) -> (Budget, Option<f64>) {
        let mut tree = PowerTree {
            title: String::new(),
            nodes: vec![n],
            edges: Vec::new(),
            stages: Vec::new(),
            issues: Vec::new(),
        };
        classify(&mut tree, &[]);
        (
            tree.nodes[0].budget,
            tree.nodes[0].demand.as_ref().map(|d| d.hi),
        )
    }

    #[test]
    fn demand_is_the_sum_of_the_loads_and_is_weighed_against_the_supply() {
        let loads = || vec![draw("a", 0.0, 0.06), draw("b", 0.01, 0.05)];
        // 110 mA at the most, from a supply of 100 mA.
        assert_eq!(
            budget(node(loads(), Some(range(0.0, 0.1)))),
            (Budget::Over, Some(0.11))
        );
        assert_eq!(
            budget(node(loads(), Some(range(0.0, 0.11)))).0,
            Budget::Within
        );
        assert_eq!(budget(node(loads(), None)).0, Budget::Unlimited);
    }

    #[test]
    fn a_supply_whose_range_ends_a_hair_above_zero_is_still_a_supply() {
        let tiny = Quantity::interval(Dimension::CURRENT, -0.19, 5e-324).unwrap();
        assert!(supplies(&tiny) && !draws(&tiny));
        let load = Quantity::interval(Dimension::CURRENT, 0.0, 0.04).unwrap();
        assert!(draws(&load) && !supplies(&load));
        let nothing = Quantity::interval(Dimension::CURRENT, 0.0, 0.0).unwrap();
        assert!(!draws(&nothing) && !supplies(&nothing));
        let mixed = Quantity::interval(Dimension::CURRENT, -0.01, 0.01).unwrap();
        assert!(!draws(&mixed) && !supplies(&mixed));
    }

    #[test]
    fn a_current_the_solver_has_not_settled_leaves_the_budget_unknown() {
        let mut unsettled = draw("c", 0.0, 0.0);
        unsettled.range = None;
        let (budget, demand) = budget(node(
            vec![draw("a", 0.0, 0.01), unsettled],
            Some(range(0.0, 1.0)),
        ));
        assert_eq!((budget, demand), (Budget::Unknown, None));
    }

    #[test]
    fn currents_are_written_as_the_page_wrote_them() {
        for (x, text) in [
            (0.08401, "84 mA"),
            (0.002501, "2.5 mA"),
            (9.702e-4, "970 uA"),
            (1.121, "1.12 A"),
            (26.84e-6, "26.8 uA"),
            (-0.1401, "-140 mA"),
            (0.9996, "1 A"),
            (0.0, "0 A"),
            (5e-324, "0 A"),
        ] {
            assert_eq!(amps_text(x), text, "{x}");
        }
    }

    fn rail(id: &str, loads: Vec<Draw>, budget: Budget) -> PowerNode {
        let mut n = node(loads, None);
        n.id = id.into();
        n.net = id.into();
        n.budget = budget;
        n.supplies = vec![draw("s", -1.0, -0.1)];
        n
    }

    fn found(tree: &PowerTree) -> Vec<(Severity, String, String)> {
        issues_of(tree)
            .into_iter()
            .map(|i| (i.severity, i.subject, i.text))
            .collect()
    }

    #[test]
    fn the_four_issues_are_found_worst_first() {
        let mut over = rail("OVER", vec![draw("a.p", 0.0, 0.3)], Budget::Over);
        over.demand = Some(range(0.0, 0.3));
        over.capacity = Some(range(0.0, 0.1));
        let mut orphan = rail("ORPHAN", vec![draw("b.p", 0.0, 0.01)], Budget::Unlimited);
        orphan.supplies.clear();
        let mut unsure = rail("UNSURE", vec![draw("c.p", 0.0, 0.0)], Budget::Unknown);
        unsure.loads[0].range = None;
        let mut two = rail(
            "TWO",
            vec![draw("d.p", 0.0, 0.0), draw("e.p", 0.0, 0.0)],
            Budget::Unknown,
        );
        two.loads.iter_mut().for_each(|d| d.range = None);
        let edge = Edge {
            from: "UNSURE".into(),
            to: "ORPHAN".into(),
            label: "buck (BuckConverter)".into(),
            kind: EdgeKind::Converts,
            at: None,
        };
        let stage = Stage {
            label: "buck (BuckConverter)".into(),
            efficiency: None,
            efficiency_unsettled: true,
            at: None,
        };
        let tree = PowerTree {
            title: String::new(),
            nodes: vec![over, orphan, unsure, two],
            edges: vec![edge],
            stages: vec![stage],
            issues: Vec::new(),
        };
        let unsettled = "with a current the solver has not settled";
        // The converter makes ORPHAN, so it has a source now: only the other three, in order.
        assert_eq!(
            found(&tree),
            [
                (
                    Severity::Error,
                    "OVER".to_string(),
                    "can draw up to 300 mA, more than the 100 mA its supply can give".to_string()
                ),
                (
                    Severity::Note,
                    "TWO".to_string(),
                    format!("has 2 loads {unsettled}")
                ),
                (
                    Severity::Note,
                    "UNSURE".to_string(),
                    format!("has a load {unsettled}")
                ),
                (
                    Severity::Note,
                    "buck".to_string(),
                    "has an efficiency the solver has not settled".to_string()
                ),
            ]
        );
        // Without the converter, ORPHAN has no source.
        let mut tree = tree;
        tree.edges.clear();
        assert!(found(&tree).contains(&(
            Severity::Note,
            "ORPHAN".to_string(),
            "has no source: nothing supplies it".to_string()
        )));
    }

    #[test]
    fn a_converter_a_rail_feeds_is_not_one_of_its_loads() {
        // `buck.vin` draws a current the solver did not settle, but it is the converter's
        // input, which the unsettled efficiency says; the rail's budget is within.
        let mut feeder = rail("IN", vec![draw("buck.vin", 0.0, 0.0)], Budget::Within);
        feeder.loads[0].range = None;
        let out = rail("OUT", vec![draw("l.p", 0.0, 0.1)], Budget::Within);
        let edge = Edge {
            from: "IN".into(),
            to: "OUT".into(),
            label: "buck (BuckConverter)".into(),
            kind: EdgeKind::Converts,
            at: None,
        };
        let tree = PowerTree {
            title: String::new(),
            nodes: vec![feeder, out],
            edges: vec![edge],
            stages: Vec::new(),
            issues: Vec::new(),
        };
        assert_eq!(found(&tree), []);
    }
}
