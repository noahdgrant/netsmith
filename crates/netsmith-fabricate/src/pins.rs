//! The pin file beside a source file (ADR 0101): `<stem>.pins.toml`.
//!
//! The old road read it with its checker and wrote it when a run picked a pin. The language's
//! road keeps the pins in the lock (page 13), and `netsmith project lock --update` folds a pin
//! file into the lock; nothing else reads it. The editor still watches the file.

use std::path::{Path, PathBuf};

/// The pin file of a source file: `main.nsm` has `main.pins.toml`.
pub fn pins_path(source: &Path) -> PathBuf {
    source.with_extension("pins.toml")
}

/// How the pin file of the source called `name` is named in a message: `src/main.pins.toml`.
pub fn file_name(name: &str) -> String {
    Path::new(name)
        .with_extension("pins.toml")
        .display()
        .to_string()
}

/// What a run did about the pin file of one source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Synced {
    /// What the run says about the file, one line each: what it wrote, and the entries that
    /// were stale.
    pub notes: Vec<String>,
}

/// What the old road did to the pin file of a source when a run picked a pin. Its checker read
/// the file, and it refused a source in the language, so on the language's road this did
/// nothing. It still does nothing: it writes nothing and says nothing. Vestigial: its one
/// caller, the command line's `sync_pins`, goes with it in switch PR 2, step 3a.
pub fn sync<L: ?Sized>(
    _name: &str,
    _path: &Path,
    _text: &str,
    _loader: &L,
    _locked: bool,
) -> Result<Synced, String> {
    Ok(Synced::default())
}
