//! The std definitions the language itself names (open question 2): `Part`, which every part
//! provides without saying so (06 4.1.3), `Board`, which every board provides without saying
//! so (06 4.6.5), and `Mating`, what a system may reach (06 4.7.3). The single named
//! exception, as page 12's built-ins are.
//!
//! `imports::run` already adds `Part` to every part's `provides` and `Board` to every board's;
//! this pass only records the three definitions in `Program::builtins`, for the passes after
//! it.

use crate::check::Cx;
use crate::ids::DefId;
use crate::imports::Named;
use crate::source::ModulePath;

/// A definition by its module and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPath {
    pub module: ModulePath,
    pub name: String,
}

impl ItemPath {
    pub fn new(module: &str, name: &str) -> ItemPath {
        ItemPath {
            module: ModulePath::parse(module),
            name: name.to_string(),
        }
    }
}

/// Where `Part`, `Board` and `Mating` are: std's ([`LangItems::std`]), or the proof's in a
/// test of the stages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LangItems {
    pub part: Option<ItemPath>,
    pub board: Option<ItemPath>,
    pub mating: Option<ItemPath>,
}

impl LangItems {
    /// std's: `std::env::Part`, `std::env::Board` and `std::parts::connector::Mating`, the
    /// paths the tool finds them by (`docs/research/std-interface-proposal.md` section 3). One
    /// std has not written yet is not found, as `None` is.
    pub fn std() -> LangItems {
        LangItems {
            part: Some(ItemPath::new("std::env", "Part")),
            board: Some(ItemPath::new("std::env", "Board")),
            mating: Some(ItemPath::new("std::parts::connector", "Mating")),
        }
    }

    /// The proof's: `proof::env::Part` and `proof::env::Board`, and no `Mating`.
    pub fn proof() -> LangItems {
        LangItems {
            part: Some(ItemPath::new("proof::env", "Part")),
            board: Some(ItemPath::new("proof::env", "Board")),
            mating: None,
        }
    }
}

/// Finds the items of `Cx::options.lang` among the program's definitions, into
/// `Program::builtins`.
pub(crate) fn run(cx: &mut Cx) {
    let part = cx.options.lang.part.clone();
    let board = cx.options.lang.board.clone();
    let mating = cx.options.lang.mating.clone();
    cx.program.builtins.part = part.and_then(|p| find(cx, &p));
    cx.program.builtins.board = board.and_then(|p| find(cx, &p));
    cx.program.builtins.mating = mating.and_then(|p| find(cx, &p));
}

/// The definition at `path`, when the program has it.
fn find(cx: &Cx, path: &ItemPath) -> Option<DefId> {
    let module = cx.items.module(&path.module)?;
    match cx.items.defined(module, &path.name)? {
        (Named::Def(d), _) => Some(d),
        _ => None,
    }
}
