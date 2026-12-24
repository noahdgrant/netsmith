//! The spec's examples: every ```nsm block of `docs/spec/*.md`, checked as a fragment beside
//! the proof (design section 5, "Spec examples").
//!
//! The proof's names are put in scope by this helper, never by the language: for each name of
//! the proof that a block writes and neither defines nor imports, an import of it is added after
//! the block's text (imports are unordered, page 13 4.4), so the block's own offsets and lines
//! are unchanged.
//!
//! Each block is either clean or listed in [`EXPECTED`] with its diagnostics (rule and message)
//! and a one-line reason.

use std::collections::BTreeMap;
use std::path::PathBuf;

use netsmith_semantics::{Checked, check_fragment};

use crate::common::{proof, proof_options, spec_dir};

/// A block that is not clean: the page, the line of its first line of code, why, and its
/// diagnostics as `(rule, message)`, in order.
struct Expected {
    page: &'static str,
    line: usize,
    reason: &'static str,
    diagnostics: &'static [(&'static str, &'static str)],
}

const EXPECTED: &[Expected] = &[
    Expected {
        page: "01-values.md",
        line: 49,
        reason: "values shown alone: `.max_current` belongs to a definition the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`max_current` is not a member of this Example"),
        ],
    },
    Expected {
        page: "02-members.md",
        line: 21,
        reason: "`Color` is page 03's example enum, not in the proof",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Color`"),
        ],
    },
    Expected {
        page: "02-members.md",
        line: 44,
        reason: "paths shown alone, outside the definition whose members they name",
        diagnostics: &[
            ("02-not-a-member", "`supply` is not a member of this Example"),
            ("02-bare-name", "`supply` is not defined in any enclosing block; write `.supply` for a member of this block"),
            ("02-not-a-member", "`decoupling` is not a member of this Example"),
        ],
    },
    Expected {
        page: "02-members.md",
        line: 59,
        reason: "declarations shown alone: `supply` and `.width` belong to a definition the block does not write",
        diagnostics: &[
            ("02-bare-name", "`supply` is not defined in any enclosing block; write `.supply` for a member of this block"),
            ("02-not-a-member", "`width` is not a member of this Example"),
        ],
    },
    Expected {
        page: "03-enums.md",
        line: 53,
        reason: "names std's `Led` and page 03's `Color`, which the proof does not have",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Led`"),
            ("13-unknown-type", "there is no type `Color`"),
        ],
    },
    Expected {
        page: "03-enums.md",
        line: 63,
        reason: "a relation shown alone: its members belong to a definition the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`temp_min` is not a member of this Example"),
            ("02-not-a-member", "`dielectric` is not a member of this Example"),
        ],
    },
    Expected {
        page: "03-enums.md",
        line: 71,
        reason: "`SimClass` is defined in the next example",
        diagnostics: &[
            ("13-unknown-type", "there is no type `SimClass`"),
            ("13-unknown-type", "there is no type `SimClass`"),
        ],
    },
    Expected {
        page: "03-enums.md",
        line: 88,
        reason: "names std's `SimRole`, which the proof does not have yet",
        diagnostics: &[
            ("13-unknown-type", "there is no type `SimRole`"),
            ("13-unknown-type", "there is no type `SimRole`"),
        ],
    },
    Expected {
        page: "04-relations.md",
        line: 23,
        reason: "relations shown alone: their members belong to a definition the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`voltage` is not a member of this Example"),
            ("02-not-a-member", "`vcc` is not a member of this Example"),
            ("02-not-a-member", "`max_current` is not a member of this Example"),
            ("02-not-a-member", "`drop` is not a member of this Example"),
            ("02-not-a-member", "`current` is not a member of this Example"),
            ("02-not-a-member", "`resistance` is not a member of this Example"),
            ("02-not-a-member", "`drop` is not a member of this Example"),
            ("02-not-a-member", "`current` is not a member of this Example"),
            ("02-not-a-member", "`max_power` is not a member of this Example"),
            ("02-not-a-member", "`current` is not a member of this Example"),
            ("02-not-a-member", "`dcr` is not a member of this Example"),
            ("02-not-a-member", "`dcr` is not a member of this Example"),
        ],
    },
    Expected {
        page: "04-relations.md",
        line: 44,
        reason: "names std's `Led`, which the proof does not have yet",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Led`"),
        ],
    },
    Expected {
        page: "05-connections.md",
        line: 21,
        reason: "connections shown alone: their members belong to a definition the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`r1` is not a member of this Example"),
            ("02-not-a-member", "`led` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
            ("02-not-a-member", "`reg` is not a member of this Example"),
            ("02-not-a-member", "`header` is not a member of this Example"),
            ("02-not-a-member", "`chip` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
            ("02-not-a-member", "`r1` is not a member of this Example"),
            ("02-not-a-member", "`led` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
            ("02-not-a-member", "`decoupling` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
        ],
    },
    Expected {
        page: "05-connections.md",
        line: 32,
        reason: "names std's `Led`, which the proof does not have yet",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Led`"),
        ],
    },
    Expected {
        page: "06-definitions.md",
        line: 37,
        reason: "names std's `TwoLayer` and `Header1x2`, which the proof does not have yet",
        diagnostics: &[
            ("13-unknown-type", "there is no type `TwoLayer`"),
            ("13-unknown-type", "there is no type `Header1x2`"),
        ],
    },
    Expected {
        page: "07-pin-tables.md",
        line: 20,
        reason: "a part's pin table shown alone: a fragment's statements are a module",
        diagnostics: &[
            ("07-pins-outside-part", "a module has no pin table: only a part has pads, and its rows give them"),
        ],
    },
    Expected {
        page: "07-pin-tables.md",
        line: 55,
        reason: "a part's DC statements shown alone: a fragment's statements are a module",
        diagnostics: &[
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
            ("07-dc-outside-part", "a module has no DC statement: only a part or a generic states its DC physics"),
        ],
    },
    Expected {
        page: "07-pin-tables.md",
        line: 70,
        reason: "a part's order codes shown alone: a fragment's statements are a module",
        diagnostics: &[
            ("07-order-outside-part", "a module has no order codes: only a part is bought, and each of its rows is one code"),
        ],
    },
    Expected {
        page: "07b-pin-functions.md",
        line: 18,
        reason: "a part's pin table shown alone: a fragment's statements are a module",
        diagnostics: &[
            ("07-pins-outside-part", "a module has no pin table: only a part has pads, and its rows give them"),
        ],
    },
    Expected {
        page: "07b-pin-functions.md",
        line: 32,
        reason: "a part's offers shown alone, in a module, where only a part offers pins (owner, 2026-12-22); names std's `Uart` and `Spi`",
        diagnostics: &[
            ("07b-offer-outside-part", "only a part offers pins"),
            ("07b-offer-outside-part", "only a part offers pins"),
            ("07b-offer-outside-part", "only a part offers pins"),
            ("13-unknown-type", "there is no type `Uart`"),
            ("07b-offer-outside-part", "only a part offers pins"),
            ("13-unknown-type", "there is no type `Uart`"),
            ("07b-offer-outside-part", "only a part offers pins"),
            ("13-unknown-type", "there is no type `Spi`"),
            ("07b-offer-outside-part", "only a part offers pins"),
            ("13-unknown-type", "there is no type `Uart`"),
        ],
    },
    Expected {
        page: "07b-pin-functions.md",
        line: 51,
        reason: "a part's check shown alone: `.uart0` and `.twim0` are the offers of the next example",
        diagnostics: &[
            ("02-not-a-member", "`uart0` is not a member of this Example"),
            ("02-not-a-member", "`twim0` is not a member of this Example"),
        ],
    },
    Expected {
        page: "07b-pin-functions.md",
        line: 60,
        reason: "a board's statements shown alone: `.u`, `.console` and `.led_r` belong to a board the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`u` is not a member of this Example"),
            ("02-not-a-member", "`console` is not a member of this Example"),
            ("02-not-a-member", "`u` is not a member of this Example"),
            ("02-not-a-member", "`u` is not a member of this Example"),
            ("02-not-a-member", "`u` is not a member of this Example"),
            ("02-not-a-member", "`led_r` is not a member of this Example"),
            ("02-not-a-member", "`u` is not a member of this Example"),
            ("02-not-a-member", "`u` is not a member of this Example"),
        ],
    },
    Expected {
        page: "07b-pin-functions.md",
        line: 75,
        reason: "names std's `Uart`, `UartRole`, `Spi`, `SpiRole`, `Zflash` and `Tmp117`, which the proof does not have; `.divider` is left out with them",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Uart`"),
            ("13-unknown-type", "there is no type `UartRole`"),
            ("13-unknown-type", "there is no type `Spi`"),
            ("13-unknown-type", "there is no type `SpiRole`"),
            ("13-unknown-type", "there is no type `Zflash`"),
            ("13-unknown-type", "there is no type `Tmp117`"),
            ("02-not-a-member", "`divider` is not a member of this Logger"),
        ],
    },
    Expected {
        page: "08-catalogs.md",
        line: 20,
        reason: "the block is the proof's own `Resistor` and `CatalogResistor`, so two parts read the `resistor` catalog (passive.nsm, line 125)",
        diagnostics: &[
            ("08-catalog-two-parts", "the resistor catalog belongs to one part, and CatalogResistor reads it at line 125; CatalogResistor reads its own family"),
        ],
    },
    Expected {
        page: "08-catalogs.md",
        line: 56,
        reason: "names std's `Led` and page 03's `Color`, which the proof does not have",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Led`"),
            ("13-unknown-type", "there is no type `Color`"),
        ],
    },
    Expected {
        page: "09-check.md",
        line: 27,
        reason: "checks shown alone: their members belong to a part the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`temp_min` is not a member of this Example"),
            ("02-not-a-member", "`temp_max` is not a member of this Example"),
            ("09-brace-not-a-member", "`.temp_min` is not a member"),
            ("09-brace-not-a-member", "`.temp_max` is not a member"),
            ("02-not-a-member", "`sense` is not a member of this Example"),
            ("02-not-a-member", "`vout` is not a member of this Example"),
            ("02-not-a-member", "`max_dcr` is not a member of this Example"),
            ("02-not-a-member", "`dielectric` is not a member of this Example"),
        ],
    },
    Expected {
        page: "09-check.md",
        line: 45,
        reason: "names std's `Soldering`, which the proof does not have yet",
        diagnostics: &[
            ("13-unknown-type", "there is no type `Soldering`"),
            ("13-unknown-type", "there is no type `Soldering`"),
        ],
    },
    Expected {
        page: "10-circuit-questions.md",
        line: 20,
        reason: "sets shown alone: their members belong to a definition the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`uart0` is not a member of this Example"),
            ("02-not-a-member", "`twim0` is not a member of this Example"),
            ("02-not-a-member", "`decoupling` is not a member of this Example"),
            ("02-not-a-member", "`a` is not a member of this Example"),
        ],
    },
    Expected {
        page: "10-circuit-questions.md",
        line: 28,
        reason: "lines 1 to 6 are templates (`S`, `COND` and `EXPR` stand for a set, a condition and a value); the rest read members of a definition the block does not write",
        diagnostics: &[
            ("13-unknown-type", "there is no type `S`"),
            ("13-unknown-type", "there is no type `S`"),
            ("13-unknown-type", "there is no type `COND`"),
            ("13-unknown-type", "there is no type `S`"),
            ("13-unknown-type", "there is no type `EXPR`"),
            ("13-unknown-type", "there is no type `S`"),
            ("13-unknown-type", "there is no type `EXPR`"),
            ("13-unknown-type", "there is no type `S`"),
            ("13-unknown-type", "there is no type `COND`"),
            ("13-unknown-type", "there is no type `S`"),
            ("13-unknown-type", "there is no type `COND`"),
            ("02-not-a-member", "`bulk` is not a member of this Example"),
            ("02-not-a-member", "`bus` is not a member of this Example"),
            ("02-not-a-member", "`resistance` is not a member of this Example"),
            ("02-not-a-member", "`supply` is not a member of this Example"),
        ],
    },
    Expected {
        page: "11-functions.md",
        line: 48,
        reason: "statements shown alone: their members belong to a definition the block does not write, and `Enable` is the next example's enum",
        diagnostics: &[
            ("02-not-a-member", "`vin` is not a member of this Example"),
            ("02-not-a-member", "`dielectric` is not a member of this Example"),
            ("02-not-a-member", "`max_dcr` is not a member of this Example"),
            ("02-not-a-member", "`dcr` is not a member of this Example"),
            ("02-not-a-member", "`max_dcr` is not a member of this Example"),
            ("02-not-a-member", "`enable` is not a member of this Example"),
            ("13-unknown-type", "there is no type `Enable`"),
            ("02-not-a-member", "`ic` is not a member of this Example"),
            ("02-not-a-member", "`ic` is not a member of this Example"),
            ("02-not-a-member", "`vin` is not a member of this Example"),
            ("02-not-a-member", "`enable` is not a member of this Example"),
            ("02-not-a-member", "`ic` is not a member of this Example"),
            ("02-not-a-member", "`vin` is not a member of this Example"),
            ("02-not-a-member", "`ic` is not a member of this Example"),
        ],
    },
    Expected {
        page: "11-functions.md",
        line: 80,
        reason: "relations shown alone: `.bias_ratio` and `.bias` belong to a definition the block does not write",
        diagnostics: &[
            ("02-not-a-member", "`bias_ratio` is not a member of this Example"),
            ("02-not-a-member", "`bias` is not a member of this Example"),
        ],
    },
    Expected {
        page: "11-functions.md",
        line: 100,
        reason: "names std's `LdoIc`, which the proof does not have yet",
        diagnostics: &[
            ("13-unknown-type", "there is no type `LdoIc`"),
        ],
    },
    Expected {
        page: "13-imports-and-files.md",
        line: 21,
        reason: "a file of a project: `src::sensors` and `shared::env` are not beside the fragment, and std's `Led` is not in the proof",
        diagnostics: &[
            ("13-unknown-name", "`proof::passive` has no `Led`"),
            ("13-unknown-module", "there is no module `src::sensors`"),
            ("13-unknown-module", "there is no module `shared::env`"),
        ],
    },
    Expected {
        page: "13-imports-and-files.md",
        line: 56,
        reason: "a file of a project: `src::power` and `shared::env` are not beside the fragment, and std's `Led` is not in the proof",
        diagnostics: &[
            ("13-unknown-module", "there is no module `std::parts::passive`"),
            ("13-unknown-module", "there is no module `src::power`"),
            ("13-unknown-module", "there is no module `shared::env`"),
        ],
    },
    Expected {
        page: "14-cases-and-time.md",
        line: 22,
        reason: "a board's statements shown alone: a fragment's statements are a module, and `.io` and `.core` belong to a board the block does not write",
        diagnostics: &[
            ("14-case-outside-board", "only a board states a case: it names a state of the board's supplies"),
            ("02-not-a-member", "`io` is not a member of this Example"),
            ("02-not-a-member", "`core` is not a member of this Example"),
            ("09-brace-not-a-member", "`.core` is not a member"),
            ("09-brace-not-a-member", "`.io` is not a member"),
        ],
    },
    Expected {
        page: "14-cases-and-time.md",
        line: 46,
        reason: "names std's `UsbPower`, `CoinCell`, `Ldo` and `SupplyMonitor`, which the proof does not have; `.load` and `.backup` are left out (`// ...`)",
        diagnostics: &[
            ("13-unknown-type", "there is no type `UsbPower`"),
            ("13-unknown-type", "there is no type `CoinCell`"),
            ("13-unknown-type", "there is no type `Ldo`"),
            ("13-unknown-type", "there is no type `SupplyMonitor`"),
            ("02-not-a-member", "`load` is not a member of this Logger"),
            ("02-not-a-member", "`backup` is not a member of this Logger"),
        ],
    },
];

/// A ```nsm block of a spec page.
struct Block {
    page: String,
    line: usize,
    code: String,
}

/// Every ```nsm block of `docs/spec/*.md`, in the order of the pages. A block's line is the
/// line of its first line of code.
fn blocks() -> Vec<Block> {
    let mut pages: Vec<PathBuf> = std::fs::read_dir(spec_dir())
        .expect("docs/spec exists")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    pages.sort();
    let mut out = Vec::new();
    for page in pages {
        let name = page
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        let text = std::fs::read_to_string(&page).expect("a page reads");
        let mut current: Option<(usize, String)> = None;
        for (i, line) in text.lines().enumerate() {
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
                        let (line, code) = current.take().expect("in a block");
                        out.push(Block {
                            page: name.clone(),
                            line,
                            code,
                        });
                    } else {
                        code.push_str(line);
                        code.push('\n');
                    }
                }
            }
        }
    }
    out
}

/// The definitions and enums of the proof: name to module path (`Rail` to `proof::sources`).
fn proof_names() -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for (path, file) in &proof().modules {
        for line in file.text.lines() {
            if let Some(name) = defined_name(line) {
                names.insert(name.to_string(), path.to_string());
            }
        }
    }
    names
}

/// The name a line defines at the top of a file: `part Capacitor {` defines `Capacitor`.
fn defined_name(line: &str) -> Option<&str> {
    let mut words = line.split(|c: char| !(c.is_alphanumeric() || c == '_'));
    let kind = words.next()?;
    if !matches!(
        kind,
        "part" | "module" | "interface" | "generic" | "enum" | "board" | "system"
    ) {
        return None;
    }
    words.next().filter(|w| !w.is_empty())
}

/// The words of a text that may be names: runs of letters, digits and `_`, outside strings and
/// comments.
fn words(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for line in code.lines() {
        let line = line.split("//").next().unwrap_or("");
        let mut in_string = false;
        let mut start = None;
        for (i, c) in line.char_indices() {
            let word = c.is_alphanumeric() || c == '_';
            if c == '"' {
                in_string = !in_string;
            }
            match (start, word && !in_string) {
                (None, true) => start = Some(i),
                (Some(s), false) => {
                    out.push(&line[s..i]);
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            out.push(&line[s..]);
        }
    }
    out
}

/// The block with an import of every proof name it writes and neither defines nor imports.
fn with_proof_names(code: &str, names: &BTreeMap<String, String>) -> String {
    let defined: Vec<&str> = code
        .lines()
        .filter_map(|l| defined_name(l.trim_start()))
        .collect();
    let imported: Vec<&str> = code
        .lines()
        .filter(|l| l.trim_start().starts_with("import "))
        .flat_map(words)
        .collect();
    let mut wanted: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for word in words(code) {
        if let Some(module) = names.get(word)
            && !defined.contains(&word)
            && !imported.contains(&word)
        {
            let list = wanted.entry(module.as_str()).or_default();
            if !list.contains(&word) {
                list.push(word);
            }
        }
    }
    let mut out: String = code
        .lines()
        .map(|l| format!("{}\n", std_to_proof(l, names)))
        .collect();
    for (module, list) in wanted {
        out.push_str(&format!("import {module}::{{{}}}\n", list.join(", ")));
    }
    out
}

/// An import from std of a name the proof has, read from the proof's module instead:
/// `import std::sources::Rail` is `import proof::sources::Rail`. Std's modules are not the
/// proof's, so the module is that of the first name the proof has; any other line is as it is.
fn std_to_proof(line: &str, names: &BTreeMap<String, String>) -> String {
    let Some(rest) = line.strip_prefix("import std::") else {
        return line.to_string();
    };
    let path_end = match rest.find('{') {
        Some(_) => rest.find('}').map_or(rest.len(), |i| i + 1),
        None => rest
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(rest.len()),
    };
    let (path, tail) = rest.split_at(path_end);
    let Some(split) = path.rfind("::") else {
        return line.to_string();
    };
    let list = &path[split + 2..];
    let Some(module) = words(list).into_iter().find_map(|w| names.get(w)) else {
        return line.to_string();
    };
    format!("import {module}::{list}{tail}")
}

fn check_block(block: &Block, names: &BTreeMap<String, String>) -> Checked {
    check_fragment(
        &with_proof_names(&block.code, names),
        &proof(),
        &proof_options(),
    )
}

fn found(checked: &Checked) -> Vec<(String, String)> {
    checked
        .diagnostics
        .iter()
        .map(|d| (d.rule.to_string(), d.message.clone()))
        .collect()
}

#[test]
fn the_blocks_are_found() {
    let blocks = blocks();
    assert!(blocks.len() > 40, "{} blocks", blocks.len());
    for e in EXPECTED {
        assert!(
            blocks.iter().any(|b| b.page == e.page && b.line == e.line),
            "{}:{} is no block",
            e.page,
            e.line
        );
    }
}

/// Every block is clean, or has exactly the diagnostics [`EXPECTED`] lists for it.
#[test]
fn every_example_checks_as_expected() {
    let names = proof_names();
    let mut failures = Vec::new();
    for block in blocks() {
        let checked = check_block(&block, &names);
        let got = found(&checked);
        let want: Vec<(String, String)> = EXPECTED
            .iter()
            .find(|e| e.page == block.page && e.line == block.line)
            .map(|e| {
                assert!(!e.reason.is_empty());
                e.diagnostics
                    .iter()
                    .map(|(r, m)| (r.to_string(), m.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if got != want {
            failures.push(format!(
                "{}:{}:\n  want {want:?}\n  got  {got:?}\n{}",
                block.page,
                block.line,
                checked.render()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} blocks differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
