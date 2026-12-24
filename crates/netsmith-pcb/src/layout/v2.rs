//! Version 2 of the layout file (P4 of the physical spec): its keys as read, and its text as
//! written. Version 1 is read by the serde shape of [`super::BoardLayout`] itself.
//!
//! An entry's keys are `at`, `turn`, `side`, `lock` and `label` (a side, a place, or hidden); `source` is kept only as
//! `source = "import"` ([`super::IMPORT_SOURCE`]), which lets two parts the KiCad import placed
//! share courtyard area, until a waiver in the physical file says that instead. A board's table
//! has `seed`, `parts`, and the `keepouts`, `cutouts` and `waive` tables of version 1, which stay
//! here until the physical file holds them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    BoardLayout, DesignatorEntry, Face, IMPORT_SOURCE, KeepoutPlace, LayoutError, PartPlace,
    ShapePlace, TextSide, Waiver, child,
};

/// A board's table as version 2 has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Board {
    #[serde(default)]
    seed: Option<u32>,
    #[serde(default)]
    parts: BTreeMap<String, Entry>,
    #[serde(default)]
    keepouts: BTreeMap<String, KeepoutPlace>,
    #[serde(default)]
    cutouts: BTreeMap<String, ShapePlace>,
    #[serde(default)]
    waive: BTreeMap<String, Waiver>,
}

/// A part's entry as version 2 has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    at: [f64; 2],
    #[serde(default)]
    turn: f64,
    #[serde(default)]
    side: Face,
    #[serde(default)]
    lock: bool,
    #[serde(default)]
    label: Option<Label>,
    #[serde(default)]
    source: Option<String>,
}

/// The `label` of an entry: one of a side, a place (with a turn), or hidden (P4 4.5).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Label {
    side: Option<TextSide>,
    at: Option<[f64; 2]>,
    turn: Option<f64>,
    hidden: Option<bool>,
}

impl Board {
    /// The board's layout, or the first entry that is wrong in itself: a label of two forms,
    /// or a `source` other than `"import"`. `text` is the file's, for the line of an entry.
    pub(super) fn into_layout(
        self,
        text: &str,
        file: &str,
        board: &str,
    ) -> Result<BoardLayout, LayoutError> {
        let lines = super::Layout::part_lines(text, board);
        let mut parts = BTreeMap::new();
        for (path, entry) in self.parts {
            let at_line = |message: String| LayoutError::Parse {
                file: lines
                    .get(&path)
                    .map_or_else(|| file.to_string(), |line| format!("{file}:{line}")),
                message: format!("[{board}.parts.{}]: {message}", key(&path)),
            };
            let (text, designator, hidden) = match entry.label {
                None => (None, None, false),
                Some(Label {
                    side: Some(side),
                    at: None,
                    turn: None,
                    hidden: None,
                }) => (Some(side), None, false),
                Some(Label {
                    side: None,
                    at: Some(at),
                    turn,
                    hidden: None,
                }) => (
                    None,
                    Some(DesignatorEntry {
                        at,
                        turn: turn.unwrap_or(0.0),
                    }),
                    false,
                ),
                // `hidden = false` says what no label says.
                Some(Label {
                    side: None,
                    at: None,
                    turn: None,
                    hidden: Some(hidden),
                }) => (None, None, hidden),
                Some(Label {
                    side: None,
                    at: None,
                    turn: Some(_),
                    hidden: None,
                }) => {
                    return Err(at_line(
                        "the label gives a `turn` and no `at`: a turned label is a place, `label = { at = [dx, dy], turn = 90 }`".to_string(),
                    ));
                }
                Some(_) => {
                    return Err(at_line(
                        "a label is a side, a place, or hidden: give one".to_string(),
                    ));
                }
            };
            if let Some(source) = entry.source.as_deref().filter(|s| *s != IMPORT_SOURCE) {
                return Err(at_line(format!(
                    "`source` is \"{source}\", and version 2 keeps `source` only as \"{IMPORT_SOURCE}\", which `netsmith routes import` writes: remove it"
                )));
            }
            parts.insert(
                path,
                PartPlace {
                    at: entry.at,
                    turn: entry.turn,
                    side: entry.side,
                    text,
                    designator,
                    hidden,
                    lock: entry.lock,
                    source: entry.source,
                },
            );
        }
        Ok(BoardLayout {
            seed: self.seed,
            parts,
            keepouts: self.keepouts,
            cutouts: self.cutouts,
            waivers: self.waive,
        })
    }
}

/// The error of a board's table that serde refused, as the file's line and the key's name where
/// the key is unknown (P4's table of errors), else as serde says it.
pub(super) fn error(text: &str, file: &str, board: &str, message: &str) -> LayoutError {
    let unknown = message
        .strip_prefix("unknown field `")
        .and_then(|rest| rest.split_once('`'));
    let Some((name, expected)) = unknown else {
        return LayoutError::Parse {
            file: file.to_string(),
            message: format!("[{board}]: {message}"),
        };
    };
    let (has, hint) = if expected.contains("`hidden`") {
        (
            "a label has a side, a place (`at` and `turn`), or hidden",
            "",
        )
    } else if expected.contains("`turn`") {
        (
            "an entry has at, turn, side, lock, label",
            match name {
                "rotation" => "; version 2 calls `rotation` `turn`",
                "text" => "; version 2 says `text = \"left\"` as `label = { side = \"left\" }`",
                "designator" => {
                    "; version 2 says the `designator` table as `label = { at = [dx, dy], turn = 90 }`"
                }
                _ => "",
            },
        )
    } else {
        (
            "a board's table has seed, parts, keepouts, cutouts, waive",
            "",
        )
    };
    LayoutError::Parse {
        file: key_line(text, board, name)
            .map_or_else(|| file.to_string(), |line| format!("{file}:{line}")),
        message: format!("unknown key `{name}`; {has}{hint}"),
    }
}

/// The line, from 1, of the first key `name` inside the board's table.
fn key_line(text: &str, board: &str, name: &str) -> Option<usize> {
    let document = toml::de::DeTable::parse(text).ok()?;
    let table = child(document.get_ref(), board)?;
    fn find(table: &toml::de::DeTable<'_>, name: &str) -> Option<usize> {
        table.iter().find_map(|(k, v)| {
            if k.get_ref().as_ref() == name {
                return Some(k.span().start);
            }
            v.get_ref().as_table().and_then(|t| find(t, name))
        })
    }
    let offset = find(table, name)?;
    Some(text[..offset.min(text.len())].matches('\n').count() + 1)
}

/// A key as TOML writes it: bare where it may be, else quoted.
pub(super) fn key(name: &str) -> String {
    let bare = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        name.to_string()
    } else {
        toml::Value::String(name.to_string()).to_string()
    }
}

/// A number as the file writes it.
fn number(v: f64) -> String {
    toml::Value::Float(v + 0.0).to_string()
}

/// The `keepouts`, `cutouts` and `waive` tables of a board, which version 2 writes as version 1
/// did.
#[derive(Serialize)]
struct Rest<'a> {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    keepouts: &'a BTreeMap<String, KeepoutPlace>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    cutouts: &'a BTreeMap<String, ShapePlace>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    waive: &'a BTreeMap<String, Waiver>,
}

/// The text of one board's table, each part's entry with the keys it needs, a blank line before
/// each table.
pub(super) fn board_text(name: &str, board: &BoardLayout) -> String {
    let head = key(name);
    let mut out = String::new();
    if let Some(seed) = board.seed {
        out.push_str(&format!("\n[{head}]\nseed = {seed}\n"));
    }
    for (path, p) in &board.parts {
        out.push_str(&format!("\n[{head}.parts.{}]\n", key(path)));
        out.push_str(&format!(
            "at = [{}, {}]\n",
            number(p.at[0]),
            number(p.at[1])
        ));
        if p.turn != 0.0 {
            out.push_str(&format!("turn = {}\n", number(p.turn)));
        }
        if p.side == Face::Bottom {
            out.push_str("side = \"bottom\"\n");
        }
        if p.lock {
            out.push_str("lock = true\n");
        }
        match (p.hidden, p.designator, p.text) {
            (true, _, _) => out.push_str("label = { hidden = true }\n"),
            (false, Some(d), _) if d.turn != 0.0 => out.push_str(&format!(
                "label = {{ at = [{}, {}], turn = {} }}\n",
                number(d.at[0]),
                number(d.at[1]),
                number(d.turn)
            )),
            (false, Some(d), _) => out.push_str(&format!(
                "label = {{ at = [{}, {}] }}\n",
                number(d.at[0]),
                number(d.at[1])
            )),
            (false, None, None) => {}
            (false, None, Some(side)) => out.push_str(&format!(
                "label = {{ side = \"{}\" }}\n",
                match side {
                    TextSide::Above => "above",
                    TextSide::Below => "below",
                    TextSide::Left => "left",
                    TextSide::Right => "right",
                }
            )),
        }
        if p.is_imported() {
            out.push_str(&format!("source = \"{IMPORT_SOURCE}\"\n"));
        }
    }
    let rest = Rest {
        keepouts: &board.keepouts,
        cutouts: &board.cutouts,
        waive: &board.waivers,
    };
    if !(rest.keepouts.is_empty() && rest.cutouts.is_empty() && rest.waive.is_empty()) {
        let mut wrapper = BTreeMap::new();
        wrapper.insert(name, rest);
        out.push('\n');
        out.push_str(&toml::to_string(&wrapper).expect("a layout is plain tables"));
    }
    out
}
