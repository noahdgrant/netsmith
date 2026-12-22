//! Paths and lines as elaboration's messages write them.
//!
//! - A path is relative to the board and starts with a dot, `.reg.ic.en`, as the spec's
//!   examples write them (open question 4). [`relative`] cuts one to an instance, for a
//!   message about a part's own pins (`.pa5`).
//! - `{self}` in a check's message is `Board.path` (09 4.5.2): [`self_path`].
//! - A line is `(line 9)` when it is in the file of the message's first statement, otherwise
//!   `(src/power.nsm line 9)` (open question 5): [`line`].
//!
//! This file belongs to EP0.

use netsmith_semantics::ids::MemberId;
use netsmith_semantics::source::At;
use netsmith_semantics::{Program, Sources, diag};

use crate::model::{Board, InstId, PinId, SlotId};

/// An instance's path, `.reg.ic`; the board's is `.`.
pub fn inst_path(board: &Board, inst: InstId) -> String {
    board.inst(inst).path.dotted()
}

/// The path of the member `member` of the instance `inst`: `.reg.ic.en`.
pub fn member_path(program: &Program, board: &Board, inst: InstId, member: MemberId) -> String {
    let i = board.inst(inst);
    let name = &program.member(i.def, member).name;
    i.path.member(name).dotted()
}

/// A pin node's path, `.reg.ic.en`, and `.u.lanes[2]` for an element of a group of pins.
pub fn pin_path(program: &Program, board: &Board, pin: PinId) -> String {
    let p = board.pin(pin);
    let path = member_path(program, board, p.owner, p.member);
    match p.elem {
        Some(e) => path + &e.suffix(),
        None => path,
    }
}

/// A value slot's path, `.reg.vout.voltage`; a pin's built-in member's is the pin's and its
/// name, `.reg.ic.en.current`.
pub fn slot_path(program: &Program, board: &Board, slot: SlotId) -> String {
    let s = board.slot(slot);
    let mut path = match s.pin {
        Some(pin) => {
            let pin_def = program
                .builtins
                .pin
                .expect("a pin's slot needs the built-in Pin");
            format!(
                "{}.{}",
                pin_path(program, board, pin),
                program.member(pin_def, s.member).name
            )
        }
        None => member_path(program, board, s.owner, s.member),
    };
    if let Some(e) = s.elem {
        path += &e.suffix();
    }
    path
}

/// `path` relative to the instance at `to`, both as [`inst_path`] writes them: `.u.pa5` from
/// `.u` is `.pa5`. A path that is not under `to` is returned whole.
pub fn relative(path: &str, to: &str) -> String {
    if to == "." {
        return path.to_string();
    }
    match path.strip_prefix(to) {
        Some(rest) if rest.starts_with('.') || rest.starts_with('[') => rest.to_string(),
        _ => path.to_string(),
    }
}

/// `{self}` of a check of `inst`: the board's name and the instance's path,
/// `BuckSupply.reg.inductor`; the board itself is its name.
pub fn self_path(program: &Program, board: &Board, inst: InstId) -> String {
    let name = &program.def(board.def).name;
    let path = &board.inst(inst).path;
    if path.0.is_empty() {
        name.clone()
    } else {
        format!("{name}.{path}")
    }
}

/// `line 3` and `line 8` for two statements of one file, `proof/sources.nsm line 23` and
/// `src/t.nsm line 9` for two of two files: each names its file then (04's two defaults, as
/// the checker words it).
pub fn two_lines(sources: &Sources, a: At, b: At) -> (String, String) {
    let (la, lb) = (diag::line_of(sources, a), diag::line_of(sources, b));
    if a.file == b.file {
        (format!("line {la}"), format!("line {lb}"))
    } else {
        (
            format!("{} line {la}", sources.name(a.file)),
            format!("{} line {lb}", sources.name(b.file)),
        )
    }
}

/// `(line 9)` for `at` in a message whose first statement is at `first`, or
/// `(src/power.nsm line 9)` when `at` is in another file.
pub fn line(sources: &Sources, first: At, at: At) -> String {
    let n = diag::line_of(sources, at);
    if at.file == first.file {
        format!("(line {n})")
    } else {
        format!("({} line {n})", sources.name(at.file))
    }
}
