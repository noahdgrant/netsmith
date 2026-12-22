//! The spec's examples: every ```nsm block of `docs/spec/*.md` and every
//! `docs/spec/proof/*.nsm` file.

use crate::common::{messages_of, nsm_blocks, spec_examples};
use netsmith_syntax::{LineIndex, parse_file, parse_fragment};

#[test]
fn the_examples_are_found() {
    let examples = spec_examples();
    let proofs = examples
        .iter()
        .filter(|e| e.file.extension().is_some_and(|x| x == "nsm"))
        .count();
    assert_eq!(proofs, 5);
    assert!(examples.len() > 40, "{} examples", examples.len());
    assert_eq!(
        nsm_blocks("text\n```nsm\n.a &= 1V\n```\n```csv\nx\n```\n  ```nsm\nb\n  ```\n"),
        [(3, ".a &= 1V\n".to_string()), (9, "b\n".to_string())]
    );
}

/// Every example parses with no error. Phase 3 turns this on, once the statements of
/// `statements.rs` and `tables.rs` are parsed (they report "not parsed yet" until then) and
/// the examples that elide with `...` are settled.
#[test]
#[ignore = "phase 3: needs every statement kind parsed"]
fn every_example_parses() {
    let mut failures = Vec::new();
    for example in spec_examples() {
        let is_file = example.file.extension().is_some_and(|x| x == "nsm");
        let diags = if is_file {
            parse_file(&example.code).1
        } else {
            parse_fragment(&example.code).1
        };
        if diags.is_empty() {
            continue;
        }
        let lines = LineIndex::new(&example.code);
        for (d, message) in diags.iter().zip(messages_of(&diags)) {
            let (line, col) = lines.line_col(&example.code, d.span.start);
            failures.push(format!(
                "{}:{}:{col}: {message}",
                example.file.display(),
                example.line + line - 1
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} errors:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
