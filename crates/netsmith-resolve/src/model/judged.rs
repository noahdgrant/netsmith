//! What the judge gives (design 1.4): its findings, each with its origin, its case, its
//! outcome and its message, and the verdict.
//!
//! This file belongs to P0 (the types), then P9 (wave D).

use netsmith_elaborate::model::{CaseId, CheckId, InstPath, RelId, SlotId};
use netsmith_semantics::Severity;
use netsmith_semantics::source::At;

use super::Widening;

/// The judge's findings over the finished design, and whether it passes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Judged {
    pub findings: Vec<Finding>,
    pub ok: bool,
}

/// One check or relation judged, in the base state or a case.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub origin: Origin,
    /// Its message starts `in the case backup: ` (14 4.1.6).
    pub case: Option<CaseId>,
    pub severity: Severity,
    pub outcome: Outcome,
    /// With `{expr}` and `{self}` filled in (09 4.5).
    pub message: String,
    /// What the condition reads, each path with its range (09 4.5.3).
    pub values: Vec<(String, String)>,
    /// The gap, when a widening decides it (01 4.1).
    pub widened: Option<Widening>,
    pub at: At,
    pub inst: InstPath,
}

/// What a finding judges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Check(CheckId),
    Relation(RelId),
    /// A rule of the tool's with no statement: its rule code.
    Tool(&'static str),
}

/// How a finding came out.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Fails,
    /// It reads values that have none, and why (09 4.1).
    NotEvaluated {
        waits: Vec<SlotId>,
        why: String,
    },
    Accepted {
        reason: String,
        at: At,
    },
    /// An `accept` whose checks all hold.
    NothingToAccept,
}
