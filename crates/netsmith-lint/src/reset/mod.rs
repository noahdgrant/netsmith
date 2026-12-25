//! The linter of the reset language (`docs/spec`; the switch plan's D2), behind the hidden
//! `--reset` road of `netsmith project lint`. It reads the syntax trees of `netsmith-syntax` and
//! the checked program of `netsmith-semantics`, and says its findings as the old linter does
//! ([`Lint`], with a [`Rule`] of [`RULES`]).
//!
//! The rules, each described on the spec page of its construct:
//!
//! - [`Rule::UnusedImport`]: a name an import brings in that the file never writes (page 13,
//!   4.2.5; `imports.rs`).
//! - [`Rule::UnusedDefinition`]: a definition, an enum or a function that no board of the
//!   project reaches, a member of a module or a board with pins that nothing joins, and a value
//!   member that nothing states or reads (page 06, "Lint"; `unused.rs`).
//!
//! `naming` is cut, since page 02 makes the naming style a language rule that the checker
//! reports, and so is `redundant`, since the `defaults {}` blocks and attributes it read are
//! gone from the language. A `// lint: off` that names one of them is refused, with why.
//!
//! A rule is turned off for one line by `// lint: off rule` (page 13, 4.5.4) at the end of the
//! line, or alone on the line above it, as on the old road.

mod imports;
mod places;
mod unused;

use std::collections::{BTreeMap, BTreeSet};

use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{Checked, FileId, Options, SourceSet};
use netsmith_syntax::ast;

use crate::{Lint, Refusal, Rule};

/// The rules of the reset linter.
pub const RULES: [Rule; 2] = [Rule::UnusedImport, Rule::UnusedDefinition];

/// The rule named `name`, or why there is none: a rule the reset language cut says so.
pub fn rule_named(name: &str) -> Result<Rule, String> {
    match Rule::from_name(name) {
        Some(rule) if RULES.contains(&rule) => Ok(rule),
        Some(Rule::Naming) => Err(format!(
            "`{name}` is no rule of the linter: the naming style is a rule of the language (page 02), which the checker reports; the rules are {}",
            names()
        )),
        Some(_) => Err(format!(
            "`{name}` is no rule of the linter: the `defaults` blocks and attributes it read are gone from the language; the rules are {}",
            names()
        )),
        None => Err(format!(
            "`{name}` names no rule of the linter; the rules are {}",
            names()
        )),
    }
}

/// The names of the rules, for a message that refuses another.
pub fn names() -> String {
    RULES
        .iter()
        .map(|r| format!("`{}`", r.name()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What the reset linter reads.
pub struct Project<'a> {
    /// Every file the check sees: std, the project's folder and its catalogs, as the reset road
    /// makes it (`netsmith_pipeline::reset::sources_of`).
    pub sources: &'a SourceSet,
    pub options: &'a Options,
    /// The files to lint, by module. Their boards are where the reach of
    /// [`Rule::UnusedDefinition`] starts.
    pub files: Vec<ModulePath>,
    /// Whether [`Project::files`] are the whole project: only then is a definition that no
    /// board reaches unused.
    pub whole: bool,
    /// The rules turned off.
    pub off: BTreeSet<Rule>,
}

/// One file linted.
pub(crate) struct File<'a> {
    pub path: &'a ModulePath,
    pub name: &'a str,
    pub text: &'a str,
    /// Its id in the checked program's sources.
    pub id: FileId,
    pub ast: ast::File,
    /// Each 1-based line with the rules a `// lint: off` turns off on it.
    pub off: BTreeMap<usize, Vec<String>>,
}

/// What the rules read.
pub(crate) struct Context<'a> {
    pub project: &'a Project<'a>,
    pub checked: &'a Checked,
    pub files: Vec<File<'a>>,
}

impl Context<'_> {
    /// A finding at `at`.
    pub fn lint(&self, rule: Rule, at: netsmith_semantics::At, message: String) -> Lint {
        let (line, column) = self.checked.sources.line_col(at);
        Lint {
            rule,
            file: self.checked.sources.name(at.file).to_string(),
            line,
            column,
            message,
        }
    }
}

/// Lints the files of a project of the reset language: the findings of every rule that is on,
/// each line's `// lint: off` obeyed, by file, line and column. A project that does not check
/// is refused, with the checker's errors.
pub fn lint(project: &Project) -> Result<Vec<Lint>, Refusal> {
    let checked = netsmith_semantics::check(project.sources, project.options);
    if !checked.is_ok() {
        let errors = checked
            .diagnostics
            .iter()
            .filter(|d| d.severity == netsmith_semantics::Severity::Error)
            .count();
        let name = project
            .files
            .first()
            .and_then(|p| project.sources.modules.get(p))
            .map_or("the project", |f| f.name.as_str());
        let mut refusal = Refusal::does_not_check(name, errors);
        refusal
            .0
            .push_str(&format!(":\n{}", checked.render().trim_end()));
        return Err(refusal);
    }
    let mut files = Vec::new();
    for path in &project.files {
        let Some(source) = project.sources.modules.get(path) else {
            return Err(Refusal(format!(
                "the module `{}` is not among the sources",
                path.segments().join("::")
            )));
        };
        let Some(module) = checked.program.modules.iter().find(|m| &m.path == path) else {
            return Err(Refusal(format!(
                "{}: the checker made no module of it",
                source.name
            )));
        };
        let (ast, _) = netsmith_syntax::parse_file(&source.text);
        let off = offs(&source.name, &source.text, &ast)?;
        files.push(File {
            path,
            name: &source.name,
            text: &source.text,
            id: module.file,
            ast,
            off,
        });
    }
    let cx = Context {
        project,
        checked: &checked,
        files,
    };
    let on = |rule: Rule| !project.off.contains(&rule);
    let mut found = Vec::new();
    if on(Rule::UnusedImport) {
        found.extend(imports::lint(&cx));
    }
    if on(Rule::UnusedDefinition) {
        found.extend(unused::lint(&cx));
    }
    found.retain(|l| {
        !cx.files.iter().any(|f| {
            f.name == l.file
                && f.off
                    .get(&l.line)
                    .is_some_and(|rules| rules.iter().any(|r| r == l.rule.name()))
        })
    });
    found.sort_by(|a, b| {
        (&a.file, a.line, a.column, a.rule).cmp(&(&b.file, b.line, b.column, b.rule))
    });
    found.dedup();
    Ok(found)
}

/// The rules each line has turned off: a `// lint: off` at the end of a line turns them off on
/// it, and one alone on its line on the line below. A word that names no rule is refused.
fn offs(name: &str, text: &str, ast: &ast::File) -> Result<BTreeMap<usize, Vec<String>>, Refusal> {
    let mut out: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for off in netsmith_syntax::lint_offs(&ast.comments) {
        for word in &off.rules {
            rule_named(word)
                .map_err(|why| Refusal(format!("{name}:{}: `// lint: off`: {why}", off.line)))?;
        }
        let start = text[..off.span.start].rfind('\n').map_or(0, |i| i + 1);
        let alone = text[start..off.span.start].trim().is_empty();
        let line = if alone { off.line + 1 } else { off.line };
        out.entry(line).or_default().extend(off.rules);
    }
    Ok(out)
}

/// The names a file writes outside its imports, each with its span: every identifier that does
/// not follow a dot (a member's name), the parts of a text's `{expr}` included.
pub(crate) fn written_names(file: &File) -> Vec<(String, netsmith_syntax::Span)> {
    use netsmith_syntax::token::{TextPiece, Token, TokenKind};
    fn walk(tokens: &[Token], out: &mut Vec<(String, netsmith_syntax::Span)>) {
        let mut after_dot = false;
        for t in tokens {
            match &t.kind {
                TokenKind::Ident(name) if !after_dot => out.push((name.clone(), t.span)),
                TokenKind::Text(pieces) => {
                    for p in pieces {
                        if let TextPiece::Interp { tokens, .. } = p {
                            walk(tokens, out);
                        }
                    }
                }
                _ => {}
            }
            after_dot = t.kind == TokenKind::Dot;
        }
    }
    let (tokens, _) = netsmith_syntax::tokens(file.text);
    let mut out = Vec::new();
    walk(&tokens, &mut out);
    let imports: Vec<netsmith_syntax::Span> = file
        .ast
        .items
        .iter()
        .filter(|i| matches!(i.kind, ast::ItemKind::Import(_)))
        .map(|i| i.span)
        .collect();
    out.retain(|(_, span)| {
        !imports
            .iter()
            .any(|s| s.start <= span.start && span.start < s.end)
    });
    out
}
