//! What a build reads besides its source text, on the language's road: the project's files
//! ([`Loader`]) and what the project's manifest and the command line say a build does with what
//! it finds ([`BuildPolicy`]). Neither names a type of the old checker or solver, whose
//! `netsmith_check::Loader` and `netsmith_solve::Catalogs` the old road ([`crate::legacy`])
//! still takes.
//!
//! The road reads std and the project's catalogs itself ([`crate::reset::std_sources`],
//! [`crate::reset::sources_with`]), so neither is here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use netsmith_core::supply::Channel;

/// The project's modules as a build reads them (an editor's unsaved text included), where each
/// source is on disk, and the physical file paired with each (ADR 0048).
#[derive(Debug, Clone, Default)]
pub struct Loader {
    /// The module's key (`src::power`, `shared::power`) to its display name and text.
    modules: HashMap<String, (String, String)>,
    /// A source file's name (the top-level file's, or a module's display name) to the physical
    /// file beside it: its display name and text.
    physical: HashMap<String, (String, String)>,
    /// A source file's name to its path on disk.
    paths: HashMap<String, PathBuf>,
}

impl Loader {
    /// A loader that holds no file: the source alone, with std.
    pub fn new() -> Self {
        Self::default()
    }

    /// Hold the module `module` (`src::power`), shown as `file_name` in messages, with `text`.
    pub fn insert(&mut self, module: &str, file_name: &str, text: &str) {
        self.modules.insert(
            module.to_string(),
            (file_name.to_string(), text.to_string()),
        );
    }

    /// Pair the physical file `file_name` (text `text`) with the source file called
    /// `source_name`: the top-level file's name, or the file name [`Loader::insert`] gave a
    /// module.
    pub fn attach_physical(&mut self, source_name: &str, file_name: &str, text: &str) {
        self.physical.insert(
            source_name.to_string(),
            (file_name.to_string(), text.to_string()),
        );
    }

    /// [`Loader::attach_physical`] on a loader that is being built.
    pub fn with_physical(mut self, source_name: &str, file_name: &str, text: &str) -> Self {
        self.attach_physical(source_name, file_name, text);
        self
    }

    /// Say that the source file called `source_name` is the file at `path` on disk.
    pub fn attach_path(&mut self, source_name: &str, path: &Path) {
        self.paths
            .insert(source_name.to_string(), path.to_path_buf());
    }

    /// The path on disk of the source file called `source_name`, when [`Loader::attach_path`]
    /// said it: none for a text given with no file.
    pub fn path_of(&self, source_name: &str) -> Option<&Path> {
        self.paths.get(source_name).map(PathBuf::as_path)
    }

    /// The physical file paired with a source file: its name and text.
    pub fn physical_of(&self, source_name: &str) -> Option<&(String, String)> {
        self.physical.get(source_name)
    }

    /// Every module, sorted by key: its key (`src::power`), the file name it is shown as in
    /// messages (`src/power.nsm`) and its text.
    pub fn modules(&self) -> Vec<(&str, &str, &str)> {
        let mut all: Vec<_> = self
            .modules
            .iter()
            .map(|(key, (file, text))| (key.as_str(), file.as_str(), text.as_str()))
            .collect();
        all.sort();
        all
    }
}

/// What the project's manifest and the command line say a build does with what it finds: the
/// supply channels in their order, whether a guideline finding stops it (`guidelines = "error"`
/// or `--strict`, ADR 0036), and whether a placement requirement it does not meet is only a
/// warning (`constraints = "warn"` or `--constraints warn`, ADR 0045).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildPolicy {
    /// The project's channels (`[supply] channels`), empty for [`Channel::DEFAULT`].
    channels: Vec<Channel>,
    strict_guidelines: bool,
    constraints_warn: bool,
}

impl BuildPolicy {
    /// The policy of a build that names none: the default channels, a guideline finding a
    /// warning, and a placement requirement an error.
    pub fn new() -> Self {
        Self::default()
    }

    /// Buy parts in `channels`, in order; none is [`Channel::DEFAULT`].
    pub fn with_channels(mut self, channels: Vec<Channel>) -> Self {
        self.channels = channels;
        self
    }

    /// The channels parts are bought in, in order: the project's, else [`Channel::DEFAULT`].
    pub fn channels(&self) -> &[Channel] {
        if self.channels.is_empty() {
            &Channel::DEFAULT
        } else {
            &self.channels
        }
    }

    pub fn with_strict_guidelines(mut self, strict: bool) -> Self {
        self.strict_guidelines = strict;
        self
    }

    /// Whether a guideline finding stops the build.
    pub fn strict_guidelines(&self) -> bool {
        self.strict_guidelines
    }

    pub fn with_constraints_warn(mut self, warn: bool) -> Self {
        self.constraints_warn = warn;
        self
    }

    /// Whether a placement requirement that the placed board does not meet is only a warning.
    pub fn constraints_warn(&self) -> bool {
        self.constraints_warn
    }
}
