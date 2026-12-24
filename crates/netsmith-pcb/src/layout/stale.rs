//! Entries the source no longer has (P4 4.3): a part's entry whose path the board does not
//! have, and a table for a board the source does not have, are read past with a note, and the
//! next tool write of the file leaves them out. A part that was renamed takes its old entry when
//! the match is certain (question 19 (c)): one stale entry and one part with no entry, of the
//! same footprint, each pad on the net the old part's pad was on. The layout file does not hold
//! the nets of a part, so the match reads them from what the last build knew of the board's
//! parts ([`PartsRecord`], kept by `netsmith_fabricate::parts_record`); anything less certain is
//! a stale entry, which `netsmith layout rename OLD NEW` carries by hand.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use netsmith_core::Design;

use super::{Layout, bank_renames};

/// What a build knew of one part, to know it again under another path (P4 4.3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartFacts {
    /// The footprint's library id (`Resistor_SMD:R_0402_1005Metric`).
    pub footprint: String,
    /// The net of each of its pins that is on one, by the pin's number.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pads: BTreeMap<String, String>,
}

/// The parts of one board, by path, as a build had them.
pub type PartsRecord = BTreeMap<String, PartFacts>;

/// The facts of every part of `design` that `footprint_of` gives a footprint for (artwork and a
/// part with no mapping have none, and are left out).
pub fn part_facts(
    design: &Design,
    footprint_of: impl Fn(&netsmith_core::Part) -> Option<String>,
) -> PartsRecord {
    let path_of: BTreeMap<&str, &str> = design
        .parts
        .iter()
        .map(|p| (p.refdes.as_str(), p.path.as_str()))
        .collect();
    let mut pads: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
    for net in &design.nets {
        for pin in &net.pins {
            if let Some(path) = path_of.get(pin.refdes.as_str()) {
                pads.entry(path)
                    .or_default()
                    .insert(pin.pin.clone(), net.name.clone());
            }
        }
    }
    design
        .parts
        .iter()
        .filter_map(|p| {
            Some((
                p.path.clone(),
                PartFacts {
                    footprint: footprint_of(p)?,
                    pads: pads.remove(p.path.as_str()).unwrap_or_default(),
                },
            ))
        })
        .collect()
}

/// `` `a`, `b` ``.
fn list(names: &[String]) -> String {
    names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Layout {
    /// Carry each entry of the board of `design` whose path the board no longer has to the part
    /// it certainly is now (P4 4.3.2): the one part with no entry whose facts in `now` are the
    /// stale path's in `before` (the same footprint, each pin on the same net), when no other
    /// stale entry matches that part too. Gives `(old, new)` for each entry carried, in the
    /// order of the old paths; an entry whose match is not certain stays where it is, stale.
    pub fn carry_renames(
        &mut self,
        design: &Design,
        now: &PartsRecord,
        before: &PartsRecord,
    ) -> Vec<(String, String)> {
        let Some(table) = self.boards.get_mut(&design.name) else {
            return Vec::new();
        };
        let paths: BTreeSet<&str> = design.parts.iter().map(|p| p.path.as_str()).collect();
        let free: Vec<&str> = paths
            .iter()
            .copied()
            .filter(|p| !table.parts.contains_key(*p))
            .collect();
        // The one free part each stale entry matches, and how many stale entries match each
        // free part.
        let mut matched: Vec<(String, &str)> = Vec::new();
        let mut claims: BTreeMap<&str, usize> = BTreeMap::new();
        for stale in table.parts.keys().filter(|k| !paths.contains(k.as_str())) {
            let Some(was) = before.get(stale) else {
                continue;
            };
            let same: Vec<&str> = free
                .iter()
                .copied()
                .filter(|p| now.get(*p) == Some(was))
                .collect();
            for p in &same {
                *claims.entry(p).or_default() += 1;
            }
            if let [one] = same[..] {
                matched.push((stale.clone(), one));
            }
        }
        let mut carried = Vec::new();
        for (old, new) in matched {
            if claims.get(new) != Some(&1) {
                continue;
            }
            let entry = table
                .parts
                .remove(&old)
                .expect("a stale entry is in the table");
            table.parts.insert(new.to_string(), entry);
            carried.push((old, new.to_string()));
        }
        carried
    }

    /// Take out the entries of the board of `design` whose path the board does not have (P4
    /// 4.3.1), and give the note that names them; `None` when there are none. `file` names the
    /// layout file.
    pub fn drop_stale_parts(&mut self, design: &Design, file: &str) -> Option<String> {
        let table = self.boards.get_mut(&design.name)?;
        let known: Vec<String> = design.parts.iter().map(|p| p.path.clone()).collect();
        let stale: Vec<String> = table
            .parts
            .keys()
            .filter(|k| !known.contains(k))
            .cloned()
            .collect();
        if stale.is_empty() {
            return None;
        }
        for path in &stale {
            table.parts.remove(path);
        }
        let one = stale.len() == 1;
        Some(format!(
            "{file}: the board `{}` has no part {}, so the entr{} {} read past and the next write of the file leaves {} out{}; if a part was renamed, `netsmith layout rename OLD NEW` carries its entry to the new path",
            design.name,
            list(&stale),
            if one { "y" } else { "ies" },
            if one { "is" } else { "are" },
            if one { "it" } else { "them" },
            bank_renames(&stale, &known),
        ))
    }

    /// Take out the tables of the boards that are not among `boards`, the boards of the source
    /// (P4 4.3.3), and give the note that names them; `None` when there are none.
    pub fn drop_stale_boards(&mut self, boards: &[&str], file: &str) -> Option<String> {
        let stale: Vec<String> = self
            .boards
            .keys()
            .filter(|k| !boards.contains(&k.as_str()))
            .cloned()
            .collect();
        if stale.is_empty() {
            return None;
        }
        for name in &stale {
            self.boards.remove(name);
        }
        let one = stale.len() == 1;
        let known: Vec<String> = boards.iter().map(ToString::to_string).collect();
        Some(format!(
            "{file}: has a table for the board{} {}, which this source does not have (its boards: {}), so {} read past and the next write of the file leaves {} out",
            if one { "" } else { "s" },
            list(&stale),
            list(&known),
            if one { "it is" } else { "they are" },
            if one { "it" } else { "them" },
        ))
    }

    /// Move the entry of the part at `old` on the board `board` to `new`, keeping all it says
    /// (`netsmith layout rename`). Refused, with the layout as it was, when the board has no
    /// entry at `old` or one at `new` already.
    pub fn rename(&mut self, board: &str, old: &str, new: &str) -> Result<(), String> {
        let table = self
            .boards
            .get_mut(board)
            .filter(|t| t.parts.contains_key(old))
            .ok_or_else(|| format!("the layout file has no entry of `{old}` on `{board}`"))?;
        if table.parts.contains_key(new) {
            return Err(format!(
                "`{new}` has an entry already: remove one of the two (`netsmith layout set`, or by hand) and rename again"
            ));
        }
        let entry = table.parts.remove(old).expect("looked for above");
        table.parts.insert(new.to_string(), entry);
        Ok(())
    }
}

/// `text`, a layout file, with the header of the entry of `old` on the board `board` naming
/// `new` instead, so that the comments round the entry stay with it when the layout with the
/// entry renamed is written over this text ([`Layout::to_text_over`]). A text with no such
/// header is returned as it is.
pub fn rename_in_text(text: &str, board: &str, old: &str, new: &str) -> String {
    let Some(line) = Layout::part_lines(text, board).get(old).copied() else {
        return text.to_string();
    };
    let header = format!("[{}.parts.{}]", super::v2::key(board), super::v2::key(new));
    text.split_inclusive('\n')
        .enumerate()
        .map(|(i, l)| {
            if i + 1 == line && l.trim_start().starts_with('[') && !l.contains("[[") {
                let end = if l.ends_with('\n') { "\n" } else { "" };
                format!("{header}{end}")
            } else {
                l.to_string()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The LED board with its parts' paths in lower case, as a layout names them.
    fn design() -> Design {
        let mut design = crate::board::tests::led_design();
        for p in &mut design.parts {
            p.path = p.refdes.to_lowercase();
        }
        design
    }

    fn facts(design: &Design) -> PartsRecord {
        part_facts(design, |p| Some(format!("fp:{}", p.kind)))
    }

    fn layout(text: &str) -> Layout {
        Layout::parse(text, "led.pcb.toml").unwrap_or_else(|e| panic!("{e}"))
    }

    const ENTRIES: &str = "version = 2\n[LedExample.parts.r1]\nat = [5.0, 4.0]\nlock = true\n[LedExample.parts.d1]\nat = [12.0, 6.0]\n";

    #[test]
    fn a_part_renamed_with_its_footprint_and_nets_takes_its_old_entry() {
        let before = facts(&design());
        let mut renamed = design();
        renamed
            .parts
            .iter_mut()
            .find(|p| p.path == "r1")
            .unwrap()
            .path = "limit".into();
        let mut layout = layout(ENTRIES);
        let carried = layout.carry_renames(&renamed, &facts(&renamed), &before);
        assert_eq!(carried, [("r1".to_string(), "limit".to_string())]);
        let parts = &layout.boards["LedExample"].parts;
        assert!(parts["limit"].lock && !parts.contains_key("r1"));
        assert_eq!(parts["limit"].at, [5.0, 4.0]);
        // Carried once, there is nothing left to carry.
        assert!(
            layout
                .carry_renames(&renamed, &facts(&renamed), &before)
                .is_empty()
        );
    }

    #[test]
    fn a_match_that_is_not_certain_stays_stale() {
        let before = facts(&design());
        // The renamed part is on another net now: not the same part for certain.
        let mut moved = design();
        moved
            .parts
            .iter_mut()
            .find(|p| p.path == "r1")
            .unwrap()
            .path = "limit".into();
        let net = moved
            .nets
            .iter_mut()
            .find(|n| n.pins.iter().any(|p| p.refdes == "R1"))
            .unwrap();
        net.name = "ELSEWHERE".into();
        let mut l = layout(ENTRIES);
        assert!(l.carry_renames(&moved, &facts(&moved), &before).is_empty());
        assert!(l.boards["LedExample"].parts.contains_key("r1"));
        // Nothing known of the old part: stale.
        let mut renamed = design();
        renamed
            .parts
            .iter_mut()
            .find(|p| p.path == "r1")
            .unwrap()
            .path = "limit".into();
        let mut l = layout(ENTRIES);
        assert!(
            l.carry_renames(&renamed, &facts(&renamed), &PartsRecord::new())
                .is_empty()
        );
        // Two parts with no entry that both match: neither is certain.
        let mut twice = renamed.clone();
        let mut copy = twice
            .parts
            .iter()
            .find(|p| p.path == "limit")
            .unwrap()
            .clone();
        copy.path = "limit2".into();
        twice.parts.push(copy);
        let mut now = facts(&twice);
        let same = now["limit"].clone();
        now.insert("limit2".into(), same);
        let mut l = layout(ENTRIES);
        assert!(l.carry_renames(&twice, &now, &before).is_empty());
    }

    #[test]
    fn a_stale_entry_and_a_stale_board_are_taken_out_with_a_note() {
        let design = design();
        let mut l = layout(&format!(
            "{ENTRIES}[LedExample.parts.\"bulk#2\"]\nat = [1.0, 1.0]\n[LedExample.parts.u9]\nat = [2.0, 2.0]\n[Old.parts.r1]\nat = [1.0, 2.0]\n"
        ));
        let note = l.drop_stale_parts(&design, "led.pcb.toml").unwrap();
        assert!(
            note.starts_with("led.pcb.toml: the board `LedExample` has no part `bulk#2`, `u9`, so the entries are read past"),
            "{note}"
        );
        assert!(note.contains("netsmith layout rename OLD NEW"), "{note}");
        let parts: Vec<&String> = l.boards["LedExample"].parts.keys().collect();
        assert_eq!(parts, ["d1", "r1"]);
        assert_eq!(l.drop_stale_parts(&design, "led.pcb.toml"), None);
        let note = l
            .drop_stale_boards(&["LedExample", "Other"], "led.pcb.toml")
            .unwrap();
        assert_eq!(
            note,
            "led.pcb.toml: has a table for the board `Old`, which this source does not have (its boards: `LedExample`, `Other`), so it is read past and the next write of the file leaves it out"
        );
        assert!(!l.boards.contains_key("Old"));
        // The next write leaves them out.
        assert!(!l.to_text().contains("u9") && !l.to_text().contains("[Old"));
    }

    #[test]
    fn a_rename_moves_the_entry_and_refuses_one_that_is_not_there_or_taken() {
        let mut l = layout(ENTRIES);
        l.rename("LedExample", "r1", "limit").unwrap();
        assert!(l.boards["LedExample"].parts["limit"].lock);
        let before = l.clone();
        let e = l.rename("LedExample", "r1", "x").unwrap_err();
        assert!(e.contains("no entry of `r1`"), "{e}");
        let e = l.rename("LedExample", "limit", "d1").unwrap_err();
        assert!(e.contains("`d1` has an entry already"), "{e}");
        assert_eq!(l, before);
    }
}
