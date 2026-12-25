//! A solved board (design 1.1, 5): its choices and elaboration, its picks, counts and line
//! assignment, every slot's range, its operating points and times, its labels, the judge's
//! findings and the lock to write. This file belongs to P0, and `DcResult::held` to the seam's
//! R0.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_elaborate::model::{CaseId, CountId, InstId, LineId, NetId, PinId};
use netsmith_elaborate::{Choices, Elaborated};
use netsmith_semantics::Diagnostic;
use netsmith_semantics::ids::DefId;

use super::{BoardLock, Bounds, Judged, Pick};
use crate::Work;

/// One board or system, solved and judged.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub unit: DefId,
    /// The providers chosen, and the elaboration with them.
    pub choices: Choices,
    pub elaborated: Elaborated,
    /// One per order (07 4.3; 08).
    pub picks: Vec<Pick>,
    /// The value of each count variable (page 02).
    pub counts: BTreeMap<CountId, u32>,
    /// The pin each line is put on (07b 4.2).
    pub pins: BTreeMap<LineId, PinId>,
    /// Each slot's range in the base state, by `SlotId`.
    pub values: Vec<Bounds>,
    /// The operating points of the base state and of each case (14 4.1).
    pub dc: DcResult,
    pub cases: Vec<CaseResult>,
    /// When each net is up (`up_at`, 14 4.2).
    pub times: BTreeMap<NetId, TimeAnswer>,
    /// Each part's `.label`, rendered (12 4.1.5).
    pub labels: BTreeMap<InstId, String>,
    pub judged: Judged,
    /// Elaboration's diagnostics, then the solver's and the judge's.
    pub diagnostics: Vec<Diagnostic>,
    /// The lock to write (13 4.6).
    pub lock: BoardLock,
    pub work: Work,
}

impl Resolved {
    /// Whether no diagnostic is an error.
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == netsmith_semantics::Severity::Error)
    }
}

/// An operating point over ranges: what the judge reads of DC (design 3.8).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DcResult {
    /// `voltage(a, b)` for every pair the board reads.
    pub voltages: BTreeMap<(NetId, NetId), Bounds>,
    /// Each physical pin's `.current`.
    pub pin_currents: BTreeMap<PinId, Bounds>,
    /// The nets no source that is on reaches (14 4.1.5); none in the base state.
    pub off_nets: BTreeSet<NetId>,
    /// The held pairs of the board's netlist (07 4.2.7), each as its `pos` net and its `neg`
    /// net: a source's rail, a regulator's output, and a pair held from outside the board
    /// (resolve open question 5). A side that is one node of several nets (a line's net and
    /// its pin's) gives a pair for each of them. Sorted, each once; filled in the base
    /// state's result only, empty in a case's.
    pub held: Vec<(NetId, NetId)>,
    /// The pairs whose voltage is one value with a held pair's, by an alias (`.x ==
    /// voltage(a, b)`, `.x == .y`; a rail's `.voltage` is `voltage(.pos, .neg)`), each as
    /// `(pair, held)`: the pair, and the held pair (of the quantity graph, as the pins' nets
    /// give it) it is one value with. A held pair is not listed with itself. Sorted, each
    /// once; filled in the base state's result only, empty in a case's.
    pub held_alike: Vec<((NetId, NetId), (NetId, NetId))>,
    /// The board's rails a chain feeds from a held pair (`Graph::fed`, 07 4.2.7), each as its
    /// `pos` net and its `neg` net. Sorted, each once; filled in the base state's result only,
    /// empty in a case's.
    pub fed: Vec<(NetId, NetId)>,
}

/// The held pairs of `netlist`, as [`DcResult::held`] gives them.
pub(crate) fn held_nets(netlist: &crate::dc::netlist::Netlist) -> Vec<(NetId, NetId)> {
    let mut out = BTreeSet::new();
    for h in &netlist.held {
        for &pos in &netlist.nodes[h.pos].nets {
            for &neg in &netlist.nodes[h.neg].nets {
                out.insert((pos, neg));
            }
        }
    }
    out.into_iter().collect()
}

/// The pairs one value with a held pair of `graph`, as [`DcResult::held_alike`] gives them.
pub(crate) fn held_alike(graph: &crate::model::Graph) -> Vec<((NetId, NetId), (NetId, NetId))> {
    let mut out = BTreeSet::new();
    for h in &graph.held {
        let Some(q) = h.quantity else { continue };
        for (&pair, &other) in &graph.voltages {
            if other == q && pair != (h.pos, h.neg) {
                out.insert((pair, (h.pos, h.neg)));
            }
        }
    }
    out.into_iter().collect()
}

/// One case's operating point (14 4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct CaseResult {
    pub case: CaseId,
    pub dc: DcResult,
}

/// When a net is up, or why it is not given (14 4.2.3).
#[derive(Debug, Clone, PartialEq)]
pub enum TimeAnswer {
    Given(Bounds),
    NotGiven(String),
}
