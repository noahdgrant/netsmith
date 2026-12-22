//! A definition that contains itself (page 06, 4.4.6): directly, through another, or as a
//! provider that contains a use of the generic it provides.
//!
//! A definition contains the definitions of its members' types (through groups and type
//! arguments), the bound of a member whose type is a type parameter, and a generic contains
//! each of its providers (a use of it may be any of them). Each cycle is reported once, at
//! its first definition that is not a generic, with the shortest way round it:
//! `A contains itself (A > B > A)`.

use std::collections::{BTreeSet, VecDeque};

use crate::check::Cx;
use crate::diag::Diagnostic;
use crate::ids::DefId;
use crate::ir::{DefKind, Origin, Program, Ty};

/// A definition that contains itself.
pub const CONTAINS_ITSELF: &str = "06-contains-itself";

/// Checks that no definition contains itself through its members.
pub(crate) fn run(cx: &mut Cx) {
    let program = &cx.program;
    let n = program.defs.len();
    let edges: Vec<Vec<DefId>> = (0..n).map(|i| contains(program, DefId::new(i))).collect();
    let mut found = Vec::new();
    for scc in sccs(&edges) {
        let cyclic = scc.len() > 1 || edges[scc[0].index()].contains(&scc[0]);
        if !cyclic {
            continue;
        }
        let start = scc
            .iter()
            .copied()
            .filter(|&d| program.def(d).module.is_some())
            .min_by_key(|&d| (program.def(d).kind == DefKind::Generic, d))
            .unwrap_or(scc[0]);
        let members: BTreeSet<DefId> = scc.iter().copied().collect();
        let Some(path) = shortest_cycle(&edges, &members, start) else {
            continue;
        };
        let names: Vec<&str> = path.iter().map(|&d| program.def(d).name.as_str()).collect();
        let d = program.def(start);
        found.push(Diagnostic::error(
            CONTAINS_ITSELF,
            d.at,
            format!("{} contains itself ({})", d.name, names.join(" > ")),
        ));
    }
    for d in found {
        cx.report(d);
    }
}

/// The definitions `def` contains, once each.
fn contains(program: &Program, def: DefId) -> Vec<DefId> {
    let d = program.def(def);
    let mut out = BTreeSet::new();
    for m in &d.members {
        if m.origin == Origin::BuiltIn {
            continue;
        }
        types_in(program, def, &m.ty, &mut out);
    }
    if d.kind == DefKind::Generic {
        out.extend(program.providers.of(def).iter().copied());
    }
    out.into_iter().collect()
}

fn types_in(program: &Program, ctx: DefId, ty: &Ty, out: &mut BTreeSet<DefId>) {
    match ty {
        Ty::Inst { def, args } => {
            out.insert(*def);
            for a in args {
                types_in(program, ctx, a, out);
            }
        }
        Ty::Param(p) => {
            if let Some(b) = program.def(ctx).params.get(p.index()).and_then(|p| p.bound) {
                out.insert(b);
            }
        }
        Ty::Group { elem, .. } | Ty::Optional(elem) | Ty::Set(elem) => {
            types_in(program, ctx, elem, out)
        }
        _ => {}
    }
}

/// The strongly connected components of the graph (Tarjan's algorithm).
fn sccs(edges: &[Vec<DefId>]) -> Vec<Vec<DefId>> {
    struct T<'a> {
        edges: &'a [Vec<DefId>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<DefId>>,
    }
    fn visit(t: &mut T<'_>, v: usize) {
        t.index[v] = Some(t.next);
        t.low[v] = t.next;
        t.next += 1;
        t.stack.push(v);
        t.on[v] = true;
        for w in t.edges[v].iter().map(|w| w.index()) {
            match t.index[w] {
                None => {
                    visit(t, w);
                    t.low[v] = t.low[v].min(t.low[w]);
                }
                Some(i) if t.on[w] => t.low[v] = t.low[v].min(i),
                _ => {}
            }
        }
        if Some(t.low[v]) == t.index[v] {
            let mut scc = Vec::new();
            while let Some(w) = t.stack.pop() {
                t.on[w] = false;
                scc.push(DefId::new(w));
                if w == v {
                    break;
                }
            }
            scc.sort();
            t.out.push(scc);
        }
    }
    let n = edges.len();
    let mut t = T {
        edges,
        index: vec![None; n],
        low: vec![0; n],
        on: vec![false; n],
        stack: Vec::new(),
        next: 0,
        out: Vec::new(),
    };
    for v in 0..n {
        if t.index[v].is_none() {
            visit(&mut t, v);
        }
    }
    t.out.sort();
    t.out
}

/// The shortest way from `start` back to it inside `within`: `[start, .., start]`.
fn shortest_cycle(
    edges: &[Vec<DefId>],
    within: &BTreeSet<DefId>,
    start: DefId,
) -> Option<Vec<DefId>> {
    let mut prev: Vec<Option<DefId>> = vec![None; edges.len()];
    let mut queue = VecDeque::from([start]);
    let mut seen = BTreeSet::from([start]);
    while let Some(v) = queue.pop_front() {
        for &w in &edges[v.index()] {
            if w == start {
                let mut chain = Vec::new();
                let mut at = v;
                loop {
                    chain.push(at);
                    if at == start {
                        break;
                    }
                    at = prev[at.index()].expect("a way back to the start");
                }
                chain.reverse();
                chain.push(start);
                return Some(chain);
            }
            if within.contains(&w) && seen.insert(w) {
                prev[w.index()] = Some(v);
                queue.push_back(w);
            }
        }
    }
    None
}
