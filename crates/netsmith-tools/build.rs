//! Lists the chapters of the language guide, `docs/language/*.md`, and the pages of the spec,
//! `docs/spec/NN-*.md` (not its `README.md`), for `init.rs` to `include_str!`: a new chapter or
//! page is a new file, with no list to edit (issue #615).

use std::{env, fs, path::Path};

/// `const <name>: [(&str, &str); N]`: the file name and the text of each `.md` file of `dir`
/// (below the repository root) that `keep` keeps, in file-name order.
fn list(name: &str, dir: &str, keep: fn(&str) -> bool) -> String {
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let dir = Path::new(&manifest).join("../..").join(dir);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| {
            entry
                .expect("a folder entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".md") && keep(name))
        .collect();
    names.sort();
    let mut code = format!("const {name}: [(&str, &str); {}] = [\n", names.len());
    for file in &names {
        let path = dir.join(file);
        code.push_str(&format!(
            "    ({file:?}, include_str!({:?})),\n",
            path.display().to_string()
        ));
    }
    code.push_str("];\n");
    code
}

fn main() {
    let mut code = list("GUIDE_CHAPTERS", "docs/language", |_| true);
    // A page of the spec starts with its number (`07b-pin-functions.md`).
    code.push_str(&list("SPEC_PAGES", "docs/spec", |name| {
        name.starts_with(|c: char| c.is_ascii_digit())
    }));
    let out =
        Path::new(&env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("guide_chapters.rs");
    fs::write(out, code).expect("OUT_DIR can be written");
}
