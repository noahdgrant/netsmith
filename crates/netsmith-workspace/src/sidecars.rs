//! What the editor shows of the pick lock a run of netsmith keeps beside a source file
//! (`<stem>.lock.toml`, ADR 0100), read only: what `netsmith project lock --check` says of it.
//!
//! The lock is solved again with no holding and compared with the file, as `project lock
//! --check` does, which needs no KiCad. The lock is never written here.

use std::path::Path;

use netsmith_editor::api::PickLockInfo;

use netsmith_fabricate::project::Target;

/// What `netsmith project lock --check` finds for the source file called `name`, as the editor shows it:
/// `None` when there is nothing to compare, because the source cannot be read or does not
/// build (the problems list says why), and an `error` when the lock file is not one this
/// netsmith reads. The lock is solved with `settings`.
pub(super) fn lock_info(
    target: &Target,
    name: &str,
    settings: &netsmith_pipeline::stages::Settings,
) -> Option<PickLockInfo> {
    let shown = Path::new(name)
        .with_extension("lock.toml")
        .display()
        .to_string();
    let source = target.files.iter().find(|f| f.name == name)?;
    // A source the project leaves out of the locks has nothing to compare.
    if !target.locks(source) {
        return None;
    }
    let readable = netsmith_pipeline::pick_lock::read_lock_beside(&source.path)
        .map(drop)
        .map_err(|e| format!("error: {e}"));
    if let Err(error) = readable {
        return Some(PickLockInfo {
            file: shown,
            exists: true,
            current: false,
            diff: Vec::new(),
            reported: String::new(),
            error: Some(error.trim().trim_start_matches("error: ").to_string()),
        });
    }
    let text = std::fs::read_to_string(&source.path).ok()?;
    let (loader, policy) = (target.loader().ok()?, target.policy().ok()?);
    // The footprint libraries, as `project lock --check` reads them, so that a footprint that
    // changed is told here too (issue #1683); a project whose libraries cannot be read keeps the
    // footprints its lock records.
    let libraries = target.libraries().ok();
    let (parts, numbering) = (
        &netsmith_pipeline::pick_lock::Parts::All,
        netsmith_pipeline::pick_lock::Numbering::Keep,
    );
    let found = netsmith_pipeline::pick_lock::refresh::refresh(
        &netsmith_pipeline::pick_lock::refresh::Source {
            path: &source.path,
            name,
            text: &text,
            loader: &loader,
            policy: &policy,
        },
        parts,
        numbering,
        libraries.as_ref(),
        settings,
    )
    .ok()?;
    Some(PickLockInfo {
        file: shown,
        exists: found.existed,
        current: found.is_current(),
        // `project lock --check` prints no lines for a lock that does not exist: only that it does
        // not, which the page says.
        diff: if found.existed {
            found.diff
        } else {
            Vec::new()
        },
        reported: found.reported.trim_end().to_string(),
        error: None,
    })
}
