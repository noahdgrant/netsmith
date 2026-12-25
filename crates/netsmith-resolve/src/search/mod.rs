//! The search (design 4): providers by depth-first search over the elaborator (P10), lines
//! by matching (P5), rows and counts per coupled group (P5's domains, P8's search). This file
//! belongs to P0.

pub(crate) mod coupling;
pub(crate) mod dfs;
pub(crate) mod domains;
pub(crate) mod lines;
pub(crate) mod nearby;
pub(crate) mod nearest;
pub(crate) mod providers;
