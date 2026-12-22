//! The judge (09; 07b 4.3; 12 4.1.5; 14 4.1.4–4.1.6; design 1.4): every check in the base
//! state and in each case, the absolute limits of pins, `accept` and the warnings level, and
//! the rendered labels. This file belongs to P0; its files belong to P9.

pub(crate) mod accept;
pub(crate) mod checks;
pub(crate) mod limits;
pub(crate) mod render;
