//! The linter (issue #1104): what is true of a source that checks and still is worth changing.
//! The checker says what is wrong; the linter judges the source as a source. It reads a project
//! that checks, never changes a file, and says each finding with its rule, the file, the line and
//! the column, and what to change.
//!
//! It reads the syntax trees of `netsmith-syntax` and the checked program of
//! `netsmith-semantics` ([`reset`], the switch plan's D2). The rules, each described on the spec
//! page of its construct:
//!
//! - [`Rule::UnusedImport`]: a name an import brings in that the file never writes (page 13,
//!   4.2.5).
//! - [`Rule::UnusedDefinition`]: a definition no board of the project reaches, and a member that
//!   nothing joins, states or reads (page 06, "Lint").
//!
//! A rule is turned off for a project by the manifest (`[lint] off = ["unused_import"]`, read by
//! the command line) and for one line by a comment, `// lint: off unused_import` at the end of
//! the line or alone on the line above it (page 13, 4.5.4).

pub mod reset;

/// One rule of the linter. Its name is what the manifest and a line's comment turn off, and
/// `lint.` and its name is the code of its findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    UnusedImport,
    UnusedDefinition,
}

impl Rule {
    pub const ALL: [Rule; 2] = [Rule::UnusedImport, Rule::UnusedDefinition];

    /// The rule's name: `unused_import`, `unused_definition`.
    pub fn name(self) -> &'static str {
        match self {
            Rule::UnusedImport => "unused_import",
            Rule::UnusedDefinition => "unused_definition",
        }
    }

    /// The code of its findings: `lint.` and its name.
    pub fn code(self) -> String {
        format!("lint.{}", self.name())
    }

    pub fn from_name(name: &str) -> Option<Rule> {
        Rule::ALL.into_iter().find(|r| r.name() == name)
    }
}

/// One finding of the linter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lint {
    pub rule: Rule,
    /// The file as the checker names it (`src/power.nsm`, `std/parts/passive.nsm`).
    pub file: String,
    /// 1-based.
    pub line: usize,
    /// 1-based, in characters.
    pub column: usize,
    /// What the finding is and what to change.
    pub message: String,
}

impl Lint {
    /// `file:line:column: lint.rule: message`, as the command line prints it after
    /// `warning: ` or `error: `.
    pub fn render(&self) -> String {
        format!(
            "{}:{}:{}: {}: {}",
            self.file,
            self.line,
            self.column,
            self.rule.code(),
            self.message
        )
    }
}

/// Why the linter did not lint: a file does not check (the checker says why,
/// `netsmith board check`), or a line's comment turns off a rule that does not exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal(pub String);

impl Refusal {
    fn does_not_check(file: &str, errors: usize) -> Refusal {
        Refusal(format!(
            "{file} does not check ({errors} error{}): the linter reads a source that checks; `netsmith board check` says what is wrong",
            if errors == 1 { "" } else { "s" }
        ))
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
