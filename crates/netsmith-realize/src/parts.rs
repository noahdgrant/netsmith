//! The design's parts (design 1.3, `Part`; 4.4): each copy's designator, numbered through
//! `netsmith-core` by path within its letters and kept from the lock, its kind, the generics it
//! provides, its value, package and path, and its pins (`pins.rs`). This file belongs to W1.
//!
//! - **The letters** are `.designator` settled. Letters that are not capital letters are an
//!   error, reported once for the instance (every copy of a tail has the same), and the part
//!   is numbered with the default letters so the stage goes on.
//! - **The numbering** is `netsmith_core::designators::number`, over the copies in the natural
//!   order of their paths from the tree's root, with the lock's designators of this board.
//!   Two lock entries of this board with one designator are an error that names both.
//! - **`kind`** is the instance's definition's name: the provider's, for a chosen provider
//!   (open question 4). **`provides`** is the generics its definition provides, at any depth,
//!   that std defines, but not `Part` and `Board` (open question 3).
//! - **`declared_kind`** is `.kind` settled, always a kind (open question 5).
//! - **`value`** is the rendered `.label`, with `DNP ` before it for a part whose `.fitted` is
//!   settled `false`.

use std::collections::{BTreeMap, BTreeSet};

use netsmith_core::designators::{DEFAULT_LETTERS, natural_path_order, number};
use netsmith_core::{Part, PartKind};
use netsmith_elaborate::model::{InstId, InstPath};
use netsmith_resolve::Settled;
use netsmith_semantics::Diagnostic;
use netsmith_semantics::ids::DefId;

use crate::model::{Expanded, PartRow, PartTable};
use crate::{Cx, messages, pins};

/// The parts of `expanded`, sorted by the natural order of their paths, and the table of them
/// in the same order. Counts each part in `Work::parts`.
pub(crate) fn parts(cx: &mut Cx<'_>, expanded: &[Expanded]) -> (Vec<Part>, PartTable) {
    let board = cx.board();
    let mut copies: Vec<(String, &Expanded)> =
        expanded.iter().map(|e| (e.tree_path(board), e)).collect();
    copies.sort_by(|a, b| natural_path_order(&a.0, &b.0));

    // The letters of each instance, its error reported once.
    let mut letters: BTreeMap<InstId, String> = BTreeMap::new();
    for (_, e) in &copies {
        if let std::collections::btree_map::Entry::Vacant(slot) = letters.entry(e.inst) {
            slot.insert(letters_of(cx, e.inst));
        }
    }
    let held = held_here(cx);
    twice(cx, &held);
    let pairs: Vec<(&str, &str)> = copies
        .iter()
        .map(|(path, e)| (path.as_str(), letters[&e.inst].as_str()))
        .collect();
    // The errors of the held map itself are reported by `twice`, with the paths dotted.
    let refdes = number(&pairs, &held, &mut Vec::new());

    let mut parts = Vec::with_capacity(copies.len());
    let mut rows = Vec::with_capacity(copies.len());
    for ((tree_path, e), refdes) in copies.iter().zip(refdes) {
        let (pins, row_pins) = pins::pins(cx, e);
        let path = cx.design_path(tree_path);
        parts.push(Part {
            refdes: refdes.clone(),
            kind: cx.program().def(board.inst(e.inst).def).name.clone(),
            provides: provides(cx, board.inst(e.inst).def),
            declared_kind: Some(declared_kind(cx, e.inst)),
            value: value(cx, e.inst),
            package: settled_text(cx, e.inst, "package"),
            path: path.clone(),
            pins,
        });
        rows.push(PartRow {
            part: (*e).clone(),
            path,
            tree_path: tree_path.clone(),
            refdes,
            pins: row_pins,
        });
        cx.work.parts += 1;
    }
    (parts, PartTable { rows })
}

/// What the solved board says of the built-in `name` of the part `inst` (12 2.1).
pub(crate) fn settled(cx: &Cx<'_>, inst: InstId, name: &str) -> Settled {
    cx.resolved
        .settled_builtin(cx.program(), inst, name)
        .unwrap_or(Settled::None)
}

/// The built-in `name` of `inst`, when it is settled to a text.
pub(crate) fn settled_text(cx: &Cx<'_>, inst: InstId, name: &str) -> Option<String> {
    settled(cx, inst, name).text().map(str::to_string)
}

/// The variant of the built-in `name` of `inst`, by its name, when it is settled to one.
pub(crate) fn settled_variant<'a>(cx: &Cx<'a>, inst: InstId, name: &str) -> Option<&'a str> {
    let program = cx.program();
    let (e, v) = settled(cx, inst, name).variant()?;
    Some(program.enum_(e).variants[v.index()].name.as_str())
}

/// `TriState` as `tri_state`: a built-in variant's name as the design's word for it.
pub(crate) fn snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The letters of the part `inst`: its `.designator`, or the default letters, with an error,
/// when they are not capital letters. A designator the solve leaves open takes the default.
fn letters_of(cx: &mut Cx<'_>, inst: InstId) -> String {
    let Some(word) = settled_text(cx, inst, "designator") else {
        return DEFAULT_LETTERS.to_string();
    };
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_uppercase()) {
        return word;
    }
    let i = cx.board().inst(inst);
    let message = messages::designator_letters(&i.path.dotted(), &word);
    let at = i.declared;
    cx.report(Diagnostic::error(messages::DESIGNATOR_LETTERS, at, message));
    DEFAULT_LETTERS.to_string()
}

/// The lock's designators of this board: those under its root's path, for a member board of a
/// system; every one, for a board.
fn held_here(cx: &Cx<'_>) -> BTreeMap<String, String> {
    let prefix = &cx.board().inst(cx.root).path.0;
    if prefix.is_empty() {
        return cx.held.clone();
    }
    cx.held
        .iter()
        .filter(|(path, _)| {
            path.strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        })
        .map(|(p, d)| (p.clone(), d.clone()))
        .collect()
}

/// Reports each two entries of `held` with one designator, the first entry and each later one
/// (design 4.4). The lock has no place in a source: the error is at the later part's
/// declaration when the board has it, else at the board's.
fn twice(cx: &mut Cx<'_>, held: &BTreeMap<String, String>) {
    let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, designator) in held {
        let Some(first) = owner.get(designator.as_str()).copied() else {
            owner.insert(designator, path);
            continue;
        };
        let message =
            messages::designator_twice(&format!(".{first}"), &format!(".{path}"), designator);
        let at = at_path(cx, path);
        cx.report(Diagnostic::error(messages::DESIGNATOR_TWICE, at, message));
    }
}

/// Where the part at the tree path `path` (`caps[2]`) is declared: its instance's, else its
/// group's (`caps[1..]`), else the board's when the tree has no such part.
fn at_path(cx: &Cx<'_>, path: &str) -> netsmith_semantics::source::At {
    let board = cx.board();
    let key = InstPath(path.to_string()).key();
    board
        .insts
        .iter()
        .find(|i| i.path.0 == path)
        .or_else(|| board.insts.iter().find(|i| i.path.key() == key))
        .map(|i| i.declared)
        .unwrap_or(board.inst(cx.root).declared)
}

/// The generics the definition `def` provides, at any depth, that std defines, in the order
/// they are first reached: not `Part` or `Board`, which every part and board provides (open
/// question 3). Std's package is the root of the module that holds the language's `Part`.
fn provides(cx: &Cx<'_>, def: DefId) -> Vec<String> {
    let program = cx.program();
    let builtins = &program.builtins;
    let root_of = |d: DefId| {
        program
            .def(d)
            .module
            .and_then(|m| program.module(m).path.segments().first().cloned())
    };
    let Some(std_root) = builtins.part.and_then(root_of) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::from([def]);
    let mut todo = vec![def];
    let mut out = Vec::new();
    while let Some(d) = todo.pop() {
        for &g in &program.def(d).provides {
            if !seen.insert(g) {
                continue;
            }
            todo.push(g);
            if Some(g) != builtins.part
                && Some(g) != builtins.board
                && root_of(g).as_deref() == Some(std_root.as_str())
            {
                out.push(program.def(g).name.clone());
            }
        }
    }
    out
}

/// `.kind` settled, as the design's kind; the built-in default, an integrated circuit, when it
/// is not settled to one (open question 5).
fn declared_kind(cx: &Cx<'_>, inst: InstId) -> PartKind {
    settled_variant(cx, inst, "kind")
        .and_then(|v| PartKind::from_word(&snake(v)))
        .unwrap_or(PartKind::Ic)
}

/// The rendered `.label` (12 4.1.5), `DNP ` before it for a part that is not fitted.
fn value(cx: &Cx<'_>, inst: InstId) -> String {
    let label = cx.resolved.labels.get(&inst).cloned().unwrap_or_default();
    if settled(cx, inst, "fitted").bool() == Some(false) {
        format!("DNP {label}")
    } else {
        label
    }
}
