//! The design stage of the reset language (`docs/spec`): a resolved board made real, with its
//! parts numbered, their pins on pads, its nets named, and what the layout reads of it, as the
//! [`netsmith_core::Design`] the old path makes. Its design is
//! `docs/research/design-seam-design.md`.
//!
//! - [`realize`] takes a [`Resolved`] with no error and gives one [`Realized`] per board: one
//!   for a board, one per member board for a system.
//! - No Rust of this crate names a std member or definition by its spelling: only page 12's
//!   built-ins, the built-in enums' variants, and the DC elements and their operands (design
//!   2; `tests/std_names.rs` holds it).
//! - Nothing is timed: what the stage does is counted in [`Work`] (AGENTS.md).
//!
//! The driver is this file. Each area of the design has its files, filled by its work package
//! (design 7): the expansion of group tails, the parts, their pins and their sourcing
//! (`expand`, `parts`, `pins`, `sourcing`; W1), the nets and the graph (`nets`, `graph`; W2),
//! the notes and the plain features (`notes`, `features`; W3) and the currents (`currents`;
//! W4). What they share is [`model`]; the stage's messages are [`messages`].

mod currents;
mod expand;
mod features;
mod graph;
pub mod messages;
pub mod model;
mod nets;
mod notes;
mod parts;
mod pins;
mod sourcing;

use std::collections::BTreeMap;

use netsmith_core::{Design, Features, Process};
use netsmith_elaborate::model::{Board, InstId};
use netsmith_resolve::Resolved;
use netsmith_semantics::ir::Supplier;
use netsmith_semantics::{Checked, Diagnostic, Program, Severity, Sources};

pub use model::{Expanded, PartRow, PartTable, RowPin, fill_path};

#[doc(hidden)] // for the tests of the nets and the graph before the parts are made (W2)
pub use graph::{Graphed, graph_of};

/// The designators the lock records (design 1.1, open question 8): each part's designator by
/// its path from the tree's root, with every tail's index put in (`stage.caps[2]`). For a
/// system the path starts with the member board's (`left.r1`).
pub type Held = BTreeMap<String, String>;

/// One board, realized.
#[derive(Debug, Clone, PartialEq)]
pub struct Realized {
    /// The design, as the old path makes it.
    pub design: Design,
    /// One per part of `design.parts`, in the same order.
    pub sourcing: Vec<Sourcing>,
    /// The elaborated instance each part of `design.parts` came from, in the same order.
    pub origins: Vec<InstId>,
    /// Each part's designator, by the part's path as [`Held`] keys it: what the lock records.
    pub designators: BTreeMap<String, String>,
    /// Things worth knowing that did not stop the stage (a net whose tracks are sized for the
    /// part of its current that is known).
    pub notes: Vec<String>,
    pub work: Work,
}

/// Where a part comes from: what the bill of materials and the fab notes need (design 1.3).
/// The pipeline's adapter makes the old `netsmith_design::Sourced` from it (design 5.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sourcing {
    pub refdes: String,
    pub manufacturer: Option<String>,
    pub mpn: Option<String>,
    /// The picked row's offers, in the row's order (page 08).
    pub suppliers: Vec<Supplier>,
    pub assembly: Assembly,
    /// Whether a narrowing or a default sets `.assembly`, not the built-in default alone.
    pub assembly_stated: bool,
    /// `.fitted` is settled `false`.
    pub not_fitted: bool,
}

/// Who puts a part on the board: the built-in `.assembly` (12 2.1; ADR 0024).
///
/// It is the old design stage's `Assembly`, which C0 moves to `netsmith-core`; once it is there
/// this enum becomes `pub use netsmith_core::Assembly`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Assembly {
    /// The board house places and solders it.
    #[default]
    Fab,
    /// Soldered by hand after the board comes back.
    Hand,
    /// Not on the bill of materials or the placement file at all.
    None,
    /// The board house places it, and the owner ships the part to it (ADR 0084).
    Consigned,
}

/// What the stage counts: never timed (AGENTS.md; design 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Work {
    /// Parts of the design made, every copy of a tail counted.
    pub parts: u64,
    /// Part pins made.
    pub pins: u64,
    /// Nets of the design made.
    pub nets: u64,
    /// Copies a tail was expanded into: of instances, pins and nets.
    pub copies: u64,
}

/// Realizes the board or system of `resolved`, which has no error (`Resolved::is_ok`): one
/// [`Realized`] per board, one per member board for a system, in the order the system declares
/// them. `held` is the lock's designators, `process` the board's process, which the caller
/// gives until the layout spec defines `Process`'s members (design, open question 2).
///
/// A resolve with an error is not realized: its errors are given back. Otherwise every error
/// the stage finds, on any board, is given, and no board is.
pub fn realize(
    checked: &Checked,
    resolved: &Resolved,
    held: &Held,
    process: Option<&Process>,
) -> Result<Vec<Realized>, Vec<Diagnostic>> {
    if !resolved.is_ok() {
        return Err(resolved
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .cloned()
            .collect());
    }
    let board = &resolved.elaborated.board;
    let program = &checked.program;
    let roots: Vec<InstId> = match &resolved.elaborated.system {
        Some(system) => system.boards.clone(),
        None => vec![InstId::BOARD],
    };
    let mut done = Vec::new();
    let mut errors = Vec::new();
    for root in roots {
        let mut cx = Cx {
            checked,
            resolved,
            root,
            held,
            process,
            diagnostics: Vec::new(),
            notes: Vec::new(),
            work: Work::default(),
        };
        let name = program.def(board.inst(root).def).name.clone();
        let realized = realize_board(&mut cx, name);
        errors.append(&mut cx.diagnostics);
        done.push(realized);
    }
    if errors.is_empty() {
        Ok(done)
    } else {
        netsmith_semantics::diag::sort(&mut errors);
        Err(errors)
    }
}

/// One board: the parts and their numbering, their sourcing, the nets, the graph's answers, the
/// notes and the features, in the order each needs the one before (design 1.3).
fn realize_board(cx: &mut Cx<'_>, name: String) -> Realized {
    let expanded = expand::parts(cx);
    let (mut parts, table) = parts::parts(cx, &expanded);
    let sourcing = sourcing::sourcing(cx, &table);
    let nets = nets::nets(cx, &table);
    graph::power_flow(cx, &table, &mut parts);
    let interfaces = graph::interfaces(cx, &table);
    let modules = graph::modules(cx, &table);
    let notes = notes::notes(cx, &table);
    let mut features = Features {
        rail_nets: graph::rail_nets(cx, &table),
        ..Features::default()
    };
    features::plain(cx, &table, &mut features);
    currents::currents(cx, &table, &nets, &mut features);
    let design = Design {
        name,
        parts,
        nets,
        process: cx.process.cloned(),
        features,
        interfaces,
        notes,
        modules,
    };
    Realized {
        design,
        sourcing,
        origins: table.rows.iter().map(|r| r.part.inst).collect(),
        designators: table
            .rows
            .iter()
            .map(|r| (r.tree_path.clone(), r.refdes.clone()))
            .collect(),
        notes: std::mem::take(&mut cx.notes),
        work: cx.work,
    }
}

/// One board's realization: what it reads, and what it reports and counts.
pub(crate) struct Cx<'a> {
    pub checked: &'a Checked,
    pub resolved: &'a Resolved,
    /// The board's instance: `InstId::BOARD` for a board, a member board's for a system.
    pub root: InstId,
    /// The lock's designators (W1 reads them).
    #[allow(dead_code)] // read by W1's numbering
    pub held: &'a Held,
    pub process: Option<&'a Process>,
    /// The errors found; an error on any board stops the stage.
    pub diagnostics: Vec<Diagnostic>,
    /// The notes of [`Realized::notes`].
    pub notes: Vec<String>,
    pub work: Work,
}

#[allow(dead_code)] // the packages of wave B and C call these
impl<'a> Cx<'a> {
    pub fn program(&self) -> &'a Program {
        &self.checked.program
    }

    pub fn sources(&self) -> &'a Sources {
        &self.checked.sources
    }

    /// The elaborated tree: the board, or the whole system for a member board.
    pub fn board(&self) -> &'a Board {
        &self.resolved.elaborated.board
    }

    /// Whether the instance `inst` is on this board: under its root, or anywhere for a board.
    pub fn on_board(&self, inst: InstId) -> bool {
        let board = self.board();
        let mut cur = inst;
        loop {
            if cur == self.root {
                return true;
            }
            match board.inst(cur).parent {
                Some((parent, _)) => cur = parent,
                None => return false,
            }
        }
    }

    /// A path from the tree's root as the design writes it, from this board: the member
    /// board's own path and its dot cut off (`left.r1` is `r1`), unchanged for a board.
    pub fn design_path(&self, tree_path: &str) -> String {
        let prefix = &self.board().inst(self.root).path.0;
        if prefix.is_empty() {
            return tree_path.to_string();
        }
        tree_path
            .strip_prefix(prefix.as_str())
            .and_then(|p| p.strip_prefix('.'))
            .unwrap_or(tree_path)
            .to_string()
    }

    /// Reports an error of the stage.
    pub fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }
}
