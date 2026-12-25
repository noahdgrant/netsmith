//! The checker of the reset language (`docs/spec`): the syntax trees of every file a project
//! can see, to a checked, typed [`Program`](ir::Program), with every error that can be found
//! without building a board. Its design is `docs/research/checker-design.md`.
//!
//! - [`check`] checks a [`SourceSet`]; [`check_fragment`] checks a spec example, whose
//!   statements become the body of an implicit `module Example`.
//! - The passes run in the order of `check.rs`. Each area of the spec has its own files, and
//!   `body.rs` hands each statement of a body to its area's `lower_*` function.
//! - [`units`], [`consts`] and [`display`] are the value algebra of page 01, public for the
//!   stages after the checker.
//! - Catalog rows are read by [`load_rows`], which the solve calls.
//! - [`query`] holds the checker's helpers that elaboration reads the program with.

mod aggregates;
mod body;
mod builtins;
mod cases;
mod catalog;
mod chains;
mod check;
mod checks;
mod conditions;
pub mod consts;
mod csv;
mod cycles;
mod dc;
mod defaults;
pub mod diag;
pub mod display;
mod enums;
mod expr;
mod functions;
pub mod ids;
mod imports;
pub mod ir;
mod items;
mod joins;
mod kinds;
mod lang;
pub mod manifest;
mod members;
mod naming;
mod nets;
mod offers;
mod optional;
mod order;
mod paths;
mod pins;
pub mod print;
mod project;
mod provides;
pub mod query;
mod questions;
mod reach;
mod relations;
pub mod rows;
mod scope;
pub mod source;
pub mod suggest;
mod system;
mod text;
mod types;
pub mod units;

pub use builtins::{PRELUDE, default_of};
pub use diag::{Diagnostic, Severity};
pub use ir::Program;
pub use lang::{ItemPath, LangItems};
pub use project::is_physical_file;
pub use rows::load_rows;
pub use source::{
    At, CatalogFile, CatalogOrigin, FileId, ModulePath, SourceFile, SourceSet, Sources,
};

/// What a check is run with.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Where the std definitions the language itself names are (`Part`, `Mating`).
    pub lang: LangItems,
}

/// The result of a check: the program, every diagnostic (sorted by file, then by offset), and
/// the files they point into.
#[derive(Debug, Clone)]
pub struct Checked {
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
    pub sources: Sources,
}

impl Checked {
    /// Whether no diagnostic is an error.
    pub fn is_ok(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// The diagnostics, one per line, with their file, line and column.
    pub fn render(&self) -> String {
        diag::render(&self.sources, &self.diagnostics)
    }
}

/// Checks every file of `sources`. It reads no disk: the caller builds the set.
pub fn check(sources: &SourceSet, options: &Options) -> Checked {
    check::run(sources, None, options)
}

/// Checks a spec example: items, and statements that become the body of an implicit
/// `module Example`, beside the files of `with` (the proof, for instance). The example is the
/// module `example`.
pub fn check_fragment(src: &str, with: &SourceSet, options: &Options) -> Checked {
    check::run(with, Some(src), options)
}
