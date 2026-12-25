//! The lock file (13 4.6; 07b 4.2.4; 08 4.4.2; design 4.5): a source's [`SourceLock`] read
//! from and written to TOML with sorted keys, so its diffs are stable; the lock a resolve
//! hands back, its providers, picks and pins; and the notes of a locked choice that was
//! searched again.
//!
//! - **Keys.** A provider by its choice key: the instance path (`reg`) for a generic member,
//!   and the path with the parameter's name (`reg<Ic>`) for a type argument. A pick by its
//!   order's instance path with every index left out (`reg.output_cap` for a group:
//!   `InstPath::key`, as the domains read it). A pin by its line's path and the pin's, with
//!   no leading dot (`mcu.twim0.sda` to `mcu.p00`, as the line assignment reads it).
//! - **Values.** A provider is the definition's module path and name
//!   (`proof::regulator::Buck`); a pick its manufacturer, `.mpn`, the group's count and the
//!   person's `held` reason (kept from the lock while the pick is the same; the solver
//!   ignores it).
//! - **Designators** by part path (`r1` to `R1`), as the old lock's `[unit.designators]`
//!   (the seam's open question 8). The design stage (`netsmith-realize`) gives them; a
//!   resolve keeps the ones of the lock it was given.
//! - **Footprints** by part path, as the designators: the footprint each part was built with
//!   and the hash of its geometry (ADR 0145), which the tool writes when it reads the
//!   footprints. A resolve keeps the ones of the lock it was given.
//! - **The format** is the tool's (07b 5, 13 5): one table per board or system name, with a
//!   `designators`, a `footprints`, a `providers`, a `picks` and a `pins` table, every key
//!   sorted and every pick and footprint an inline table on one line. Writing it and reading it back gives the same lock, and the same
//!   bytes.
//! - **The lock records; it does not decide** (13 4.6.3). The domains and the line assignment
//!   try a locked row or pin first, and the provider search a locked provider. A locked choice
//!   the build moved is a note ([`LOCK_MOVED`]); with `locked: true` it is an error.
//!
//! Awaiting the owner's review: the notes' words (``the lock's KT-0603R for `.led` no longer
//! fits; picked XL-1608SURC-06``, ``the lock's pin `.mcu.p00` for `.mcu.twim0.sda` is no
//! longer allowed; put it on `.mcu.p01` ``, ``the lock's Zbuck2 for `.reg` no longer works;
//! picked Zbuck``), and the lock's format.
//!
//! This file belongs to P10 (wave E).

use std::collections::BTreeMap;

use netsmith_elaborate::model::{Board, InstPath, OrderId};
use netsmith_elaborate::{ChoiceKey, ChoiceSlot, Choices, Elaborated};
use netsmith_semantics::Program;
use netsmith_semantics::diag::{Diagnostic, Severity};
use netsmith_semantics::ids::DefId;
use netsmith_semantics::source::At;
use toml::{Table, Value};

use crate::messages::{LOCK_MOVED, pin_path};
use crate::model::{BoardLock, LockedFootprint, LockedPick, SourceLock};
use crate::{Cx, Leaf, Project};

/// The lock of a source, from its TOML.
pub fn read_lock(text: &str) -> Result<SourceLock, String> {
    let table: Table = text.parse().map_err(|e: toml::de::Error| {
        format!("the lock is not TOML: {}", e.message().trim_end())
    })?;
    let mut lock = SourceLock::default();
    for (name, board) in table {
        let board = as_table(&board, &name)?;
        let mut out = BoardLock::default();
        for (section, entries) in board {
            let place = format!("{name}.{section}");
            let entries = as_table(entries, &place)?;
            match section.as_str() {
                "providers" => {
                    for (k, v) in entries {
                        out.providers
                            .insert(k.clone(), as_text(v, &format!("{place}.{k}"))?);
                    }
                }
                "pins" => {
                    for (k, v) in entries {
                        out.pins
                            .insert(k.clone(), as_text(v, &format!("{place}.{k}"))?);
                    }
                }
                "designators" => {
                    for (k, v) in entries {
                        out.designators
                            .insert(k.clone(), as_text(v, &format!("{place}.{k}"))?);
                    }
                }
                "picks" => {
                    for (k, v) in entries {
                        out.picks
                            .insert(k.clone(), read_pick(v, &format!("{place}.{k}"))?);
                    }
                }
                "footprints" => {
                    for (k, v) in entries {
                        out.footprints
                            .insert(k.clone(), read_footprint(v, &format!("{place}.{k}"))?);
                    }
                }
                _ => return Err(format!("the lock's `{place}` is not a section of a board")),
            }
        }
        lock.boards.insert(name, out);
    }
    Ok(lock)
}

fn as_table<'v>(v: &'v Value, place: &str) -> Result<&'v Table, String> {
    v.as_table()
        .ok_or_else(|| format!("the lock's `{place}` is not a table"))
}

fn as_text(v: &Value, place: &str) -> Result<String, String> {
    v.as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("the lock's `{place}` is not a text"))
}

fn read_pick(v: &Value, place: &str) -> Result<LockedPick, String> {
    let t = as_table(v, place)?;
    let text = |key: &str| -> Result<Option<String>, String> {
        t.get(key)
            .map(|v| as_text(v, &format!("{place}.{key}")))
            .transpose()
    };
    for key in t.keys() {
        if !["manufacturer", "mpn", "count", "held"].contains(&key.as_str()) {
            return Err(format!("the lock's `{place}` has no key `{key}`"));
        }
    }
    let count = match t.get("count") {
        None => None,
        Some(v) => Some(
            v.as_integer()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| format!("the lock's `{place}.count` is not a count"))?,
        ),
    };
    Ok(LockedPick {
        manufacturer: text("manufacturer")?,
        mpn: text("mpn")?.ok_or_else(|| format!("the lock's `{place}` has no `mpn`"))?,
        count,
        held: text("held")?,
    })
}

fn read_footprint(v: &Value, place: &str) -> Result<LockedFootprint, String> {
    let t = as_table(v, place)?;
    for key in t.keys() {
        if !["footprint", "hash"].contains(&key.as_str()) {
            return Err(format!("the lock's `{place}` has no key `{key}`"));
        }
    }
    let text = |key: &str| -> Result<String, String> {
        t.get(key)
            .map(|v| as_text(v, &format!("{place}.{key}")))
            .transpose()?
            .ok_or_else(|| format!("the lock's `{place}` has no `{key}`"))
    };
    Ok(LockedFootprint {
        footprint: text("footprint")?,
        hash: text("hash")?,
    })
}

/// A source's lock as TOML, its keys sorted.
pub fn write_lock(lock: &SourceLock) -> String {
    let mut out = String::new();
    for (name, board) in &lock.boards {
        let sections: [(&str, Vec<(&String, String)>); 5] = [
            (
                "designators",
                board
                    .designators
                    .iter()
                    .map(|(k, v)| (k, text(v)))
                    .collect(),
            ),
            (
                "footprints",
                board
                    .footprints
                    .iter()
                    .map(|(k, f)| {
                        (
                            k,
                            format!(
                                "{{ footprint = {}, hash = {} }}",
                                text(&f.footprint),
                                text(&f.hash)
                            ),
                        )
                    })
                    .collect(),
            ),
            (
                "picks",
                board.picks.iter().map(|(k, p)| (k, pick_text(p))).collect(),
            ),
            (
                "pins",
                board.pins.iter().map(|(k, v)| (k, text(v))).collect(),
            ),
            (
                "providers",
                board.providers.iter().map(|(k, v)| (k, text(v))).collect(),
            ),
        ];
        if sections.iter().all(|(_, s)| s.is_empty()) {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[{}]\n", key(name)));
            continue;
        }
        for (section, entries) in sections {
            if entries.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[{}.{section}]\n", key(name)));
            for (k, v) in entries {
                out.push_str(&format!("{} = {v}\n", key(k)));
            }
        }
    }
    out
}

/// A key, bare where TOML allows it and quoted otherwise.
fn key(k: &str) -> String {
    let bare = !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare { k.to_string() } else { text(k) }
}

/// A text as a TOML basic string, on one line.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A pick as an inline table, its keys in a fixed order.
fn pick_text(p: &LockedPick) -> String {
    let mut fields = Vec::new();
    if let Some(n) = p.count {
        fields.push(format!("count = {n}"));
    }
    if let Some(h) = &p.held {
        fields.push(format!("held = {}", text(h)));
    }
    if let Some(m) = &p.manufacturer {
        fields.push(format!("manufacturer = {}", text(m)));
    }
    fields.push(format!("mpn = {}", text(&p.mpn)));
    format!("{{ {} }}", fields.join(", "))
}

/// The lock of what a resolve chose.
pub(crate) fn record(
    project: &Project<'_>,
    choices: &Choices,
    elaborated: &Elaborated,
    leaf: &Leaf,
) -> BoardLock {
    let program = &project.checked.program;
    let board = &elaborated.board;
    let mut lock = BoardLock::default();
    for (k, &def) in &choices.picks {
        if let Some(name) = choice_key(program, board, k) {
            lock.providers.insert(name, def_path(program, def));
        }
    }
    let before = project.lock;
    for pick in &leaf.found.picks {
        let key = order_key(board, pick.order);
        let count = order_count(program, board, pick.order).and_then(|c| {
            let var = board.counts[c.index()];
            leaf.found
                .counts
                .get(&c)
                .or_else(|| var.same_as.and_then(|s| leaf.found.counts.get(&s)))
                .copied()
        });
        let held = before
            .and_then(|l| l.picks.get(&key))
            .filter(|l| l.mpn == pick.mpn && l.manufacturer == pick.manufacturer)
            .and_then(|l| l.held.clone());
        lock.picks.insert(
            key,
            LockedPick {
                manufacturer: pick.manufacturer.clone(),
                mpn: pick.mpn.clone(),
                count,
                held,
            },
        );
    }
    // The design stage gives the designators, and the tool the footprints; until they do, the
    // lock keeps the ones it had.
    if let Some(before) = before {
        lock.designators = before.designators.clone();
        lock.footprints = before.footprints.clone();
    }
    for (&line, &pin) in &leaf.pins {
        let node = board.lines[line.index()].node;
        lock.pins.insert(
            bare(&pin_path(program, board, node)),
            bare(&pin_path(program, board, pin)),
        );
    }
    lock
}

/// The notes of the locked choices the build moved: a provider the lock names for a key the
/// build chose otherwise, a row for an order it picked otherwise (or not at all), and a pin
/// for a line it put elsewhere. A key the board no longer has is quiet. With `locked: true`
/// each is an error (13 4.6.3).
pub(crate) fn notes(cx: &mut Cx<'_>, choices: &Choices, elaborated: &Elaborated, leaf: &Leaf) {
    let Some(before) = cx.project.lock else {
        return;
    };
    let program = cx.program();
    let board = &elaborated.board;
    let now = record(cx.project, choices, elaborated, leaf);
    let severity = if cx.project.locked {
        Severity::Error
    } else {
        Severity::Note
    };
    let mut found = Vec::new();
    // Providers.
    let keys: BTreeMap<String, &ChoiceKey> = choices
        .picks
        .keys()
        .filter_map(|k| choice_key(program, board, k).map(|n| (n, k)))
        .collect();
    for (name, locked) in &before.providers {
        let (Some(k), Some(picked)) = (keys.get(name), now.providers.get(name)) else {
            continue;
        };
        if picked != locked {
            let short = |p: &str| p.rsplit("::").next().unwrap_or(p).to_string();
            found.push((
                inst_at(board, &k.inst),
                format!(
                    "the lock's {} for `{}` no longer works; picked {}",
                    short(locked),
                    k.inst.dotted(),
                    short(picked)
                ),
            ));
        }
    }
    // Picks.
    for (o, order) in board.orders.iter().enumerate() {
        let key = order_key(board, OrderId::new(o));
        let Some(locked) = before.picks.get(&key) else {
            continue;
        };
        let path = InstPath(key.clone()).dotted();
        let message = match now.picks.get(&key) {
            Some(p) if p.mpn == locked.mpn && p.manufacturer == locked.manufacturer => continue,
            Some(p) => format!(
                "the lock's {} for `{path}` no longer fits; picked {}",
                locked.mpn, p.mpn
            ),
            None => format!("the lock's {} for `{path}` no longer fits", locked.mpn),
        };
        found.push((board.inst(order.insts[0]).declared, message));
    }
    // Pins.
    for line in &board.lines {
        let name = bare(&pin_path(program, board, line.node));
        let Some(locked) = before.pins.get(&name) else {
            continue;
        };
        let at = board.inst(board.offers[line.offer.index()].part).declared;
        let message = match now.pins.get(&name) {
            Some(p) if p == locked => continue,
            Some(p) => format!(
                "the lock's pin `.{locked}` for `.{name}` is no longer allowed; put it on `.{p}`"
            ),
            None => format!("the lock's pin `.{locked}` for `.{name}` is no longer allowed"),
        };
        found.push((at, message));
    }
    for (at, message) in found {
        cx.report(Diagnostic {
            severity,
            at,
            message,
            related: Vec::new(),
            rule: LOCK_MOVED,
        });
    }
}

/// Where the instance at `path` is declared; the board's own place when none is.
fn inst_at(board: &Board, path: &InstPath) -> At {
    board
        .insts
        .iter()
        .find(|i| &i.path == path)
        .unwrap_or(&board.insts[0])
        .declared
}

/// A choice key as the lock writes it: `reg`, `reg<Ic>`. `None` for a type argument whose
/// module is not in the board.
pub(crate) fn choice_key(program: &Program, board: &Board, k: &ChoiceKey) -> Option<String> {
    match k.slot {
        ChoiceSlot::Provider => Some(k.inst.0.clone()),
        ChoiceSlot::Arg(p) => {
            let inst = board.insts.iter().find(|i| i.path == k.inst)?;
            let param = program.def(inst.def).params.get(p.index())?;
            Some(format!("{}<{}>", k.inst.0, param.name))
        }
    }
}

/// A definition as the lock writes it: `proof::regulator::Buck`.
pub(crate) fn def_path(program: &Program, def: DefId) -> String {
    let d = program.def(def);
    match d.module {
        Some(m) => format!("{}::{}", program.module(m).path, d.name),
        None => d.name.clone(),
    }
}

/// The lock's key of an order: its first instance's path with every index left out.
pub(crate) fn order_key(board: &Board, order: OrderId) -> String {
    board
        .inst(board.orders[order.index()].insts[0])
        .path
        .key()
        .0
}

/// The count of the group an order picks for, where it is one.
fn order_count(
    program: &Program,
    board: &Board,
    order: OrderId,
) -> Option<netsmith_elaborate::model::CountId> {
    let key = order_key(board, order);
    board.counts.iter().enumerate().find_map(|(c, var)| {
        let owner = board.inst(var.owner);
        let name = &program.member(owner.def, var.member).name;
        (owner.path.member(name).key().0 == key).then(|| netsmith_elaborate::model::CountId::new(c))
    })
}

/// A path with no leading dot, as the lock keys it.
fn bare(path: &str) -> String {
    path.strip_prefix('.').unwrap_or(path).to_string()
}
