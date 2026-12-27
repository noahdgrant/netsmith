//! The physical file's front-end: the text of a `<stem>.physical.nsm` (ADR 0048), in its old form,
//! to a syntax tree, and its formatter. A circuit file (`.nsm`) is `netsmith-syntax`'s; this crate
//! reads the physical file alone until the physical spec's grammar (`docs/spec/physical/`) is built
//! and replaces it.
//!
//! The grammar: `import`s, `//!` and `///` doc comments, `enclosure Name { ... }` definitions and
//! `physical for Board { ... }` units. A body holds declarations (`.x: Type { ... }`), relations
//! (`&=`, `?=`, `==`, `>=`, `<=`), `case { ... }` sections, `case Name`, and the `row`, `within`,
//! `route`, `polygon`, `anchor`, `soft margin` and `keep ... between` statements. A value is a
//! number with its unit, a text, a path, or `-`, `+`, `-`, `*`, `/`, `..`, `+/-` and parentheses
//! of them.

pub mod ast;
pub mod error;
pub mod format;
mod lexer;
mod parser;
mod printer;

pub use error::{ParseError, Span, floor_boundary};
pub use format::{FormatError, format};
pub use parser::parse;
