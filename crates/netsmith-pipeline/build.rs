//! Embeds the reset road's std in the binary (`reset::std`, switch plan A1): every `.nsm` file
//! under the workspace's `std-next/` folder, as its path below the folder
//! (`parts/passive.nsm`) and its text, and every `.csv` file of `std-next/catalogs/`, as its
//! family (`resistor`) and its text. Adding a file touches no list. A released or installed
//! binary then needs no checkout, as `netsmith-check/build.rs` does for the old std.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let std_dir = manifest.join("../../std-next");
    // Cargo rescans a folder named here for added, removed and changed files.
    println!("cargo:rerun-if-changed={}", std_dir.display());

    let mut files = Vec::new();
    collect(&std_dir, &mut files);
    files.sort();
    let mut out = String::from("&[\n");
    for file in &files {
        let relative = file
            .strip_prefix(&std_dir)
            .expect("under std-next/")
            .to_str()
            .expect("UTF-8 file name")
            .replace('\\', "/");
        writeln!(
            out,
            "    ({relative:?}, include_str!({:?})),",
            absolute(file)
        )
        .unwrap();
    }
    out.push_str("]\n");

    let catalogs_dir = std_dir.join("catalogs");
    let mut catalogs: Vec<PathBuf> = std::fs::read_dir(&catalogs_dir)
        .expect("read std-next/catalogs/")
        .map(|e| e.expect("std-next/catalogs/ entry").path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "csv"))
        .collect();
    catalogs.sort();
    let mut rows = String::from("&[\n");
    for file in &catalogs {
        let family = file
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("UTF-8 file name");
        writeln!(
            rows,
            "    ({family:?}, include_str!({:?})),",
            absolute(file)
        )
        .unwrap();
    }
    rows.push_str("]\n");

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("std_next_files.rs"), out).expect("write std_next_files.rs");
    std::fs::write(out_dir.join("std_next_catalogs.rs"), rows).expect("write std_next_catalogs.rs");
}

fn absolute(file: &Path) -> String {
    file.canonicalize()
        .expect("std-next file path")
        .to_str()
        .expect("UTF-8 path")
        .to_string()
}

/// Every `.nsm` file under `dir`, at any depth.
fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read std-next/") {
        let path = entry.expect("std-next/ entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "nsm") {
            files.push(path);
        }
    }
}
