//! [`Rule::UnusedImport`]: a name an import brings into a file that the file never writes
//! (page 13, 4.2.5). A name is used when the file writes it anywhere but in its imports, as a
//! bare name: a type, an enum before `::`, a function. The providers of a generic need no
//! import (13 4.4.1), so an import is never used for them alone.

use std::collections::BTreeSet;

use netsmith_semantics::At;
use netsmith_syntax::ast::ItemKind;

use super::{Context, written_names};
use crate::{Lint, Rule};

pub(crate) fn lint(cx: &Context) -> Vec<Lint> {
    let mut out = Vec::new();
    for file in &cx.files {
        let written: BTreeSet<String> = written_names(file).into_iter().map(|(n, _)| n).collect();
        for item in &file.ast.items {
            let ItemKind::Import(import) = &item.kind else {
                continue;
            };
            let module = import
                .module
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>()
                .join("::");
            for name in &import.names {
                if name.name.is_empty() || written.contains(&name.name) {
                    continue;
                }
                out.push(cx.lint(
                    Rule::UnusedImport,
                    At::new(file.id, name.span),
                    format!(
                        "`{}` is imported from `{module}` and never used in this file; delete it from the import",
                        name.name
                    ),
                ));
            }
        }
    }
    out
}
