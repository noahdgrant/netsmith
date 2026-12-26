//! Orders (ADR 0035): which boards go into one fabrication order, and how many of each.
//!
//! An order is a named table of `netsmith.toml`:
//!
//! ```toml
//! [order.devkit.boards]
//! "DevKit/carrier" = 2
//! "DevKit/power_card" = 1
//! Unit = 10
//! ```
//!
//! Each key is a board as its output folder names it (`Board`, or `System/member`) or a whole
//! system (`System`, all its members), and the value is how many to order. `netsmith project
//! order devkit` builds those boards only, writes them under `<fab>/orders/devkit/`, and
//! adds `order.txt` (the summary and the notes to read before ordering) and `order-bom.csv`
//! (the bill of materials of the whole order).
//!
//! This module holds the manifest part (types, reading, rendering), the choice of boards,
//! the summary, and the run that `main` and the editor share.
//!
//! # What an order does, in detail (ADR 0035; the owner reviewed it on 2026-11-02)
//!
//! A project holds many boards (ADR 0010), and `netsmith board fab` made a package for every one, with
//! nothing saying which go into one order to the board house or how many of each. There is one
//! way to choose boards: a named order. A plain `netsmith board fab` still makes every board of the
//! project, and `netsmith board fab <file.nsm>` one file's boards.
//!
//! - **A key** is a board as its output folder names it, or a system's name for all its
//!   members, each with that quantity. A name that is neither is an error naming the manifest line
//!   and listing the boards that exist; naming one board twice (alone, and through its system) is
//!   an error naming both lines. **The value** is a whole number of at least 1; 0 is an error that
//!   says to leave the board out. There is no default quantity, so a reader of the order sees every
//!   number. The name is letters, digits, `-` and `_` (it is a folder name) and is unique, because
//!   TOML does not allow a table twice. An order with no boards is an error. `--order` with no name
//!   lists the orders and takes no file. The tables are read by the `toml` crate through serde with
//!   `deny_unknown_fields` on the file and on each order, so any other key refuses with the line and
//!   column; mistakes the types cannot say are `netsmith.toml:LINE: order `name`: ...`.
//! - **The spelling** was chosen from three. (1) `boards = [...]` and `quantity = { ... }` with a
//!   default of 1: rejected, a board is named in two places, which allows a quantity for a board
//!   that is not in the order and a duplicate in the list, and a default of 1 is a second way to
//!   say "1". (2) An array of tables `[[order.devkit.board]] name = "..." quantity = 2`: rejected,
//!   a block of three lines for each board, and the name still needs the uniqueness check. (3) A
//!   table from board to quantity: each board is named once, TOML itself refuses a duplicate key
//!   with its line, and a line reads "this board, this many". The cost is that an order has no room
//!   for other per-board fields. None is wanted; if one is, that order's table becomes a table of
//!   tables and this form is replaced, not extended (ADR 0001).
//! - **The run** builds every top-level file once (the checker and solver, no KiCad) to learn the
//!   project's boards, resolves the order against them, then runs the usual `fab` for the boards
//!   named only (`FabOptions::only`). Each package goes under
//!   `<fab>/orders/<name>/<board folder>/`. `orders/<name>/` was chosen over `fab/<name>/` so an
//!   order's name can never be the folder of a board; a board or system called `orders` is refused
//!   when an order runs. A folder of the same order from an earlier run is removed first, only if
//!   it holds an `order.txt`, so nothing else is deleted and a board dropped from the order does
//!   not linger. If any board fails, nothing of the summary is written and all the problems are
//!   reported. A board an order names is routed and checked again when the order runs, unless a
//!   plain `fab` made its package from the same inputs and no file of it has changed since: the
//!   order then copies that package ([`Reuse::From`](crate::fab::Reuse), issue #841; `reuse` says
//!   how a package is known to be fresh) and the board's [`Fabricated::stages_run`] is 0. A board
//!   of a system and a panel are always made again.
//! - **`order.txt`**, for a person: with a `revision` in the manifest (issue #1134), a first line
//!   `<project>, revision <revision>`; the number of board designs and of boards; for each board its
//!   copies, copper layers, size in mm, thickness (or "thickness open"), the surface
//!   finish (the process's `.finish`, `finish HASL lead-free`, which the order form has to match:
//!   `std::mfg::jlcpcb` gives each process the finishes JLCPCB offers and the one it defaults to,
//!   issue #842) and the solder mask colour where the board states one (`, solder mask Black`,
//!   issue #771), the parts the board house assembles and on how many BOM lines, the hand-solder
//!   parts, and its vias in pads (`3 vias in pads: the board house's filled and capped option is
//!   needed (extra cost): U1, U4`, issue #1118); the combined bill of materials; the parts the
//!   owner buys, by supply channel (below); with a `[supply]` provider, its `prices`
//!   (below); "before you order", each board's
//!   `fab-notes.txt` lines; and the total of unverified items, counted once for each board and not
//!   once for each copy because the check is of the design (`Package::unverified`).
//! - **Vias in pads** (issue #1118): the board house fills and caps them, an option of its order
//!   form that costs extra, so an order whose boards have any stops after the packages are made,
//!   before `order.txt`, naming each board with its count and parts, until the cost is accepted:
//!   `via_in_pad = "accepted"` in the order's own table (`[order.<name>]`, beside its `boards`),
//!   or `project order --accept-via-in-pad` for one run ([`refuse_vias_in_pads`]).
//! - **The prices of `order.txt`** (issue #804): a line of the combined bill is priced at the
//!   quantity of the whole order, so a part used on several boards, or on a panel (a panel's parts
//!   are those of the whole panel and its quantity counts panels), gets the price break the total
//!   reaches and not the break of one board. A quantity below the provider's first break is
//!   shown at the first break's price, marked "from N pieces" (owner, 2026-11-04); a part with no
//!   quote is "no known price" with the reason, and the total counts the priced lines and says how
//!   many are left out. The section is there only when the project configures a provider (ADR
//!   0047); `order-bom.csv` has no prices.
//! - **The parts the owner buys, by supply channel** (ADR 0143, issue #1461): the consigned and
//!   hand-soldered parts of the boards that a channel has an offer of ([`crate::buying`]), under
//!   a heading for each channel in the order of `Channel::ALL`, each sku with the quantity of the
//!   whole order, what the part is, who places it and where it is used, summed as the board
//!   house's bill is ([`combined_buys`]). They are priced as its lines are, and every line, the
//!   board house's too, from the price ladder of the channel that buys it (`price_of`); where
//!   the provider quotes the part in no such channel, the stock it answers first, which the line
//!   names. No file a supplier's upload reads is written for them: the formats of Digi-Key's and
//!   Mouser's uploads could not be read from their documentation (issue #1563).
//! - **`order-bom.csv`**: `Comment,Footprint,LCSC Part #,Quantity,Used on`, one row for each LCSC
//!   number. The quantity is the copies of each board times the parts of that number on one board,
//!   summed over the boards, with **no spares or overage**: how many spares to buy is a decision
//!   about the assembler's minimums and the user's risk, not a fact of the design. `Used on` reads
//!   `2 x 4 DevKit/carrier; 10 x 1 Unit` (copies x parts on one board) so a number can be checked
//!   by hand. It is named apart from each board's `bom.csv`, which is the upload JLCPCB reads for
//!   one board and has other columns.
//! - **The editor's Build panel** has an Order section: a select of the manifest's orders, the
//!   picked order's boards with quantities, and a "Make order" button that runs the same function
//!   ([`fab_order`]). The server has `GET /api/orders`, `POST /api/order?name=` and `GET
//!   /api/order/download?name=&file=` (`summary` or `bom`); orders are read when the editor
//!   starts, like the rest of the manifest.
//! - **The pick lock** (ADR 0100) is read for each source file that builds a board of the
//!   order, and only for those: the boards of that file are solved held to `<stem>.lock.toml`,
//!   so an order gets the rows `fab` of the same file gets. What `fab` does with the file, an
//!   order does: an absent lock is written (the picks of a file are the picks `fab` would
//!   write, whatever boards the order takes from it), an existing lock is never rewritten, and
//!   a difference is a note. With `--locked` ([`OrderLocks::Locked`]) an order refuses, before
//!   it removes or writes anything, a lock that does not exist or that the picks of any of
//!   those files differ from, and says all of them.
//! - **A key may be a panel** (ADR 0040), and its quantity counts panels. The questions that
//!   ADR 0035 left open for panels (how a panel references boards, the quantity inside a panel,
//!   where it lives, what `fab` writes) were decided by ADR 0040.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use netsmith_check::Loader;
use netsmith_fab::{BomEntry, KicadCli, Package};
use netsmith_pcb::ViasInPads;
use netsmith_pcb::stage::Routed;
use netsmith_solve::Catalogs;
use serde::{Deserialize, Serialize};
use toml::Spanned;

use crate::fab::{FabOptions, Fabricated, fab_with_options};
use crate::project::{MANIFEST, Target, is_project_name};
use crate::refresh;
use netsmith_pipeline::pick_lock::{self, Use};
use netsmith_pipeline::supply::{Channel, Lookup, PartKey, Supply};
use netsmith_pipeline::{Built, Libraries, outcome_with, render_problems};

/// The directory of `fab` that holds the orders: `fab/orders/<name>/`.
pub const ORDERS_DIR: &str = "orders";
/// The summary an order writes, for a person to read before ordering.
pub const SUMMARY_FILE: &str = "order.txt";
/// The bill of materials of the whole order.
pub const BOM_FILE: &str = "order-bom.csv";

/// One `[order.<name>.boards]` table of the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub name: String,
    /// The line of the manifest it starts on.
    pub line: usize,
    /// In the order they are written in the manifest.
    pub boards: Vec<OrderBoard>,
    /// The order's `via_in_pad = "accepted"`: the cost of the board house's filled and capped
    /// vias is accepted, and a board with vias in pads does not stop the order (issue #1118).
    /// `project order --accept-via-in-pad` accepts it for one run.
    pub via_in_pad_accepted: bool,
}

/// One line of an order: a board or a system, and how many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderBoard {
    /// `Unit`, `DevKit/carrier`, or a system's name for all its members.
    pub name: String,
    pub quantity: u32,
    /// The line of the manifest it is written on.
    pub line: usize,
}

impl Order {
    /// `DevKit/carrier x2, Unit x10`, for listings.
    pub fn describe(&self) -> String {
        self.boards
            .iter()
            .map(|b| match b.quantity {
                1 => b.name.clone(),
                n => format!("{} x{n}", b.name),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What the `order` tables hold as the TOML crate reads them, with the position of every
/// name and number so a mistake can name its line.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawOrder {
    boards: BTreeMap<Spanned<String>, Spanned<u32>>,
    #[serde(default)]
    via_in_pad: Option<ViaInPadCost>,
}

/// What an order says of the cost of vias in pads (issue #1118): `via_in_pad = "accepted"`, the
/// one word, so that a reader of the manifest sees what was agreed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ViaInPadCost {
    Accepted,
}

pub(crate) type RawOrders = BTreeMap<Spanned<String>, RawOrder>;

/// What is written back: the same tables, without positions.
#[derive(Serialize)]
pub(crate) struct RenderedOrder {
    #[serde(skip_serializing_if = "Option::is_none")]
    via_in_pad: Option<ViaInPadCost>,
    boards: BTreeMap<String, u32>,
}

pub(crate) fn rendered(orders: &[Order]) -> BTreeMap<String, RenderedOrder> {
    orders
        .iter()
        .map(|o| {
            let boards = o.boards.iter().map(|b| (b.name.clone(), b.quantity));
            (
                o.name.clone(),
                RenderedOrder {
                    via_in_pad: o.via_in_pad_accepted.then_some(ViaInPadCost::Accepted),
                    boards: boards.collect(),
                },
            )
        })
        .collect()
}

/// The 1-based line of byte `offset` of `text`.
fn line_of(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

/// Check the orders the TOML crate read: names, quantities and the form of each board name.
/// What needs the project's boards (does this board exist?) is [`resolve`]'s.
pub(crate) fn check(text: &str, raw: RawOrders) -> Result<Vec<Order>, String> {
    let mut orders = Vec::new();
    for (name, order) in raw {
        let line = line_of(text, name.span().start);
        let fail = |line: usize, what: String| format!("{MANIFEST}:{line}: order `{name}`: {what}");
        if !is_project_name(name.get_ref()) {
            return Err(format!(
                "{MANIFEST}:{line}: order name {:?} must be letters, digits, `-` and `_`, and not empty (it is a folder name)",
                name.get_ref()
            ));
        }
        if order.boards.is_empty() {
            return Err(fail(line, "lists no boards".to_string()));
        }
        let mut boards = Vec::new();
        for (board, quantity) in order.boards {
            let line = line_of(text, board.span().start);
            if !is_board_name(board.get_ref()) {
                return Err(fail(
                    line,
                    format!(
                        "{:?} is not a board name; write `Board`, `System/member`, or `System` for all of a system's boards",
                        board.get_ref()
                    ),
                ));
            }
            if *quantity.get_ref() == 0 {
                return Err(fail(
                    line,
                    format!(
                        "the quantity of {:?} is 0; leave the board out to not order it",
                        board.get_ref()
                    ),
                ));
            }
            boards.push(OrderBoard {
                name: board.into_inner(),
                quantity: quantity.into_inner(),
                line,
            });
        }
        // The TOML crate hands a table over by key; the file's order is what a reader and
        // the messages follow.
        boards.sort_by_key(|b| b.line);
        orders.push(Order {
            name: name.into_inner(),
            line,
            boards,
            via_in_pad_accepted: order.via_in_pad == Some(ViaInPadCost::Accepted),
        });
    }
    Ok(orders)
}

/// `Board` or `System/member`: one or two names, none of them empty.
fn is_board_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() <= 2
        && parts.iter().all(|p| {
            let mut chars = p.chars();
            chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
                && chars.all(|c| c.is_alphanumeric() || c == '_')
        })
}

/// One board of an order, with the quantity asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    /// The board's output folder: `Unit`, `DevKit/carrier`.
    pub label: String,
    pub quantity: u32,
}

/// The boards of `order`, with quantities, in the order of `boards` (every board of the
/// project, as its folder names it). A name that is a board selects it; one that is a
/// system selects all its members. Every name that matches nothing, and every board named
/// twice, is one error line naming the manifest line.
pub fn resolve(order: &Order, boards: &[String]) -> Result<Vec<Selected>, String> {
    let mut problems = Vec::new();
    // Board label -> the order's line that selected it, and its quantity.
    let mut chosen: BTreeMap<&str, (&OrderBoard, u32)> = BTreeMap::new();
    for entry in &order.boards {
        let prefix = format!("{}/", entry.name);
        let matches: Vec<&String> = if boards.contains(&entry.name) {
            boards.iter().filter(|b| **b == entry.name).collect()
        } else {
            boards.iter().filter(|b| b.starts_with(&prefix)).collect()
        };
        if matches.is_empty() {
            problems.push(format!(
                "{MANIFEST}:{}: order `{}` names `{}`, but the project has no such board, panel or system; the boards and panels are: {}",
                entry.line,
                order.name,
                entry.name,
                if boards.is_empty() {
                    "(none)".to_string()
                } else {
                    boards.join(", ")
                }
            ));
        }
        for label in matches {
            match chosen.get(label.as_str()) {
                Some((first, _)) => problems.push(format!(
                    "{MANIFEST}:{}: order `{}` names `{label}` twice: as `{}` on line {} and as `{}` here",
                    entry.line, order.name, first.name, first.line, entry.name
                )),
                None => {
                    chosen.insert(label, (entry, entry.quantity));
                }
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n") + "\n");
    }
    Ok(boards
        .iter()
        .filter_map(|b| {
            chosen.get(b.as_str()).map(|(_, quantity)| Selected {
                label: b.clone(),
                quantity: *quantity,
            })
        })
        .collect())
}

/// What the summary needs to know of a finished board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardFacts {
    pub layers: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    /// `None` when the board leaves the thickness open.
    pub thickness_mm: Option<f64>,
    /// The surface finish the process states (`HASL lead-free`, `ENIG`...), which the order form
    /// has to match.
    pub finish: String,
    /// The solder mask colour the board states (`Black`, issue #771), which the order form has to
    /// match; `None` where the board states none, and the order line says nothing of it.
    pub mask_colour: Option<String>,
    /// Parts the board house places from its own stock (the consigned ones are in `consigned`).
    pub assembled_parts: usize,
    /// The BOM lines of those parts, each with a part number.
    pub bom: Vec<BomEntry>,
    /// The BOM lines of the consigned parts, which the owner ships to the board house
    /// (ADR 0084). They are not in `bom`, so the bill of materials of the order does not
    /// count them as parts to buy.
    pub consigned: Vec<BomEntry>,
    pub hand_solder: Vec<String>,
    pub not_fitted: Vec<String>,
    /// Parts to be assembled that have no part number (only when allowed through).
    pub unassembled: Vec<String>,
    /// Parts whose rotation or side could not be verified (see `fab-notes.txt`).
    pub unverified: Vec<String>,
    /// For a panel (ADR 0040), what it is made of; `None` for a board. A panel's size, bill
    /// of materials and lists of parts are those of the whole panel.
    pub panel: Option<PanelFacts>,
    /// The drilled vias that stand in pads, which the board house fills and caps at extra cost
    /// (issue #1118); for a panel, those of all its boards. An order stops on them until the
    /// cost is accepted ([`refuse_vias_in_pads`]).
    #[serde(default)]
    pub vias_in_pads: ViasInPads,
    /// The drilled vias whose hole touches a pad's edge or comes within the process's
    /// `.via_hole_pad_reach` of a pad of any net and layer (`reach`), their centre outside it
    /// (issues #1578 and #1579); for a panel, those of all its boards. Said for a person to decide; it stops nothing.
    #[serde(default)]
    pub vias_touching_pads: ViasInPads,
    /// The parts the owner buys, by supply channel (ADR 0143): the consigned and hand-soldered
    /// ones that a channel has an offer of ([`crate::buying`]). For a panel, those of all its
    /// cells.
    #[serde(default)]
    pub bought: Vec<crate::buying::BuyLine>,
    /// The supply channel that buys each line of `bom` the board house buys, by its LCSC number
    /// (`C25744` to `jlcpcb-assembly`): a line is priced from that channel's price ladder. A
    /// number with no entry (a part made in code) is priced as the provider answers first.
    #[serde(default)]
    pub bom_channels: BTreeMap<String, String>,
}

/// What a panel is made of, for an order's summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelFacts {
    /// The board it repeats.
    pub board: String,
    pub columns: u32,
    pub rows: u32,
    pub cell_width_mm: f64,
    pub cell_height_mm: f64,
    /// The rail on all four sides, 0 for none.
    pub rail_mm: f64,
}

impl PanelFacts {
    pub fn cells(&self) -> u32 {
        self.columns * self.rows
    }
}

/// The parts of a plan that the board house places from its own stock: the placed parts less
/// the consigned ones.
pub(crate) fn stock_parts(plan: &netsmith_fab::Plan) -> usize {
    plan.assembled.len()
        - plan
            .consigned
            .iter()
            .map(|e| e.designators.len())
            .sum::<usize>()
}

impl BoardFacts {
    pub fn of(board: &Routed, package: &Package) -> Self {
        let stackup = &board.placed.designed.process.stackup;
        Self {
            layers: stackup.layers,
            width_mm: board.placed.designed.outline.width(),
            height_mm: board.placed.designed.outline.height(),
            thickness_mm: stackup.chosen_thickness(),
            finish: board.placed.designed.process.finish.clone(),
            mask_colour: stackup.mask_colour.clone(),
            assembled_parts: stock_parts(&package.plan),
            bom: package.plan.bom.clone(),
            consigned: package.plan.consigned.clone(),
            hand_solder: package.plan.hand_solder.clone(),
            not_fitted: package.plan.not_fitted.clone(),
            unassembled: package.plan.unassembled.clone(),
            unverified: package.unverified.clone(),
            panel: None,
            vias_in_pads: board.filled_vias_in_pads(),
            vias_touching_pads: board.drilled_vias_touching_pads(),
            bought: Vec::new(),
            bom_channels: BTreeMap::new(),
        }
    }

    /// These facts with what `sourcing` (the board's, after generic parts were resolved) says of
    /// who buys each part where: [`BoardFacts::bought`] and [`BoardFacts::bom_channels`].
    pub fn bought_by(mut self, sourcing: &[netsmith_core::Sourced]) -> Self {
        self.bought = crate::buying::lines(sourcing);
        self.bom_channels = sourcing
            .iter()
            .filter(|s| s.needs_part_number() && s.not_fitted.is_none())
            .filter_map(|s| {
                let channel = s.channel?;
                Some((s.lcsc_number()?.to_string(), channel.word().to_string()))
            })
            .collect();
        self
    }
}

/// One line of the order's bill of materials: a part number, how many in all, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct BomLine {
    pub lcsc: String,
    /// The supply channel that buys it (`jlcpcb-assembly` or `lcsc-retail`, ADR 0143), whose
    /// price ladder prices the line; `None` for a number no board says the channel of (a part
    /// made in code).
    pub channel: Option<Channel>,
    pub value: String,
    pub footprint: String,
    /// The quantity of the order: the sum over boards of copies x parts on one board.
    pub quantity: u64,
    /// `(board, copies, parts on one board)`.
    pub used_on: Vec<(String, u32, usize)>,
    /// What the supplier says the line costs at `quantity`, the whole order's (issue #804);
    /// `None` until [`price_bom`] asks, and when the project configures no provider.
    pub price: Option<Price>,
}

/// What a supply provider says of one line of the order, at the quantity of the whole order.
#[derive(Debug, Clone, PartialEq)]
pub enum Price {
    /// A quote in US dollars.
    Quoted {
        /// One piece, at the highest price break at or below the quantity of the line.
        unit_usd: f64,
        /// The quantity of the first break when the line needs fewer: the price applies "from
        /// N pieces" and is the first break's (owner, 2026-11-04).
        from: Option<u32>,
        /// `file, JLCPCB assembly stock`.
        source: String,
        /// The day the provider answered, `2026-10-31`.
        day: String,
    },
    /// No price: the reason, never a guess and never 0.
    Unknown(String),
}

/// The bill of materials of the whole order, one line for each part number, by number.
/// A line's quantity is the copies of each board times its parts, with no overage.
pub fn combined_bom(boards: &[(Selected, &BoardFacts)]) -> Vec<BomLine> {
    let mut lines: Vec<BomLine> = Vec::new();
    for (selected, facts) in boards {
        for entry in &facts.bom {
            let Some(lcsc) = &entry.lcsc else { continue };
            let per_board = entry.designators.len();
            let position = match lines.iter().position(|l| &l.lcsc == lcsc) {
                Some(i) => i,
                None => {
                    lines.push(BomLine {
                        lcsc: lcsc.clone(),
                        channel: facts.bom_channels.get(lcsc).and_then(|w| Channel::parse(w)),
                        value: entry.value.clone(),
                        footprint: entry.footprint.clone(),
                        quantity: 0,
                        used_on: Vec::new(),
                        price: None,
                    });
                    lines.len() - 1
                }
            };
            let line = &mut lines[position];
            line.quantity += u64::from(selected.quantity) * per_board as u64;
            line.used_on
                .push((selected.label.clone(), selected.quantity, per_board));
        }
    }
    lines.sort_by_key(|l| {
        (
            l.lcsc
                .trim_start_matches('C')
                .parse::<u64>()
                .unwrap_or(u64::MAX),
            l.lcsc.clone(),
        )
    });
    lines
}

/// Ask `supply` for the price of each line at the quantity of the **whole order**: the copies of
/// every board times the parts of one board, summed over the boards (a panel's parts are those of
/// the whole panel, and its quantity counts panels), so a part used on several boards of an order
/// is priced at the break the total reaches, not the break of one board (issue #804). A line
/// needing fewer pieces than the first break gets the first break's price, marked "from N
/// pieces" (ADR 0047). With no provider configured nothing is asked and no line has a price.
pub fn price_bom(bom: &mut [BomLine], supply: &Supply) {
    if !supply.is_configured() {
        return;
    }
    for line in bom {
        line.price = Some(price_of(
            supply,
            &PartKey::lcsc(&line.lcsc),
            line.channel,
            line.quantity,
        ));
    }
}

/// What `supply` says `quantity` pieces of `key` cost (ADR 0143): the quote of `channel`, the
/// channel that buys the line, from its price ladder. With no channel, or where the provider
/// quotes none in it, the quote the provider answers first for the project's channels, whose
/// source names its channel (ADR 0047: a stock is never shown as another).
fn price_of(supply: &Supply, key: &PartKey, channel: Option<Channel>, quantity: u64) -> Price {
    let quote = match supply.lookup(key) {
        Lookup::Unknown(why) => return Price::Unknown(why),
        Lookup::Quoted(first) => channel
            .and_then(|c| supply.quote_in(key, c))
            .unwrap_or(first),
    };
    if quote.currency != "USD" {
        return Price::Unknown(format!(
            "{} answered in {}, and only US dollars are shown",
            quote.provider, quote.currency
        ));
    }
    match quote.price_for(quantity) {
        Some((unit_usd, from)) => Price::Quoted {
            unit_usd,
            from,
            source: quote.source(),
            day: refresh::date_of(quote.fetched),
        },
        None => Price::Unknown(format!("{} gave no price", quote.provider)),
    }
}

/// One part number the owner buys for the whole order in one supply channel (ADR 0143): the
/// consigned and hand-soldered parts of its boards ([`crate::buying`]), summed as the bill of
/// the board house is.
#[derive(Debug, Clone, PartialEq)]
pub struct BuyTotal {
    pub channel: Channel,
    pub sku: String,
    /// What the part is: `Acme ZZR-1234`.
    pub what: String,
    /// Shipped to the board house (ADR 0084); otherwise soldered by hand.
    pub consigned: bool,
    /// The copies of each board times its parts of this number, summed over the boards, with no
    /// spares.
    pub quantity: u64,
    /// `(board, copies, parts on one board)`.
    pub used_on: Vec<(String, u32, usize)>,
    /// What the channel's price ladder says the line costs at `quantity`; `None` until
    /// [`price_buys`] asks, and when the project configures no provider.
    pub price: Option<Price>,
}

/// The parts the owner buys for the whole order, a line for each channel, sku and way of
/// placing, by the order of the channels ([`netsmith_core::supply::Channel::ALL`]) and then by sku.
pub fn combined_buys(boards: &[(Selected, &BoardFacts)]) -> Vec<BuyTotal> {
    let mut lines: Vec<BuyTotal> = Vec::new();
    for (selected, facts) in boards {
        for bought in &facts.bought {
            let Some(channel) = bought.channel() else {
                continue;
            };
            let per_board = bought.designators.len();
            let position = match lines.iter().position(|l| {
                l.channel == channel && l.sku == bought.sku && l.consigned == bought.consigned
            }) {
                Some(i) => i,
                None => {
                    lines.push(BuyTotal {
                        channel,
                        sku: bought.sku.clone(),
                        what: bought.what(),
                        consigned: bought.consigned,
                        quantity: 0,
                        used_on: Vec::new(),
                        price: None,
                    });
                    lines.len() - 1
                }
            };
            let line = &mut lines[position];
            line.quantity += u64::from(selected.quantity) * per_board as u64;
            line.used_on
                .push((selected.label.clone(), selected.quantity, per_board));
        }
    }
    lines.sort_by(|a, b| {
        crate::buying::channel_rank(a.channel.word())
            .cmp(&crate::buying::channel_rank(b.channel.word()))
            .then_with(|| a.sku.cmp(&b.sku))
            .then_with(|| a.consigned.cmp(&b.consigned))
    });
    lines
}

/// Ask `supply` for the price of each line the owner buys, in the line's own channel, at the
/// quantity of the whole order (issue #804), as [`price_bom`] does for the board house's.
pub fn price_buys(lines: &mut [BuyTotal], supply: &Supply) {
    if !supply.is_configured() {
        return;
    }
    for line in lines {
        line.price = Some(price_of(
            supply,
            &PartKey::lcsc(&line.sku),
            Some(line.channel),
            line.quantity,
        ));
    }
}

/// The `prices` section of `order.txt`: each priced line at the quantity of the whole order, the
/// total of the priced lines, and how many lines have no known price. Empty when no line was
/// asked (no provider).
fn prices_text(bom: &[BomLine], buys: &[BuyTotal]) -> String {
    if bom.iter().all(|l| l.price.is_none()) && buys.iter().all(|l| l.price.is_none()) {
        return String::new();
    }
    let mut s = String::from(
        "\nprices (each line at the quantity of the whole order, so a part on several boards or a panel gets the break the total reaches; no spares, shipping or feeder fee; they move, so check the order preview)\n",
    );
    let mut total = 0.0;
    let mut priced = 0usize;
    let mut unknown = 0usize;
    // The board house's lines, then the owner's, each by its sku and in its own channel.
    let rows = bom
        .iter()
        .map(|l| (&l.lcsc, l.quantity, &l.price))
        .chain(buys.iter().map(|l| (&l.sku, l.quantity, &l.price)));
    for (sku, quantity, price) in rows {
        match price {
            Some(Price::Quoted {
                unit_usd,
                from,
                source,
                day,
            }) => {
                let line = unit_usd * quantity as f64;
                total += line;
                priced += 1;
                let from = from.map_or(String::new(), |n| {
                    format!("; the price is for {n} pieces or more")
                });
                s.push_str(&format!(
                    "  {sku:<10} {quantity:>6} x {unit_usd:.4} = {line:.2} USD  ({source}, read {day}{from})\n",
                ));
            }
            Some(Price::Unknown(why)) => {
                unknown += 1;
                s.push_str(&format!(
                    "  {sku:<10} {quantity:>6}  no known price: {why}\n",
                ));
            }
            None => {}
        }
    }
    s.push_str(&format!(
        "  total {total:.2} USD for {priced} priced line{}",
        if priced == 1 { "" } else { "s" }
    ));
    if unknown > 0 {
        s.push_str(&format!(
            "; {unknown} line{} left out with no known price",
            if unknown == 1 { "" } else { "s" }
        ));
    }
    s.push('\n');
    s
}

/// The section of `order.txt` that lists what the owner buys, by supply channel (ADR 0143):
/// under each channel, each sku with its quantity for the whole order, what it is, who places
/// it and where it is used. Empty when the owner buys nothing in a channel.
fn buys_text(buys: &[BuyTotal]) -> String {
    if buys.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "\nparts you buy, by supply channel (consigned: you ship them to the board house, which places them; hand-solder: you solder them; copies x parts on one board, no spares)\n",
    );
    let mut last: Option<Channel> = None;
    for l in buys {
        if last != Some(l.channel) {
            s.push_str(&format!("  {} ({})\n", l.channel, l.channel.describe()));
            last = Some(l.channel);
        }
        let used: Vec<String> = l
            .used_on
            .iter()
            .map(|(board, copies, parts)| format!("{copies} x {parts} {board}"))
            .collect();
        s.push_str(&format!(
            "    {:<10} {:>6}  {}, {} ({})\n",
            l.sku,
            l.quantity,
            l.what,
            if l.consigned {
                "consigned"
            } else {
                "hand-solder"
            },
            used.join("; ")
        ));
    }
    s
}

/// A number of millimetres as short as it reads: `50`, `12.5`.
fn mm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The text of `order-bom.csv`: `Comment,Footprint,LCSC Part #,Quantity,Used on`, where the
/// last column reads `2 x 4 DevKit/carrier; 10 x 1 Unit` (copies x parts on one board).
pub fn bom_csv(lines: &[BomLine]) -> String {
    let mut out = String::from("Comment,Footprint,LCSC Part #,Quantity,Used on\n");
    for l in lines {
        let used: Vec<String> = l
            .used_on
            .iter()
            .map(|(board, copies, parts)| format!("{copies} x {parts} {board}"))
            .collect();
        out.push_str(&format!(
            "{},{},{},{},{}\n",
            csv_field(&l.value),
            csv_field(&l.footprint),
            csv_field(&l.lcsc),
            l.quantity,
            csv_field(&used.join("; "))
        ));
    }
    out
}

/// The text of `order.txt`, for an order whose boards have no part the owner buys in a channel.
pub fn summary_text(
    order: &str,
    boards: &[(Selected, &BoardFacts, &str)],
    bom: &[BomLine],
) -> String {
    summary_with_buys(order, boards, bom, &[])
}

/// The text of `order.txt`: the boards, the bill of materials of the board house, the parts the
/// owner buys by supply channel (`buys`, [`combined_buys`]), the prices of both, the notes of
/// each board and the unverified items.
pub fn summary_with_buys(
    order: &str,
    boards: &[(Selected, &BoardFacts, &str)],
    bom: &[BomLine],
    buys: &[BuyTotal],
) -> String {
    let pieces: u64 = boards
        .iter()
        .filter(|(_, f, _)| f.panel.is_none())
        .map(|(s, ..)| u64::from(s.quantity))
        .sum();
    let panels: u64 = boards
        .iter()
        .filter(|(_, f, _)| f.panel.is_some())
        .map(|(s, ..)| u64::from(s.quantity))
        .sum();
    let on_panels: u64 = boards
        .iter()
        .filter_map(|(s, f, _)| f.panel.as_ref().map(|p| u64::from(s.quantity * p.cells())))
        .sum();
    let designs = boards.len();
    let mut s = if panels == 0 {
        format!(
            "order {order}: {designs} board design{}, {pieces} board{} in all\n\n",
            if designs == 1 { "" } else { "s" },
            if pieces == 1 { "" } else { "s" },
        )
    } else {
        format!(
            "order {order}: {designs} design{}, {pieces} board{} and {panels} panel{} in all (the panels hold {on_panels} boards)\n\n",
            if designs == 1 { "" } else { "s" },
            if pieces == 1 { "" } else { "s" },
            if panels == 1 { "" } else { "s" },
        )
    };
    s.push_str("boards\n");
    for (selected, facts, _) in boards {
        let thickness = facts
            .thickness_mm
            .map_or("thickness open".to_string(), |t| {
                format!("{} mm thick", mm(t))
            });
        s.push_str(&format!(
            "  {} x{}: {} layers, {} x {} mm, {thickness}, finish {}{}\n",
            selected.label,
            selected.quantity,
            facts.layers,
            mm(facts.width_mm),
            mm(facts.height_mm),
            facts.finish,
            facts
                .mask_colour
                .as_ref()
                .map_or(String::new(), |c| format!(", solder mask {c}")),
        ));
        if let Some(p) = &facts.panel {
            s.push_str(&format!(
                "    a panel of {} x {} {} ({} x {} mm each), V-cut, {}\n",
                p.columns,
                p.rows,
                p.board,
                mm(p.cell_width_mm),
                mm(p.cell_height_mm),
                if p.rail_mm > 0.0 {
                    format!("{} mm rails", mm(p.rail_mm))
                } else {
                    "no rails".to_string()
                }
            ));
        }
        let lines = facts.bom.len();
        s.push_str(&format!(
            "    assembled by the board house: {} part{} on {lines} BOM line{}\n",
            facts.assembled_parts,
            if facts.assembled_parts == 1 { "" } else { "s" },
            if lines == 1 { "" } else { "s" },
        ));
        if facts.hand_solder.is_empty() {
            s.push_str("    hand-solder: none\n");
        } else {
            s.push_str(&format!(
                "    hand-solder: {} ({} part{} on each {}, {} in all)\n",
                facts.hand_solder.join(", "),
                facts.hand_solder.len(),
                if facts.hand_solder.len() == 1 {
                    ""
                } else {
                    "s"
                },
                if facts.panel.is_some() {
                    "panel"
                } else {
                    "board"
                },
                facts.hand_solder.len() as u64 * u64::from(selected.quantity),
            ));
        }
        if !facts.consigned.is_empty() {
            let parts: Vec<String> = facts
                .consigned
                .iter()
                .map(|e| format!("{} ({})", e.designators.join(", "), e.value))
                .collect();
            let count: usize = facts.consigned.iter().map(|e| e.designators.len()).sum();
            s.push_str(&format!(
                "    consigned: {} ({count} part{} on each {}, {} in all): ship them to the board house, which cannot go on without them\n",
                parts.join("; "),
                if count == 1 { "" } else { "s" },
                if facts.panel.is_some() { "panel" } else { "board" },
                count as u64 * u64::from(selected.quantity),
            ));
        }
        let in_pads = &facts.vias_in_pads;
        if in_pads.count > 0 {
            s.push_str(&format!(
                "    {}: {} (on each {})\n",
                in_pads.headline(),
                in_pads.parts.join(", "),
                if facts.panel.is_some() {
                    "panel"
                } else {
                    "board"
                },
            ));
        }
        let touching = &facts.vias_touching_pads;
        if touching.count > 0 {
            s.push_str(&format!(
                "    {}: {} (on each {}; see fab-notes.txt)\n",
                touching.touching_headline(),
                touching.parts.join(", "),
                if facts.panel.is_some() {
                    "panel"
                } else {
                    "board"
                },
            ));
        }
        if !facts.not_fitted.is_empty() {
            s.push_str(&format!(
                "    not fitted: {}\n",
                facts.not_fitted.join(", ")
            ));
        }
        if !facts.unassembled.is_empty() {
            s.push_str(&format!(
                "    unassembled (no LCSC part number): {}\n",
                facts.unassembled.join(", ")
            ));
        }
    }

    s.push_str(
        "\nbill of materials (copies x parts on one board, no spares; also in order-bom.csv)\n",
    );
    if bom.is_empty() {
        s.push_str("  no assembled parts\n");
    }
    for l in bom {
        let used: Vec<String> = l
            .used_on
            .iter()
            .map(|(board, copies, parts)| format!("{copies} x {parts} {board}"))
            .collect();
        s.push_str(&format!(
            "  {:<10} {:>6}  {} {} ({})\n",
            l.lcsc,
            l.quantity,
            l.value,
            l.footprint,
            used.join("; ")
        ));
    }

    s.push_str(&buys_text(buys));
    s.push_str(&prices_text(bom, buys));

    s.push_str("\nbefore you order\n");
    for (selected, _, notes) in boards {
        s.push_str(&format!("  {}\n", selected.label));
        let lines: Vec<&str> = notes
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with("fab-notes for"))
            .collect();
        for l in lines {
            s.push_str(&format!("    {l}\n"));
        }
    }

    let unverified: usize = boards.iter().map(|(_, f, _)| f.unverified.len()).sum();
    s.push_str(&format!(
        "\nunverified items: {unverified}{}\n",
        if unverified == 0 {
            String::new()
        } else {
            " (part rotations and sides to check in the board house's order preview, counted once for each board and not for each copy)".to_string()
        }
    ));
    s
}

/// An order, made.
#[derive(Debug)]
pub struct Made {
    pub name: String,
    /// `<fab>/orders/<name>`.
    pub dir: PathBuf,
    /// Each board's package, with the copies ordered, in the project's order.
    pub boards: Vec<(Selected, Fabricated)>,
    pub bom: Vec<BomLine>,
    /// The text of `order.txt`.
    pub summary: String,
    /// `order.txt` and `order-bom.csv`.
    pub files: Vec<PathBuf>,
}

impl Made {
    /// How many stages (resolve, place, route, package...) the order ran in all: the count that
    /// shows what it reused (issue #841).
    pub fn stages_run(&self) -> u64 {
        self.boards.iter().map(|(_, f)| f.stages_run).sum()
    }

    /// How many boards took the package a plain `fab` made and made nothing.
    pub fn reused(&self) -> usize {
        self.boards.iter().filter(|(_, f)| f.reused).count()
    }

    /// The line that says what was reused, for the command line: `reused 2 of 3 boards from a
    /// plain fab; 11 stages run`.
    pub fn reuse_line(&self) -> String {
        format!(
            "reused {} of {} boards from a plain fab; {} stages run",
            self.reused(),
            self.boards.len(),
            self.stages_run()
        )
    }
}

/// Every board and panel of the project, as its folder names it, with the index of the source file
/// that builds it. Only the checker and solver run (no KiCad is needed).
pub fn project_boards(
    target: &Target,
    loader: &Loader,
    catalogs: &Catalogs,
) -> Result<Vec<(String, usize)>, String> {
    Ok(boards_and_processes(target, loader, catalogs)?
        .into_iter()
        .map(|b| (b.label, b.file))
        .collect())
}

/// A board or panel of the project, as [`project_boards`] finds it.
struct ProjectBoard {
    label: String,
    /// The index of the source file that builds it.
    file: usize,
    /// The process it is made by, `Process::name` and `Process::fabricator`, when the
    /// fabricator is fictional (ADR 0112): such a board cannot be ordered.
    fictional: Option<(String, String)>,
}

fn boards_and_processes(
    target: &Target,
    loader: &Loader,
    catalogs: &Catalogs,
) -> Result<Vec<ProjectBoard>, String> {
    let mut found: Vec<ProjectBoard> = Vec::new();
    for (i, source) in target.files.iter().enumerate() {
        let text =
            fs::read_to_string(&source.path).map_err(|e| format!("{}: {e}\n", source.name))?;
        // Which boards a file builds is read with no lock: the lock of a file with no board in
        // the order is not read at all, and the boards' picks do not change their names.
        let unlocked =
            netsmith_pipeline::Language::Reset(Box::new(netsmith_pipeline::reset::Settings {
                unlocked: true,
                ..Default::default()
            }));
        let outcome = netsmith_pipeline::outcome_in(
            &unlocked,
            &source.name,
            &text,
            loader,
            catalogs,
            None,
            &|_| {},
        )
        .map_err(|problems| render_problems(&problems))?;
        let fictional = |b: &Built| {
            b.design
                .process
                .as_ref()
                .filter(|p| p.is_fictional())
                .map(|p| (p.name.clone(), p.fabricator.clone()))
        };
        // The boards, then the panels (ADR 0040): an order names either. A panel is made by
        // the process of the board it repeats.
        let labels = outcome
            .boards
            .iter()
            .map(|b| (b.label(), fictional(b)))
            .chain(outcome.panels.iter().map(|p| {
                let cell = outcome
                    .boards
                    .iter()
                    .find(|b| b.system.is_none() && b.board == p.cell);
                (p.name.clone(), cell.and_then(fictional))
            }));
        for (label, fictional) in labels {
            if let Some(first) = found.iter().find(|b| b.label == label) {
                return Err(format!(
                    "error: the board or panel {label} is built by both {} and {}; their names are the folders they are written to and must differ\n",
                    target.files[first.file].name, source.name
                ));
            }
            found.push(ProjectBoard {
                label,
                file: i,
                fictional,
            });
        }
    }
    Ok(found)
}

/// What an order does with the pick lock beside each source file it makes boards from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderLocks {
    /// Leaves the lock out: the boards are solved from the source alone (the editor's order).
    Ignored,
    /// As `fab` does without `--locked`: holds the parts to the lock when the file exists and
    /// writes it when it does not.
    Held,
    /// As `board fab --locked`: holds the parts to the lock, and refuses a file that does not exist
    /// or that the picks differ from.
    Locked,
}

/// The catalogs to solve `source` with and what to do with its lock, for each file with
/// boards in the order (`None` for the others, and for every file when the locks are ignored).
type Opened = Option<(Option<Catalogs>, Use)>;

/// With `--locked`, every lock of `files` is compared with the picks before anything is made,
/// and every one that would change is said. Nothing is written.
fn refuse_changed_locks(
    files: &[(usize, &Opened)],
    target: &Target,
    loader: &Loader,
    catalogs: &Catalogs,
) -> Result<(), String> {
    let mut problems = String::new();
    for (i, opened) in files {
        let Some((held, using)) = opened else {
            continue;
        };
        let source = &target.files[*i];
        let text =
            fs::read_to_string(&source.path).map_err(|e| format!("{}: {e}\n", source.name))?;
        let catalogs = held.as_ref().unwrap_or(catalogs);
        match outcome_with(&source.name, &text, loader, catalogs, None) {
            Err(found) => problems.push_str(&render_problems(&found)),
            Ok(outcome) => {
                if let Err(e) = pick_lock::settle_built(using, catalogs.pick_lock(), &outcome) {
                    problems.push_str(&format!("{e}\n"));
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// Build the boards of `order` and write the package of each, `order.txt` and
/// `order-bom.csv` under `<out>/orders/<name>/`. On failure the error is every problem.
/// `locks` says what is done with the pick lock of each source file that builds a board of
/// the order ([`OrderLocks`]).
#[allow(clippy::too_many_arguments)]
pub fn fab_order(
    order: &Order,
    target: &Target,
    loader: &Loader,
    catalogs: &Catalogs,
    libraries: &Libraries,
    kicad: Option<&dyn KicadCli>,
    options: &FabOptions,
    locks: OrderLocks,
    out: &Path,
) -> Result<Made, String> {
    let boards = boards_and_processes(target, loader, catalogs)?;
    let found: Vec<(String, usize)> = boards.iter().map(|b| (b.label.clone(), b.file)).collect();
    if let Some((label, _)) = found
        .iter()
        .find(|(l, _)| l.split('/').next() == Some(ORDERS_DIR))
    {
        return Err(format!(
            "error: the board {label} is written to {out}/{ORDERS_DIR}/..., the folder of the orders; rename it\n",
            out = out.display()
        ));
    }
    let labels: Vec<String> = found.iter().map(|(l, _)| l.clone()).collect();
    let selected = resolve(order, &labels)?;
    // A board of a fictional fabricator (ADR 0112) has a package, but no one makes it.
    let fictional: Vec<String> = selected
        .iter()
        .filter_map(|s| {
            let board = boards.iter().find(|b| b.label == s.label)?;
            let (process, fabricator) = board.fictional.as_ref()?;
            Some(format!(
                "error: order `{}`: {} is made by {fabricator}'s `{process}`, and {fabricator} is a fictional fabricator: its numbers were chosen, not sourced, so the board cannot be ordered; `fab` still writes its package. Take it out of the order, or move it to a real fabricator's process (`std::mfg::jlcpcb`)\n",
                order.name, s.label
            ))
        })
        .collect();
    // With `--all-refusals` (issue #1707) each refusal of the order is listed and the order goes
    // on to the next check; nothing of the order is written.
    let all = options.all_refusals;
    let mut problems = String::new();
    if !fictional.is_empty() {
        if !all {
            return Err(fictional.concat());
        }
        problems.push_str(&fictional.concat());
    }
    // The boards of the order that each source file builds, and the lock of each of those files.
    let mut files: Vec<(usize, Vec<String>, Opened)> = Vec::new();
    for (i, source) in target.files.iter().enumerate() {
        let mine: Vec<String> = selected
            .iter()
            .filter(|s| found.iter().any(|(l, f)| *l == s.label && *f == i))
            .map(|s| s.label.clone())
            .collect();
        if mine.is_empty() {
            continue;
        }
        let opened = match locks {
            OrderLocks::Ignored => {
                // A picks file is refused even where the lock is left out (ADR 0122).
                match netsmith_pipeline::picks::refuse(&source.path) {
                    Err(e) if all => {
                        problems.push_str(&format!(
                            "{}\n  not reached: the boards of {}\n",
                            e.trim_end(),
                            source.name
                        ));
                        continue;
                    }
                    r => r?,
                }
                None
            }
            OrderLocks::Held | OrderLocks::Locked => match pick_lock::open(
                &source.path,
                catalogs,
                locks == OrderLocks::Locked,
                target.locks(source),
            ) {
                Ok(opened) => Some(opened),
                Err(e) if all => {
                    problems.push_str(&format!(
                        "{}\n  not reached: the boards of {}, which are made only with its pick lock\n",
                        e.trim_end(),
                        source.name
                    ));
                    continue;
                }
                Err(e) => return Err(e),
            },
        };
        files.push((i, mine, opened));
    }
    if locks == OrderLocks::Locked {
        let opened: Vec<(usize, &Opened)> = files.iter().map(|(i, _, o)| (*i, o)).collect();
        match refuse_changed_locks(&opened, target, loader, catalogs) {
            Err(e) if all => problems.push_str(&e),
            r => r?,
        }
    }
    // The price of a line is for the quantity of the whole order (issue #804). A project with no
    // `[supply]` table has no provider, and its summary says nothing of price. Read before
    // anything is removed or written, so a supply file that is wrong stops the order whole.
    let supply = match target.project.as_ref().map(|p| p.supply()) {
        Some(Ok(supply)) => supply,
        Some(Err(e)) if all => {
            problems.push_str(&e);
            Supply::none()
        }
        Some(Err(e)) => return Err(e),
        None => Supply::none(),
    };
    let dir = out.join(ORDERS_DIR).join(&order.name);
    // An order folder netsmith made before is replaced whole, so that a board dropped from
    // the order does not stay in it. Anything else at that path is left alone.
    if !all && dir.join(SUMMARY_FILE).is_file() {
        fs::remove_dir_all(&dir).map_err(|e| format!("error: {}: {e}\n", dir.display()))?;
    }

    let mut made: Vec<(Selected, Fabricated)> = Vec::new();
    for (i, mine, opened) in files {
        let source = &target.files[i];
        let text =
            fs::read_to_string(&source.path).map_err(|e| format!("{}: {e}\n", source.name))?;
        let (held, using) = match opened {
            Some((held, using)) => (held, Some(using)),
            None => (None, None),
        };
        let file_options = FabOptions {
            only: Some(mine),
            layout: Some(crate::layout::layout_path(&source.path)),
            schematic: Some(crate::schematic::Inputs::of(
                &source.path,
                target.project.as_ref(),
            )),
            revision: target
                .project
                .as_ref()
                .and_then(|p| p.manifest.revision.clone()),
            lock: using,
            pin_map_source: Some(source.stable_name(target.project.as_ref())),
            // An order is a release: a seed that would change stops it (issue #458).
            ..options.clone()
        };
        match fab_with_options(
            &source.name,
            &text,
            loader,
            &dir,
            held.as_ref().unwrap_or(catalogs),
            libraries,
            kicad,
            &file_options,
        ) {
            Err(e) => problems.push_str(&e),
            Ok(boards) => {
                for fabricated in boards {
                    let selected = selected
                        .iter()
                        .find(|s| s.label == fabricated.board)
                        .cloned()
                        .expect("only the selected boards were made");
                    made.push((selected, fabricated));
                }
            }
        }
    }
    if !all && !problems.is_empty() {
        return Err(problems);
    }
    // In the project's order.
    made.sort_by_key(|(s, _)| labels.iter().position(|l| *l == s.label));
    // Vias in pads cost extra, so the order needs a yes before it goes on (issue #1118).
    let facts: Vec<(&str, &BoardFacts)> = made
        .iter()
        .map(|(s, f)| (s.label.as_str(), &f.facts))
        .collect();
    match refuse_vias_in_pads(order, &facts) {
        Err(e) if all => problems.push_str(&e),
        r => r?,
    }
    if all {
        if !problems.is_empty() {
            return Err(problems);
        }
        // Nothing refused: the order would be made; nothing of it is written.
        return Ok(Made {
            name: order.name.clone(),
            dir,
            boards: made,
            bom: Vec::new(),
            summary: String::new(),
            files: Vec::new(),
        });
    }

    let rows: Vec<(Selected, &BoardFacts)> =
        made.iter().map(|(s, f)| (s.clone(), &f.facts)).collect();
    let mut bom = combined_bom(&rows);
    price_bom(&mut bom, &supply);
    let mut buys = combined_buys(&rows);
    price_buys(&mut buys, &supply);
    let listed: Vec<(Selected, &BoardFacts, &str)> = made
        .iter()
        .map(|(s, f)| (s.clone(), &f.facts, f.notes.as_str()))
        .collect();
    let mut summary = summary_with_buys(&order.name, &listed, &bom, &buys);
    // The project's revision comes first (issue #1134): it is one for all the boards of the order.
    if let Some(project) = &target.project
        && let Some(revision) = &project.manifest.revision
    {
        summary = format!(
            "{}, revision {revision}\n\n{summary}",
            project.manifest.name
        );
    }
    let mut files = Vec::new();
    for (name, text) in [(SUMMARY_FILE, summary.clone()), (BOM_FILE, bom_csv(&bom))] {
        let path = dir.join(name);
        fs::write(&path, text).map_err(|e| format!("error: {}: {e}\n", path.display()))?;
        files.push(path);
    }
    Ok(Made {
        name: order.name.clone(),
        dir,
        boards: made,
        bom,
        summary,
        files,
    })
}

/// Stops an order whose boards have vias in pads (issue #1118) until the cost is accepted: the
/// board house's filled and capped vias are an option of the order form that costs extra, so the
/// person ordering says yes to it, in the manifest (`via_in_pad = "accepted"` in the order's
/// table) or for one run (`project order --accept-via-in-pad`). The packages are written by then;
/// `order.txt` is not. Every board with vias in pads is named, with its count and parts.
pub fn refuse_vias_in_pads(order: &Order, boards: &[(&str, &BoardFacts)]) -> Result<(), String> {
    if order.via_in_pad_accepted {
        return Ok(());
    }
    let with: Vec<String> = boards
        .iter()
        .filter(|(_, f)| f.vias_in_pads.count > 0)
        .map(|(label, f)| {
            format!(
                "  {label}: {} (on {})\n",
                f.vias_in_pads.headline(),
                f.vias_in_pads.parts.join(", ")
            )
        })
        .collect();
    if with.is_empty() {
        return Ok(());
    }
    Err(format!(
        "error: order `{name}` has boards with vias in pads, which the board house fills and caps at extra cost; the order goes on only when that cost is accepted:\n{}  accept it with `via_in_pad = \"accepted\"` under `[order.{name}]` in {MANIFEST}, or with `--accept-via-in-pad` for this run; or forbid vias in pads on the board (`.process.via_in_pad &= 0mm`), and the router then takes every track out between the pads and says what that cost in open connections\n",
        with.concat(),
        name = order.name,
    ))
}

/// What `netsmith project order` with no name prints.
pub fn list(orders: &[Order]) -> String {
    if orders.is_empty() {
        return format!(
            "{MANIFEST} has no orders; add one:\n\n[order.devkit.boards]\n\"System/member\" = 2\nBoard = 10\n"
        );
    }
    let mut s = format!("orders in {MANIFEST}:\n");
    for o in orders {
        s.push_str(&format!("  {}: {}\n", o.name, o.describe()));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Manifest;

    fn manifest(orders: &str) -> Result<Manifest, String> {
        Manifest::parse(&format!("[project]\nname = \"p\"\n{orders}"))
    }

    fn order(text: &str) -> Order {
        manifest(text).unwrap().orders.remove(0)
    }

    fn boards(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    const DEVKIT: &str = "\n[order.devkit.boards]\n\"DevKit/carrier\" = 2\nUnit = 10\n";

    #[test]
    fn an_order_is_a_table_of_boards_and_quantities() {
        let o = order(DEVKIT);
        assert_eq!(o.name, "devkit");
        assert_eq!(o.line, 4);
        assert_eq!(
            o.boards,
            [
                OrderBoard {
                    name: "DevKit/carrier".into(),
                    quantity: 2,
                    line: 5
                },
                OrderBoard {
                    name: "Unit".into(),
                    quantity: 10,
                    line: 6
                },
            ]
        );
        assert_eq!(o.describe(), "DevKit/carrier x2, Unit x10");
    }

    #[test]
    fn orders_survive_a_round_trip() {
        let m = manifest(&format!("{DEVKIT}\n[order.one.boards]\nDevKit = 1\n")).unwrap();
        assert_eq!(m.orders.len(), 2);
        let again = Manifest::parse(&m.render()).unwrap();
        assert_eq!(again.orders.len(), 2);
        assert_eq!(again.orders[0].boards[0].name, "DevKit/carrier");
        assert_eq!(again.orders[0].boards[0].quantity, 2);
        assert!(!Manifest::new("p").render().contains("order"));
    }

    #[test]
    fn manifest_mistakes_name_the_line() {
        let e = manifest("\n[order.d.boards]\nUnit = 0\n").unwrap_err();
        assert!(
            e.starts_with("netsmith.toml:5:")
                && e.contains("order `d`")
                && e.contains("\"Unit\" is 0"),
            "{e}"
        );
        let e = manifest("\n[order.d.boards]\nUnit = -1\n").unwrap_err();
        assert!(e.contains("line 5") && e.contains("-1"), "{e}");
        let e = manifest("\n[order.d.boards]\nUnit = \"two\"\n").unwrap_err();
        assert!(e.contains("line 5"), "{e}");
        let e = manifest("\n[order.d.boards]\nUnit = 1\nUnit = 2\n").unwrap_err();
        assert!(e.contains("line 6") && e.contains("duplicate key"), "{e}");
        let e = manifest("\n[order.d.boards]\nUnit = 1\n[order.d.boards]\n").unwrap_err();
        assert!(e.contains("line 6") || e.contains("line 5"), "{e}");
        let e = manifest("\n[order.d]\n").unwrap_err();
        assert!(
            e.contains("missing field `boards`") && e.contains("line 4"),
            "{e}"
        );
        let e = manifest("\n[order.d]\nboards = {}\n").unwrap_err();
        assert!(
            e.starts_with("netsmith.toml:4:") && e.contains("lists no boards"),
            "{e}"
        );
        let e = manifest("\n[order.d]\nquantity = 2\n").unwrap_err();
        assert!(
            e.contains("unknown field `quantity`") && e.contains("line 5"),
            "{e}"
        );
        let e = manifest("\n[order.\"two words\".boards]\nUnit = 1\n").unwrap_err();
        assert!(
            e.starts_with("netsmith.toml:4:") && e.contains("two words"),
            "{e}"
        );
        let e = manifest("\n[order.d.boards]\n\"A/b/c\" = 1\n").unwrap_err();
        assert!(
            e.starts_with("netsmith.toml:5:") && e.contains("\"A/b/c\" is not a board name"),
            "{e}"
        );
        let e = manifest("\n[order.d.boards]\n\"/b\" = 1\n").unwrap_err();
        assert!(e.contains("is not a board name"), "{e}");
        let e = manifest("\n[orders.d.boards]\nUnit = 1\n").unwrap_err();
        assert!(
            e.contains("unknown field `orders`") && e.contains("line 4"),
            "{e}"
        );
    }

    #[test]
    fn a_system_selects_its_members_and_boards_come_in_project_order() {
        let o = order("\n[order.d.boards]\nUnit = 10\nDevKit = 2\n");
        let all = boards(&["DevKit/carrier", "DevKit/power_card", "Unit", "Other"]);
        let chosen = resolve(&o, &all).unwrap();
        let got: Vec<(&str, u32)> = chosen
            .iter()
            .map(|s| (s.label.as_str(), s.quantity))
            .collect();
        assert_eq!(
            got,
            [
                ("DevKit/carrier", 2),
                ("DevKit/power_card", 2),
                ("Unit", 10)
            ]
        );
    }

    #[test]
    fn an_unknown_board_lists_the_boards_that_exist() {
        let o = order("\n[order.d.boards]\nUnit = 1\nUnti = 3\n\"DevKit/nope\" = 1\n");
        let e = resolve(&o, &boards(&["DevKit/carrier", "Unit"])).unwrap_err();
        assert!(
            e.contains("netsmith.toml:6: order `d` names `Unti`")
                && e.contains("netsmith.toml:7: order `d` names `DevKit/nope`")
                && e.contains("the boards and panels are: DevKit/carrier, Unit"),
            "{e}"
        );
        let e = resolve(&o, &[]).unwrap_err();
        assert!(e.contains("the boards and panels are: (none)"), "{e}");
    }

    #[test]
    fn a_board_named_twice_is_refused() {
        let o = order("\n[order.d.boards]\nDevKit = 1\n\"DevKit/carrier\" = 2\n");
        let e = resolve(&o, &boards(&["DevKit/carrier", "DevKit/power_card"])).unwrap_err();
        assert!(
            e.contains("names `DevKit/carrier` twice")
                && e.contains("as `DevKit` on line 5")
                && e.contains("as `DevKit/carrier` here"),
            "{e}"
        );
    }

    fn entry(designators: &[&str], value: &str, lcsc: &str) -> BomEntry {
        BomEntry {
            designators: designators.iter().map(ToString::to_string).collect(),
            value: value.into(),
            footprint: "C_0402_1005Metric".into(),
            lcsc: Some(lcsc.into()),
        }
    }

    fn facts(bom: Vec<BomEntry>) -> BoardFacts {
        BoardFacts {
            layers: 2,
            width_mm: 50.0,
            height_mm: 40.5,
            thickness_mm: Some(1.6),
            finish: "HASL lead-free".into(),
            mask_colour: None,
            assembled_parts: bom.iter().map(|e| e.designators.len()).sum(),
            bom,
            consigned: vec![],
            bought: vec![],
            bom_channels: BTreeMap::new(),
            hand_solder: vec!["J1".into(), "J2".into()],
            not_fitted: vec![],
            unassembled: vec![],
            unverified: vec!["D1".into()],
            panel: None,
            vias_in_pads: ViasInPads::default(),
            vias_touching_pads: ViasInPads::default(),
        }
    }

    /// A board with `count` vias in the pads of `parts`.
    fn with_vias_in_pads(count: usize, parts: &[&str]) -> BoardFacts {
        let mut f = facts(vec![entry(&["C1"], "100n", "C1525")]);
        f.vias_in_pads = ViasInPads {
            count,
            parts: parts.iter().map(ToString::to_string).collect(),
            pads: parts.iter().map(|p| format!("{p}.1")).collect(),
            reach: 0.0,
        };
        f
    }

    #[test]
    fn an_order_with_vias_in_pads_stops_until_the_cost_is_accepted() {
        // Issue #1118: one board with a via in a pad, one with none.
        let carrier = with_vias_in_pads(3, &["U1", "U4"]);
        let unit = facts(vec![entry(&["C1"], "100n", "C1525")]);
        let boards = [("DevKit/carrier", &carrier), ("Unit", &unit)];
        let mut o = order(DEVKIT);
        assert!(!o.via_in_pad_accepted);
        let err = refuse_vias_in_pads(&o, &boards).unwrap_err();
        assert!(
            err.contains("  DevKit/carrier: 3 vias in pads: the board house's filled and capped option is needed (extra cost) (on U1, U4)\n")
                && err.contains("`via_in_pad = \"accepted\"` under `[order.devkit]` in netsmith.toml")
                && err.contains("`--accept-via-in-pad`")
                && !err.contains("Unit"),
            "{err}"
        );
        // A board with none, or the cost accepted, goes on.
        assert_eq!(refuse_vias_in_pads(&o, &[("Unit", &unit)]), Ok(()));
        o.via_in_pad_accepted = true;
        assert_eq!(refuse_vias_in_pads(&o, &boards), Ok(()));
        // Accepted, the summary says it under the board.
        let one = with_vias_in_pads(1, &["U1"]);
        let bom = combined_bom(&[
            (pick("DevKit/carrier", 2), &carrier),
            (pick("Unit", 1), &one),
        ]);
        let text = summary_text(
            "devkit",
            &[
                (pick("DevKit/carrier", 2), &carrier, ""),
                (pick("Unit", 1), &one, ""),
            ],
            &bom,
        );
        assert!(
            text.contains("    3 vias in pads: the board house's filled and capped option is needed (extra cost): U1, U4 (on each board)\n")
                && text.contains("    1 via in a pad: the board house's filled and capped option is needed (extra cost): U1 (on each board)\n"),
            "{text}"
        );
    }

    #[test]
    fn vias_whose_hole_touches_a_pad_are_said_in_the_summary_and_stop_no_order() {
        // Issue #1578: the order goes on, and `order.txt` says them under the board.
        let mut board = facts(vec![entry(&["C1"], "100n", "C1525")]);
        board.vias_touching_pads = ViasInPads {
            count: 2,
            parts: vec!["U1".into()],
            pads: vec!["U1.5".into(), "U1.6".into()],
            reach: 0.0,
        };
        let boards = [("Unit", &board)];
        assert_eq!(refuse_vias_in_pads(&order(DEVKIT), &boards), Ok(()));
        let bom = combined_bom(&[(pick("Unit", 1), &board)]);
        let text = summary_text("devkit", &[(pick("Unit", 1), &board, "")], &bom);
        assert!(
            text.contains(
                "    2 vias whose hole touches a pad's edge: U1 (on each board; see fab-notes.txt)\n"
            ),
            "{text}"
        );
        // The order's JSON carries them, and an older one without them still reads.
        let json = serde_json::to_value(&board).unwrap();
        assert_eq!(json["vias_touching_pads"]["count"], 2);
        let mut old = json.clone();
        old.as_object_mut().unwrap().remove("vias_touching_pads");
        let back: BoardFacts = serde_json::from_value(old).unwrap();
        assert_eq!(back.vias_touching_pads, ViasInPads::default());
        // Issue #1579: with the process's reach, the line says how near the holes come.
        board.vias_touching_pads.reach = 0.1;
        let text = summary_text("devkit", &[(pick("Unit", 1), &board, "")], &bom);
        assert!(
            text.contains(
                "    2 vias whose hole touches or comes within 0.1 mm of a pad's edge: U1 (on each board; see fab-notes.txt)\n"
            ),
            "{text}"
        );
        let json = serde_json::to_value(&board).unwrap();
        assert_eq!(json["vias_touching_pads"]["reach"], 0.1);
    }

    #[test]
    fn an_order_accepts_the_cost_of_vias_in_pads_in_the_manifest() {
        let text =
            "\n[order.devkit]\nvia_in_pad = \"accepted\"\n\n[order.devkit.boards]\nUnit = 10\n";
        let m = manifest(text).unwrap();
        assert!(m.orders[0].via_in_pad_accepted);
        // It survives a round trip, and an order that does not say it writes nothing.
        let again = Manifest::parse(&m.render()).unwrap();
        assert!(again.orders[0].via_in_pad_accepted);
        assert!(
            m.render().contains("via_in_pad = \"accepted\""),
            "{}",
            m.render()
        );
        assert!(!manifest(DEVKIT).unwrap().render().contains("via_in_pad"));
        // The one word is "accepted".
        let err = manifest(&text.replace("\"accepted\"", "\"yes\"")).unwrap_err();
        assert!(err.contains("accepted"), "{err}");
    }

    fn pick(label: &str, quantity: u32) -> Selected {
        Selected {
            label: label.into(),
            quantity,
        }
    }

    #[test]
    fn the_combined_bom_is_copies_times_parts_with_no_spares() {
        let carrier = facts(vec![entry(&["C1", "C2", "C3", "C4"], "100n", "C1525")]);
        let unit = facts(vec![
            entry(&["C1"], "100n", "C1525"),
            entry(&["R1", "R2"], "10k", "C25744"),
        ]);
        let lines = combined_bom(&[
            (pick("DevKit/carrier", 2), &carrier),
            (pick("Unit", 10), &unit),
        ]);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].lcsc, "C1525");
        assert_eq!(lines[0].quantity, 2 * 4 + 10, "{lines:?}");
        assert_eq!(
            lines[0].used_on,
            [
                ("DevKit/carrier".to_string(), 2, 4),
                ("Unit".to_string(), 10, 1)
            ]
        );
        assert_eq!(lines[1].lcsc, "C25744");
        assert_eq!(lines[1].quantity, 20);
        assert_eq!(
            bom_csv(&lines),
            "Comment,Footprint,LCSC Part #,Quantity,Used on\n100n,C_0402_1005Metric,C1525,18,2 x 4 DevKit/carrier; 10 x 1 Unit\n10k,C_0402_1005Metric,C25744,20,10 x 2 Unit\n"
        );
    }

    #[test]
    fn the_summary_names_the_solder_mask_colour_the_board_states_and_says_nothing_otherwise() {
        // Issue #771: the order form has to match the colour, so the line says it.
        let mut black = facts(vec![entry(&["C1"], "100n", "C1525")]);
        black.mask_colour = Some("Black".into());
        let plain = facts(vec![entry(&["C1"], "100n", "C1525")]);
        let bom = combined_bom(&[(pick("Dark", 1), &black), (pick("Plain", 1), &plain)]);
        let text = summary_text(
            "colours",
            &[
                (pick("Dark", 1), &black, ""),
                (pick("Plain", 1), &plain, ""),
            ],
            &bom,
        );
        assert!(
            text.contains("Dark x1: 2 layers, 50 x 40.5 mm, 1.6 mm thick, finish HASL lead-free, solder mask Black\n"),
            "{text}"
        );
        assert!(
            text.contains(
                "Plain x1: 2 layers, 50 x 40.5 mm, 1.6 mm thick, finish HASL lead-free\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn the_summary_lists_each_board_the_bom_the_notes_and_the_unverified_total() {
        let carrier = facts(vec![entry(&["C1", "C2"], "100n", "C1525")]);
        let unit = facts(vec![entry(&["C1"], "100n", "C1525")]);
        let boards_made = [
            (
                pick("DevKit/carrier", 2),
                &carrier,
                "fab-notes for carrier\nhand-solder: J1, J2\nrotation unverified: D1\n",
            ),
            (
                pick("Unit", 10),
                &unit,
                "fab-notes for Unit\nprocess: JLCPCB TwoLayer\n",
            ),
        ];
        let bom = combined_bom(&[
            (pick("DevKit/carrier", 2), &carrier),
            (pick("Unit", 10), &unit),
        ]);
        let text = summary_text("devkit", &boards_made, &bom);
        for expected in [
            "order devkit: 2 board designs, 12 boards in all",
            "DevKit/carrier x2: 2 layers, 50 x 40.5 mm, 1.6 mm thick, finish HASL lead-free",
            "assembled by the board house: 2 parts on 1 BOM line",
            "hand-solder: J1, J2 (2 parts on each board, 4 in all)",
            "C1525          14  100n C_0402_1005Metric (2 x 2 DevKit/carrier; 10 x 1 Unit)",
            "before you order\n  DevKit/carrier\n    hand-solder: J1, J2\n    rotation unverified: D1\n  Unit\n    process: JLCPCB TwoLayer\n",
            "unverified items: 2 (part rotations and sides to check",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in\n{text}");
        }
        assert!(!text.contains("fab-notes for"), "{text}");
    }

    /// Invented quotes: C1525 breaks at 1, 10 and 100; C25744 from 100 only; C77 is in
    /// another currency; nothing lists C99.
    fn quotes() -> Supply {
        let text = "lcsc,mpn,channel,stock,price_breaks,currency,date\n\
             C1525,,jlcpcb-assembly,5000,1:0.0100 10:0.0080 100:0.0050,USD,2026-10-31\n\
             C25744,,jlcpcb-assembly,5000,100:0.0200,USD,2026-10-31\n\
             C77,,jlcpcb-assembly,5000,1:0.5,EUR,2026-10-31\n";
        Supply::none().with_provider(Box::new(
            netsmith_pipeline::supply::FileProvider::parse("quotes.csv", text).unwrap(),
        ))
    }

    fn unit_of(line: &BomLine) -> (f64, Option<u32>) {
        match line.price.as_ref().expect("priced") {
            Price::Quoted { unit_usd, from, .. } => (*unit_usd, *from),
            Price::Unknown(why) => panic!("no price: {why}"),
        }
    }

    #[test]
    fn a_line_is_priced_at_the_break_the_whole_order_reaches_and_not_one_boards() {
        // 4 on each carrier x 2 and 1 on each of 10 units: 4 on one board (the first break), 18 in
        // the order (the second).
        let carrier = facts(vec![entry(&["C1", "C2", "C3", "C4"], "100n", "C1525")]);
        let unit = facts(vec![entry(&["C1"], "100n", "C1525")]);
        let mut bom = combined_bom(&[
            (pick("DevKit/carrier", 2), &carrier),
            (pick("Unit", 10), &unit),
        ]);
        assert_eq!(bom[0].quantity, 18);
        price_bom(&mut bom, &quotes());
        assert_eq!(unit_of(&bom[0]), (0.0080, None));
        // A bigger order reaches the third break: 4 x 25 + 10.
        let mut bom = combined_bom(&[
            (pick("DevKit/carrier", 25), &carrier),
            (pick("Unit", 10), &unit),
        ]);
        price_bom(&mut bom, &quotes());
        assert_eq!(bom[0].quantity, 110);
        assert_eq!(unit_of(&bom[0]), (0.0050, None));
        // One board alone stays at the first break.
        let mut bom = combined_bom(&[(pick("DevKit/carrier", 1), &carrier)]);
        price_bom(&mut bom, &quotes());
        assert_eq!(unit_of(&bom[0]), (0.0100, None));
    }

    #[test]
    fn a_panel_counts_all_its_cells_and_its_quantity_counts_panels() {
        // The facts of a panel hold the parts of the whole panel: 6 cells x 2 parts = 12 on one
        // panel, so 2 panels need 24 pieces, the second break.
        let mut panel = facts(vec![entry(
            &[
                "C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9", "C10", "C11", "C12",
            ],
            "100n",
            "C1525",
        )]);
        panel.panel = Some(PanelFacts {
            board: "Unit".into(),
            columns: 3,
            rows: 2,
            cell_width_mm: 20.0,
            cell_height_mm: 10.0,
            rail_mm: 5.0,
        });
        let mut bom = combined_bom(&[(pick("UnitPanel", 2), &panel)]);
        price_bom(&mut bom, &quotes());
        assert_eq!(bom[0].quantity, 24);
        assert_eq!(unit_of(&bom[0]), (0.0080, None));
    }

    #[test]
    fn below_the_first_break_the_first_breaks_price_is_marked_from_n_pieces() {
        let unit = facts(vec![entry(&["C1", "C2"], "10k", "C25744")]);
        let mut bom = combined_bom(&[(pick("Unit", 3), &unit)]);
        price_bom(&mut bom, &quotes());
        assert_eq!(unit_of(&bom[0]), (0.0200, Some(100)));
        let text = summary_text("d", &[(pick("Unit", 3), &unit, "")], &bom);
        assert!(
            text.contains("6 x 0.0200 = 0.12 USD  (file, JLCPCB assembly stock, read 2026-10-31; the price is for 100 pieces or more)"),
            "{text}"
        );
    }

    #[test]
    fn a_part_with_no_quote_is_unknown_and_left_out_of_the_total() {
        let unit = facts(vec![
            entry(&["C1"], "100n", "C1525"),
            entry(&["C2"], "1u", "C99"),
            entry(&["C3"], "2u", "C77"),
        ]);
        let mut bom = combined_bom(&[(pick("Unit", 20), &unit)]);
        price_bom(&mut bom, &quotes());
        let text = summary_text("d", &[(pick("Unit", 20), &unit, "")], &bom);
        for expected in [
            "prices (each line at the quantity of the whole order",
            "C1525          20 x 0.0080 = 0.16 USD  (file, JLCPCB assembly stock, read 2026-10-31)",
            "C77            20  no known price: file answered in EUR, and only US dollars are shown",
            "C99            20  no known price: file does not list the part",
            "total 0.16 USD for 1 priced line; 2 lines left out with no known price",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in\n{text}");
        }
    }

    #[test]
    fn with_no_provider_the_summary_says_nothing_of_price() {
        let unit = facts(vec![entry(&["C1"], "100n", "C1525")]);
        let mut bom = combined_bom(&[(pick("Unit", 20), &unit)]);
        price_bom(&mut bom, &Supply::none());
        assert_eq!(bom[0].price, None);
        let text = summary_text("d", &[(pick("Unit", 20), &unit, "")], &bom);
        assert!(!text.contains("prices"), "{text}");
    }

    #[test]
    fn the_listing_names_each_order_and_says_what_to_write_when_there_is_none() {
        let o = order(DEVKIT);
        assert_eq!(
            list(std::slice::from_ref(&o)),
            "orders in netsmith.toml:\n  devkit: DevKit/carrier x2, Unit x10\n"
        );
        assert!(list(&[]).contains("[order.devkit.boards]"));
    }
}
