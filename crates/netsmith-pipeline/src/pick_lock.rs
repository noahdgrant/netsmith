//! The pick lock beside a source file: `<stem>.lock.toml` (see `GLOSSARY.md`, ADR 0100).
//!
//! It says which catalog row each part of each board was picked as, so that a change of a
//! catalog, of the resolve or of the order of the rows does not move a pick without a line in a
//! pull request. `build` and `fab` write it when it does not exist and read it when it does. A
//! lock that no longer matches the picks is told, and with `--locked` is an error; it is never
//! rewritten behind a person's back. `netsmith project lock --update` rewrites it on purpose and
//! `project lock --check` says whether it is current ([`refresh_with`]).
//!
//! The lock is the language's (`netsmith_resolve::read_lock`), and the build reads it itself
//! ([`read_lock_beside`]): [`open`] holds nothing and refuses a lock of 0.12, [`settle_built`]
//! settles the lock a build made ([`settle_lock`]), and [`refresh_with`] refreshes it and
//! converts a lock of 0.12 ([`refresh`], reading the files of 0.12 with [`old_files`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use netsmith_resolve::model::SourceLock;

use crate::Libraries;

pub mod old_files;
pub mod refresh;

/// The lock of a source file: `led.nsm` has `led.lock.toml`.
pub fn lock_path(source: &Path) -> PathBuf {
    source.with_extension("lock.toml")
}

/// What a command does with the lock of one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub file: PathBuf,
    /// `--locked`: the lock must exist and must not change.
    pub locked: bool,
    /// The project says this source has no lock (`lock` in `netsmith.toml`): the file is not
    /// read, written or compared, and `--locked` has nothing to refuse.
    pub off: bool,
}

/// What to do with the lock of one source file after its build. A picks file beside the source
/// is an error that says how to move it into the source (ADR 0122). With `applies` false (the
/// project's `lock` key leaves this source out) the file is not read: a [`Use`] that
/// [`settle_built`] does nothing with.
///
/// Nothing is held: the road reads the lock beside the source itself. It is read here once, so
/// a lock of 0.12 stops the command with how to convert it.
pub fn open(source: &Path, locked: bool, applies: bool) -> Result<Use, String> {
    crate::picks::refuse(source)?;
    let file = lock_path(source);
    if applies {
        read_lock_beside(source).map_err(|e| format!("error: {e}"))?;
    }
    Ok(Use {
        file,
        locked,
        off: !applies,
    })
}

/// What `project lock --update` and `project lock --check` found for the lock of one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refresh {
    /// The lock file: beside the source.
    pub file: PathBuf,
    /// Whether the file exists now.
    pub existed: bool,
    /// The difference between the file and `now`, one line for each part ([`diff`]); all the
    /// parts of the board as added when there is no file. The line of a part that is added or
    /// takes another row for a hand pick ends in where the source states it
    /// ([`hand_picks_of`]). A file of an older version of the format has a first line that says
    /// so (`version 1 -> 2`). Empty when the lock is current.
    pub diff: Vec<String>,
    /// The path of every part of the source's boards, and of every entry of the file, in order
    /// of the board and then the path: what a part named to `project lock --update` is looked up in.
    pub paths: Vec<String>,
    /// What the solver said when it held the parts to the rows of the file as it is: the rows
    /// that no longer pass or are no longer in a catalog, in its own words (the messages of a
    /// `build`, with the relation and its numbers). Empty when every locked row still holds.
    pub reported: String,
    /// The rows a person holds on purpose (`held = "reason"`, issue #1197) and that stay as they
    /// are: they are not called not current, however the solver would pick now. In board order,
    /// then path.
    pub held: Vec<Kept>,
    /// With `Parts::Except` on a check: the parts the run did not judge, held to the row the
    /// lock has for them (a held row is in `held`, not here).
    pub not_judged: Vec<Kept>,
    /// The lock as `--update` writes it.
    pub lock: netsmith_resolve::model::SourceLock,
    /// The pin file of 0.12 folded into `lock`, which writing it removes.
    pub folded: Option<PathBuf>,
}

/// A part of a board that a run left on the row the lock has for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The board or system.
    pub unit: String,
    /// The part's path.
    pub path: String,
    /// The row as a line of a diff names it ([`describe`]).
    pub row: String,
    /// Why a person holds it, for a held row.
    pub reason: Option<String>,
}

impl Kept {
    /// `Board: `r1`: `A` in the `resistor` catalog (mpn M1)`, then `: reason` for a held row.
    pub fn line(&self) -> String {
        let mut line = format!("{}: `{}`: {}", self.unit, self.path, self.row);
        if let Some(reason) = &self.reason {
            line.push_str(&format!(": {reason}"));
        }
        line
    }
}

impl Refresh {
    /// Whether the lock is as `--update` would write it. A source with no part to lock needs
    /// no file.
    pub fn is_current(&self) -> bool {
        self.diff.is_empty()
    }

    /// Writes the file as it would be after the refresh. Nothing is written when the lock is
    /// current, so a file that holds the right rows keeps its bytes.
    pub fn write(&self) -> Result<(), String> {
        if self.is_current() {
            return Ok(());
        }
        std::fs::write(&self.file, self.text())
            .map_err(|e| format!("error: {}: {e}", self.file.display()))?;
        match &self.folded {
            Some(pins) => {
                std::fs::remove_file(pins).map_err(|e| format!("error: {}: {e}", pins.display()))
            }
            None => Ok(()),
        }
    }

    /// The text of the file as the refresh would write it.
    pub fn text(&self) -> String {
        netsmith_resolve::write_lock(&self.lock)
    }
}

/// Which parts of a source `project lock --update` takes new picks for (the rest keep the row the lock
/// holds them to), named by their path in the board (`r1`, `stage.output_cap`), in every board
/// of the file that has one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Parts {
    /// Every part: the solver's picks of today.
    #[default]
    All,
    /// Only the named parts take a new pick.
    Only(Vec<String>),
    /// Every part but the named ones takes a new pick.
    Except(Vec<String>),
}

impl Parts {
    /// The paths the person named, none for [`Parts::All`].
    pub fn named(&self) -> &[String] {
        match self {
            Parts::All => &[],
            Parts::Only(p) | Parts::Except(p) => p,
        }
    }

    /// Whether the person named the part at `path` for a new pick.
    pub(crate) fn names(&self, path: &str) -> bool {
        matches!(self, Parts::Only(p) if p.iter().any(|n| n == path))
    }

    /// Whether the part at `path` takes a new pick.
    pub(crate) fn refreshes(&self, path: &str) -> bool {
        match self {
            Parts::All => true,
            Parts::Only(p) => p.iter().any(|n| n == path),
            Parts::Except(p) => !p.iter().any(|n| n == path),
        }
    }
}

/// Solves each board and system of the source called `name` (with text `text`, at `source`)
/// twice: held to the rows of its lock file as it is, to say what no longer holds, and then
/// with no lock, to find the rows the solver picks now. Writes nothing, and reads no KiCad
/// library, so the footprints the lock records are kept as they are ([`refresh_with`] reads
/// them). An error is the message to print: the file
/// cannot be read or is not a lock, or the source does not build even with no lock.
pub fn refresh(
    source: &Path,
    name: &str,
    text: &str,
    loader: &crate::Loader,
    policy: &crate::BuildPolicy,
) -> Result<Refresh, String> {
    refresh_parts(source, name, text, loader, policy, &Parts::All)
}

/// [`refresh`] with only some parts taking a new pick. The parts that do not are held to the row
/// the lock has for them, as `build` holds them, and judged by everything the design says: a
/// held row that no longer passes is an error with the solver's words, and `parts` is the way
/// to let it take a new pick. A part the lock has no row for takes the solver's pick, whether it
/// is named or not. With no lock file every part does. A row of the lock whose part is now in a
/// built-in catalog under another name (a release added a part the project's catalog had, issue
/// #1119) is rewritten to the built-in row and kept on it, whichever parts are named, unless
/// `Parts::Only` names it; if that row no longer passes, the part takes a new pick.
pub fn refresh_parts(
    source: &Path,
    name: &str,
    text: &str,
    loader: &crate::Loader,
    policy: &crate::BuildPolicy,
    parts: &Parts,
) -> Result<Refresh, String> {
    refresh_with(
        source,
        name,
        text,
        loader,
        policy,
        parts,
        Numbering::Keep,
        None,
    )
}

/// What `project lock --update` does with the designators the lock records (issue #1653).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Numbering {
    /// Each part keeps the designator the lock records for it, and a new part takes the next
    /// free number of its letters.
    #[default]
    Keep,
    /// The record is left out, and the parts are numbered by path from 1 (`--renumber`).
    Renumber,
}

/// [`refresh_parts`], with the designators the lock records kept or renumbered by path, and with
/// `libraries` the footprint of each part read and its hash recorded as it is now (issue #1683),
/// as `build` reads them; with none, the footprints the lock records are kept as they are.
///
/// A lock of 0.12 is converted ([`refresh::refresh`]).
#[allow(clippy::too_many_arguments)]
pub fn refresh_with(
    source: &Path,
    name: &str,
    text: &str,
    loader: &crate::Loader,
    policy: &crate::BuildPolicy,
    parts: &Parts,
    numbering: Numbering,
    libraries: Option<&Libraries>,
) -> Result<Refresh, String> {
    refresh::refresh(
        &refresh::Source {
            path: source,
            name,
            text,
            loader,
            policy,
        },
        parts,
        numbering,
        libraries,
        &crate::stages::Settings::default(),
    )
}

/// What a run says about the lock, besides the error that stops it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    /// The file written, if the lock did not exist.
    pub wrote: Option<PathBuf>,
    /// Lines for a person, each to be printed as a note.
    pub notes: Vec<String>,
}

/// What the picks of a build do to the lock they were made under: the lock is settled
/// ([`settle_lock_file`]), written when there is none and refused with `--locked`
/// when it is missing or would change. The file that exists is never rewritten.
pub fn settle_built(using: &Use, outcome: &crate::Outcome) -> Result<Settled, String> {
    match &outcome.lock {
        Some(lock) if !using.off => settle_lock_file(&using.file, lock, using.locked),
        _ => Ok(Settled::default()),
    }
}

/// Whether the lock beside `source` can be read: one of 0.12 is refused with how to convert it.
pub fn readable(source: &Path) -> Result<(), String> {
    read_lock_beside(source)
        .map(drop)
        .map_err(|e| format!("error: {e}"))
}

/// The lock beside `path`, if there is one. A lock of the old format is refused with the
/// command that converts it ([`refresh::old_format`]).
pub fn read_lock_beside(path: &Path) -> Result<Option<SourceLock>, String> {
    let file = lock_path(path);
    match std::fs::read_to_string(&file) {
        Ok(text) => refresh::parse(&file, &text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// Writes `lock` beside `path` when there is no lock there; says when the one there differs, and
/// with `locked` refuses both a missing lock and one that differs.
///
/// The footprints (ADR 0145) are written with a new lock and never rewritten: a lock with no
/// footprints of a board is not refused for them, a part built with another footprint follows
/// its row or the mapping, which say so themselves, and a part whose footprint's geometry is not
/// the one the lock records is a note each, with `locked` an error.
pub fn settle_lock(path: &Path, lock: &SourceLock, locked: bool) -> Result<Settled, String> {
    settle_lock_file(&lock_path(path), lock, locked)
}

/// [`settle_lock`] with the lock file itself named.
pub fn settle_lock_file(file: &Path, lock: &SourceLock, locked: bool) -> Result<Settled, String> {
    let file = file.to_path_buf();
    let text = netsmith_resolve::write_lock(lock);
    let old = match std::fs::read_to_string(&file) {
        Ok(old) => old,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if locked {
                return Err(format!(
                    "error: {} is not there, and --locked needs it",
                    file.display()
                ));
            }
            std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            return Ok(Settled {
                wrote: Some(file),
                notes: Vec::new(),
            });
        }
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    if old == text {
        return Ok(Settled::default());
    }
    let before = refresh::parse(&file, &old).map_err(|e| format!("error: {e}"))?;
    let mut notes = Vec::new();
    for (unit, board) in &lock.boards {
        let Some(theirs) = before.boards.get(unit) else {
            continue;
        };
        for (part, now) in &board.footprints {
            if let Some(was) = theirs.footprints.get(part)
                && was.footprint == now.footprint
                && was.hash != now.hash
            {
                notes.push(format!(
                    "{unit}: `{part}`: footprint changed: `{}` is not the one the lock records (hash {} in the lock, {} now)",
                    now.footprint, was.hash, now.hash
                ));
            }
        }
    }
    let without_footprints = |lock: &SourceLock| {
        let mut lock = lock.clone();
        for board in lock.boards.values_mut() {
            board.footprints.clear();
        }
        netsmith_resolve::write_lock(&lock)
    };
    let differs = without_footprints(lock) != without_footprints(&before);
    let parts = differing_parts(&before, lock);
    if locked && differs {
        // The resolve's `13-lock-moved` is a warning a caller may not print before this error,
        // so the picks that moved are named here too.
        let moved = moved_picks(&before, lock);
        return Err(format!(
            "error: the build would change {}, and --locked keeps it{}",
            file.display(),
            moved
                .iter()
                .chain(&parts)
                .map(|l| format!("\n  {l}"))
                .collect::<String>()
        ));
    }
    if locked && !notes.is_empty() {
        return Err(format!(
            "error: {}, and --locked keeps {}",
            notes.join("; "),
            file.display()
        ));
    }
    if differs {
        let mut said = vec![format!(
            "the choices made differ from {}; `netsmith project lock --update` records them",
            file.display()
        )];
        said.extend(parts);
        notes.splice(0..0, said);
    }
    Ok(Settled { wrote: None, notes })
}

/// A line for each part whose pick in `before` is another row in `now`.
fn moved_picks(before: &SourceLock, now: &SourceLock) -> Vec<String> {
    let mut lines = Vec::new();
    for (unit, is) in &now.boards {
        let Some(was) = before.boards.get(unit) else {
            continue;
        };
        for (key, pick) in &is.picks {
            if let Some(old) = was.picks.get(key)
                && (old.mpn != pick.mpn || old.manufacturer != pick.manufacturer)
            {
                lines.push(format!(
                    "{unit}: `{key}` is in the lock as `{}`; the build picks `{}`",
                    old.mpn, pick.mpn
                ));
            }
        }
    }
    lines
}

/// What a build's lock `now` changes of the file's `before`, a line for each part: a part the
/// lock has no pick for, a part the lock picks that the board no longer has, and a part the
/// lock has no designator for. A pick that moved is the resolve's own `13-lock-moved`.
fn differing_parts(before: &SourceLock, now: &SourceLock) -> Vec<String> {
    let empty = netsmith_resolve::model::BoardLock::default();
    let mut lines = Vec::new();
    let units: BTreeSet<&String> = before.boards.keys().chain(now.boards.keys()).collect();
    for unit in units {
        let was = before.boards.get(unit).unwrap_or(&empty);
        let is = now.boards.get(unit).unwrap_or(&empty);
        for key in is.picks.keys().filter(|k| !was.picks.contains_key(*k)) {
            lines.push(format!("{unit}: `{key}` is not in the lock"));
        }
        for (key, pick) in was.picks.iter().filter(|(k, _)| !is.picks.contains_key(*k)) {
            lines.push(format!(
                "{unit}: `{key}` is in the lock as `{}`, and is no longer a part of the board",
                pick.mpn
            ));
        }
        for (key, designator) in &is.designators {
            if !was.designators.contains_key(key) && !is.picks.contains_key(key) {
                lines.push(format!(
                    "{unit}: `{key}` has no designator in the lock (it is numbered {designator})"
                ));
            }
        }
    }
    lines
}
