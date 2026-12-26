//! The pin map for the firmware author that `fab` wrote of the pin requests of a board on the
//! old road (ADR 0101): a C header and a JSON map in the board's `fab/` folder. The language's
//! road has no pin requests of its own (the pins are in the lock), so no board has a pin map:
//! `fab` removes the two files an earlier run left.

use std::fs;
use std::path::Path;

/// The name of the header beside the schematic of the board called `board`.
pub fn header_name(board: &str) -> String {
    format!("{board}.pins.h")
}

/// The name of the JSON map beside the schematic of the board called `board`.
pub fn json_name(board: &str) -> String {
    format!("{board}.pins.json")
}

/// Remove the pin map of the board called `board` from `dir`, if an earlier run left one.
pub fn remove(dir: &Path, board: &str) -> std::io::Result<()> {
    for file in [dir.join(header_name(board)), dir.join(json_name(board))] {
        match fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}
