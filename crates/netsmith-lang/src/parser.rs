//! Recursive-descent parser of a physical file. Statements end at a newline or `;`. Newlines
//! are ignored inside parentheses and after an infix operator, so long expressions can wrap.
//!
//! The parser never looks at whitespace: the lexer already decided which dots are
//! member access and which start a name.

use crate::ast::*;
use crate::error::{ParseError, Span};
use crate::lexer::{Tok, Token, lex};

pub fn parse(src: &str) -> Result<File, ParseError> {
    Parser {
        toks: lex(src)?,
        pos: 0,
        depth: 0,
        last_end: 0,
    }
    .file()
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
    /// Open parentheses; newlines are not significant while this is above zero.
    depth: usize,
    last_end: usize,
}

type Res<T> = Result<T, ParseError>;

/// `///` lines collected before an item, with the span of the first for errors.
struct Docs {
    lines: Vec<String>,
    first: Option<Span>,
}

impl Docs {
    fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

impl Parser {
    fn peek(&mut self) -> &Token {
        if self.depth > 0 {
            while self.toks[self.pos].tok == Tok::Newline {
                self.pos += 1;
            }
        }
        &self.toks[self.pos]
    }

    fn bump(&mut self) -> Token {
        self.peek();
        let t = self.toks[self.pos].clone();
        if t.tok != Tok::Eof {
            self.pos += 1;
        }
        self.last_end = t.span.end;
        t
    }

    fn at(&mut self, tok: &Tok) -> bool {
        &self.peek().tok == tok
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        let found = self.at(tok);
        if found {
            self.bump();
        }
        found
    }

    fn expect(&mut self, tok: &Tok, what: &str) -> Res<Token> {
        if self.at(tok) {
            Ok(self.bump())
        } else {
            Err(unexpected(self.peek(), what))
        }
    }

    fn skip_newlines(&mut self) {
        while self.peek().tok == Tok::Newline {
            self.pos += 1;
        }
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek().tok, Tok::Newline | Tok::Semi) {
            self.pos += 1;
        }
    }

    fn end_statement(&mut self, in_block: bool) -> Res<()> {
        match self.peek().tok {
            Tok::Newline | Tok::Semi => {
                self.bump();
                Ok(())
            }
            Tok::Eof => Ok(()),
            Tok::RBrace if in_block => Ok(()),
            _ => Err(unexpected(self.peek(), "end of line or `;`")),
        }
    }

    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.last_end)
    }

    fn ident(&mut self, what: &str) -> Res<Ident> {
        let t = self.peek().clone();
        match t.tok {
            Tok::Ident(name) => {
                self.bump();
                Ok(Ident {
                    name,
                    quoted: false,
                    span: t.span,
                })
            }
            Tok::QuotedIdent(name) => {
                self.bump();
                Ok(Ident {
                    name,
                    quoted: true,
                    span: t.span,
                })
            }
            _ => Err(unexpected(&t, what)),
        }
    }

    /// Consecutive `//!` lines.
    fn inner_docs(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            self.skip_separators();
            match self.peek().tok.clone() {
                Tok::DocInner(text) => {
                    self.bump();
                    lines.push(text);
                }
                _ => return lines,
            }
        }
    }

    /// Consecutive `///` lines.
    fn outer_docs(&mut self) -> Docs {
        let mut docs = Docs {
            lines: Vec::new(),
            first: None,
        };
        loop {
            self.skip_separators();
            let t = self.peek().clone();
            match t.tok {
                Tok::DocOuter(text) => {
                    self.bump();
                    docs.first.get_or_insert(t.span);
                    docs.lines.push(text);
                }
                _ => return docs,
            }
        }
    }

    fn misplaced_inner_doc(&mut self) -> Option<ParseError> {
        let t = self.peek().clone();
        matches!(t.tok, Tok::DocInner(_)).then(|| {
            ParseError::new(
                t.span,
                "inner doc comments (`//!`) belong at the very start of a file or definition",
            )
        })
    }

    fn file(mut self) -> Res<File> {
        let mut file = File {
            inner_docs: self.inner_docs(),
            imports: Vec::new(),
            definitions: Vec::new(),
            physicals: Vec::new(),
        };
        loop {
            self.skip_separators();
            if let Some(e) = self.misplaced_inner_doc() {
                return Err(e);
            }
            let docs = self.outer_docs();
            let t = self.peek().clone();
            match &t.tok {
                Tok::Eof if docs.is_empty() => return Ok(file),
                Tok::Ident(k) if k == "import" && docs.is_empty() => {
                    file.imports.push(self.import()?)
                }
                Tok::Ident(k) if DefKind::from_keyword(k).is_some() => {
                    file.definitions.push(self.definition(docs)?)
                }
                Tok::Ident(k)
                    if k == "physical"
                        && matches!(self.peek_second(), Tok::Ident(w) if w == "for") =>
                {
                    file.physicals.push(self.physical(docs)?)
                }
                // Docs only get the blame when the next thing really is not a definition.
                Tok::Eof | Tok::Ident(_) if !docs.is_empty() && is_import_or_end(&t.tok) => {
                    return Err(ParseError::new(
                        docs.first.expect("docs is not empty"),
                        "this doc comment is not followed by a definition",
                    ));
                }
                _ => {
                    return Err(unexpected(&t, "`import`, `enclosure` or `physical for`"));
                }
            }
            self.end_statement(false)?;
        }
    }

    /// `enclosure Name { ... }`.
    fn definition(&mut self, docs: Docs) -> Res<Definition> {
        let keyword = self.bump();
        let Tok::Ident(word) = &keyword.tok else {
            unreachable!("caller checked the keyword")
        };
        let kind = DefKind::from_keyword(word).expect("caller checked the keyword");
        let name = self.ident(&format!("a name for the {word}"))?;
        let open = self.expect(&Tok::LBrace, &format!("`{{` after the {word} name"))?;
        let inner_docs = self.inner_docs();
        let items = self.block(open.span)?;
        Ok(Definition {
            docs: docs.lines,
            inner_docs,
            kind,
            name,
            items,
            span: self.span_from(keyword.span.start),
        })
    }

    fn import(&mut self) -> Res<Import> {
        let start = self.bump().span.start;
        let mut path = vec![self.ident("a module name after `import`")?];
        let mut names = None;
        while self.eat(&Tok::ColonColon) {
            if self.eat(&Tok::LBrace) {
                names = Some(self.name_list()?);
                break;
            }
            path.push(self.ident("a name after `::`")?);
        }
        Ok(Import {
            path,
            names,
            span: self.span_from(start),
        })
    }

    fn name_list(&mut self) -> Res<Vec<Ident>> {
        let mut names = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(&Tok::RBrace) {
                return Ok(names);
            }
            names.push(self.ident("a name to import")?);
            self.skip_newlines();
            if !self.eat(&Tok::Comma) {
                self.expect(&Tok::RBrace, "`,` or `}`")?;
                return Ok(names);
            }
        }
    }

    /// `physical for Board { ... }`.
    fn physical(&mut self, docs: Docs) -> Res<Physical> {
        let keyword = self.bump();
        self.bump(); // `for`
        let board = self.ident("the name of the board after `physical for`")?;
        let open = self.expect(&Tok::LBrace, "`{` after the board name")?;
        let inner_docs = self.inner_docs();
        let items = self.block(open.span)?;
        Ok(Physical {
            docs: docs.lines,
            inner_docs,
            board,
            items,
            span: self.span_from(keyword.span.start),
        })
    }

    /// Items up to and including the closing `}`.
    fn block(&mut self, open: Span) -> Res<Vec<Item>> {
        let mut items = Vec::new();
        loop {
            self.skip_separators();
            if let Some(e) = self.misplaced_inner_doc() {
                return Err(e);
            }
            let docs = self.outer_docs();
            match self.peek().tok {
                Tok::RBrace | Tok::Eof if !docs.is_empty() => {
                    return Err(ParseError::new(
                        docs.first.expect("docs is not empty"),
                        "this doc comment is not followed by a declaration",
                    ));
                }
                Tok::RBrace => {
                    self.bump();
                    return Ok(items);
                }
                Tok::Eof => return Err(ParseError::new(open, "this `{` is never closed")),
                _ => {}
            }
            items.push(self.item(docs)?);
            self.end_statement(true)?;
        }
    }

    /// The token after the next one, without consuming anything.
    fn peek_second(&self) -> &Tok {
        &self.toks[(self.pos + 1).min(self.toks.len() - 1)].tok
    }

    fn item(&mut self, docs: Docs) -> Res<Item> {
        let start = self.peek().span.start;
        let doc_span = docs.first;
        let docs = docs.lines;
        let only_decls = |item: Item| -> Res<Item> {
            match (doc_span, &item) {
                (Some(at), item) if !matches!(item, Item::Decl(_)) => Err(ParseError::new(
                    at,
                    "doc comments can only be attached to declarations",
                )),
                _ => Ok(item),
            }
        };

        // `row`, `anchor`, `soft margin`, `keep`, `polygon` and `case` are keywords at the start
        // of a statement.
        if let Tok::Ident(word) = self.peek().tok.clone() {
            match word.as_str() {
                "row" if matches!(self.peek_second(), Tok::LeadingDot) => {
                    return only_decls(self.row(start)?);
                }
                "anchor" if matches!(self.peek_second(), Tok::LeadingDot) => {
                    return only_decls(self.anchor(start)?);
                }
                "soft" if matches!(self.peek_second(), Tok::Ident(w) if w == "margin") => {
                    return only_decls(self.soft_margin(start)?);
                }
                "keep"
                    if matches!(
                        self.peek_second(),
                        Tok::Number(_) | Tok::LParen | Tok::Minus
                    ) =>
                {
                    return only_decls(self.keep_apart(start)?);
                }
                "polygon" if matches!(self.peek_second(), Tok::LParen) => {
                    return only_decls(self.polygon(start)?);
                }
                "case" if matches!(self.peek_second(), Tok::Ident(_)) => {
                    self.bump();
                    let name = self.ident("the name of an enclosure after `case`")?;
                    return only_decls(Item::CaseOf(CaseOf {
                        name,
                        span: self.span_from(start),
                    }));
                }
                "case" if matches!(self.peek_second(), Tok::LBrace) => {
                    self.bump();
                    let open = self.bump();
                    let items = self.block(open.span)?;
                    return only_decls(Item::Case(Case {
                        items,
                        span: self.span_from(start),
                    }));
                }
                _ => {}
            }
        }
        let lhs = self.expr()?;
        let t = self.peek().clone();
        match t.tok {
            Tok::Colon => {
                let name = as_path(lhs, "a name before `:`")?;
                self.bump();
                let ty = self.type_path()?;
                let body = if self.at(&Tok::LBrace) {
                    let open = self.bump();
                    Some(self.block(open.span)?)
                } else {
                    None
                };
                Ok(Item::Decl(Decl {
                    docs,
                    name,
                    ty,
                    body,
                    span: self.span_from(start),
                }))
            }
            Tok::Eq => Err(ParseError::new(
                t.span,
                "there is no `=`: use `&=` to narrow a value, or `==` for an equation that must hold",
            )),
            Tok::AmpEq | Tok::QuestionEq | Tok::EqEq | Tok::GtEq | Tok::LtEq => {
                let op = match t.tok {
                    Tok::AmpEq => CmpOp::Narrow,
                    Tok::QuestionEq => CmpOp::Default,
                    Tok::EqEq => CmpOp::EqEq,
                    Tok::GtEq => CmpOp::Ge,
                    _ => CmpOp::Le,
                };
                self.bump();
                self.skip_newlines();
                let rhs = self.expr()?;
                only_decls(Item::Constraint(Constraint {
                    lhs,
                    op,
                    rhs,
                    span: self.span_from(start),
                }))
            }
            // `.ant within 8mm of .radio.ant` and `.radio.ant route one_layer` (issue #1274):
            // `within`, `of` and `route` are read as words only after a path, so they stay
            // usable as names.
            Tok::Ident(ref w) if w == "within" && matches!(lhs, Expr::Path(_)) => {
                let subject = as_path(lhs, "a part before `within`")?;
                self.bump();
                let distance = self.expr()?;
                let t = self.peek().clone();
                if !matches!(&t.tok, Tok::Ident(w) if w == "of") {
                    return Err(unexpected(&t, "`of` and the pin after the distance"));
                }
                self.bump();
                let pin = self.path()?;
                only_decls(Item::Within(Within {
                    subject,
                    distance,
                    pin,
                    span: self.span_from(start),
                }))
            }
            Tok::Ident(ref w) if w == "route" && matches!(lhs, Expr::Path(_)) => {
                let pin = as_path(lhs, "a pin before `route`")?;
                self.bump();
                let t = self.peek().clone();
                let one_layer = match &t.tok {
                    Tok::Ident(w) if w == "one_layer" => true,
                    Tok::Ident(w) if w == "any_layer" => false,
                    _ => {
                        return Err(unexpected(&t, "`one_layer` or `any_layer` after `route`"));
                    }
                };
                let word_span = self.bump().span;
                only_decls(Item::Route(RouteLayers {
                    pin,
                    one_layer,
                    word_span,
                    span: self.span_from(start),
                }))
            }
            _ => Err(unexpected(&t, "`:`, `&=`, `?=`, `==`, `>=` or `<=`")),
        }
    }

    /// `row .a1 .. .a12 along x pitch 2.54mm +/- 0.05mm`.
    fn row(&mut self, start: usize) -> Res<Item> {
        self.bump();
        let first = self.path()?;
        self.expect(
            &Tok::DotDot,
            "`..` between the first and the last part of the row",
        )?;
        self.skip_newlines();
        let last = self.path()?;
        let t = self.peek().clone();
        if !matches!(&t.tok, Tok::Ident(w) if w == "along") {
            return Err(unexpected(&t, "`along x` or `along y` after the last part"));
        }
        self.bump();
        let t = self.peek().clone();
        let axis = match &t.tok {
            Tok::Ident(w) if w == "x" => Axis::X,
            Tok::Ident(w) if w == "y" => Axis::Y,
            _ => return Err(unexpected(&t, "`x` or `y` after `along`")),
        };
        let axis_span = self.bump().span;
        let t = self.peek().clone();
        if !matches!(&t.tok, Tok::Ident(w) if w == "pitch") {
            return Err(unexpected(
                &t,
                "`pitch` and the distance between neighbours after the axis",
            ));
        }
        self.bump();
        let pitch = self.tolerance()?;
        Ok(Item::Row(Row {
            first,
            last,
            axis,
            axis_span,
            pitch,
            span: self.span_from(start),
        }))
    }

    /// `soft margin 3mm round .u1`.
    fn soft_margin(&mut self, start: usize) -> Res<Item> {
        self.bump();
        self.bump();
        let margin = self.additive()?;
        let t = self.peek().clone();
        if !matches!(&t.tok, Tok::Ident(w) if w == "round") {
            return Err(unexpected(
                &t,
                "`round` and the part after the distance (`soft margin 3mm round .u1`)",
            ));
        }
        self.bump();
        let part = self.path()?;
        Ok(Item::SoftMargin(SoftMargin {
            margin,
            part,
            span: self.span_from(start),
        }))
    }

    /// `keep 10mm between BuckIc and Crystal`.
    fn keep_apart(&mut self, start: usize) -> Res<Item> {
        self.bump();
        let distance = self.additive()?;
        let t = self.peek().clone();
        if !matches!(&t.tok, Tok::Ident(w) if w == "between") {
            return Err(unexpected(
                &t,
                "`between` and two kinds of parts after the distance (`keep 10mm between BuckIc and Crystal`)",
            ));
        }
        self.bump();
        let first =
            self.ident("a kind of part after `between` (`keep 10mm between BuckIc and Crystal`)")?;
        let t = self.peek().clone();
        if !matches!(&t.tok, Tok::Ident(w) if w == "and") {
            return Err(unexpected(
                &t,
                "`and` and the second kind of part (`keep 10mm between BuckIc and Crystal`)",
            ));
        }
        self.bump();
        let second =
            self.ident("a kind of part after `and` (`keep 10mm between BuckIc and Crystal`)")?;
        Ok(Item::KeepApart(KeepApart {
            distance,
            kinds: [first, second],
            span: self.span_from(start),
        }))
    }

    /// `anchor .dock = .row_a`.
    fn anchor(&mut self, start: usize) -> Res<Item> {
        self.bump();
        let name = self.path()?;
        if name.segments.len() != 1 {
            return Err(ParseError::new(
                name.span,
                "an anchor is one name of its own, such as `anchor .dock = .row_a`, not a path",
            ));
        }
        self.expect(&Tok::Eq, "`=` and the part the anchor names")?;
        let target = self.path()?;
        let name = name.segments.into_iter().next().expect("one segment");
        Ok(Item::Anchor(Anchor {
            name,
            target,
            span: self.span_from(start),
        }))
    }

    /// `polygon (x, y) round R (x, y) arc through (x, y) (x, y) ...`. The run may go on over
    /// newlines: a line that begins with `(`, `round` or `arc` continues it.
    fn polygon(&mut self, start: usize) -> Res<Item> {
        self.bump();
        let mut corners = Vec::new();
        loop {
            let corner_start = self.peek().span.start;
            let at = self.point("a corner `(x, y)`")?;
            let round = if self.continues("round") {
                self.skip_newlines();
                self.bump();
                Some(self.tolerance()?)
            } else {
                None
            };
            let through = if self.continues("arc") {
                self.skip_newlines();
                self.bump();
                let t = self.peek().clone();
                if !matches!(&t.tok, Tok::Ident(w) if w == "through") {
                    return Err(unexpected(&t, "`through (x, y)` after `arc`"));
                }
                self.bump();
                Some(self.point("the point `(x, y)` the arc passes through")?)
            } else {
                None
            };
            corners.push(PolygonCorner {
                at,
                round,
                through,
                span: self.span_from(corner_start),
            });
            if !self.continues("(") {
                break;
            }
            self.skip_newlines();
        }
        Ok(Item::Polygon(Polygon {
            corners,
            span: self.span_from(start),
        }))
    }

    /// Whether the polygon goes on with `word` (or `(`), on this line or at the start of the
    /// next ones.
    fn continues(&self, word: &str) -> bool {
        let mut k = self.pos;
        while self.toks[k].tok == Tok::Newline {
            k += 1;
        }
        match &self.toks[k].tok {
            Tok::LParen => word == "(",
            Tok::Ident(w) => w == word,
            _ => false,
        }
    }

    /// `(x, y)`.
    fn point(&mut self, what: &str) -> Res<Point> {
        let open = self.expect(&Tok::LParen, what)?;
        self.depth += 1;
        let x = self.expr();
        let x = x.and_then(|x| {
            self.expect(&Tok::Comma, "`,` between x and y")?;
            Ok(x)
        });
        let point = x.and_then(|x| {
            let y = self.expr()?;
            Ok((x, y))
        });
        self.depth -= 1;
        let (x, y) = point?;
        self.expect(&Tok::RParen, "`)` after the point's y")?;
        Ok(Point {
            x,
            y,
            span: self.span_from(open.span.start),
        })
    }

    fn type_path(&mut self) -> Res<TypePath> {
        let mut segments = vec![self.ident("a type name")?];
        while self.eat(&Tok::ColonColon) {
            segments.push(self.ident("a name after `::`")?);
        }
        Ok(TypePath { segments })
    }

    /// `[2]` touching the name before it: the index of one member of a group (ADR 0119),
    /// which becomes part of the name (`decoupling[2]`).
    fn index_suffix(&mut self, ident: &mut Ident) -> Res<()> {
        let open = self.peek().clone();
        if open.tok != Tok::LBracket || open.span.start != ident.span.end {
            return Ok(());
        }
        self.bump();
        let t = self.peek().clone();
        let index = match &t.tok {
            Tok::Number(n) if n.unit.is_none() && n.value.fract() == 0.0 && n.value >= 0.0 => {
                n.value as u64
            }
            _ => {
                return Err(unexpected(
                    &t,
                    "the index of a member of a group, a whole number such as `[0]`",
                ));
            }
        };
        self.bump();
        let close = self.expect(&Tok::RBracket, "`]` after the index")?;
        ident.name = format!("{}[{index}]", ident.name);
        ident.span = Span::new(ident.span.start, close.span.end);
        Ok(())
    }

    fn path(&mut self) -> Res<Path> {
        let start = self.peek().span.start;
        let leading_dot = self.eat(&Tok::LeadingDot);
        let mut first = self.ident("a name")?;
        self.index_suffix(&mut first)?;
        let mut segments = vec![first];
        while self.eat(&Tok::Dot) {
            let mut next = self.ident("a name after `.`")?;
            self.index_suffix(&mut next)?;
            segments.push(next);
        }
        Ok(Path {
            leading_dot,
            segments,
            span: self.span_from(start),
        })
    }

    // expr := range
    // range := tol ".." tol? | ".." tol | tol       tol := add ("+/-" add)?
    // add := mul (("+" | "-") mul)*   mul := unary (("*" | "/") unary)*
    //
    // A range with an open end is `lo..` (no upper limit) or `..hi` (no lower limit). After
    // `..` the high end is whatever value starts on the same line (inside parentheses, the
    // next token); a line that ends there leaves the end open.
    fn expr(&mut self) -> Res<Expr> {
        let start = self.peek().span.start;
        let lo = if self.at(&Tok::DotDot) {
            None
        } else {
            let lo = self.tolerance()?;
            if !self.at(&Tok::DotDot) {
                return Ok(lo);
            }
            Some(Box::new(lo))
        };
        let dots = self.bump().span;
        let hi = if self.starts_value() {
            Some(Box::new(self.tolerance()?))
        } else {
            None
        };
        if lo.is_none() && hi.is_none() {
            let next = self.peek().clone();
            return Err(unexpected(&next, "a value on either side of `..`"));
        }
        let end = hi.as_ref().map_or(dots.end, |h| h.span().end);
        Ok(Expr::Range {
            lo,
            hi,
            span: Span::new(start, end),
        })
    }

    /// Whether the next token begins a value (the high end of a range).
    fn starts_value(&mut self) -> bool {
        matches!(
            self.peek().tok,
            Tok::Number(_)
                | Tok::Str(_)
                | Tok::Ident(_)
                | Tok::QuotedIdent(_)
                | Tok::LeadingDot
                | Tok::LParen
                | Tok::Minus
        )
    }

    fn tolerance(&mut self) -> Res<Expr> {
        let center = self.additive()?;
        if self.eat(&Tok::PlusMinus) {
            self.skip_newlines();
            let tol = self.additive()?;
            let span = Span::new(center.span().start, tol.span().end);
            return Ok(Expr::Tolerance {
                center: Box::new(center),
                tol: Box::new(tol),
                span,
            });
        }
        Ok(center)
    }

    fn additive(&mut self) -> Res<Expr> {
        let mut lhs = self.multiplicative()?;
        loop {
            let op = match self.peek().tok {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => return Ok(lhs),
            };
            self.bump();
            self.skip_newlines();
            let rhs = self.multiplicative()?;
            lhs = binary(op, lhs, rhs);
        }
    }

    fn multiplicative(&mut self) -> Res<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek().tok {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                _ => return Ok(lhs),
            };
            self.bump();
            self.skip_newlines();
            let rhs = self.unary()?;
            lhs = binary(op, lhs, rhs);
        }
    }

    fn unary(&mut self) -> Res<Expr> {
        if self.at(&Tok::Minus) {
            let start = self.bump().span.start;
            let inner = self.unary()?;
            return Ok(Expr::Neg(Box::new(inner), self.span_from(start)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Res<Expr> {
        let t = self.peek().clone();
        match t.tok {
            Tok::Number(n) => {
                self.bump();
                Ok(Expr::Number(n, t.span))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(Expr::Str(s, t.span))
            }
            Tok::LeadingDot | Tok::Ident(_) | Tok::QuotedIdent(_) => Ok(Expr::Path(self.path()?)),
            Tok::LParen => {
                self.bump();
                self.depth += 1;
                let inner = self.expr()?;
                let close = self.expect(&Tok::RParen, "`)`")?;
                self.depth -= 1;
                Ok(Expr::Paren(
                    Box::new(inner),
                    Span::new(t.span.start, close.span.end),
                ))
            }
            _ => Err(unexpected(&t, "a value")),
        }
    }
}

fn binary(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
    let span = Span::new(lhs.span().start, rhs.span().end);
    Expr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
        span,
    }
}

fn as_path(expr: Expr, what: &str) -> Res<Path> {
    match expr {
        Expr::Path(p) => Ok(p),
        other => Err(ParseError::new(other.span(), format!("expected {what}"))),
    }
}

fn unexpected(found: &Token, what: &str) -> ParseError {
    ParseError::new(
        found.span,
        format!("expected {what}, found {}", describe(&found.tok)),
    )
}

fn describe(tok: &Tok) -> String {
    let symbol = |s: &str| format!("`{s}`");
    match tok {
        Tok::Ident(s) => symbol(s),
        Tok::QuotedIdent(s) => format!("`'{s}'`"),
        Tok::Number(n) => symbol(&n.text),
        Tok::Str(_) => "a string".into(),
        Tok::LBrace => symbol("{"),
        Tok::RBrace => symbol("}"),
        Tok::LParen => symbol("("),
        Tok::RParen => symbol(")"),
        Tok::LBracket => symbol("["),
        Tok::RBracket => symbol("]"),
        Tok::Comma => symbol(","),
        Tok::Semi => symbol(";"),
        Tok::Colon => symbol(":"),
        Tok::ColonColon => symbol("::"),
        Tok::Dot | Tok::LeadingDot => symbol("."),
        Tok::DotDot => symbol(".."),
        Tok::AmpEq => symbol("&="),
        Tok::QuestionEq => symbol("?="),
        Tok::Eq => symbol("="),
        Tok::EqEq => symbol("=="),
        Tok::GtEq => symbol(">="),
        Tok::LtEq => symbol("<="),
        Tok::Plus => symbol("+"),
        Tok::Minus => symbol("-"),
        Tok::Star => symbol("*"),
        Tok::Slash => symbol("/"),
        Tok::PlusMinus => symbol("+/-"),
        Tok::DocOuter(_) => "a doc comment".into(),
        Tok::DocInner(_) => "an inner doc comment".into(),
        Tok::Newline => "end of line".into(),
        Tok::Eof => "end of file".into(),
    }
}

fn is_import_or_end(tok: &Tok) -> bool {
    matches!(tok, Tok::Eof) || matches!(tok, Tok::Ident(k) if k == "import")
}
