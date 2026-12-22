//! A part's tables: pin tables (pages 07 and 07b), order codes (pages 07 and 08), offers
//! (page 07b), the DC statement (pages 07 and 14) and the support section (page 06).
//!
//! The statement dispatch (`stmt.rs`) calls these with the cursor at their word (`pins`,
//! `order`, ...), not taken. Each returns the statement's [`StmtKind`] (`StmtKind::Error` when
//! it did not parse) and leaves the cursor at the statement's end: a newline, `;`, the block's
//! `}`, or the end. A table whose header parsed keeps the rows that parsed (and an offer the
//! lines that parsed): a bad row is reported and skipped to its end, and the next is read.
//!
//! ```text
//! pins     := "pins" text* "{" pin_row (sep pin_row)* "}"
//! pin_row  := path kind text text+ (pin_fact | "in" pool ("," pool)*)*
//! pool     := Name [text]
//! order    := "order" "(" path ("," path)* ")" ("{" order_row (sep order_row)* "}" | "from" text)
//! order_row:= cell* "source" text (supplier text [class])*
//! offer    := "offer" "." name ":" type [block] ("on" Name | "{" line (sep line)* "}")
//! line     := path "on" path ("," path)*
//! dc       := "dc" element "(" name ":" expr ("," name ":" expr)* [","] ")"
//! support  := "support" block
//! ```
//!
//! What the core offers:
//!
//! - `self.cell()`, one cell of a row, where cells are separated by spaces (`3.3V +/- 2%`,
//!   `..250mV`, `1uA..5uA`, `"SOT-23-5"`, `false`); `self.peek().space_before` tells whether a
//!   space comes before the current token;
//! - `self.pin_fact()`, one of `may_float`, `must_join`, `abs_min V`, `abs_max V`,
//!   `from .pin`, if it is next (a `Pin` type reads them too);
//! - `self.path()`, a path; it does not continue across a space before a `.`;
//! - `self.text()`, a text literal; `self.block()`, a block of statements; `self.ty()`, a type
//!   (it stops at `on`); `self.expr()`;
//! - `self.ident()`, `self.eat_word(w)`, `self.at_word(w)`, `self.expect(kind, what)`,
//!   `self.skip_statement()`, `self.skip_to(closer)`, `self.skip_newlines()`.

use super::Parser;
use crate::ast::{
    Dc, DcOperand, Ident, Offer, OfferLine, OfferPlacement, Order, OrderBody, OrderRow, Path,
    PinKind, PinRow, PinTable, PoolEntry, StmtKind, SupplierCode, Support, TypeKind,
};
use crate::token::TokenKind;

/// The elements of the DC statement (page 07, section 2).
pub(crate) const DC_ELEMENTS: &[&str] = &[
    "resistor",
    "diode",
    "nmos",
    "pmos",
    "linear_regulator",
    "switching_regulator",
    "source",
    "load_switch",
    "open",
];

/// The suppliers whose codes a row may give after its source (page 08, 4.5).
pub(crate) const SUPPLIERS: &[&str] = &["lcsc", "digikey", "mouser"];

/// The classes a supplier sorts its parts into (page 08, 4.5).
pub(crate) const SUPPLIER_CLASSES: &[&str] = &["basic", "preferred", "extended"];

const PIN_KINDS: &str =
    "power, input, output, bidirectional, tri_state, open_drain, passive or no_connect";

impl Parser<'_> {
    // -----------------------------------------------------------------------------------------
    // Pin tables
    // -----------------------------------------------------------------------------------------

    /// `pins "PKG" "PKG2" { .path kind "NAME" "pad" ... words }`. At `pins`.
    pub(crate) fn pins_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let mut packages = Vec::new();
        while let Some(package) = self.text() {
            packages.push(package);
        }
        if !self.at(&TokenKind::LBrace) {
            self.expected("a package (`\"SOT-23-5\"`) or `{` and the pin table's rows");
            self.skip_statement();
            return StmtKind::Error;
        }
        let rows = self.rows(Self::pin_row);
        StmtKind::Pins(PinTable {
            packages,
            rows,
            span: self.span_from(start),
        })
    }

    /// `{ row; row }`: the rows of a table, one per line (or between `;`). A row that reports
    /// an error is skipped to its end and left out. At the `{`.
    fn rows<T>(&mut self, mut row: impl FnMut(&mut Self) -> Option<T>) -> Vec<T> {
        let open = self.bump().span;
        let mut rows = Vec::new();
        loop {
            self.skip_separators();
            if self.eat(&TokenKind::RBrace).is_some() {
                break;
            }
            if self.at(&TokenKind::Eof) {
                self.error(open, "this `{` is not closed");
                break;
            }
            let before = self.diags.len();
            let parsed = row(self);
            if self.diags.len() > before {
                self.skip_statement();
                continue;
            }
            if let Some(parsed) = parsed {
                rows.push(parsed);
            }
            self.end_of_statement();
        }
        rows
    }

    /// `.vout.pos power "OUT" "5" abs_max 6V from .vin.neg in App, Analog "AIN0"`
    fn pin_row(&mut self) -> Option<PinRow> {
        let start = self.here();
        let pin = self.member_path("the pin's path (`.en`) to begin the row")?;
        let (kind, kind_span) = match self.kind() {
            TokenKind::Ident(word) => match PinKind::from_word(word) {
                Some(kind) => (kind, self.bump().span),
                None => {
                    let word = word.clone();
                    self.error_here(format!("`{word}` is not a pin kind; a pin is {PIN_KINDS}"));
                    return None;
                }
            },
            _ => {
                self.expected(&format!("the pin's kind ({PIN_KINDS})"));
                return None;
            }
        };
        let Some(name) = self.text() else {
            self.expected("the name the datasheet prints for the pin (`\"EN\"`)");
            return None;
        };
        let mut pads = Vec::new();
        while let Some(pad) = self.text() {
            pads.push(pad);
        }
        if pads.is_empty() {
            self.expected("the pin's pads after its name (`.en input \"EN\" \"3\"`)");
            return None;
        }
        let mut facts = Vec::new();
        let mut pools: Vec<PoolEntry> = Vec::new();
        while !self.at_stmt_end() {
            let before = self.diags.len();
            if let Some(fact) = self.pin_fact() {
                facts.push(fact);
                if self.diags.len() > before {
                    return None;
                }
                continue;
            }
            if self.diags.len() > before {
                return None;
            }
            if let Some(span) = self.eat_word("in") {
                if !pools.is_empty() {
                    self.error(
                        span,
                        "a pin's pools follow one `in`: `in App, Analog \"AIN0\"`",
                    );
                    return None;
                }
                pools = self.pools()?;
                continue;
            }
            self.bad_pin_word();
            return None;
        }
        Some(PinRow {
            pin,
            kind,
            kind_span,
            name,
            pads,
            facts,
            pools,
            span: self.span_from(start),
        })
    }

    /// `App, Analog "AIN0"`, after `in`.
    fn pools(&mut self) -> Option<Vec<PoolEntry>> {
        let mut pools = Vec::new();
        loop {
            let start = self.here();
            let pool = self.expect_ident("a pool's name (`in App`)")?;
            let name = self.text();
            pools.push(PoolEntry {
                pool,
                name,
                span: self.span_from(start),
            });
            if self.eat(&TokenKind::Comma).is_none() {
                return Some(pools);
            }
        }
    }

    /// Reports a word of a pin row after its pads that is none of the row's words.
    fn bad_pin_word(&mut self) {
        let message = match self.kind() {
            TokenKind::Ident(w) if w == "optional" => {
                "write `may_float`: `optional` is for values (page 04)".to_string()
            }
            TokenKind::Ident(w) if w == "required" => "write `must_join`".to_string(),
            TokenKind::Ident(w) if w == "fn" => {
                "a pin's functions are the pools it is in: `in App, Analog \"AIN0\"`".to_string()
            }
            TokenKind::Text(_) => {
                "a pin's pads come right after its name, before the words of the row".to_string()
            }
            TokenKind::Error => return,
            other => format!(
                "expected the end of the row, or one of may_float, must_join, abs_min, abs_max, from or in, found {}",
                other.describe()
            ),
        };
        self.error_here(message);
    }

    /// A path that begins with a dot, a member of the part: `.en`, `.vin.pos`. Reports
    /// "expected `what`" when the current token begins none.
    fn member_path(&mut self, what: &str) -> Option<Path> {
        if !self.at(&TokenKind::Dot) {
            self.expected(what);
            return None;
        }
        let path = self.path();
        if path.is_none() {
            self.expected(what);
        }
        path
    }

    // -----------------------------------------------------------------------------------------
    // Order codes
    // -----------------------------------------------------------------------------------------

    /// `order (.mpn, ...) { rows }` or `order (.mpn, ...) from "name"`. At `order`.
    pub(crate) fn order_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let Some(open) = self.expect(
            &TokenKind::LParen,
            "`(` and the members the rows give (`order (.mpn, .package)`)",
        ) else {
            self.skip_statement();
            return StmtKind::Error;
        };
        let mut columns = Vec::new();
        loop {
            if let Some(close) = self.eat(&TokenKind::RParen) {
                if columns.is_empty() {
                    self.error(
                        open.to(close),
                        "an order table names the members its rows give: `order (.mpn, .package)`",
                    );
                    self.skip_statement();
                    return StmtKind::Error;
                }
                break;
            }
            let Some(column) = self.member_path("a member of the part (`.mpn`) as a column") else {
                self.skip_statement();
                return StmtKind::Error;
            };
            columns.push(column);
            if self.eat(&TokenKind::Comma).is_none() {
                if self.expect(&TokenKind::RParen, "`,` or `)`").is_none() {
                    self.skip_statement();
                    return StmtKind::Error;
                }
                break;
            }
        }
        let body = if let Some(from) = self.eat_word("from") {
            match self.text() {
                Some(name) => OrderBody::From(name),
                None => {
                    if self.at_stmt_end() {
                        self.error(from, "`from` names a catalog file: `from \"resistor\"`");
                    } else {
                        self.expected("the name of a catalog file (`from \"resistor\"`)");
                    }
                    self.skip_statement();
                    return StmtKind::Error;
                }
            }
        } else if self.at(&TokenKind::LBrace) {
            OrderBody::Rows(self.rows(Self::order_row))
        } else {
            self.expected("`{` and the rows, or `from` and a catalog file (`from \"resistor\"`)");
            self.skip_statement();
            return StmtKind::Error;
        };
        StmtKind::Order(Order {
            columns,
            body,
            span: self.span_from(start),
        })
    }

    /// Whether the cursor is at a supplier's code: `lcsc "C25804"`.
    fn at_supplier(&self) -> bool {
        matches!(self.kind(), TokenKind::Ident(w) if SUPPLIERS.contains(&w.as_str()))
            && matches!(self.nth_kind(1), TokenKind::Text(_))
    }

    /// `"LDO9-33-SOT" "SOT-23-5" 3.3V +/- 2%  source "..." lcsc "C25804" basic`
    fn order_row(&mut self) -> Option<OrderRow> {
        let start = self.here();
        let mut cells = Vec::new();
        while !self.at_stmt_end() && !self.at_word("source") && !self.at_supplier() {
            let before = self.diags.len();
            cells.push(self.cell());
            if self.diags.len() > before {
                return None;
            }
        }
        let mut source = None;
        if let Some(word) = self.eat_word("source") {
            match self.text() {
                Some(text) => source = Some(text),
                None => {
                    if self.at_stmt_end() {
                        self.error(
                            word,
                            "`source` names where the row was read: `source \"Acme LDO9 datasheet rev. C, p.3\"`",
                        );
                    } else {
                        self.expected("the row's source as text (`source \"... p.3\"`)");
                    }
                    return None;
                }
            }
        }
        let mut suppliers = Vec::new();
        while !self.at_stmt_end() {
            suppliers.push(self.supplier_code()?);
        }
        if source.is_none() {
            self.error(self.span_from(start), "every order code states its source");
            return None;
        }
        Some(OrderRow {
            cells,
            source,
            suppliers,
            span: self.span_from(start),
        })
    }

    /// `lcsc "C25804" basic`, after a row's source.
    fn supplier_code(&mut self) -> Option<SupplierCode> {
        let start = self.here();
        let supplier = match self.kind() {
            TokenKind::Ident(w) if w == "source" => {
                self.error_here("a row states one source; put every reference in its text");
                return None;
            }
            TokenKind::Ident(w) if SUPPLIERS.contains(&w.as_str()) => {
                self.ident().expect("at an identifier")
            }
            TokenKind::Ident(w) => {
                let w = w.clone();
                self.error_here(format!(
                    "`{w}` is not a supplier; a row's supplier codes are lcsc, digikey or mouser: `lcsc \"C25804\" basic`"
                ));
                return None;
            }
            _ => {
                self.expected("the end of the row, or a supplier's code (`lcsc \"C25804\"`)");
                return None;
            }
        };
        let Some(code) = self.text() else {
            self.expected(&format!(
                "the part's number at {} as text (`{} \"C25804\"`)",
                supplier.name, supplier.name
            ));
            return None;
        };
        let class = match self.kind() {
            TokenKind::Ident(w) if !self.at_supplier() && w != "source" => {
                if !SUPPLIER_CLASSES.contains(&w.as_str()) {
                    let w = w.clone();
                    self.error_here(format!(
                        "`{w}` is not a supplier's class; it is basic, preferred or extended"
                    ));
                    return None;
                }
                self.ident()
            }
            _ => None,
        };
        Some(SupplierCode {
            supplier,
            code,
            class,
            span: self.span_from(start),
        })
    }

    // -----------------------------------------------------------------------------------------
    // Offers
    // -----------------------------------------------------------------------------------------

    /// `offer .name: Type { ... } on Pool`, or with a block of `.line on .pin, ...`. At
    /// `offer`.
    pub(crate) fn offer_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        if !self.at(&TokenKind::Dot) || !matches!(self.nth_kind(1), TokenKind::Ident(_)) {
            self.expected("the offer's name (`offer .uart0: Uart on App`)");
            self.skip_statement();
            return StmtKind::Error;
        }
        self.bump();
        let name = self.ident().expect("checked above");
        if self
            .expect(&TokenKind::Colon, "`:` and the offered type")
            .is_none()
        {
            self.skip_statement();
            return StmtKind::Error;
        }
        let saved = self.decl_name.replace(name.name.clone());
        let ty = self.ty();
        self.decl_name = saved;
        if matches!(ty.kind, TypeKind::Error) {
            self.skip_statement();
            return StmtKind::Error;
        }
        let mut block = None;
        if self.at(&TokenKind::LBrace) && !self.at_lines_block() {
            block = Some(self.block());
        }
        let placement = if self.eat_word("on").is_some() {
            match self.expect_ident("the pool the offer's lines go on (`on App`)") {
                Some(pool) => OfferPlacement::Pool(pool),
                None => {
                    self.skip_statement();
                    return StmtKind::Error;
                }
            }
        } else if self.at(&TokenKind::LBrace) {
            OfferPlacement::Lines(self.rows(Self::offer_line))
        } else {
            if !self.at(&TokenKind::Error) {
                let found = self.kind().describe();
                self.error_here(format!(
                    "an offer says where its lines go: `on App`, or a block of `.line on .pin, ...`; found {found}"
                ));
            }
            self.skip_statement();
            return StmtKind::Error;
        };
        StmtKind::Offer(Offer {
            name,
            ty,
            block,
            placement,
            span: self.span_from(start),
        })
    }

    /// Whether the `{` at the cursor opens a block of lines (`{ .sclk on .pa5 }`) rather
    /// than the offered instance's statements: its first entry is a path and `on` (or a kind
    /// and `on`, which is an error the lines report).
    fn at_lines_block(&mut self) -> bool {
        let saved = self.save();
        self.bump();
        self.skip_separators();
        let lines = self.at(&TokenKind::Dot)
            && self.path().is_some()
            && (self.at_word("on")
                || (matches!(self.kind(), TokenKind::Ident(w) if PinKind::from_word(w).is_some())
                    && self.nth_kind(1).is_word("on")));
        self.restore(saved);
        lines
    }

    /// `.sclk on .pa5, .pb3`
    fn offer_line(&mut self) -> Option<OfferLine> {
        let start = self.here();
        let line = self.member_path("a line of the offer and its pins (`.sclk on .pa5`)")?;
        if let TokenKind::Ident(w) = self.kind()
            && PinKind::from_word(w).is_some()
        {
            let w = w.clone();
            self.error_here(format!("a line's kind is the interface's; drop '{w}'"));
            return None;
        }
        if self.eat_word("on").is_none() {
            self.expected("`on` and the pins the line may go on (`.sclk on .pa5, .pb3`)");
            return None;
        }
        let mut pins = Vec::new();
        loop {
            pins.push(self.member_path("a pin of the part (`.pa5`)")?);
            if self.eat(&TokenKind::Comma).is_none() {
                break;
            }
        }
        Some(OfferLine {
            line,
            pins,
            span: self.span_from(start),
        })
    }

    // -----------------------------------------------------------------------------------------
    // The DC statement
    // -----------------------------------------------------------------------------------------

    /// `dc element(operand: .member, ...)`. At `dc`.
    pub(crate) fn dc_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        let Some(element) = self.expect_ident("the DC element (`dc resistor(...)`)") else {
            self.skip_statement();
            return StmtKind::Error;
        };
        if !DC_ELEMENTS.contains(&element.name.as_str()) {
            self.error(
                element.span,
                format!(
                    "`{}` is not a DC element; the elements are resistor, diode, nmos, pmos, linear_regulator, switching_regulator, source, load_switch and open",
                    element.name
                ),
            );
        }
        if self
            .expect(
                &TokenKind::LParen,
                "`(` and the element's operands (`dc resistor(from: .a, to: .b, ...)`)",
            )
            .is_none()
        {
            self.skip_statement();
            return StmtKind::Error;
        }
        let mut operands: Vec<DcOperand> = Vec::new();
        loop {
            if self.eat(&TokenKind::RParen).is_some() {
                break;
            }
            let Some(op) = self.dc_operand() else {
                self.skip_to(&TokenKind::RParen);
                break;
            };
            if let Some(first) = operands.iter().find(|o| o.name.name == op.name.name) {
                let line = self.line_of(first.span.start);
                self.error(
                    op.name.span,
                    format!(
                        "the operand `{}` is given twice (first on line {line}); give each operand once",
                        op.name.name
                    ),
                );
            } else {
                operands.push(op);
            }
            if self.eat(&TokenKind::Comma).is_none() {
                if self.expect(&TokenKind::RParen, "`,` or `)`").is_none() {
                    self.skip_to(&TokenKind::RParen);
                }
                break;
            }
        }
        StmtKind::Dc(Dc {
            element,
            operands,
            span: self.span_from(start),
        })
    }

    /// `input: .vin`
    fn dc_operand(&mut self) -> Option<DcOperand> {
        let start = self.here();
        let name: Ident = match self.kind() {
            TokenKind::Ident(_) => self.ident().expect("at an identifier"),
            TokenKind::Dot => {
                self.error_here(
                    "a DC operand is given by name: `input: .vin` (page 07 lists each element's)",
                );
                return None;
            }
            _ => {
                self.expected("an operand's name (`input: .vin`)");
                return None;
            }
        };
        if !self.at(&TokenKind::Colon) {
            self.error(
                name.span,
                format!("a DC operand is given by name: `{}: .member`", name.name),
            );
            return None;
        }
        self.bump();
        let before = self.diags.len();
        let value = self.expr();
        if self.diags.len() > before {
            return None;
        }
        Some(DcOperand {
            name,
            value,
            span: self.span_from(start),
        })
    }

    // -----------------------------------------------------------------------------------------
    // The support section
    // -----------------------------------------------------------------------------------------

    /// `support { ... }`. At `support`.
    pub(crate) fn support_stmt(&mut self) -> StmtKind {
        let start = self.bump().span;
        if !self.at(&TokenKind::LBrace) {
            self.expected("`{` and the parts of the support section");
            self.skip_statement();
            return StmtKind::Error;
        }
        let body = self.block();
        StmtKind::Support(Support {
            body,
            span: self.span_from(start),
        })
    }
}
