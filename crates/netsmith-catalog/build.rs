//! Embeds std's catalogs in the binary: every `.csv` file of the workspace's `std/catalogs/`, as
//! its family (`resistor`) and its text ([`rows::STD_CATALOGS`]). Adding a file touches no list.
//! The pipeline's std (`std_lib::embedded_std`) reads them from here, and so does the refusal of
//! an old picks file, which names the part an LCSC code is.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let catalogs_dir = manifest.join("../../std/catalogs");
    // Cargo rescans a folder named here for added, removed and changed files.
    println!("cargo:rerun-if-changed={}", catalogs_dir.display());
    let mut catalogs: Vec<PathBuf> = std::fs::read_dir(&catalogs_dir)
        .expect("read std/catalogs/")
        .map(|e| e.expect("std/catalogs/ entry").path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "csv"))
        .collect();
    catalogs.sort();
    let mut rows = String::from("&[\n");
    for file in &catalogs {
        let family = file
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("UTF-8 file name");
        let absolute = file.canonicalize().expect("std catalog path");
        writeln!(
            rows,
            "    ({family:?}, include_str!({:?})),",
            absolute.to_str().expect("UTF-8 path")
        )
        .unwrap();
    }
    rows.push_str("]\n");
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("std_catalogs.rs"), rows).expect("write std_catalogs.rs");
}
