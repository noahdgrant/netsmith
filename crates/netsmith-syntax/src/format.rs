//! The formatter: one layout for source in the reset language, what `netsmith project fmt
//! --reset` writes. The house style is the spec's (`docs/spec/13-imports-and-files.md`, 4.7).
//!
//! It lays out the tokens and the comments of a source that parses, and changes nothing else:
//! the formatted text parses to the same syntax tree (spans aside) with the same comments, which
//! [`format`] checks before it answers. Formatting a formatted text changes nothing.
//!
//! - **The line breaks are the author's.** It joins no lines and breaks none. A newline ends a
//!   statement (page 01), so where the lines go is part of what the source says.
//! - **4 spaces of indent for each `{`.** A line that continues a statement (inside `( )` or
//!   `[ ]`, or one that begins with an operator, `else`, `then`, `from`, `in`, `and` or `or`)
//!   keeps the author's indent relative to the statement's first line, at least 4 (0 for a line
//!   that begins with `)`, `]`, `}` or `else`). So an `order (...)` header aligned under its
//!   `(` stays aligned.
//! - **One space between tokens, or none, as the author wrote it,** but always one around `~`,
//!   `~>`, `&=`, `?=`, `==`, `!=`, `<=`, `>=`, `=`, `=>` and `+/-`, after `,`, `;` and `:`, and
//!   before `{`; never after `(` or `[`, before `)`, `]`, `,`, `;` or `:`, or around `::`.
//!   Inside a `{ }` on one line the spaces are as written (a block is `{ .a &= 1V }`, a set
//!   `{.a, .b}`). A space before `.` after a name (`except { .gnd .vdd }`) and around `..` (a
//!   table cell's `..250mV`) means something, and is kept as written.
//! - **The rows of a pin table and of an order table are aligned in columns** (the pin, the
//!   kind, the name, the pads, the facts; each cell of an order row, its `source`, each supplier
//!   code), one space apart, over the rows not parted by a blank line. A column is as wide as
//!   its widest cell among the rows that have a cell after it.
//! - **Comments at the end of lines are aligned** over consecutive lines that each have one: at
//!   the column the first is written at, or two spaces after the longest code if that is
//!   further. A comment's text is kept as written, its trailing spaces dropped.
//! - **At most one blank line in a row,** none at the start or the end of a block or the file,
//!   and one after the file's `//!` lines, after the imports and after a definition that ends
//!   with `}` at the top level.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use crate::ast::{
    Block, ChainLink, ElseBranch, File, Fragment, FragmentEntry, Item, ItemKind, OrderBody, Stmt,
    StmtKind,
};
use crate::comments::{Comment, CommentKind};
use crate::layout::continues;
use crate::lexer;
use crate::span::{Diagnostic, LineIndex};
use crate::token::{TextPiece, Token, TokenKind};
use crate::{parse_file, parse_fragment};

/// The spaces of one level of indent.
pub const INDENT: usize = 4;
/// The words that begin a definition with a body in braces.
const ITEM_WORDS: &[&str] = &[
    "part",
    "interface",
    "generic",
    "module",
    "board",
    "system",
    "enum",
];
/// The spaces between two columns of a table (the old formatter's, which the ports keep).
const COLUMN_GAP: usize = 1;
/// The least spaces before a comment at the end of a line.
const COMMENT_GAP: usize = 2;

/// Why a text could not be formatted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// The text does not parse: the formatter lays out a program, and this is not one yet. The
    /// first error, with its span in the text.
    Parse(Diagnostic),
    /// The layout would have changed what the text says. This is a fault of the formatter, and
    /// the text is left as it is.
    Changed(String),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(d) => write!(f, "{}", d.message),
            Self::Changed(why) => write!(
                f,
                "the formatter would change what the file says ({why}); the file is left as it is (a fault of netsmith: please report it)"
            ),
        }
    }
}

/// A file in the formatter's layout. The answer parses to what `src` parses to and keeps every
/// comment; formatting it again changes nothing.
pub fn format(src: &str) -> Result<String, FormatError> {
    run(src, false)
}

/// A piece of source that is not a whole file (definitions and statements in any order, as a
/// spec example often is), in the formatter's layout.
pub fn format_fragment(src: &str) -> Result<String, FormatError> {
    run(src, true)
}

/// A fingerprint of what `src` says apart from its plain comments and the spaces around them:
/// two texts with the same fingerprint have the same tokens at the same lines and columns, so
/// an analysis of one holds for the other (its spans included). The editor skips a re-analysis
/// when a change keeps it.
pub fn fingerprint(src: &str) -> u64 {
    let (tokens, _) = crate::tokens(src);
    let lines = LineIndex::new(src);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hash_tokens(src, &lines, &tokens, &mut hasher);
    hasher.finish()
}

/// Hashes each token's kind and its line and column, never a byte offset: a comment added on
/// an earlier line moves the offsets of everything after it and nothing of the program.
fn hash_tokens(src: &str, lines: &LineIndex, tokens: &[Token], hasher: &mut impl Hasher) {
    for token in tokens {
        // A newline stands at the end of its line, after any comment on it: its column says
        // nothing about the program (the line of the next token does).
        if token.kind != TokenKind::Newline {
            lines.line_col(src, token.span.start).hash(hasher);
        }
        match &token.kind {
            // A text's pieces carry their spans: hash what they say, and the tokens of each
            // `{expr}` as tokens.
            TokenKind::Text(pieces) => {
                "text".hash(hasher);
                for piece in pieces {
                    match piece {
                        TextPiece::Str { value, .. } => value.hash(hasher),
                        TextPiece::Interp { tokens, .. } => {
                            "{".hash(hasher);
                            hash_tokens(src, lines, tokens, hasher);
                            "}".hash(hasher);
                        }
                    }
                }
            }
            kind => format!("{kind:?}").hash(hasher),
        }
    }
}

fn run(src: &str, fragment: bool) -> Result<String, FormatError> {
    let clean = trim_line_ends(src);
    // The error is reported at its place in `src`, which has the spaces `clean` drops.
    let before = Tree::parse(&clean, fragment)
        .map_err(|d| FormatError::Parse(Tree::parse(src, fragment).err().unwrap_or(d)))?;
    let out = layout(&clean, &before.rows());
    let after = Tree::parse(&out, fragment)
        .map_err(|d| FormatError::Changed(format!("the result does not parse: {}", d.message)))?;
    if before.program() != after.program() {
        return Err(FormatError::Changed(
            "the result parses to another program".into(),
        ));
    }
    Ok(out)
}

/// `src` with no spaces at the end of a line, and `\n` for every line break.
fn trim_line_ends(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split('\n') {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out.pop();
    out
}

enum Tree {
    File(File),
    Fragment(Fragment),
}

impl Tree {
    fn parse(src: &str, fragment: bool) -> Result<Tree, Diagnostic> {
        let (tree, diags) = if fragment {
            let (f, d) = parse_fragment(src);
            (Tree::Fragment(f), d)
        } else {
            let (f, d) = parse_file(src);
            (Tree::File(f), d)
        };
        match diags.into_iter().next() {
            Some(d) => Err(d),
            None => Ok(tree),
        }
    }

    /// What the tree says, apart from where it is written: its debug text with every span and
    /// every comment's line left out.
    fn program(&self) -> String {
        let text = match self {
            Tree::File(f) => format!("{f:?}"),
            Tree::Fragment(f) => format!("{f:?}"),
        };
        program_text(&text)
    }

    /// The rows of the tables, to align.
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        match self {
            Tree::File(f) => f.items.iter().for_each(|i| item_rows(i, &mut rows)),
            Tree::Fragment(f) => {
                for entry in &f.entries {
                    match entry {
                        FragmentEntry::Item(i) => item_rows(i, &mut rows),
                        FragmentEntry::Stmt(s) => stmt_rows(s, &mut rows),
                    }
                }
            }
        }
        rows
    }
}

/// A syntax tree's debug text with the spans (`Span { start: 1, end: 2 }`) and the comments'
/// lines (`, line: 3`) left out.
fn program_text(text: &str) -> String {
    const SPAN: &str = "Span { start: ";
    const LINE: &str = ", line: ";
    let find = |what: &str, from: usize| text[from..].find(what).map(|i| from + i);
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    let (mut span, mut line) = (find(SPAN, 0), find(LINE, 0));
    loop {
        let (at, end) = match (span, line) {
            (None, None) => break,
            (Some(s), l) if l.is_none_or(|l| s < l) => {
                (s, text[s..].find('}').map_or(text.len(), |e| s + e + 1))
            }
            (_, Some(l)) => {
                let digits = l + LINE.len();
                let end = text[digits..]
                    .find(|c: char| !c.is_ascii_digit())
                    .map_or(text.len(), |e| digits + e);
                (l, end)
            }
            (Some(_), None) => unreachable!("matched above"),
        };
        out.push_str(&text[pos..at]);
        pos = end;
        if span.is_some_and(|s| s < pos) {
            span = find(SPAN, pos);
        }
        if line.is_some_and(|l| l < pos) {
            line = find(LINE, pos);
        }
    }
    out.push_str(&text[pos..]);
    out
}

// ---------------------------------------------------------------------------------------------
// The rows of the tables
// ---------------------------------------------------------------------------------------------

/// A row of a pin table or an order table: its table, its span, and where its cells start.
struct Row {
    table: usize,
    start: usize,
    end: usize,
    cells: Vec<usize>,
}

fn item_rows(item: &Item, rows: &mut Vec<Row>) {
    if let ItemKind::Definition(d) = &item.kind {
        block_rows(&d.body, rows);
    }
}

fn block_rows(block: &Block, rows: &mut Vec<Row>) {
    block.stmts.iter().for_each(|s| stmt_rows(s, rows));
}

fn stmt_rows(stmt: &Stmt, rows: &mut Vec<Row>) {
    match &stmt.kind {
        StmtKind::Pins(table) => {
            for row in &table.rows {
                let mut cells = vec![row.pin.span.start, row.kind_span.start, row.name.span.start];
                if let Some(first) = row.pads.first() {
                    cells.push(first.span.start);
                }
                // The facts and pools, one cell after the pads.
                let last = row.pads.last().map_or(row.name.span.end, |p| p.span.end);
                if last < row.span.end {
                    cells.push(last + 1);
                }
                rows.push(Row {
                    table: table.span.start,
                    start: row.span.start,
                    end: row.span.end,
                    cells,
                });
            }
        }
        StmtKind::Order(order) => {
            if let OrderBody::Rows(order_rows) = &order.body {
                for row in order_rows {
                    let mut cells: Vec<usize> = row.cells.iter().map(|c| c.span.start).collect();
                    if row.source.is_some() {
                        // The `source` word, the first token after the last value.
                        cells.push(row.cells.last().map_or(row.span.start, |c| c.span.end + 1));
                    }
                    cells.extend(row.suppliers.iter().map(|s| s.span.start));
                    rows.push(Row {
                        table: order.span.start,
                        start: row.span.start,
                        end: row.span.end,
                        cells,
                    });
                }
            }
        }
        StmtKind::Decl(d) => {
            if let Some(b) = &d.block {
                block_rows(b, rows);
            }
        }
        StmtKind::Chain(chain) => {
            for link in &chain.links {
                if let ChainLink::Inline { block: Some(b), .. } = link {
                    block_rows(b, rows);
                }
            }
        }
        StmtKind::If(s) => {
            let mut s = s;
            loop {
                block_rows(&s.then_block, rows);
                match &s.else_branch {
                    Some(ElseBranch::If(next)) => s = next,
                    Some(ElseBranch::Block(b)) => {
                        block_rows(b, rows);
                        break;
                    }
                    None => break,
                }
            }
        }
        StmtKind::Match(m) => m.arms.iter().for_each(|a| block_rows(&a.block, rows)),
        StmtKind::For(f) => block_rows(&f.body, rows),
        StmtKind::Case(c) => block_rows(&c.body, rows),
        StmtKind::Support(s) => block_rows(&s.body, rows),
        StmtKind::Offer(o) => {
            if let Some(b) = &o.block {
                block_rows(b, rows);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// The layout
// ---------------------------------------------------------------------------------------------

/// A line of the source.
struct Line {
    /// The columns of its indent, as written.
    indent: usize,
    /// Its tokens, as indices into the code tokens.
    toks: Vec<usize>,
    /// The comment at its end, or the comment that is the whole line.
    comment: Option<Comment>,
}

impl Line {
    fn blank(&self) -> bool {
        self.toks.is_empty() && self.comment.is_none()
    }
}

/// A line as it is written out.
struct Out {
    indent: usize,
    /// The code, as cells: one, or a table row's.
    cells: Vec<String>,
    /// The widths the cells are padded to, but for the last.
    widths: Vec<usize>,
    comment: Option<String>,
    /// The comment's column, when it follows code: as written, and as written out.
    comment_written: usize,
    comment_at: usize,
    blank_before: bool,
    /// Whether the line closes a definition's body at the top level.
    ends_item: bool,
}

impl Out {
    fn code(&self) -> String {
        let mut s = String::new();
        for (i, cell) in self.cells.iter().enumerate() {
            s.push_str(cell);
            if i + 1 < self.cells.len() {
                let width = self.widths.get(i).copied().unwrap_or(0);
                let pad = width.saturating_sub(cell.chars().count()) + COLUMN_GAP;
                s.extend(std::iter::repeat_n(' ', pad));
            }
        }
        s
    }
}

fn layout(src: &str, rows: &[Row]) -> String {
    let mut diags = Vec::new();
    let lexed = lexer::lex(src, &mut diags);
    let index = LineIndex::new(src);
    let code: Vec<Token> = lexed
        .tokens
        .into_iter()
        .filter(|t| {
            !matches!(
                t.kind,
                TokenKind::Newline | TokenKind::Eof | TokenKind::Doc(_) | TokenKind::FileDoc(_)
            )
        })
        .collect();
    let mut lines: Vec<Line> = src
        .split('\n')
        .map(|l| Line {
            indent: l
                .chars()
                .take_while(|c| c.is_whitespace())
                .map(|c| if c == '\t' { INDENT } else { 1 })
                .sum(),
            toks: Vec::new(),
            comment: None,
        })
        .collect();
    for (i, t) in code.iter().enumerate() {
        lines[index.line(t.span.start) - 1].toks.push(i);
    }
    for c in lexed.comments {
        let at = index.line(c.span.start) - 1;
        lines[at].comment = Some(c);
    }
    let rows_at: HashMap<usize, &Row> = rows.iter().map(|r| (r.start, r)).collect();

    let mut out: Vec<Out> = Vec::new();
    // The openers that are not closed, each with whether it opens a definition's body at the
    // top level; and the indent of the last statement's first line (as written, and as written
    // out).
    let mut open: Vec<(TokenKind, bool)> = Vec::new();
    let mut statement = (0usize, 0usize);
    let mut blanks = false;
    // The row's table of each line written out, if the line is one row.
    let mut tables: Vec<Option<usize>> = Vec::new();
    for line in &lines {
        if line.blank() {
            blanks = true;
            continue;
        }
        let in_parens = matches!(
            open.last(),
            Some((TokenKind::LParen | TokenKind::LBracket, _))
        );
        let braces = open.iter().filter(|k| k.0 == TokenKind::LBrace).count();
        let mut ends_item = false;
        let indent;
        let mut cells = Vec::new();
        let mut table = None;
        if let Some(&first) = line.toks.first() {
            let first = &code[first];
            let mut depth = braces;
            let mut shadow = open.clone();
            for &t in &line.toks {
                match code[t].kind {
                    TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => {
                        if shadow.pop().is_some_and(|k| k.0 == TokenKind::LBrace) {
                            depth = depth.saturating_sub(1);
                        }
                    }
                    _ => break,
                }
            }
            let continuation = in_parens || continues(&first.kind);
            if continuation {
                let least = if matches!(
                    first.kind,
                    TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace
                ) || first.kind.is_word("else")
                {
                    0
                } else {
                    INDENT
                };
                indent = statement.1 + line.indent.saturating_sub(statement.0).max(least);
            } else {
                indent = INDENT * depth;
                statement = (line.indent, indent);
            }
            let toks: Vec<&Token> = line.toks.iter().map(|&t| &code[t]).collect();
            let starts = toks.first().map(|t| t.span.start);
            let row = starts
                .and_then(|s| rows_at.get(&s))
                .filter(|r| toks.last().is_some_and(|t| t.span.end == r.end));
            let bounds: Vec<usize> = match row {
                Some(r) => {
                    table = Some(r.table);
                    let mut b: Vec<usize> = r
                        .cells
                        .iter()
                        .filter_map(|&at| toks.iter().position(|t| t.span.start >= at))
                        .collect();
                    b.dedup();
                    b
                }
                None => vec![0],
            };
            for (k, &from) in bounds.iter().enumerate() {
                let to = bounds.get(k + 1).copied().unwrap_or(toks.len());
                cells.push(render(src, &toks[from..to]));
            }
            let item = open.is_empty()
                && matches!(&first.kind, TokenKind::Ident(w) if ITEM_WORDS.contains(&w.as_str()));
            for &t in &line.toks {
                match &code[t].kind {
                    TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => {
                        open.push((code[t].kind.clone(), item));
                    }
                    TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => {
                        let opener = match code[t].kind {
                            TokenKind::RParen => TokenKind::LParen,
                            TokenKind::RBracket => TokenKind::LBracket,
                            _ => TokenKind::LBrace,
                        };
                        if let Some(pos) = open.iter().rposition(|k| k.0 == opener) {
                            ends_item |= pos == 0 && open[0].1;
                            open.truncate(pos);
                        }
                    }
                    _ => {}
                }
            }
        } else if in_parens {
            indent = statement.1 + line.indent.saturating_sub(statement.0);
        } else {
            indent = INDENT * braces;
        }
        let comment = line
            .comment
            .as_ref()
            .map(|c| c.span.text(src).trim_end().to_string());
        out.push(Out {
            indent,
            cells,
            widths: Vec::new(),
            comment,
            comment_written: line
                .comment
                .as_ref()
                .map_or(0, |c| index.line_col(src, c.span.start).1 - 1),
            comment_at: 0,
            blank_before: blanks,
            ends_item,
        });
        tables.push(table);
        blanks = false;
    }

    align_rows(&mut out, &tables);
    align_comments(&mut out);
    blank_lines(&mut out, &lines, &code);
    write(&out)
}

/// One cell's or one line's tokens, with their spaces.
fn render(src: &str, toks: &[&Token]) -> String {
    let mut s = String::new();
    for (i, t) in toks.iter().enumerate() {
        if i > 0 {
            let before = toks[i - 1];
            let written = before.span.end < t.span.start;
            if space(&before.kind, &t.kind, written) {
                s.push(' ');
            }
        }
        s.push_str(t.span.text(src));
    }
    s
}

/// Whether one space goes between `a` and `b`, which were written with a space or not.
fn space(a: &TokenKind, b: &TokenKind, written: bool) -> bool {
    use TokenKind as K;
    // The spaces the parser reads: before a `.` that would continue a path, around `..`.
    if matches!(a, K::DotDot) || matches!(b, K::DotDot) {
        return written;
    }
    if matches!(b, K::Dot)
        && matches!(
            a,
            K::Ident(_) | K::Quoted(_) | K::RParen | K::RBracket | K::Number(_) | K::Text(_)
        )
    {
        return written;
    }
    if matches!(a, K::Dot) {
        return written;
    }
    if matches!(a, K::LParen | K::LBracket)
        || matches!(b, K::RParen | K::RBracket | K::Comma | K::Semi | K::Colon)
        || matches!(a, K::ColonColon)
        || matches!(b, K::ColonColon)
    {
        return false;
    }
    // Inside braces on one line, as written: a block is `{ .a &= 1V }` and a set `{.a, .b}`.
    if matches!(a, K::LBrace) || matches!(b, K::RBrace) {
        return written;
    }
    if matches!(a, K::Comma | K::Semi | K::Colon)
        || spaced(a)
        || spaced(b)
        || matches!(b, K::LBrace)
    {
        return true;
    }
    written
}

/// The operators that always have a space on each side.
fn spaced(kind: &TokenKind) -> bool {
    use TokenKind as K;
    matches!(
        kind,
        K::Tilde
            | K::TildeArrow
            | K::AmpEq
            | K::QuestionEq
            | K::EqEq
            | K::NotEq
            | K::LtEq
            | K::GtEq
            | K::Eq
            | K::FatArrow
            | K::PlusMinus
    )
}

/// Aligns the cells of the rows of a table over each run of rows not parted by a blank line
/// (a comment's line between two rows does not part them).
fn align_rows(out: &mut [Out], tables: &[Option<usize>]) {
    let mut i = 0;
    while i < out.len() {
        let Some(table) = tables[i] else {
            i += 1;
            continue;
        };
        let mut run = vec![i];
        let mut j = i + 1;
        while j < out.len() && !out[j].blank_before {
            match tables[j] {
                Some(t) if t == table => run.push(j),
                None if out[j].cells.is_empty() => {}
                _ => break,
            }
            j += 1;
        }
        let columns = run.iter().map(|&r| out[r].cells.len()).max().unwrap_or(0);
        let mut widths = vec![0; columns.saturating_sub(1)];
        for &r in &run {
            let cells = &out[r].cells;
            for (k, w) in widths.iter_mut().enumerate() {
                if k + 1 < cells.len() {
                    *w = (*w).max(cells[k].chars().count());
                }
            }
        }
        for &r in &run {
            out[r].widths = widths.clone();
        }
        i = run.last().map_or(j, |l| l + 1);
    }
}

/// Aligns the comments at the ends of lines over each run of consecutive lines that have one.
fn align_comments(out: &mut [Out]) {
    let trailing = |o: &Out| !o.cells.is_empty() && o.comment.is_some();
    let mut i = 0;
    while i < out.len() {
        if !trailing(&out[i]) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < out.len() && trailing(&out[j]) && !out[j].blank_before {
            j += 1;
        }
        let at = out[i..j]
            .iter()
            .map(|o| o.indent + o.code().chars().count())
            .max()
            .unwrap_or(0)
            + COMMENT_GAP;
        // The column the first comment is written at, if every comment of the run fits there.
        let at = at.max(out[i].comment_written);
        for o in &mut out[i..j] {
            o.comment_at = at;
        }
        i = j;
    }
}

/// Which lines have a blank line before them: as written, at most one, none at the start or
/// the end of a block; and one after the file's doc, the imports and a definition.
fn blank_lines(out: &mut [Out], lines: &[Line], code: &[Token]) {
    // The lines written out are the non-blank source lines, in order.
    let source: Vec<&Line> = lines.iter().filter(|l| !l.blank()).collect();
    let first = |l: &Line| l.toks.first().map(|&t| &code[t].kind);
    let last = |l: &Line| l.toks.last().map(|&t| &code[t].kind);
    let file_doc = |l: &Line| {
        l.toks.is_empty()
            && l.comment
                .as_ref()
                .is_some_and(|c| c.kind == CommentKind::FileDoc)
    };
    let plain_comment = |l: &Line| {
        l.toks.is_empty()
            && l.comment
                .as_ref()
                .is_some_and(|c| c.kind == CommentKind::Line)
    };
    let import = |l: &Line, o: &Out| o.indent == 0 && first(l).is_some_and(|k| k.is_word("import"));
    for k in 0..out.len() {
        if k == 0 {
            out[k].blank_before = false;
            continue;
        }
        let (p, l) = (source[k - 1], source[k]);
        let opens = matches!(last(p), Some(TokenKind::LBrace));
        let closes = matches!(
            first(l),
            Some(TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket)
        );
        let mut blank = out[k].blank_before && !opens && !closes;
        if file_doc(p) && !file_doc(l) {
            blank = true;
        }
        if import(p, &out[k - 1]) && !import(l, &out[k]) && !plain_comment(l) {
            blank = true;
        }
        let continued = first(l).is_some_and(continues);
        if out[k - 1].ends_item && !continued && !closes {
            blank = true;
        }
        out[k].blank_before = blank;
    }
}

fn write(out: &[Out]) -> String {
    let mut s = String::new();
    for o in out {
        if o.blank_before {
            s.push('\n');
        }
        let start = s.len();
        s.extend(std::iter::repeat_n(' ', o.indent));
        let code = o.code();
        s.push_str(&code);
        if let Some(c) = &o.comment {
            if !code.is_empty() {
                let col = s[start..].chars().count();
                s.extend(std::iter::repeat_n(
                    ' ',
                    o.comment_at.saturating_sub(col).max(1),
                ));
            }
            s.push_str(c);
        }
        s.push('\n');
    }
    s
}
