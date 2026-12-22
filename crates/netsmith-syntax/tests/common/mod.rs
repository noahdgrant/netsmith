//! Helpers of the tests: parse and print, and the spec's examples.
#![allow(dead_code)]

use std::path::PathBuf;

use netsmith_syntax::ast::{FragmentEntry, StmtKind};
use netsmith_syntax::token::{TextPiece, Token, TokenKind};
use netsmith_syntax::{Diagnostic, parse_file, parse_fragment, print};

/// The messages of `diags`, in order.
pub fn messages_of(diags: &[Diagnostic]) -> Vec<String> {
    diags.iter().map(|d| d.message.clone()).collect()
}

/// A fragment, printed; it must parse with no error.
pub fn fragment(src: &str) -> String {
    let (f, diags) = parse_fragment(src);
    assert!(
        diags.is_empty(),
        "{src:?} has errors: {:?}",
        messages_of(&diags)
    );
    print::fragment(&f)
}

/// A file, printed; it must parse with no error.
pub fn file(src: &str) -> String {
    let (f, diags) = parse_file(src);
    assert!(
        diags.is_empty(),
        "{src:?} has errors: {:?}",
        messages_of(&diags)
    );
    print::file(&f)
}

/// One statement of a fragment, printed; it must parse with no error.
pub fn stmt(src: &str) -> String {
    let (f, diags) = parse_fragment(src);
    assert!(
        diags.is_empty(),
        "{src:?} has errors: {:?}",
        messages_of(&diags)
    );
    assert_eq!(f.entries.len(), 1, "{src:?} is not one statement: {f:#?}");
    match &f.entries[0] {
        FragmentEntry::Stmt(s) => print::stmt(s),
        FragmentEntry::Item(i) => panic!("{src:?} is an item: {}", print::item(i)),
    }
}

/// An expression, printed: the right side of `.e == SRC`, which must parse with no error.
pub fn expr(src: &str) -> String {
    let whole = format!(".e == {src}");
    let (f, diags) = parse_fragment(&whole);
    assert!(
        diags.is_empty(),
        "{src:?} has errors: {:?}",
        messages_of(&diags)
    );
    assert_eq!(f.entries.len(), 1, "{src:?} is not one expression");
    match &f.entries[0] {
        FragmentEntry::Stmt(s) => match &s.kind {
            StmtKind::Relation(r) => print::expr(&r.right),
            _ => panic!("{src:?} is not an expression: {}", print::stmt(s)),
        },
        FragmentEntry::Item(i) => panic!("{src:?} is an item: {}", print::item(i)),
    }
}

/// The error messages of a fragment.
pub fn errors(src: &str) -> Vec<String> {
    messages_of(&parse_fragment(src).1)
}

/// The error messages of a file.
pub fn file_errors(src: &str) -> Vec<String> {
    messages_of(&parse_file(src).1)
}

/// The tokens of `src` after the layout pass, one word each (`NL` for a newline), without
/// the end; and the lexer's errors.
pub fn tokens(src: &str) -> (Vec<String>, Vec<String>) {
    let (tokens, diags) = netsmith_syntax::tokens(src);
    let words = tokens
        .iter()
        .filter(|t| t.kind != TokenKind::Eof)
        .map(token_word)
        .collect();
    (words, messages_of(&diags))
}

/// The tokens of `src` joined by spaces; it must lex with no error.
pub fn token_line(src: &str) -> String {
    let (words, errors) = tokens(src);
    assert!(errors.is_empty(), "{src:?} has errors: {errors:?}");
    words.join(" ")
}

pub fn token_word(t: &Token) -> String {
    match &t.kind {
        TokenKind::Ident(s) => s.clone(),
        TokenKind::Quoted(s) => format!("'{s}'"),
        TokenKind::Number(n) => format!(
            "{}{}",
            n.digits,
            n.unit.map(|u| u.spelling()).unwrap_or_default()
        ),
        TokenKind::Text(pieces) => {
            let mut s = String::from("\"");
            for p in pieces {
                match p {
                    TextPiece::Str { value, .. } => s.push_str(value),
                    TextPiece::Interp { tokens, .. } => {
                        let inner: Vec<String> = tokens
                            .iter()
                            .filter(|t| t.kind != TokenKind::Eof)
                            .map(token_word)
                            .collect();
                        s.push_str(&format!("{{{}}}", inner.join(" ")));
                    }
                }
            }
            s.push('"');
            s
        }
        TokenKind::Doc(s) => format!("///{s}"),
        TokenKind::FileDoc(s) => format!("//!{s}"),
        TokenKind::Newline => "NL".into(),
        TokenKind::Error => "ERR".into(),
        TokenKind::Eof => "EOF".into(),
        other => other.describe().trim_matches('`').to_string(),
    }
}

/// An example of the spec: a fenced ```nsm block of a page, or a whole proof file.
pub struct SpecExample {
    pub file: PathBuf,
    /// The 1-based line of the example's first line in its file.
    pub line: usize,
    pub code: String,
}

pub fn spec_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/spec")
}

/// Every ```nsm block of `docs/spec/*.md` and every `docs/spec/proof/*.nsm` file, in the order
/// of their names.
pub fn spec_examples() -> Vec<SpecExample> {
    let mut out = Vec::new();
    let mut pages: Vec<PathBuf> = std::fs::read_dir(spec_dir())
        .expect("docs/spec exists")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    pages.sort();
    for page in pages {
        let text = std::fs::read_to_string(&page).expect("a page reads");
        out.extend(
            nsm_blocks(&text)
                .into_iter()
                .map(|(line, code)| SpecExample {
                    file: page.clone(),
                    line,
                    code,
                }),
        );
    }
    let mut proofs: Vec<PathBuf> = std::fs::read_dir(spec_dir().join("proof"))
        .expect("docs/spec/proof exists")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "nsm"))
        .collect();
    proofs.sort();
    for proof in proofs {
        let code = std::fs::read_to_string(&proof).expect("a proof file reads");
        out.push(SpecExample {
            file: proof,
            line: 1,
            code,
        });
    }
    out
}

/// The ```nsm blocks of a Markdown text: the line of each block's first line, and its code.
pub fn nsm_blocks(markdown: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for (i, line) in markdown.lines().enumerate() {
        let trimmed = line.trim_start();
        match &mut current {
            None => {
                if trimmed
                    .strip_prefix("```")
                    .is_some_and(|rest| rest.trim() == "nsm")
                {
                    current = Some((i + 2, String::new()));
                }
            }
            Some((_, code)) => {
                if trimmed.starts_with("```") {
                    blocks.push(current.take().expect("in a block"));
                } else {
                    code.push_str(line);
                    code.push('\n');
                }
            }
        }
    }
    blocks
}
