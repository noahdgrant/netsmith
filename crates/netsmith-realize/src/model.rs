//! What the stage's files share (design 5.1): an expanded instance ([`Expanded`]), the table of
//! the board's parts once they are numbered ([`PartTable`]), and the path of a copy of a group
//! tail ([`fill_path`]).
//!
//! W1 makes the table (`parts.rs`); W2 to W4 read it. Until W1 lands, [`PartTable::from_paths`]
//! makes one from the elaborated tree alone, so the other packages can test against it. This
//! file belongs to Z0.

use netsmith_elaborate::model::{Board, InstId, InstKind, PinId};
use netsmith_semantics::Program;

/// One copy of an elaborated instance (design 4.2): the instance, and its index, one entry per
/// factor of the instance's `mult` (the outermost tail first). An instance outside every tail
/// has an empty index.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Expanded {
    pub inst: InstId,
    pub index: Vec<u32>,
}

impl Expanded {
    /// The one copy of an instance outside every tail.
    pub fn one(inst: InstId) -> Expanded {
        Expanded {
            inst,
            index: Vec::new(),
        }
    }

    /// The copy's path from the tree's root, with each tail's `[lo..]` replaced by its index:
    /// `stages[1..].caps[1..]` at `[2, 1]` is `stages[2].caps[1]`.
    pub fn tree_path(&self, board: &Board) -> String {
        fill_path(&board.inst(self.inst).path.0, &self.index)
    }
}

/// `path` with its tails' `[lo..]`, in order, replaced by the entries of `index`:
/// `stages[1..].caps[1..]` and `[2, 1]` give `stages[2].caps[1]`. A tail past the end of
/// `index` is left as it is, and so is the rest of the path.
pub fn fill_path(path: &str, index: &[u32]) -> String {
    let mut out = String::with_capacity(path.len());
    let mut next = index.iter();
    let mut rest = path;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']').map(|c| open + c) else {
            break;
        };
        let inside = &rest[open + 1..close];
        out.push_str(&rest[..open]);
        match (inside.strip_suffix(".."), next.clone().next()) {
            (Some(lo), Some(&i)) if lo.parse::<u32>().is_ok() => {
                next.next();
                out.push_str(&format!("[{i}]"));
            }
            _ => out.push_str(&rest[open..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The board's parts as the design lists them: one row per part of `Design::parts`, in the same
/// order, which is the natural order of their paths (design 1.3).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartTable {
    pub rows: Vec<PartRow>,
}

/// One part of the design.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartRow {
    /// The elaborated instance and the copy of it.
    pub part: Expanded,
    /// Its path in the design, from its board (`stage.caps[2]`). For a board this is the
    /// tree's path; for a member board of a system the board's own member is cut off.
    pub path: String,
    /// Its path from the tree's root: the key of the lock's designators (`Held`).
    pub tree_path: String,
    pub refdes: String,
    /// Its pins that have pads in its package, in the order of `Part::pins`.
    pub pins: Vec<RowPin>,
}

/// A pin of a part that has pads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPin {
    /// The elaborated pin node, and the copy of it: its index has one entry per factor of the
    /// pin's `mult`, the part's own first.
    pub pin: PinId,
    pub index: Vec<u32>,
    /// `PartPin::name`, the pin's place below the part (`vin.pos`).
    pub name: String,
    pub pads: Vec<String>,
}

impl PartTable {
    /// The row of a part's copy, by its place in the design.
    pub fn position(&self, part: &Expanded) -> Option<usize> {
        self.rows.iter().position(|r| &r.part == part)
    }

    /// The part and the pads of a copy of a pin node: what a net's `PinRef`s are made of.
    pub fn pads_of(&self, pin: PinId, index: &[u32]) -> Option<(&PartRow, &RowPin)> {
        self.rows.iter().find_map(|r| {
            r.pins
                .iter()
                .find(|p| p.pin == pin && p.index == index)
                .map(|p| (r, p))
        })
    }

    /// A table made from the tree alone, for the tests of the packages that read the table
    /// before W1's is in (design 7, W2): every part instance under `root` that is outside every
    /// tail, in the tree's order, its designator its tree path, and each pin node it owns, or
    /// an interface inside it owns, with one pad named as the pin is (`vin.pos`). It counts nothing and
    /// reads no value.
    pub fn from_paths(program: &Program, board: &Board, root: InstId) -> PartTable {
        let under = |mut inst: InstId, top: InstId| loop {
            if inst == top {
                return true;
            }
            match board.inst(inst).parent {
                Some((parent, _)) => inst = parent,
                None => return false,
            }
        };
        let cut = |path: &str| {
            let prefix = &board.inst(root).path.0;
            if prefix.is_empty() {
                path.to_string()
            } else {
                path.strip_prefix(prefix.as_str())
                    .and_then(|p| p.strip_prefix('.'))
                    .unwrap_or(path)
                    .to_string()
            }
        };
        let mut rows = Vec::new();
        for (i, inst) in board.insts.iter().enumerate() {
            let id = InstId::new(i);
            if inst.kind != InstKind::Part || !inst.mult.is_one() || !under(id, root) {
                continue;
            }
            let own = &inst.path.0;
            let pins = board
                .pins
                .iter()
                .enumerate()
                .filter(|(_, p)| p.mult.is_one() && under(p.owner, id))
                .map(|(k, p)| {
                    let owner = &board.inst(p.owner).path.0;
                    let inside = owner
                        .strip_prefix(own.as_str())
                        .map(|s| s.trim_start_matches('.'))
                        .unwrap_or("");
                    let member = &program.member(board.inst(p.owner).def, p.member).name;
                    let mut name = if inside.is_empty() {
                        member.clone()
                    } else {
                        format!("{inside}.{member}")
                    };
                    if let Some(e) = p.elem {
                        name += &e.suffix();
                    }
                    RowPin {
                        pin: PinId::new(k),
                        index: Vec::new(),
                        pads: vec![name.clone()],
                        name,
                    }
                })
                .collect();
            rows.push(PartRow {
                part: Expanded::one(id),
                path: cut(own),
                tree_path: own.clone(),
                refdes: own.clone(),
                pins,
            });
        }
        PartTable { rows }
    }
}

#[cfg(test)]
mod tests {
    use super::fill_path;

    #[test]
    fn a_tail_takes_its_index() {
        assert_eq!(fill_path("caps[1..]", &[2]), "caps[2]");
        assert_eq!(
            fill_path("stages[1..].caps[1..]", &[2, 1]),
            "stages[2].caps[1]"
        );
        assert_eq!(fill_path("stages[0].caps[1..]", &[3]), "stages[0].caps[3]");
        assert_eq!(fill_path("r1", &[]), "r1");
        assert_eq!(fill_path("caps[1..]", &[]), "caps[1..]");
    }
}
