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
