//! The files of the project as the editor names them, and reading and saving them.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use netsmith_editor::{
    ApiError,
    api::{FileContent, FileRole, Project, Saved, TreeFile},
};
use netsmith_pipeline::Loader;

use super::{
    Workspace,
    outline::{self, Kinds},
    reset_source,
};
use netsmith_fabricate::project::MANIFEST;

/// Modification time and length of each file, `None` for one that cannot be read.
pub fn stamps(paths: &[PathBuf]) -> Vec<Option<(SystemTime, u64)>> {
    paths
        .iter()
        .map(|p| {
            fs::metadata(p)
                .and_then(|m| Ok((m.modified()?, m.len())))
                .ok()
        })
        .collect()
}

/// What a file was like when read, as text: a save gives it back, and is refused if the
/// file is different now.
pub(super) fn stamp_of(path: &Path) -> String {
    match fs::metadata(path).and_then(|m| Ok((m.modified()?, m.len()))) {
        Ok((time, len)) => {
            let nanos = time
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            format!("{nanos}-{len}")
        }
        Err(_) => "none".to_string(),
    }
}

/// A file the editor may show.
pub struct Entry {
    pub path: String,
    pub role: FileRole,
    /// On disk, or `None` for the standard library, which is in the binary.
    pub fs: Option<PathBuf>,
    pub embedded: Option<String>,
    pub readonly: bool,
}

impl Workspace {
    /// Every file the editor knows, in tree order: the top-level files, the modules, the
    /// dependencies' modules, the manifest and the standard library.
    fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = self
            .target()
            .files
            .iter()
            .map(|f| Entry {
                path: f.name.clone(),
                role: FileRole::TopLevel,
                fs: Some(f.path.clone()),
                embedded: None,
                readonly: false,
            })
            .collect();
        if let Some(project) = &self.target().project {
            for module in project.modules().unwrap_or_default() {
                if entries
                    .iter()
                    .any(|e| e.fs.as_deref().is_some_and(|p| same(p, &module.path)))
                {
                    continue;
                }
                entries.push(Entry {
                    path: module.name(&project.root),
                    role: FileRole::Module,
                    fs: Some(module.path.clone()),
                    embedded: None,
                    readonly: false,
                });
            }
            // The modules of the dependencies, named as messages name them
            // (`../shared/src/power.nsm`, or `shared@0123456789ab/src/power.nsm` for one by
            // `git`), read-only: they are changed in their own project (issue #1012).
            for (module, name) in project.dependency_modules().unwrap_or_default() {
                entries.push(Entry {
                    path: name,
                    role: FileRole::Dependency,
                    fs: Some(module.path),
                    embedded: None,
                    readonly: true,
                });
            }
            entries.push(Entry {
                path: MANIFEST.to_string(),
                role: FileRole::Manifest,
                fs: Some(project.root.join(MANIFEST)),
                embedded: None,
                readonly: true,
            });
        }
        // The physical file beside each source that has one (ADR 0048).
        let physical: Vec<Entry> = entries
            .iter()
            .filter(|e| matches!(e.role, FileRole::TopLevel | FileRole::Module))
            .filter_map(|e| {
                let source = e.fs.as_ref()?;
                let file = netsmith_fabricate::physical::physical_path(source);
                file.is_file().then(|| Entry {
                    path: netsmith_core::physical_file_name(&e.path),
                    role: FileRole::Physical,
                    fs: Some(file),
                    embedded: None,
                    readonly: false,
                })
            })
            .collect();
        entries.extend(physical);
        // The schematic layout file beside each top-level source that has one (ADR 0061); a
        // module has none of its own, its sheets are in the board's.
        let drawn: Vec<Entry> = entries
            .iter()
            .filter(|e| e.role == FileRole::TopLevel)
            .filter_map(|e| {
                let file = netsmith_view::schematic_hints_path(e.fs.as_ref()?);
                file.is_file().then(|| Entry {
                    path: super::hints::name_of(&e.path),
                    role: FileRole::SchematicLayout,
                    fs: Some(file),
                    embedded: None,
                    readonly: false,
                })
            })
            .collect();
        entries.extend(drawn);
        // The standard library the source is read with: on the reset road the new std, which
        // the binary embeds as it does the old.
        let std: Vec<(String, String)> = if self.on_reset_road() {
            netsmith_pipeline::reset::std_sources()
                .map(|set| {
                    set.modules
                        .into_values()
                        .map(|file| (file.name, file.text))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            netsmith_check::Loader::std()
                .modules()
                .into_iter()
                .map(|(_, file, text)| (file.to_string(), text.to_string()))
                .collect()
        };
        for (path, text) in std {
            entries.push(Entry {
                path,
                role: FileRole::Std,
                fs: None,
                embedded: Some(text),
                readonly: true,
            });
        }
        entries
    }

    /// On the reset road, the check of the source set the editor's files are read in, for go
    /// to definition and the outline: around `asked`, a file of the tree with the text the
    /// editor holds, or around the first source on disk. `None` when there is no source on
    /// disk or the set cannot be read (a file of a project outside its `src/`), and then only
    /// what a file itself says is known.
    pub(super) fn reset_program(
        &self,
        loader: &Loader,
        asked: Option<(&Entry, &str)>,
    ) -> Option<reset_source::Program> {
        let entries = self.entries();
        let (path, text) = match asked {
            Some((Entry { fs: Some(path), .. }, text)) => (path.clone(), text.to_string()),
            _ => {
                let source = entries
                    .iter()
                    .filter(|e| matches!(e.role, FileRole::TopLevel | FileRole::Module))
                    .find_map(|e| e.fs.clone())?;
                let text = fs::read_to_string(&source).ok()?;
                (source, text)
            }
        };
        let std = netsmith_pipeline::reset::std_sources().ok()?;
        let held = netsmith_pipeline::reset::held_of(loader);
        let (set, _) = netsmith_pipeline::reset::sources_with(&path, &text, std, &held).ok()?;
        let root = self.target().project.as_ref().map(|p| canonical(&p.root));
        let on_disk: Vec<(PathBuf, &str)> = entries
            .iter()
            .filter_map(|e| Some((canonical(e.fs.as_ref()?), e.path.as_str())))
            .collect();
        Some(reset_source::Program::check(&set, |name| {
            if entries.iter().any(|e| e.path == name) {
                return Some(name.to_string());
            }
            // A file of the project is named from its root; one in no project from its
            // folder (`led.nsm`).
            let wanted = match &root {
                Some(root) => canonical(&root.join(name)),
                None if name.contains('/') => return None,
                None => canonical(path.parent()?).join(name),
            };
            on_disk
                .iter()
                .find(|(p, _)| *p == wanted)
                .map(|(_, n)| n.to_string())
        }))
    }

    /// The file named `path` in the tree. Nothing else can be read or written.
    pub(super) fn entry(&self, path: &str) -> Result<Entry, ApiError> {
        self.entries()
            .into_iter()
            .find(|e| e.path == path)
            .ok_or_else(|| ApiError::not_found(format!("`{path}` is not a file of this project")))
    }

    pub(super) fn tree(&self) -> Project {
        let kicad = netsmith_fab::KicadCliExe::locate();
        // What a declaration's type is, for the outline: the modules of the project and the
        // standard library, read again as `build` reads them. Without them (a module that
        // cannot be read) only the definitions of a file itself resolve.
        let loader = self.target().loader().ok();
        // On the old road the outline reads the old checker's kinds.
        let old_loader = (!self.on_reset_road())
            .then(|| self.target().old_loader().ok())
            .flatten();
        let kinds = old_loader.as_ref().map_or_else(Kinds::alone, Kinds::new);
        let program = match &loader {
            Some(loader) if self.on_reset_road() => self.reset_program(loader, None),
            _ => None,
        };
        let files = self
            .entries()
            .into_iter()
            .map(|e| {
                let text = self.text_of(&e).ok();
                let defs = match (&e.role, &text) {
                    (FileRole::Manifest | FileRole::SchematicLayout, _) | (_, None) => Vec::new(),
                    (_, Some(text)) if self.on_reset_road() => reset_source::definitions(
                        text,
                        program
                            .as_ref()
                            .and_then(|p| Some((p, p.file_of(&e.path)?))),
                    ),
                    (_, Some(text)) => outline::definitions(text, &kinds),
                };
                TreeFile {
                    path: e.path,
                    role: e.role,
                    readonly: e.readonly,
                    defs,
                }
            })
            .collect();
        Project {
            title: self.target().title.clone(),
            has_manifest: self.target().project.is_some(),
            kicad: kicad.is_some(),
            files,
            folders: self.folders(),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            git_describe: None,
            root: self.root().map(|r| r.display().to_string()),
            kicad_path: kicad.map(|k| k.exe().display().to_string()),
            bundle_hash: None,
        }
    }

    /// The project folder, absolute: the manifest's, or for a single file the one it is in.
    fn root(&self) -> Option<PathBuf> {
        let folder = match (&self.target().project, self.target().files.first()) {
            (Some(project), _) => project.root.clone(),
            (None, Some(file)) => file.path.parent()?.to_path_buf(),
            (None, None) => return None,
        };
        let folder = if folder.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            folder
        };
        std::path::absolute(folder).ok()
    }

    fn text_of(&self, entry: &Entry) -> Result<String, ApiError> {
        match (&entry.fs, &entry.embedded) {
            (Some(path), _) => fs::read_to_string(path)
                .map_err(|e| ApiError::internal(format!("{}: {e}", entry.path))),
            (None, Some(text)) => Ok(text.clone()),
            (None, None) => Err(ApiError::internal("a file with no text")),
        }
    }

    pub(super) fn read(&self, path: &str) -> Result<FileContent, ApiError> {
        let entry = self.entry(path)?;
        let text = self.text_of(&entry)?;
        Ok(FileContent {
            path: entry.path,
            text,
            stamp: entry.fs.as_deref().map_or("embedded".to_string(), stamp_of),
            readonly: entry.readonly,
        })
    }

    /// Write `text` over the file as a temporary file renamed into place, so a reader (or
    /// a crash) never sees half a file.
    pub(super) fn write(&self, path: &str, text: &str, stamp: &str) -> Result<Saved, ApiError> {
        let entry = self.entry(path)?;
        let Some(file) = entry.fs.filter(|_| !entry.readonly) else {
            return Err(ApiError::forbidden(format!("{path} is read-only")));
        };
        let now = stamp_of(&file);
        if now != stamp {
            return Err(ApiError::conflict(format!(
                "{path} changed on disk since it was opened; reload it before saving"
            )));
        }
        write_atomic(&file, text).map_err(|e| ApiError::internal(format!("{path}: {e}")))?;
        Ok(Saved {
            stamp: stamp_of(&file),
        })
    }
}

/// Write `text` over `file` as a temporary file renamed into place, so a reader (or a crash)
/// never sees half a file.
pub(super) fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    let name = file
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let temporary = file.with_file_name(format!(".{name}.netsmith-save"));
    fs::write(&temporary, text)
        .and_then(|()| fs::rename(&temporary, file))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
}

/// `path`, absolute and with its links resolved where it exists.
fn canonical(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    absolute.canonicalize().unwrap_or(absolute)
}

fn same(a: &Path, b: &Path) -> bool {
    match (std::path::absolute(a), std::path::absolute(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
