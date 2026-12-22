//! The naming case (page 02, 7.2): lower_snake_case for members, UpperCamelCase for types,
//! over every declared name; and a function named like a built-in (11 4.5.1).
//!
//! The parser already holds a declared member's name to the case (`.MaxVoltage: Voltage`).
//! This pass holds the rest: the names of definitions, enums, variants and type parameters,
//! of functions, their parameters, bound names, checks and cases, and what a pin table
//! declares: a row's pin (07 4.1.1) and its pools (`UpperCamelCase`, 07b 2). A quoted name is
//! exempt: it is quoted to be written as it is.

use std::collections::BTreeSet;

use netsmith_syntax::ast::{Block, EnumMemberKind, Ident, ItemKind, PathSegment, StmtKind};

use crate::builtins;
use crate::check::{Asts, Cx};
use crate::diag::Diagnostic;
use crate::items::{self, Declared, Visitor};
use crate::kinds;
use crate::source::{At, FileId};

/// A name in the wrong case (02 7.2).
pub const NAME_CASE: &str = "02-name-case";
/// A function named like a built-in function or question (11 4.5.1).
pub const BUILTIN_NAME: &str = "11-builtin-name";

/// Checks the case of every declared name.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for parsed in &asts.modules {
        let file = parsed.file;
        let mut names = Names { cx, file };
        for item in &parsed.ast.items {
            match &item.kind {
                ItemKind::Definition(d) => {
                    names.upper(&d.name, "a type name");
                    for p in &d.params {
                        names.upper(&p.name, "a type name");
                    }
                    names.pin_tables(&d.body);
                }
                ItemKind::Enum(e) => {
                    names.upper(&e.name, "a type name");
                    for m in &e.members {
                        if let EnumMemberKind::Variant { name, .. } = &m.kind {
                            names.upper(name, "a variant name");
                        }
                    }
                }
                ItemKind::Fn(f) => {
                    names.lower(&f.name, "a function name");
                    if builtins::is_function(&f.name.name) {
                        names.cx.report(Diagnostic::error(
                            BUILTIN_NAME,
                            At::new(file, f.name.span),
                            format!("`{}` is a built-in function", f.name.name),
                        ));
                    }
                    for p in &f.params {
                        names.lower(&p.name, "a parameter name");
                    }
                }
                ItemKind::Import(_) | ItemKind::Error => {}
            }
            items::walk_item(&mut names, item);
        }
    }
}

struct Names<'a> {
    cx: &'a mut Cx,
    file: FileId,
}

impl Names<'_> {
    fn upper(&mut self, name: &Ident, what: &str) {
        if name.quoted || name.name.is_empty() || is_upper_camel(&name.name) {
            return;
        }
        self.cx.report(Diagnostic::error(
            NAME_CASE,
            At::new(self.file, name.span),
            format!("{what} is UpperCamelCase: `{}`", upper_camel(&name.name)),
        ));
    }

    fn lower(&mut self, name: &Ident, what: &str) {
        if name.quoted || !name.name.chars().any(|c| c.is_ascii_uppercase()) {
            return;
        }
        self.cx.report(Diagnostic::error(
            NAME_CASE,
            At::new(self.file, name.span),
            format!("{what} is lower_snake_case: `{}`", snake_case(&name.name)),
        ));
    }
}

impl Names<'_> {
    /// The names a pin table declares: a row's pin when it is a plain pin (`.en`; a row
    /// declares it, 07 4.1.1), and each pool at its first row (07b 2).
    fn pin_tables(&mut self, body: &Block) {
        let mut rows = Vec::new();
        kinds::each_stmt(body, &mut |s| {
            if let StmtKind::Pins(t) = &s.kind {
                rows.extend(&t.rows);
            }
        });
        let mut pools = BTreeSet::new();
        for row in rows {
            if let [PathSegment::Member(name)] = row.pin.segments.as_slice()
                && row.pin.dotted
                && !name.quoted
                && name.name.chars().any(|c| c.is_ascii_uppercase())
            {
                self.cx.report(Diagnostic::error(
                    NAME_CASE,
                    At::new(self.file, name.span),
                    format!(
                        "a member name is lower_snake_case: `.{}`",
                        snake_case(&name.name)
                    ),
                ));
            }
            for entry in &row.pools {
                if pools.insert(entry.pool.name.clone()) {
                    self.upper(&entry.pool, "a pool name");
                }
            }
        }
    }
}

impl Visitor for Names<'_> {
    fn declared(&mut self, what: Declared, name: &Ident) {
        let what = match what {
            Declared::Binder => "a bound name",
            Declared::Check => "a check name",
            Declared::Case => "a case name",
        };
        self.lower(name, what);
    }
}

/// `Rail`, `I2cRole`, `X5R`: an upper-case letter first, and no `_`.
fn is_upper_camel(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase()) && !name.contains('_')
}

/// `buck_ic` as `BuckIc`, `rail` as `Rail`.
fn upper_camel(name: &str) -> String {
    name.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + c.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// `MaxVoltage` and `maxVoltage` as `max_voltage`, `VinMAX` as `vin_max` (as the parser
/// writes a member's).
fn snake_case(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower)
            {
                out.push('_');
            }
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cases_convert() {
        assert_eq!(upper_camel("buck_ic"), "BuckIc");
        assert_eq!(upper_camel("rail"), "Rail");
        assert_eq!(snake_case("MaxVoltage"), "max_voltage");
        assert_eq!(snake_case("VinMAX"), "vin_max");
        assert!(is_upper_camel("X5R") && is_upper_camel("I2cRole"));
        assert!(!is_upper_camel("Buck_Ic") && !is_upper_camel("rail"));
    }
}
