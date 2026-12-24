//! Rust knows electricity and graphs; std knows parts (design 2). No string of the crate's
//! `src/` names a member, a definition or an enum variant of the std files these tests read
//! (the proof, both stages' fixtures and the ports) by its spelling: only page 12's built-ins,
//! the built-in enums' variants, the members of the built-ins written in the language (P9's
//! process and areas, `netsmith_semantics::PRELUDE`) and the DC elements' operands may be named.

use std::collections::BTreeSet;
use std::path::Path;

use crate::common::{manifest_dir, std_dirs};

/// Page 12's built-in members (12 2.1, 2.2).
const BUILT_IN: &[&str] = &[
    "designator",
    "mpn",
    "manufacturer",
    "package",
    "assembly",
    "fitted",
    "kind",
    "label",
    "net",
    "current",
    "pin",
];

/// The pin kinds a pin table's row writes.
const PIN_KINDS: &[&str] = &[
    "power",
    "passive",
    "input",
    "output",
    "bidirectional",
    "tri_state",
    "open_drain",
    "no_connect",
];

/// The names std defines: its definitions and enums, their members and pins, and the enums'
/// variants.
#[derive(Debug, Default)]
struct Names {
    /// Definitions, enums and variants: written as they are, a word of their own.
    types: BTreeSet<String>,
    /// Members and pins: written after a dot, or alone.
    members: BTreeSet<String>,
    /// The DC elements' operands, which Rust may name.
    operands: BTreeSet<String>,
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The word at the start of `s`.
fn word(s: &str) -> &str {
    let end = s.find(|c: char| !is_ident(c)).unwrap_or(s.len());
    &s[..end]
}

/// Reads the names of one `.nsm` file: each line with its comment cut off.
fn read_names(text: &str, names: &mut Names) {
    let mut in_enum = false;
    let mut in_dc = false;
    for raw in text.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if in_dc || line.starts_with("dc ") {
            // `dc diode(anode: .anode, ...)`, over one line or several.
            let args = line.split_once('(').map_or(line, |(_, a)| a);
            for piece in args.split(',') {
                if let Some((name, _)) = piece.split_once(':') {
                    let name = name.trim();
                    if !name.is_empty() && name.chars().all(is_ident) {
                        names.operands.insert(name.to_string());
                    }
                }
            }
            in_dc = !line.contains(')');
            continue;
        }
        for key in ["part ", "generic ", "interface ", "module ", "enum "] {
            if let Some(rest) = line.strip_prefix(key) {
                names.types.insert(word(rest).to_string());
                in_enum = key == "enum ";
            }
        }
        if in_enum {
            if line.starts_with('}') {
                in_enum = false;
            } else if line.starts_with(|c: char| c.is_ascii_uppercase()) {
                names.types.insert(word(line).to_string());
            }
        }
        let decl = line.strip_prefix("offer ").unwrap_or(line);
        if let Some(rest) = decl.strip_prefix('.') {
            let name = word(rest);
            let after = rest[name.len()..].trim_start();
            let pin_row = PIN_KINDS.iter().any(|k| word(after) == *k);
            if after.starts_with(':') || pin_row {
                names.members.insert(name.to_string());
            }
        }
    }
}

fn read_dir(dir: &Path, names: &mut Names) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{} reads: {e}", dir.display()))
        .map(|e| e.expect("an entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            read_dir(&path, names);
        } else if path.extension().is_some_and(|e| e == "nsm") {
            let text = std::fs::read_to_string(&path).expect("a source reads");
            read_names(&text, names);
        }
    }
}

fn std_names() -> Names {
    let mut names = Names::default();
    for dir in std_dirs() {
        read_dir(&dir, &mut names);
    }
    // The members of the built-ins written in the language (P9: the process, the areas) are
    // the language's own names, not std's.
    let mut builtins = Names::default();
    read_names(netsmith_semantics::PRELUDE, &mut builtins);
    let allowed: BTreeSet<String> = BUILT_IN
        .iter()
        .map(|s| s.to_string())
        .chain(names.operands.iter().cloned())
        .chain(builtins.members.iter().cloned())
        .collect();
    names.members.retain(|m| !allowed.contains(m));
    names
}

/// The string literals of Rust source, with comments skipped and the `#[cfg(test)]` module
/// at the end of a file left out.
fn literals(src: &str) -> Vec<String> {
    let src = src.split("#[cfg(test)]").next().unwrap_or(src);
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '\'' => {
                // A char literal ('"', '\''), or a lifetime, which has no closing quote.
                if chars.get(i + 1) == Some(&'\\') {
                    i += 4;
                } else if chars.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            'r' if chars.get(i + 1) == Some(&'#') || chars.get(i + 1) == Some(&'"') => {
                let mut hashes = 0;
                let mut j = i + 1;
                while chars.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                if chars.get(j) != Some(&'"') || (i > 0 && is_ident(chars[i - 1])) {
                    i += 1;
                    continue;
                }
                let close: String = std::iter::once('"').chain((0..hashes).map(|_| '#')).collect();
                let rest: String = chars[j + 1..].iter().collect();
                let end = rest.find(&close).expect("a raw string closes");
                out.push(rest[..end].to_string());
                i = j + 1 + rest[..end].chars().count() + close.chars().count();
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                out.push(s);
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// The std names `literal` spells: a member alone or after a dot, a type as a word.
fn hits(literal: &str, names: &Names) -> Vec<String> {
    let mut found = Vec::new();
    if names.members.contains(literal) || names.types.contains(literal) {
        found.push(literal.to_string());
    }
    let bytes: Vec<char> = literal.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if !is_ident(bytes[i]) || (i > 0 && is_ident(bytes[i - 1])) {
            i += 1;
            continue;
        }
        let rest: String = bytes[i..].iter().collect();
        let w = word(&rest).to_string();
        let dotted = i > 0 && bytes[i - 1] == '.';
        if (dotted && names.members.contains(&w)) || names.types.contains(&w) {
            found.push(w.clone());
        }
        i += w.chars().count().max(1);
    }
    found
}

#[test]
fn no_string_of_the_stage_names_std() {
    let names = std_names();
    assert!(names.types.contains("Capacitor") && names.members.contains("voltage"));
    assert!(!names.members.contains("designator") && !names.members.contains("anode"));
    let src = manifest_dir().join("src");
    let mut found = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(&src)
        .expect("src reads")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    for path in files {
        let text = std::fs::read_to_string(&path).expect("a source reads");
        for literal in literals(&text) {
            for name in hits(&literal, &names) {
                let file = path.file_name().unwrap().to_string_lossy();
                found.push(format!("{file}: \"{literal}\" names {name}"));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_string_that_names_std_is_found() {
    let names = std_names();
    let src = r##"
        // ".voltage" in a comment is not a string
        fn f() -> [&'static str; 5] {
            ['"'; 1];
            ["voltage", "{}.peak", "a Rail of it", r#"Color::Red"#, ".current of {}"]
        }
    "##;
    let found: Vec<String> = literals(src)
        .iter()
        .flat_map(|l| hits(l, &names))
        .collect();
    assert_eq!(found, ["voltage", "peak", "Rail", "Color", "Red"]);
}
