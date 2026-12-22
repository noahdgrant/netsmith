//! The checker's helpers that the stages after it read the program with (elaboration's design,
//! `docs/research/elaborate-design.md` 1.5, item 2). Each is the function the checker itself
//! uses, so a type, a port or a rail means one thing in every stage.
//!
//! - [`subst`] puts type arguments into a type; [`members_of`] finds where a type's members
//!   are (a parameter's are its bound's).
//! - [`shape`] says what a place is for a join (a pin, an interface, a part, a value), and
//!   [`is_port`] whether a member is one a join pairs.
//! - [`provides`] says whether a definition provides a generic, directly or through another.
//! - [`is_rail`] says whether a type is a rail, an interface with two pins.
//! - [`dc_element`] and [`terminal_count`] give a DC element's operands and terminals.
//! - [`solver_members`] lists the members whose values the solve gives.

pub use crate::builtins::{DcOperand, dc_element, terminal_count};
pub use crate::conditions::solver_members;
pub use crate::dc::is_rail;
pub use crate::joins::{Shape, is_port, shape};
pub use crate::paths::{Members, members_of, subst};
pub use crate::provides::provides;
