//! Coupling (design 4.4.4): two orders are coupled when one constraint reads atoms of both, a
//! DC island counting as one constraint; union-find gives the groups, each searched alone in
//! the order of its first instance path.
//!
//! - **The choices** are the orders and the counts (each count's own atom: a count a join
//!   ties to another is that one). A constraint's choices are those whose atoms it reads, a
//!   quantity of the DC analysis reading what [`Ranges::depends_on`] says.
//! - **A constraint that reads no choice is static** (design 4.4.1): it is judged once,
//!   before the search, and refuses no row.
//! - **A DC quantity** couples every choice it depends on, whether a constraint reads it or
//!   not, so the parts of one network are picked together.
//! - **An order or a count nothing reads** is a group of its own: its first row, its lowest
//!   count.
//!
//! This file belongs to P8 (wave D).

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::{Board, OrderId};

use crate::Cx;
use crate::dc::netlist::Netlist;
use crate::dc::range::Ranges;
use crate::eval::expr::Ctx;
use crate::eval::judge_rel::initial_box;
use crate::model::{AtomId, AtomKind, Graph, Node, NodeId};

/// A choice the search makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Var {
    /// The row of an order.
    Order(OrderId),
    /// The value of a count, by its atom.
    Count(AtomId),
}

/// The coupled groups of orders and counts.
#[derive(Debug, Clone, Default)]
pub(crate) struct Groups {
    /// In the order of their first instance path.
    pub groups: Vec<Group>,
    /// The constraints that read no choice, by their index in `Graph::constraints`.
    pub statics: Vec<usize>,
    /// The choices each constraint reads, by its index in `Graph::constraints`.
    pub reads: Vec<Vec<Var>>,
    /// Every atom a constraint reads.
    pub read: BTreeSet<AtomId>,
}

/// Choices searched together, and the constraints that read them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Group {
    /// Its counts in path order, then its orders in path order.
    pub vars: Vec<Var>,
    /// The constraints that read its choices, by index.
    pub constraints: Vec<usize>,
}

/// The groups of `board`'s orders and counts.
pub(crate) fn groups(cx: &mut Cx<'_>, board: &Board, graph: &Graph, netlist: &Netlist) -> Groups {
    let sub = initial_box(graph);
    let mut ranges = Ranges::new(board, graph, netlist);
    let var_of = |a: AtomId| match graph.atoms[a.index()].kind {
        AtomKind::Cell { order, .. } => Some(Var::Order(order)),
        AtomKind::Count(_) => Some(Var::Count(a)),
        _ => None,
    };
    let mut every: BTreeSet<Var> = BTreeSet::new();
    every.extend((0..board.orders.len()).map(|o| Var::Order(OrderId::new(o))));
    for (i, a) in graph.atoms.iter().enumerate() {
        if matches!(a.kind, AtomKind::Count(_)) {
            every.insert(Var::Count(AtomId::new(i)));
        }
    }
    let mut work = crate::Work::default();
    let mut reads = Vec::with_capacity(graph.constraints.len());
    let mut islands: Vec<Vec<Var>> = Vec::new();
    let mut read: BTreeSet<AtomId> = BTreeSet::new();
    {
        let mut ctx = Ctx::new(graph, &sub, &mut ranges, &mut work);
        for c in &graph.constraints {
            let mut nodes: Vec<NodeId> = vec![c.left, c.right];
            nodes.extend(c.guard);
            let mut vars: BTreeSet<Var> = BTreeSet::new();
            for n in nodes {
                let atoms = ctx.reads(n);
                read.extend(atoms.iter().copied());
                vars.extend(atoms.iter().filter_map(|&a| var_of(a)));
            }
            reads.push(vars.into_iter().collect::<Vec<_>>());
        }
        for (i, node) in graph.nodes.iter().enumerate() {
            if matches!(node, Node::Dc(_)) {
                let vars: BTreeSet<Var> = ctx
                    .reads(NodeId::new(i))
                    .iter()
                    .filter_map(|&a| var_of(a))
                    .collect();
                islands.push(vars.into_iter().collect());
            }
        }
    }
    crate::dc::range::add(&mut cx.work, work);
    ranges.drain(cx);

    // Union-find over the choices.
    let index: BTreeMap<Var, usize> = every.iter().enumerate().map(|(i, v)| (*v, i)).collect();
    let mut parent: Vec<usize> = (0..index.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for vars in reads.iter().chain(&islands) {
        let mut ids = vars.iter().filter_map(|v| index.get(v).copied());
        if let Some(first) = ids.next() {
            for other in ids {
                let (a, b) = (find(&mut parent, first), find(&mut parent, other));
                if a != b {
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
    }
    let path = |v: &Var| -> String {
        match v {
            Var::Order(o) => board.inst(board.orders[o.index()].insts[0]).path.0.clone(),
            Var::Count(a) => match graph.atoms[a.index()].kind {
                AtomKind::Count(c) => board.inst(board.counts[c.index()].owner).path.0.clone(),
                _ => String::new(),
            },
        }
    };
    let mut by_root: BTreeMap<usize, Vec<Var>> = BTreeMap::new();
    for (v, &i) in &index {
        let root = find(&mut parent, i);
        by_root.entry(root).or_default().push(*v);
    }
    let mut groups: Vec<Group> = by_root
        .into_values()
        .map(|mut vars| {
            vars.sort_by_key(|v| (matches!(v, Var::Order(_)), path(v), *v));
            Group {
                vars,
                constraints: Vec::new(),
            }
        })
        .collect();
    groups.sort_by_key(|g| g.vars.iter().map(&path).min().unwrap_or_default());
    let group_of: BTreeMap<Var, usize> = groups
        .iter()
        .enumerate()
        .flat_map(|(g, group)| group.vars.iter().map(move |v| (*v, g)))
        .collect();
    let mut statics = Vec::new();
    for (i, vars) in reads.iter().enumerate() {
        match vars.first().and_then(|v| group_of.get(v)) {
            Some(&g) => groups[g].constraints.push(i),
            None => statics.push(i),
        }
    }
    Groups {
        groups,
        statics,
        reads,
        read,
    }
}
