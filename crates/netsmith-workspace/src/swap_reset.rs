//! The swap on the reset road (switch plan E, #1864): for a part the resolve picked a row of,
//! the rows near it that the board's filters also leave ([`netsmith_resolve::nearby`]), each
//! judged by resolving the board again with it in the pick's place and every other choice kept,
//! and the change to the pick lock that chooses one.
//!
//! The reset language keeps a hand pick in the lock beside the source (13 4.6): the swap writes
//! the part's entry of `[Board.picks]` with the row's manufacturer and `.mpn` and a `held`
//! reason, so the next build picks it first and `project lock --update` keeps it. The other
//! entries of the lock stay as they are; with no lock beside the source, the swap writes the
//! lock the build records, with the part's entry changed. The source is not touched.

use std::fs;
use std::path::{Path, PathBuf};

use netsmith_editor::ApiError;
use netsmith_editor::api::{
    Location, Swap, SwapAlternative, SwapApply, SwapCheck, SwapEdit, Swapped,
};
use netsmith_pipeline::BuildPolicy;
use netsmith_pipeline::ResetTrace;
use netsmith_pipeline::power::api_location;
use netsmith_resolve::model::{LockedPick, SourceLock};
use netsmith_resolve::{Nearby, Project};

use super::Workspace;
use super::analysis::BoardData;
use super::files;

/// The rows the swap offers for a part, nearest first.
pub const NEAREST: usize = 3;

/// The `held` reason of a pick the swap writes.
pub const HELD: &str = "chosen with the swap";

/// What the swap of one part found on the reset road.
struct Found {
    swap: Swap,
    /// The name the lock keeps the board's (or its system's) picks under.
    unit: String,
    /// The part's key in the lock's picks.
    key: String,
    /// Each alternative's row, in the order of `swap.alternatives`.
    rows: Vec<Nearby>,
}

impl Workspace {
    /// [`Workspace::swap_of`] on the reset road.
    pub(super) fn reset_swap_of(
        &self,
        data: &BoardData,
        trace: &ResetTrace,
        policy: &BuildPolicy,
        refdes: &str,
    ) -> Result<Swap, ApiError> {
        let lock = self.lock_file(data)?;
        Ok(find(data, trace, policy, refdes, &lock)?.swap)
    }

    /// [`Workspace::swap_apply`] on the reset road: the lock beside the source with the part's
    /// pick changed, written when the row passes.
    pub(super) fn reset_swap_apply(
        &self,
        data: &BoardData,
        trace: &ResetTrace,
        policy: &BuildPolicy,
        edit: &SwapApply,
    ) -> Result<Swapped, ApiError> {
        let (lock_file, lock_name) = self.lock_file(data)?;
        let found = find(
            data,
            trace,
            policy,
            &edit.refdes,
            &(lock_file.clone(), lock_name.clone()),
        )?;
        let i = found
            .swap
            .alternatives
            .iter()
            .position(|a| a.name == edit.alternative)
            .ok_or_else(|| {
                ApiError::not_found(format!(
                    "`{}` is not an alternative of {}",
                    edit.alternative, edit.refdes
                ))
            })?;
        let alternative = &found.swap.alternatives[i];
        if alternative.check == SwapCheck::Fails {
            return Err(refused(format!(
                "with {} the board does not build, so nothing was written: {}",
                alternative.name,
                alternative.why.as_deref().unwrap_or("a check fails")
            )));
        }
        let lock = changed_lock(&lock_file, trace, &found.unit, &found.key, &found.rows[i])?;
        let entry = self.entry(&lock_name).ok();
        if entry.as_ref().is_some_and(|e| e.readonly) {
            return Err(refused(format!("{lock_name} is read-only")));
        }
        files::write_atomic(&lock_file, &netsmith_resolve::write_lock(&lock))
            .map_err(|e| ApiError::internal(format!("{lock_name}: {e}")))?;
        Ok(Swapped {
            file: lock_name,
            lock: None,
        })
    }

    /// The lock beside the board's source file, and its name as the project names files.
    fn lock_file(&self, data: &BoardData) -> Result<(PathBuf, String), ApiError> {
        let target = self.target();
        let file = target
            .files
            .iter()
            .find(|f| f.name == data.file)
            .ok_or_else(|| {
                ApiError::internal(format!("{} is not a file of the project", data.file))
            })?;
        let path = netsmith_pipeline::reset::lock_path(&file.path);
        let name = Path::new(&file.name)
            .with_extension("lock.toml")
            .to_string_lossy()
            .replace('\\', "/");
        Ok((path, name))
    }
}

fn refused(message: impl Into<String>) -> ApiError {
    ApiError::unprocessable(message, "swap_refused", &[])
}

/// The lock beside the source as it is on disk (`None` when there is none); a lock of the old
/// format is refused, with the command that converts it.
fn read_lock(file: &Path) -> Result<Option<SourceLock>, ApiError> {
    match fs::read_to_string(file) {
        Ok(text) if netsmith_pipeline::reset::lock::is_old(&text) => {
            Err(refused(netsmith_pipeline::reset::lock::old_format(file)))
        }
        Ok(text) => netsmith_resolve::read_lock(&text)
            .map(Some)
            .map_err(|e| refused(format!("{}: {e}", file.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ApiError::internal(format!("{}: {e}", file.display()))),
    }
}

/// The lock to write: the one on disk with the part's pick changed to `row` and held, or with
/// none on disk the lock the build records, so the other parts keep their rows.
fn changed_lock(
    file: &Path,
    trace: &ResetTrace,
    unit: &str,
    key: &str,
    row: &Nearby,
) -> Result<SourceLock, ApiError> {
    let resolved = &trace.resolved;
    let mut lock = read_lock(file)?.unwrap_or_default();
    let board = lock
        .boards
        .entry(unit.to_string())
        .or_insert_with(|| resolved.lock.clone());
    let count = board
        .picks
        .get(key)
        .and_then(|p| p.count)
        .or_else(|| resolved.lock.picks.get(key).and_then(|p| p.count));
    board.picks.insert(
        key.to_string(),
        LockedPick {
            manufacturer: row.pick.manufacturer.clone(),
            mpn: row.pick.mpn.clone(),
            count,
            held: Some(HELD.to_string()),
        },
    );
    Ok(lock)
}

/// A pick as the swap names it: `0402WGF3000TCE (UNI-ROYAL)`.
fn identity(manufacturer: Option<&str>, mpn: &str) -> String {
    match manufacturer {
        Some(m) => format!("{mpn} ({m})"),
        None => mpn.to_string(),
    }
}

/// The swap of the part `refdes` of a board the reset road built; `lock` is the lock beside
/// its source and its name.
fn find(
    data: &BoardData,
    trace: &ResetTrace,
    policy: &BuildPolicy,
    refdes: &str,
    lock: &(PathBuf, String),
) -> Result<Found, ApiError> {
    let built = &data.built;
    let index = built
        .design
        .parts
        .iter()
        .position(|p| p.refdes == refdes)
        .ok_or_else(|| ApiError::not_found(format!("`{}` has no part {refdes}", built.label())))?;
    let resolved = &trace.resolved;
    let board = &resolved.elaborated.board;
    let inst = *trace
        .origins
        .get(index)
        .ok_or_else(|| ApiError::internal(format!("{refdes} has no instance")))?;
    let nothing = || {
        ApiError::unprocessable(
            format!(
                "{refdes} has no row picked from an order table or a catalog, so it has nothing to swap"
            ),
            "not_unresolved",
            &[],
        )
    };
    let order = board
        .orders
        .iter()
        .position(|o| o.insts.contains(&inst))
        .ok_or_else(nothing)?;
    let picked = resolved
        .picks
        .iter()
        .find(|p| p.order.index() == order)
        .ok_or_else(nothing)?;
    let order_id = picked.order;
    let key = netsmith_resolve::order_key(resolved, order_id);
    let unit = trace.checked.program.def(resolved.unit).name.clone();
    let project = Project {
        checked: &trace.checked,
        prefs: netsmith_pipeline::reset::preferences(policy),
        lock: Some(&resolved.lock),
        locked: false,
    };
    let rows = netsmith_resolve::nearby(&project, resolved, NEAREST)
        .into_iter()
        .nth(order)
        .unwrap_or_default();

    let (lock_file, lock_name) = lock;
    let on_disk = fs::read_to_string(lock_file).ok();
    // The lock as the swap of each row would write it, for its edit.
    let now = identity(picked.manufacturer.as_deref(), &picked.mpn);
    let group = board.orders[order].insts.len();
    let mut message = format!("{refdes} is {now}");
    if group > 1 {
        message += &format!(", the row of every one of the {group} parts of its group");
    }
    message += ". These are the rows nearest it that the board's filters also leave, each solved again in its place with every other choice kept; Use this holds the row in the pick lock.";
    let mut alternatives = Vec::new();
    for row in &rows {
        let check = netsmith_resolve::judge_nearby(&project, resolved, row);
        let name = row.pick.mpn.clone();
        let sku = row
            .pick
            .suppliers
            .iter()
            .find(|s| s.supplier == "lcsc")
            .or_else(|| row.pick.suppliers.first())
            .map(|s| s.code.clone());
        let mut line = identity(row.pick.manufacturer.as_deref(), &row.pick.mpn);
        if let Some(sku) = &sku {
            line += &format!(" {sku}");
        }
        if !row.changes.is_empty() {
            let changes: Vec<String> = row
                .changes
                .iter()
                .map(|(member, text)| format!("{member} {text}"))
                .collect();
            line += &format!(": {}", changes.join(", "));
        }
        let edit = changed_lock(lock_file, trace, &unit, &key, row)
            .ok()
            .map(|lock| lock_edit(on_disk.as_deref(), &lock, &unit, &key, lock_name));
        alternatives.push(SwapAlternative {
            name,
            line,
            sku,
            mpn: Some(row.pick.mpn.clone()),
            check: if check.is_ok() {
                SwapCheck::Passes
            } else {
                SwapCheck::Fails
            },
            why: check
                .err()
                .map(|why| why.lines().next().unwrap_or("").to_string()),
            value: Some(identity(row.pick.manufacturer.as_deref(), &row.pick.mpn)),
            edit,
        });
    }
    let refused = read_lock(lock_file).err().map(|e| e.message);
    Ok(Found {
        swap: Swap {
            board: built.label(),
            refdes: refdes.to_string(),
            path: key.clone(),
            message,
            member: None,
            stated: trace.declared(index).map(api_location),
            refused,
            alternatives,
        },
        unit,
        key,
        rows,
    })
}

/// The change to the lock file that holds the part's new pick: its line of `[unit.picks]` in the
/// file on disk replaced (or, with none there, the line added), as `lock` writes it.
fn lock_edit(
    on_disk: Option<&str>,
    lock: &SourceLock,
    unit: &str,
    key: &str,
    name: &str,
) -> SwapEdit {
    let written = netsmith_resolve::write_lock(lock);
    let new = pick_line(&written, unit, key)
        .map(|(_, line)| line)
        .unwrap_or_default();
    let (line, old) = on_disk
        .and_then(|text| pick_line(text, unit, key))
        .unwrap_or_else(|| {
            let at = pick_line(&written, unit, key).map_or(1, |(n, _)| n);
            (at, String::new())
        });
    SwapEdit {
        at: Location {
            file: name.to_string(),
            line,
            column: 1,
            end_line: line,
            end_column: old.chars().count() as u32 + 1,
        },
        old,
        new,
    }
}

/// The line of the pick `key` in the table `[unit.picks]` of a lock's text, and its number
/// from 1.
fn pick_line(text: &str, unit: &str, key: &str) -> Option<(u32, String)> {
    let header = |name: &str| {
        let bare = format!("[{name}.picks]");
        let quoted = format!("[\"{name}\".picks]");
        move |line: &str| line.trim() == bare || line.trim() == quoted
    };
    let is_header = header(unit);
    let mut inside = false;
    for (n, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            inside = is_header(line);
            continue;
        }
        if !inside {
            continue;
        }
        let Some((k, _)) = trimmed.split_once('=') else {
            continue;
        };
        let k = k.trim();
        if k == key || k.trim_matches('"') == key {
            return Some((n as u32 + 1, line.to_string()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::pick_line;

    #[test]
    fn a_picks_line_is_found_in_its_boards_table() {
        let text = "[A.picks]\nr1 = { mpn = \"X\" }\n\n[B.designators]\nr1 = \"R1\"\n\n[B.picks]\n\"led.r1\" = { mpn = \"Y\" }\nr1 = { mpn = \"Z\" }\n";
        assert_eq!(
            pick_line(text, "A", "r1"),
            Some((2, "r1 = { mpn = \"X\" }".to_string()))
        );
        assert_eq!(
            pick_line(text, "B", "r1"),
            Some((9, "r1 = { mpn = \"Z\" }".to_string()))
        );
        assert_eq!(
            pick_line(text, "B", "led.r1"),
            Some((8, "\"led.r1\" = { mpn = \"Y\" }".to_string()))
        );
        assert_eq!(pick_line(text, "A", "led"), None);
    }
}
