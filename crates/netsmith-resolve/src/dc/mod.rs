//! The DC analysis (07 4.2; 05 4.2.3; 12 4.2; 14 4.1; design 3): the netlist and its point
//! solves (P4), and its ranges, power tree and cases (P6). The [`DcOracle`] it answers the
//! evaluator through is in `model`. This file belongs to P0.
//!
//! [`DcOracle`]: crate::model::DcOracle

pub(crate) mod cases;
pub(crate) mod netlist;
pub(crate) mod point;
pub(crate) mod power;
pub(crate) mod range;
