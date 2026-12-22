//! A part's tables: pin tables, pools and offers (pages 07 and 07b), DC statements (07 4.2,
//! 14 2) and order codes (07 4.3). WP8 owns this file (WP12 the offers).

use std::collections::BTreeMap;

use crate::ids::{MemberId, PoolId};
use crate::ir::{PinFacts, Place, Value};
use crate::source::At;

/// `pins "SOT-23-5" "SOT-353" { rows }`; no package holds for every package.
#[derive(Debug, Clone, PartialEq)]
pub struct PinTable {
    pub packages: Vec<String>,
    pub rows: Vec<PinRow>,
    pub at: At,
}

/// `.vout.pos power "OUT" "5" abs_max 6V from .vin.neg in App, Analog "AIN0"`
#[derive(Debug, Clone, PartialEq)]
pub struct PinRow {
    pub pin: Place,
    /// The name the datasheet prints.
    pub name: String,
    pub pads: Vec<String>,
    /// The kind and the facts of the row.
    pub facts: PinFacts,
    /// The pools the pin is in, each with the pin's name in it.
    pub pools: Vec<(PoolId, Option<String>)>,
    pub at: At,
    /// Where the kind is written.
    pub kind_at: At,
    /// Where the `abs_min` and the `abs_max` values are written, when the row gives them.
    pub abs_min_at: Option<At>,
    pub abs_max_at: Option<At>,
}

/// A pool of a pin table: the pins its rows put in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pool {
    pub name: String,
    pub pins: Vec<MemberId>,
    pub at: At,
}

/// `offer .uart0: Uart { ... } on App`: the member it declares, and where its lines go.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub member: MemberId,
    pub placement: OfferPlacement,
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OfferPlacement {
    /// Every line on any pin of the pool.
    Pool(PoolId),
    /// Each line on its own pins.
    Lines(Vec<(Place, Vec<MemberId>)>),
}

/// The elements of a DC statement (open question 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DcElement {
    Resistor,
    Diode,
    Nmos,
    Pmos,
    LinearRegulator,
    SwitchingRegulator,
    LoadSwitch,
    Source,
    Open,
}

/// `dc resistor(from: .a, to: .b, resistance: .resistance)`
#[derive(Debug, Clone, PartialEq)]
pub struct DcStmt {
    pub element: DcElement,
    /// By the operand's name.
    pub operands: BTreeMap<&'static str, Place>,
    pub at: At,
}

/// `order (.mpn, .package) { rows }` or `order (...) from "resistor"`
#[derive(Debug, Clone, PartialEq)]
pub struct OrderTable {
    pub columns: Vec<Place>,
    pub rows: OrderRows,
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OrderRows {
    Inline(Vec<OrderRow>),
    /// The family of a catalog (page 08).
    Catalog(String),
}

/// A row of an order table: a value per column (`None` where it did not check).
#[derive(Debug, Clone, PartialEq)]
pub struct OrderRow {
    pub cells: Vec<Option<Value>>,
    pub source: String,
    pub suppliers: Vec<Supplier>,
    pub at: At,
}

/// `lcsc "C25804" basic`: a supplier's number for the part, and its class there (08 4.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supplier {
    pub supplier: String,
    pub code: String,
    pub class: Option<String>,
}
