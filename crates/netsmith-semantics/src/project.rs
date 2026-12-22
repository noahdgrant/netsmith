//! Files and modules (page 13, 4.1): module paths from file paths ([`SourceSet::from_dir`]),
//! and the file-name rule (lower case with underscores). The lexer holds the text to ASCII
//! outside text and comments (4.1.3).

use std::io;
use std::path::Path;

use netsmith_syntax::Span;

use crate::check::{Asts, Cx, FRAGMENT_MODULE};
use crate::diag::Diagnostic;
use crate::source::{At, CatalogFile, CatalogOrigin, ModulePath, SourceFile, SourceSet};

/// A file or folder name that is not lower case with underscores (13 4.1.1; no table row:
/// awaiting the owner's wording).
pub const FILE_NAME: &str = "13-file-name";

/// Checks every file's name: lower case with underscores. The first segment of a module's
/// path is its root (`src`, `std` or a dependency's name), which is not a file.
pub(crate) fn run(asts: &Asts, cx: &mut Cx) {
    for parsed in &asts.modules {
        let segments = parsed.path.segments();
        if segments == [FRAGMENT_MODULE] {
            continue;
        }
        for segment in segments.iter().skip(1) {
            if is_file_name(segment) {
                continue;
            }
            cx.report(Diagnostic::error(
                FILE_NAME,
                At::new(parsed.file, Span::at(0)),
                format!(
                    "a file name is lower case with underscores: `{segment}` should be `{}`",
                    file_name(segment)
                ),
            ));
        }
    }
}

/// `power`, `buck_2`: lower-case letters, digits and `_`, a letter first.
fn is_file_name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `PowerStage` as `power_stage`, `power-stage` as `power_stage`.
fn file_name(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let prev = i.checked_sub(1).map(|p| chars[p]);
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if prev.is_some_and(|p| {
                p.is_ascii_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_ascii_uppercase() && next_lower)
            }) {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out
}

impl SourceSet {
    /// Every `.nsm` file under `dir` as a module whose path starts with `prefix` (page 13,
    /// 4.1.1): `dir/power/buck.nsm` is `prefix::power::buck`. Each file's display name is
    /// `prefix/` and its path below `dir`, with `/` between folders. Files are read in the
    /// order of their names; a file of another extension is not read.
    pub fn from_dir(dir: &Path, prefix: &str) -> io::Result<SourceSet> {
        let mut set = SourceSet::default();
        set.add_dir(dir, prefix)?;
        Ok(set)
    }

    /// Adds the modules of [`SourceSet::from_dir`] to this set.
    pub fn add_dir(&mut self, dir: &Path, prefix: &str) -> io::Result<()> {
        let mut segments = vec![prefix.to_string()];
        self.add_tree(dir, &mut segments)
    }

    fn add_tree(&mut self, dir: &Path, segments: &mut Vec<String>) -> io::Result<()> {
        let mut entries = std::fs::read_dir(dir)?
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<Vec<_>>>()?;
        entries.sort();
        for path in entries {
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            if path.is_dir() {
                segments.push(name);
                self.add_tree(&path, segments)?;
                segments.pop();
                continue;
            }
            let Some(stem) = name.strip_suffix(".nsm") else {
                continue;
            };
            let text = std::fs::read_to_string(&path)?;
            let mut module = segments.clone();
            module.push(stem.to_string());
            let display = format!("{}.nsm", module.join("/"));
            self.modules.insert(
                ModulePath(module),
                SourceFile {
                    name: display,
                    text,
                },
            );
        }
        Ok(())
    }

    /// Adds every `.csv` file of `dir` (not of its sub-folders) as a catalog of the family of
    /// its name, shown as `catalogs/<family>.csv`, in the order of their names.
    pub fn add_catalogs(&mut self, dir: &Path, origin: CatalogOrigin) -> io::Result<()> {
        let mut files = std::fs::read_dir(dir)?
            .map(|e| e.map(|e| e.path()))
            .collect::<io::Result<Vec<_>>>()?;
        files.retain(|p| p.extension().is_some_and(|e| e == "csv") && p.is_file());
        files.sort();
        for path in files {
            let Some(family) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            self.catalogs.push(CatalogFile {
                name: format!("catalogs/{family}.csv"),
                family,
                text: std::fs::read_to_string(&path)?,
                origin,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_convert() {
        assert!(is_file_name("power") && is_file_name("buck_2"));
        assert!(!is_file_name("Power") && !is_file_name("power-stage") && !is_file_name("2x"));
        assert_eq!(file_name("PowerStage"), "power_stage");
        assert_eq!(file_name("power-stage"), "power_stage");
        assert_eq!(file_name("USBHub"), "usb_hub");
    }
}
