//! The new lock on every command of the reset road (switch plan B): what `project lock` does with
//! it, and the conversion of an old lock and of a pin file.
//!
//! - **Reading.** A lock of the old format (`version = 2`, ADR 0100) beside a source is refused
//!   by every command but `project lock --update`, with that command named ([`parse`]).
//! - **Refreshing** ([`refresh`]). `--update` builds the board with the lock less the picks
//!   that take a new pick, and writes what the build records; `--check` builds the same and
//!   compares. With every part refreshed the providers and pins go too, as the old road solves
//!   with no lock. A pick with a `held` reason stays unless `--part` names it.
//! - **Converting** (B2). An old lock is read once: each part's `mpn` and manufacturer by path
//!   become the new lock's picks, held for that run whatever the parts named (only `--part`
//!   takes a new pick), with its `held` reason and its designators. A group of one, which the
//!   old lock keys by its bare member (`reg.input_cap`), is `reg.input_cap[0]` in the new one.
//!   The old providers are left to the resolve, since the old std's paths are not the new
//!   std's, and the footprints are read again.
//! - **The pin file** (`<stem>.pins.toml`, ADR 0101) is cut (page 13: one lock per source,
//!   with the pins). `--update` folds each entry into the lock's `pins`, on the line of the same
//!   path (`status`, and `dbg.tx` for a bus's line), and removes the file.
//!
//! The paths a converted designator or pin needs are the board's, so a conversion builds twice:
//! once to learn them, and once with them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use netsmith_check::{Loader, PinFile};
use netsmith_elaborate::model::InstPath;
use netsmith_resolve::model::{BoardLock, LockedPick, SourceLock};
use netsmith_solve::{Catalogs, PickLock};

use super::Settings;
use crate::pick_lock::{Kept, Numbering, Parts, Refresh};
use crate::{Libraries, Outcome, Trace, render_problems};

/// Whether `text` is a lock of the old format: one with a `version` number at its top. The new
/// format has only a table for each board.
pub fn is_old(text: &str) -> bool {
    text.parse::<toml::Table>()
        .is_ok_and(|t| t.get("version").is_some_and(toml::Value::is_integer))
}

/// What a command says of an old lock beside a source on the reset road (B2).
pub fn old_format(file: &Path) -> String {
    format!(
        "{} is a lock of netsmith 0.12 and before; convert it with `netsmith project lock --update`",
        file.display()
    )
}

/// The lock in `text`, the file at `file`; an old lock is [`old_format`].
pub(crate) fn parse(file: &Path, text: &str) -> Result<SourceLock, String> {
    if is_old(text) {
        return Err(old_format(file));
    }
    let lock = netsmith_resolve::read_lock(text).map_err(|e| format!("{}: {e}", file.display()))?;
    // A designator is capital letters and a number from 1 (13 4.6), as the old lock's were.
    for (unit, board) in &lock.boards {
        for (path, designator) in &board.designators {
            let digits = designator.trim_start_matches(|c: char| c.is_ascii_uppercase());
            let fine = digits.len() < designator.len()
                && !digits.is_empty()
                && !digits.starts_with('0')
                && digits.chars().all(|c| c.is_ascii_digit());
            if !fine {
                return Err(format!(
                    "{}: [{unit}.designators] `{path}` is \"{designator}\", which is not a designator: capital letters and a number from 1, such as \"R1\" or \"TP12\"",
                    file.display()
                ));
            }
        }
    }
    Ok(lock)
}

/// The new lock of an old one (B2): each part's `mpn`, manufacturer and `held` reason, keyed by
/// its path with every index left out as the new lock keys a pick (`caps[1]` is `caps`, and the
/// first entry of a group stands for it), and the designators as they are. A part with no `mpn`
/// (a lock of version 1) is left out and picked again.
pub fn convert(old: &PickLock) -> SourceLock {
    let mut lock = SourceLock::default();
    for (unit, rows) in old.units() {
        let board = lock.boards.entry(unit.to_string()).or_default();
        for row in rows {
            let Some(mpn) = &row.mpn else { continue };
            let key = InstPath(row.path.clone()).key().0;
            board.picks.entry(key).or_insert_with(|| LockedPick {
                manufacturer: row.manufacturer.clone(),
                mpn: mpn.clone(),
                count: None,
                held: row.held.clone(),
            });
        }
    }
    for (unit, designators) in old.designators.units() {
        let board = lock.boards.entry(unit.to_string()).or_default();
        board.designators = designators.clone();
    }
    lock
}

/// The source a refresh builds: its path, its name, its text and what it is checked and solved
/// with.
pub struct Source<'a> {
    pub path: &'a Path,
    pub name: &'a str,
    pub text: &'a str,
    pub loader: &'a Loader,
    pub catalogs: &'a Catalogs,
}

/// `project lock --update` and `--check` of the source on the reset road, as
/// `pick_lock::refresh_with` is on the old one: the lock the build records now, what differs
/// from the file, and the picks held on purpose. Writes nothing ([`Refresh::write`] does).
pub fn refresh(
    source: &Source<'_>,
    parts: &Parts,
    numbering: Numbering,
    libraries: Option<&Libraries>,
    settings: &Settings,
) -> Result<Refresh, String> {
    crate::picks::refuse(source.path)?;
    let file = super::lock_path(source.path);
    let shown = |e: std::io::Error, at: &Path| format!("error: {}: {e}", at.display());
    let found = match std::fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(shown(e, &file)),
    };
    let converted = found.as_deref().is_some_and(is_old);
    let before = match &found {
        None => None,
        Some(_) if converted => crate::pick_lock::read(&file)?.map(|old| convert(&old)),
        Some(text) => Some(parse(&file, text).map_err(|e| format!("error: {e}"))?),
    };
    let pin_path = pin_file(source.path);
    let pin_file = match std::fs::read_to_string(&pin_path) {
        Ok(text) => Some(PinFile::parse(&text).map_err(|errors| {
            let first = errors.first().map_or("", |e| e.message.as_str());
            format!("error: {}: {first}", pin_path.display())
        })?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(shown(e, &pin_path)),
    };

    // The lock the build is given: the file's, less what takes a new pick.
    let held_on_purpose = |pick: &LockedPick, key: &str| pick.held.is_some() && !parts.names(key);
    let mut given = before.clone().unwrap_or_default();
    for board in given.boards.values_mut() {
        board.picks.retain(|key, pick| {
            !parts.names(key) && (converted || held_on_purpose(pick, key) || !parts.refreshes(key))
        });
        if *parts == Parts::All && !converted {
            board.providers.clear();
            board.pins.clear();
        }
        if numbering == Numbering::Renumber {
            board.designators.clear();
        }
    }
    let build = |lock: &SourceLock, libraries: Option<&Libraries>| -> Result<Outcome, String> {
        super::outcome_locked(
            source.name,
            source.text,
            source.loader,
            source.catalogs,
            &Settings {
                locked: false,
                ..settings.clone()
            },
            Some(lock),
            libraries,
            &|_| {},
        )
        .map_err(|problems| render_problems(&problems))
    };
    let mut lines = Vec::new();
    if converted || pin_file.is_some() {
        // The board's paths, with the designators and pins of the old files left out.
        let mut learn = given.clone();
        for board in learn.boards.values_mut() {
            if converted {
                board.designators.clear();
            }
        }
        let learned = build(&learn, None)?.reset_lock.unwrap_or_default();
        if converted {
            for (unit, board) in &mut given.boards {
                let paths = learned.boards.get(unit).map(|b| &b.designators);
                board.designators = std::mem::take(&mut board.designators)
                    .into_iter()
                    .filter_map(|(path, designator)| {
                        let paths = paths?;
                        let grouped = format!("{path}[0]");
                        if paths.contains_key(&path) {
                            Some((path, designator))
                        } else if paths.contains_key(&grouped) {
                            Some((grouped, designator))
                        } else {
                            None
                        }
                    })
                    .collect();
            }
        }
        if let Some(pins) = &pin_file {
            lines.push(format!(
                "{}: folded into the lock's pins",
                pin_path.display()
            ));
            lines.extend(fold_pins(pins, &learned, &mut given));
        }
    }
    // The picks kept (held on purpose, or not named for a new pick) are held to their rows: a
    // row that no longer passes stops the refresh and says how to move it, as `lock --help`
    // says, instead of the build picking another (#1908).
    let kept = !converted && given.boards.values().any(|b| !b.picks.is_empty());
    if kept {
        let held = given
            .boards
            .values()
            .any(|b| b.picks.values().any(|p| p.held.is_some()));
        let strict = super::outcome_locked(
            source.name,
            source.text,
            source.loader,
            source.catalogs,
            &Settings {
                locked: true,
                ..settings.clone()
            },
            Some(&given),
            libraries,
            &|_| {},
        );
        if let Err(problems) = strict {
            let how = if held {
                "the parts held on purpose (`held` in the lock) and the parts not named for a new pick are held to the rows of {}, which no longer pass: name the part with `--update --part` to take a new pick, or remove its `held` line"
            } else {
                "the parts not named for a new pick are held to the rows of {}, which no longer pass: name them to take a new pick"
            };
            return Err(format!(
                "{}{}\n",
                render_problems(&problems),
                how.replace("{}", &file.display().to_string())
            ));
        }
    }
    let outcome = build(&given, libraries)?;
    let mut reported = moved_picks(&outcome);
    let present = present_parts(&outcome);
    let mut now = outcome.reset_lock.unwrap_or_default();
    // The build keeps the designator of a part that is gone, so that no new part takes its
    // number; a refresh drops it (13 4.6), and the lock is the one a fresh build writes.
    for (unit, board) in &mut now.boards {
        if let Some((paths, designators)) = present.get(unit) {
            board
                .designators
                .retain(|key, d| paths.contains(key) || designators.contains(d));
        }
    }
    // A source with no part to pick needs no lock.
    if now.boards.values().all(|b| b.picks.is_empty()) {
        now = SourceLock::default();
    }

    // A pick of the file that the build moved is said in the resolve's words, as `build` says
    // it: the file's lock is built with, and its `13-lock-moved` notes are what no longer
    // passes (#1908).
    if !converted && let Some(before) = &before {
        let moved = now.boards.iter().any(|(unit, board)| {
            before.boards.get(unit).is_some_and(|was| {
                was.picks
                    .iter()
                    .any(|(key, pick)| board.picks.get(key).is_some_and(|p| p.mpn != pick.mpn))
            })
        });
        if moved && let Ok(with_file) = build(before, None) {
            for line in moved_picks(&with_file).lines() {
                if !reported.contains(line) {
                    reported.push_str(line);
                    reported.push('\n');
                }
            }
        }
    }

    let mut held = Vec::new();
    let mut not_judged = Vec::new();
    for (unit, board) in &now.boards {
        let mine = before.as_ref().and_then(|b| b.boards.get(unit));
        for (key, pick) in &board.picks {
            let Some(was) = mine.and_then(|b| b.picks.get(key)) else {
                continue;
            };
            if was.mpn != pick.mpn {
                continue;
            }
            let kept = Kept {
                unit: unit.clone(),
                path: key.clone(),
                row: describe(pick),
                reason: None,
            };
            if pick.held.is_some() && held_on_purpose(was, key) {
                held.push(Kept {
                    reason: pick.held.clone(),
                    ..kept
                });
            } else if matches!(parts, Parts::Except(named) if named.contains(key)) {
                not_judged.push(kept);
            }
        }
    }
    let mut paths: BTreeSet<String> = BTreeSet::new();
    for lock in [Some(&now), before.as_ref()].into_iter().flatten() {
        for board in lock.boards.values() {
            paths.extend(board.picks.keys().cloned());
            paths.extend(board.designators.keys().cloned());
        }
    }

    // What differs from the file: from an old one, from the lock it was converted to, with its
    // designators on the board's paths.
    let mut diff = Vec::new();
    if converted {
        diff.push(format!(
            "{}: the lock of netsmith 0.12 and before -> the new lock",
            file.display()
        ));
    }
    diff.extend(lines);
    let base = if converted {
        let mut base = before.clone().unwrap_or_default();
        for (unit, board) in &mut base.boards {
            board.designators = given
                .boards
                .get(unit)
                .map(|b| b.designators.clone())
                .unwrap_or_default();
        }
        base
    } else {
        before.clone().unwrap_or_default()
    };
    diff.extend(differences(&base, &now));
    Ok(Refresh {
        file: file.clone(),
        existed: found.is_some(),
        now: PickLock::new(&file.display().to_string()),
        diff,
        paths: paths.into_iter().collect(),
        reported,
        held,
        not_judged,
        reset: Some(now),
        folded: pin_file.is_some().then_some(pin_path),
    })
}

/// The parts each unit of `outcome` has, by unit: their paths in the unit and their
/// designators.
fn present_parts(outcome: &Outcome) -> BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> {
    let mut present: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for built in &outcome.boards {
        let Trace::Reset(trace) = &built.trace else {
            continue;
        };
        let unit = built.system.clone().unwrap_or_else(|| built.board.clone());
        let (paths, designators) = present.entry(unit).or_default();
        for &origin in &trace.origins {
            paths.insert(trace.resolved.elaborated.board.inst(origin).path.0.clone());
        }
        designators.extend(built.design.parts.iter().map(|p| p.refdes.clone()));
    }
    present
}

/// Folds the entries of a pin file into `given`'s pins: each on the line of the request's path
/// (`status`), or for a bus the line's (`dbg.tx`), in the part the build `learned` put that line
/// in. An entry with no such line is left out, with a line that says so.
fn fold_pins(pins: &PinFile, learned: &SourceLock, given: &mut SourceLock) -> Vec<String> {
    let mut lines = Vec::new();
    let mut fold = |unit: &str, line: String, pin: &str| {
        let part = learned
            .boards
            .get(unit)
            .and_then(|b| b.pins.get(&line))
            .and_then(|at| at.rsplit_once('.'))
            .map(|(part, _)| part.to_string());
        match part {
            Some(part) => {
                let board = given.boards.entry(unit.to_string()).or_default();
                board.pins.insert(line, format!("{part}.{pin}"));
            }
            None => lines.push(format!(
                "{unit}: pin `{line}` = `{pin}`: the board has no line `{line}`; left out"
            )),
        }
    };
    for (unit, entries) in &pins.boards {
        for (request, entry) in entries {
            fold(unit, request.clone(), &entry.pin);
        }
    }
    for (unit, entries) in &pins.buses {
        for (request, entry) in entries {
            for (line, pin) in &entry.pins {
                fold(unit, format!("{request}.{line}"), pin);
            }
        }
    }
    lines
}

/// What the build said of the locked choices it moved, in its words: a note for each, with its
/// place.
fn moved_picks(outcome: &Outcome) -> String {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for built in &outcome.boards {
        let Trace::Reset(trace) = &built.trace else {
            continue;
        };
        for d in &trace.resolved.diagnostics {
            if d.rule != netsmith_resolve::messages::LOCK_MOVED {
                continue;
            }
            let (line, _) = trace.checked.sources.line_col(d.at);
            let text = format!(
                "note: {}:{line}: {}\n",
                trace.checked.sources.name(d.at.file),
                d.message
            );
            if seen.insert(text.clone()) {
                out.push_str(&text);
            }
        }
    }
    out
}

/// A pick as a line of a diff names it: `0402WGF3300TCE (UNI-ROYAL)`.
fn describe(pick: &LockedPick) -> String {
    match &pick.manufacturer {
        Some(m) => format!("{} ({m})", pick.mpn),
        None => pick.mpn.clone(),
    }
}

/// The lines of the difference between two locks, a line for each entry that changed, was
/// added or went, by board, section and key. A footprint whose geometry changed is said in the
/// words `build` uses. A pick the old lock records with no manufacturer is the same pick with
/// one.
pub fn differences(before: &SourceLock, now: &SourceLock) -> Vec<String> {
    let empty = BoardLock::default();
    let units: BTreeSet<&String> = before.boards.keys().chain(now.boards.keys()).collect();
    let mut lines = Vec::new();
    for unit in units {
        let was = before.boards.get(unit).unwrap_or(&empty);
        let is = now.boards.get(unit).unwrap_or(&empty);
        let texts = |m: &BTreeMap<String, String>| m.clone();
        let picks = |b: &BoardLock| -> BTreeMap<String, String> {
            b.picks
                .iter()
                .map(|(k, p)| (k.clone(), describe(p)))
                .collect()
        };
        for (key, a, b) in changed(&picks(was), &picks(is)) {
            let same = match (was.picks.get(&key), is.picks.get(&key)) {
                (Some(x), Some(y)) => {
                    x.mpn == y.mpn && (x.manufacturer.is_none() || x.manufacturer == y.manufacturer)
                }
                _ => false,
            };
            if !same {
                let mut said = line(unit, "pick", &key, a, b);
                // A held pick that takes a new one says what held it (`--part`).
                if let (Some(x), Some(y)) = (was.picks.get(&key), is.picks.get(&key))
                    && let (Some(why), None) = (&x.held, &y.held)
                {
                    said.push_str(&format!(" (no longer held: {why})"));
                }
                lines.push(said);
            }
        }
        for (section, x, y) in [
            (
                "designator",
                texts(&was.designators),
                texts(&is.designators),
            ),
            ("pin", texts(&was.pins), texts(&is.pins)),
            ("provider", texts(&was.providers), texts(&is.providers)),
        ] {
            for (key, a, b) in changed(&x, &y) {
                lines.push(line(unit, section, &key, a, b));
            }
        }
        let footprints = |b: &BoardLock| -> BTreeMap<String, String> {
            b.footprints
                .iter()
                .map(|(k, f)| (k.clone(), f.footprint.clone()))
                .collect()
        };
        for (key, a, b) in changed(&footprints(was), &footprints(is)) {
            lines.push(line(unit, "footprint", &key, a, b));
        }
        for (key, now) in &is.footprints {
            if let Some(then) = was.footprints.get(key)
                && then.footprint == now.footprint
                && then.hash != now.hash
            {
                lines.push(format!(
                    "{unit}: `{key}`: footprint changed: `{}` is not the one the lock records (hash {} in the lock, {} now)",
                    now.footprint, then.hash, now.hash
                ));
            }
        }
    }
    lines
}

/// The keys of two maps whose values differ, with the value before and after.
fn changed(
    before: &BTreeMap<String, String>,
    now: &BTreeMap<String, String>,
) -> Vec<(String, Option<String>, Option<String>)> {
    let keys: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    keys.into_iter()
        .filter_map(|k| {
            let (a, b) = (before.get(k), now.get(k));
            (a != b).then(|| (k.clone(), a.cloned(), b.cloned()))
        })
        .collect()
}

fn line(unit: &str, what: &str, key: &str, before: Option<String>, now: Option<String>) -> String {
    match (before, now) {
        (Some(a), Some(b)) => format!("{unit}: {what} `{key}`: {a} -> {b}"),
        (None, Some(b)) => format!("{unit}: {what} `{key}`: + {b}"),
        (Some(a), None) => format!("{unit}: {what} `{key}`: - {a}"),
        (None, None) => format!("{unit}: {what} `{key}`"),
    }
}

/// The path of the pin file beside a source, which `--update` folds into the lock.
pub fn pin_file(source: &Path) -> PathBuf {
    source.with_extension("pins.toml")
}
