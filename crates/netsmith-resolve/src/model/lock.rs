//! The pick lock (13 4.6; 07b 4.2.4; 08 4.4.2; design 4.5): per board or system name, the
//! providers, the rows and the pins chosen, so the next build keeps them.
//!
//! This file belongs to P0 (the types), then P10 (wave E); `designators` to the seam's R0.

use std::collections::BTreeMap;

/// One source file's lock: one [`BoardLock`] per board or system name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceLock {
    pub boards: BTreeMap<String, BoardLock>,
}

/// What one board's build chose.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoardLock {
    /// By choice key: `"reg"` to `"proof::regulator::Buck"`, `"reg<Ic>"` to
    /// `"src::parts::Zbuck"`.
    pub providers: BTreeMap<String, String>,
    /// By instance path (`"reg.output_cap"` for a group).
    pub picks: BTreeMap<String, LockedPick>,
    /// By line path (`"status"`, `"mcu.twim0.sda"`), the pin's path (`"mcu.p00"`).
    pub pins: BTreeMap<String, String>,
    /// By part path (`"r1"`, `"reg.output_cap[1]"`), its designator (`"R1"`): the design
    /// stage (`netsmith-realize`) keeps each and numbers a new part after them (#1653).
    pub designators: BTreeMap<String, String>,
}

/// A row picked, known by its manufacturer and `.mpn` (ADR 0143), never by a line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedPick {
    pub manufacturer: Option<String>,
    pub mpn: String,
    /// A group's count.
    pub count: Option<u32>,
    /// A person's reason to hold it, which `--update` keeps; the solver ignores it.
    pub held: Option<String>,
}
