//! The std definitions the language itself names (open question 2): `Part`, which every part
//! provides without saying so (06 4.1.3), and `Mating`, what a system may reach (06 4.7.3).
//! The single named exception, as page 12's built-ins are.
//!
//! WP3 fills this file. The stubs have their final signatures and do nothing.

use crate::check::Cx;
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

/// Where `Part` and `Mating` are. `None` until std has them; a test points them at the proof.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LangItems {
    pub part: Option<ItemPath>,
    pub mating: Option<ItemPath>,
}

impl LangItems {
    /// The proof's: `proof::env::Part`, and no `Mating`.
    pub fn proof() -> LangItems {
        LangItems {
            part: Some(ItemPath::new("proof::env", "Part")),
            mating: None,
        }
    }
}

/// Finds the items of `Cx::options.lang` among the program's definitions, into
/// `Program::builtins`.
pub(crate) fn run(_cx: &mut Cx) {}
