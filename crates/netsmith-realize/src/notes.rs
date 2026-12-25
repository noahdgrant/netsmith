//! The source's own writing the drawing may show (design 4.6): the doc comments of the members
//! and definitions of the board, and its `==` relations with their results. This file belongs
//! to W3.
//!
//! - **A doc note** is the doc comment of the board's definition, of a module (its
//!   definition's, then its declaration's, as two paragraphs), of a part's declaration, or of
//!   the declaration of an interface that is not inside a part. A module with no part below it
//!   has no sheet and no note; an interface no part is on has none either. A part's note is
//!   anchored to the part, an interface's to the parts on the nets of its pins when there are
//!   few ([`MAX_DOC_ANCHORS`]). Its `at` is the declaration's line, or the definition's when
//!   only the definition has a doc comment.
//! - **A relation note** is each `==` the source writes (`IRelation::written`), anchored to the
//!   parts that own the slots it reads, in the order its sides name them, and with the left
//!   slot's range as its result (`led.current = 7.05mA..10.57mA`). A relation that names no
//!   part (one of rails only) is about the parts on its interfaces' nets other than ground, as
//!   an interface's doc is. The DC elements' equations are written by no line, and no note is
//!   `derived` (a chain writes no relation in the reset language).
//! - What std writes is not the design's: a doc comment or a relation of a file of std's
//!   package (the module root of the language's `Part`, open question 3), or of the built-ins
//!   written in the language (a process's stackup, P9), is left out, as the old path left out
//!   the standard library's.
//!
//! A copy of a group tail gets its own note, at its own path. The notes are sorted as the old
//! path sorts them: the doc comments first, then by path in natural order, then by text.

use std::collections::BTreeSet;

use netsmith_core::designators::natural_path_order;
use netsmith_core::{Note, NoteAt, NoteKind};
use netsmith_elaborate::model::{IExpr, IRelation, InstId, InstKind, NetId, Slotted};
use netsmith_semantics::ir::{RelOp, Ty};
use netsmith_semantics::source::{At, FileId};

use crate::Cx;
use crate::expand;
use crate::model::{PartTable, fill_path};

/// The most parts an interface's note, or a relation's of rails only, is anchored to: one on
/// more names no part in particular (the old path's bound).
pub(crate) const MAX_DOC_ANCHORS: usize = 3;

/// The notes of the board, sorted: doc comments before relations, then by path in natural
/// order, then by text.
pub(crate) fn notes(cx: &mut Cx<'_>, table: &PartTable) -> Vec<Note> {
    let notes_cx = Notes::new(cx, table);
    let mut notes = notes_cx.docs();
    notes.extend(notes_cx.relations());
    notes.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| natural_path_order(&a.path, &b.path))
            .then_with(|| a.text.cmp(&b.text))
    });
    notes
}

/// What the notes read: the stage's context, the table of parts, and the files of std.
struct Notes<'c, 'a> {
    cx: &'c Cx<'a>,
    table: &'c PartTable,
    std_files: BTreeSet<FileId>,
    /// The nets a return runs on that no held pair holds up: ground, which every part is on.
    ground: BTreeSet<NetId>,
}

impl<'c, 'a> Notes<'c, 'a> {
    fn new(cx: &'c Cx<'a>, table: &'c PartTable) -> Notes<'c, 'a> {
        let held = &cx.resolved.dc.held;
        let pos: BTreeSet<NetId> = held.iter().map(|&(p, _)| p).collect();
        let ground = held
            .iter()
            .map(|&(_, n)| n)
            .filter(|n| !pos.contains(n))
            .collect();
        Notes {
            cx,
            table,
            std_files: std_files(cx),
            ground,
        }
    }

    /// Whether `at` is written in the project's source: not in std, and not built in.
    fn in_source(&self, at: At) -> bool {
        at.file != FileId::BUILTIN && !self.std_files.contains(&at.file)
    }

    fn note_at(&self, at: At) -> NoteAt {
        let sources = self.cx.sources();
        NoteAt {
            file: sources.name(at.file).to_string(),
            line: sources.line_col(at).0,
        }
    }

    /// The doc comment of the declaration of `inst`, when the project's source writes one.
    fn declaration_doc(&self, inst: InstId) -> Option<&'a str> {
        let i = self.cx.board().inst(inst);
        let (parent, member) = i.parent?;
        if !self.in_source(i.declared) {
            return None;
        }
        let parent_def = self.cx.board().inst(parent).def;
        self.cx
            .program()
            .member(parent_def, member)
            .doc
            .as_deref()
            .filter(|d| !d.trim().is_empty())
    }

    /// The doc comment of the definition of `inst`, when the project's source writes one.
    fn definition_doc(&self, inst: InstId) -> Option<(&'a str, At)> {
        let def = self.cx.program().def(self.cx.board().inst(inst).def);
        let doc = def.doc.as_deref().filter(|d| !d.trim().is_empty())?;
        self.in_source(def.at).then_some((doc, def.at))
    }

    /// Whether `inst` is inside a part: an interface of the part's own definition.
    fn in_part(&self, inst: InstId) -> bool {
        let board = self.cx.board();
        let mut cur = board.inst(inst).parent;
        while let Some((c, _)) = cur {
            if board.inst(c).kind == InstKind::Part {
                return true;
            }
            cur = board.inst(c).parent;
        }
        false
    }

    /// The design's path of the copy at `index` of `inst`.
    fn path(&self, inst: InstId, index: &[u32]) -> String {
        let tree = fill_path(&self.cx.board().inst(inst).path.0, index);
        self.cx.design_path(&tree)
    }

    /// The doc notes, one per copy of each instance that has one.
    fn docs(&self) -> Vec<Note> {
        let board = self.cx.board();
        let mut notes = Vec::new();
        for (i, inst) in board.insts.iter().enumerate() {
            let id = InstId::new(i);
            if !self.cx.on_board(id) {
                continue;
            }
            let decl = self.declaration_doc(id);
            if id == self.cx.root {
                // The board: its definition's doc comment, and a member board's declaration's.
                let def = self.definition_doc(id);
                let at = decl.map(|_| inst.declared).or(def.map(|(_, at)| at));
                let text = doc_text(def.map(|(d, _)| d), decl);
                if let Some(at) = at.filter(|_| !text.is_empty()) {
                    notes.push(self.doc_note(String::new(), text, at, Vec::new()));
                }
                continue;
            }
            match inst.kind {
                InstKind::Module => {
                    let def = self.definition_doc(id);
                    let at = decl.map(|_| inst.declared).or(def.map(|(_, at)| at));
                    let text = doc_text(def.map(|(d, _)| d), decl);
                    let Some(at) = at.filter(|_| !text.is_empty()) else {
                        continue;
                    };
                    for index in expand::indexes(self.cx, &inst.mult) {
                        let path = self.path(id, &index);
                        // A module that has no part in this design has no sheet.
                        let below = format!("{path}.");
                        if !self.table.rows.iter().any(|r| r.path.starts_with(&below)) {
                            continue;
                        }
                        notes.push(self.doc_note(path, text.clone(), at, Vec::new()));
                    }
                }
                InstKind::Part => {
                    let Some(decl) = decl else { continue };
                    let text = doc_text(None, Some(decl));
                    for row in self.table.rows.iter().filter(|r| r.part.inst == id) {
                        notes.push(self.doc_note(
                            row.path.clone(),
                            text.clone(),
                            inst.declared,
                            vec![row.path.clone()],
                        ));
                    }
                }
                InstKind::Interface | InstKind::Taker => {
                    let Some(decl) = decl else { continue };
                    if self.in_part(id) {
                        continue;
                    }
                    let text = doc_text(None, Some(decl));
                    for index in expand::indexes(self.cx, &inst.mult) {
                        let named = self.interface_parts(id, &index, &BTreeSet::new());
                        // An interface no part is on is not in the schematic: its comment
                        // stays in the source.
                        if named.is_empty() {
                            continue;
                        }
                        let anchors = if named.len() <= MAX_DOC_ANCHORS {
                            named
                        } else {
                            Vec::new()
                        };
                        let path = self.path(id, &index);
                        notes.push(self.doc_note(path, text.clone(), inst.declared, anchors));
                    }
                }
                _ => {}
            }
        }
        notes
    }

    fn doc_note(&self, path: String, text: String, at: At, anchors: Vec<String>) -> Note {
        Note {
            path,
            kind: NoteKind::Doc,
            text,
            at: Some(self.note_at(at)),
            anchors,
            result: None,
            derived: false,
        }
    }

    /// The design's paths of the parts on the nets of the pins of the copy at `index` of the
    /// interface `inst`, leaving out the nets of `skip`, in natural order. On a net a tail
    /// makes several, a part's pin is the interface's copy's when its outer indexes are the
    /// copy's.
    fn interface_parts(&self, inst: InstId, index: &[u32], skip: &BTreeSet<NetId>) -> Vec<String> {
        let board = self.cx.board();
        let mut nets = Vec::new();
        for member in &board.inst(inst).members {
            if let Slotted::Pin(pin) = member {
                let net = board.pin(*pin).net;
                if !skip.contains(&net) && !nets.contains(&net) {
                    nets.push(net);
                }
            }
        }
        let mut named: Vec<String> = Vec::new();
        for net in nets {
            // The net's pins, and the physical pins its offers' lines are put on (07b 4.2.2):
            // a line and its pin are one net (`nets.rs`).
            let mut on_net = board.net(net).pins.clone();
            for (&line, &physical) in &self.cx.resolved.pins {
                if on_net.contains(&board.lines[line.index()].node) {
                    on_net.push(physical);
                }
            }
            for row in &self.table.rows {
                let on = row.pins.iter().any(|p| {
                    on_net.contains(&p.pin) && p.index.iter().zip(index).all(|(a, b)| a == b)
                });
                if on {
                    named.push(row.path.clone());
                }
            }
        }
        named.sort_by(|a, b| natural_path_order(a, b));
        named.dedup();
        named
    }

    /// The relation notes, one per copy of each `==` the source writes.
    fn relations(&self) -> Vec<Note> {
        let board = self.cx.board();
        let mut notes = Vec::new();
        for relation in &board.relations {
            let written = &relation.written;
            if relation.op != RelOp::Equate
                || relation.case.is_some()
                || !self.in_source(written.at)
                || !self.cx.on_board(written.scope)
            {
                continue;
            }
            let scope = board.inst(written.scope);
            for index in expand::indexes(self.cx, &scope.mult) {
                notes.push(self.relation_note(relation, &index));
            }
        }
        notes
    }

    fn relation_note(&self, relation: &IRelation, index: &[u32]) -> Note {
        let board = self.cx.board();
        let written = &relation.written;
        let mut slots = Vec::new();
        slots_of(&relation.left, &mut slots);
        slots_of(&relation.right, &mut slots);
        // The parts whose slots it reads, in the order its sides name them.
        let mut anchors: Vec<String> = Vec::new();
        for &slot in &slots {
            let Some(part) = self.part_of(board.slot(slot).owner) else {
                continue;
            };
            let path = self.path(part, index);
            if self.table.rows.iter().any(|r| r.path == path) && !anchors.contains(&path) {
                anchors.push(path);
            }
        }
        // A relation of rails only names no part: it is about the parts on the nets of the
        // interfaces it names, ground left out, when there are few.
        if anchors.is_empty() {
            let mut interfaces: Vec<InstId> = Vec::new();
            for &slot in &slots {
                let mut cur = Some(board.slot(slot).owner);
                while let Some(c) = cur {
                    match board.inst(c).kind {
                        InstKind::Interface | InstKind::Taker => {
                            if !interfaces.contains(&c) {
                                interfaces.push(c);
                            }
                            break;
                        }
                        InstKind::Part => break,
                        _ => cur = board.inst(c).parent.map(|(p, _)| p),
                    }
                }
            }
            let mut named: Vec<String> = Vec::new();
            for i in interfaces {
                for path in self.interface_parts(i, index, &self.ground) {
                    if !named.contains(&path) {
                        named.push(path);
                    }
                }
            }
            if named.len() <= MAX_DOC_ANCHORS {
                anchors = named;
            }
        }
        let scope = self.path(written.scope, index);
        Note {
            path: scope.clone(),
            kind: NoteKind::Relation,
            text: written.text.clone(),
            at: Some(self.note_at(written.at)),
            anchors,
            result: self.result(&relation.left, written.scope, index),
            derived: false,
        }
    }

    /// What the solve settled the left side on, when it is one quantity's slot with a range:
    /// its path from the relation's scope, and its range (`led.current = 7.05mA..10.57mA`).
    fn result(&self, left: &IExpr, scope: InstId, index: &[u32]) -> Option<String> {
        let IExpr::Slot(slot) = left else {
            return None;
        };
        let board = self.cx.board();
        let Ty::Quantity(q) = board.slot(*slot).ty else {
            return None;
        };
        let bounds = self.cx.resolved.values.get(slot.index())?;
        if !bounds.outer.lo.is_finite() && !bounds.outer.hi.is_finite() {
            return None;
        }
        let program = self.cx.program();
        let path = fill_path(
            &netsmith_elaborate::messages::slot_path(program, board, *slot),
            index,
        );
        let from = fill_path(&board.inst(scope).path.dotted(), index);
        let shown = netsmith_elaborate::messages::relative(&path, &from);
        let shown = shown.strip_prefix('.').unwrap_or(&shown);
        Some(format!(
            "{shown} = {}",
            netsmith_resolve::messages::range(bounds.outer, q)
        ))
    }

    /// The part `inst` is, or is inside.
    fn part_of(&self, inst: InstId) -> Option<InstId> {
        let board = self.cx.board();
        let mut cur = Some(inst);
        while let Some(c) = cur {
            if board.inst(c).kind == InstKind::Part {
                return Some(c);
            }
            cur = board.inst(c).parent.map(|(p, _)| p);
        }
        None
    }
}

/// The files of std's package: every module under the root of the module of the language's
/// `Part` (`std`, and `proof` in the tests; open question 3), and the file of the built-ins
/// written in the language (P9's `Process` and its stackup), which is no project's either.
/// Only the built-ins' file when the program has no `Part`.
pub(crate) fn std_files(cx: &Cx<'_>) -> BTreeSet<FileId> {
    let program = cx.program();
    let prelude = program
        .builtins
        .process
        .and_then(|p| program.def(p).module)
        .map(|m| program.module(m).file);
    let root = program
        .builtins
        .part
        .and_then(|p| program.def(p).module)
        .and_then(|m| program.module(m).path.segments().first().cloned());
    let Some(root) = root else {
        return prelude.into_iter().collect();
    };
    program
        .modules
        .iter()
        .filter(|m| m.path.segments().first() == Some(&root))
        .map(|m| m.file)
        .chain(prelude)
        .collect()
}

/// The slots `e` reads, in the order it names them, each once.
fn slots_of(e: &IExpr, out: &mut Vec<netsmith_elaborate::model::SlotId>) {
    let mut push = |s| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    match e {
        IExpr::Slot(s) => push(*s),
        IExpr::Neg(a) | IExpr::Not(a) | IExpr::Given(a) => slots_of(a, out),
        IExpr::Bin(_, a, b)
        | IExpr::Tolerance(a, b)
        | IExpr::Else(a, b)
        | IExpr::CurveRead(a, b) => {
            slots_of(a, out);
            slots_of(b, out);
        }
        IExpr::Range(a, b) => {
            for x in [a, b].into_iter().flatten() {
                slots_of(x, out);
            }
        }
        IExpr::Math(_, args) => args.iter().for_each(|a| slots_of(a, out)),
        IExpr::Curve(_, points) => points.iter().for_each(|(a, b)| {
            slots_of(a, out);
            slots_of(b, out);
        }),
        IExpr::If(c, a, b) => {
            slots_of(c, out);
            slots_of(a, out);
            slots_of(b, out);
        }
        IExpr::Match(a, arms) => {
            slots_of(a, out);
            arms.iter().for_each(|(_, x)| slots_of(x, out));
        }
        IExpr::Agg { terms, tail, .. } => {
            terms.iter().for_each(|t| slots_of(t, out));
            if let Some((_, t)) = tail {
                slots_of(t, out);
            }
        }
        IExpr::TimeAt(_, a) => slots_of(a, out),
        IExpr::Template(pieces) => {
            for p in pieces {
                if let netsmith_elaborate::model::IPiece::Expr(x) = p {
                    slots_of(x, out);
                }
            }
        }
        IExpr::Const(_)
        | IExpr::Count(_)
        | IExpr::Absent
        | IExpr::Pin(_)
        | IExpr::Voltage(..)
        | IExpr::UpAt(_)
        | IExpr::LineOn { .. }
        | IExpr::Pending(_)
        | IExpr::Unknown => {}
    }
}

/// A doc comment as a note writes it: the definition's, then the declaration's, as paragraphs.
/// The lines of a paragraph are joined with a space, and a blank line (or the gap between the
/// two comments) makes a line break (`\n`).
fn doc_text(definition: Option<&str>, declaration: Option<&str>) -> String {
    let mut lines: Vec<&str> = Vec::new();
    if let Some(d) = definition {
        lines.extend(d.lines());
    }
    if let Some(d) = declaration {
        if !lines.is_empty() {
            lines.push("");
        }
        lines.extend(d.lines());
    }
    let mut paragraphs: Vec<String> = Vec::new();
    let mut open = false;
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            open = false;
        } else if open {
            let p = paragraphs.last_mut().expect("an open paragraph");
            p.push(' ');
            p.push_str(line);
        } else {
            paragraphs.push(line.to_string());
            open = true;
        }
    }
    let mut text = String::new();
    for (i, p) in paragraphs.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(p);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::doc_text;

    #[test]
    fn a_doc_comment_is_its_paragraphs() {
        assert_eq!(doc_text(None, Some("one\ntwo\n\nthree")), "one two\nthree");
        assert_eq!(doc_text(Some("def"), Some("decl")), "def\ndecl");
        assert_eq!(doc_text(Some("def"), None), "def");
        assert_eq!(doc_text(None, None), "");
    }
}
