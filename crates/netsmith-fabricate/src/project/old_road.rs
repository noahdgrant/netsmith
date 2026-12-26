//! What the old road reads of a project: the old checker's [`Loader`] (with the old std) and the
//! old solver's [`Catalogs`], which the old road's tests and its branches build with. The
//! language's road takes [`netsmith_pipeline::Loader`] ([`Project::loader`]) and
//! [`netsmith_pipeline::BuildPolicy`] ([`Project::policy`]). This goes with the old road.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use netsmith_check::Loader;
use netsmith_solve::Catalogs;

use super::{
    CatalogFile, Channel, CurveFile, MANIFEST, OfferFile, PartsEntry, Project, SupplyConfig,
    Target, environment_key, series_of,
};

/// The modules of the old road's std (`std-old/`, which the old checker's `Loader::std` holds):
/// a manifest's `environment` that names one is let through to the build, which says that
/// `environment` is gone, as it did when the project's loader held the old std.
pub(super) const OLD_STD_MODULES: &[&str] = &[
    "std::bus",
    "std::checks",
    "std::env",
    "std::layouts",
    "std::logic",
    "std::mfg::acme",
    "std::mfg::jlcpcb",
    "std::mfg::jlcpcb_buildups",
    "std::mfg::stackup",
    "std::parts::connector",
    "std::parts::diode",
    "std::parts::logic",
    "std::parts::mcu",
    "std::parts::mechanical",
    "std::parts::passive",
    "std::parts::regulator",
    "std::parts::switch",
    "std::parts::transistor",
    "std::pcb",
    "std::prelude",
    "std::radio",
    "std::sources",
];

impl SupplyConfig {
    /// The entries of `[supply.parts]` (ADR 0143 item 4), each with what a message calls it:
    /// `netsmith.toml: [supply.parts.Board] "u3"`. The words were checked by `validate`.
    pub fn part_channels(&self) -> Vec<netsmith_solve::PartChannel> {
        let entry = |unit: Option<&str>, path: &str, word: &str| {
            let table = unit.map_or("[supply.parts]".to_string(), |u| {
                format!("[supply.parts.{u}]")
            });
            netsmith_solve::PartChannel {
                unit: unit.map(str::to_string),
                path: path.to_string(),
                named: netsmith_solve::NamedChannel {
                    channel: Channel::parse(word).expect("the manifest was validated"),
                    key: format!("{MANIFEST}: {table} {path:?}"),
                },
            }
        };
        let mut out = Vec::new();
        for (key, value) in self.parts.iter().flatten() {
            match value {
                PartsEntry::Part(word) => out.push(entry(None, key, word)),
                PartsEntry::Board(parts) => {
                    for (path, word) in parts {
                        out.push(entry(Some(key), path, word));
                    }
                }
            }
        }
        out
    }
}

impl Project {
    /// The standard JLCPCB catalogs and the project's own catalog files
    /// ([`Project::catalog_files`]), with the standard offers and the project's
    /// ([`Project::all_offer_files`]), read again on each call. A problem names the file and
    /// line.
    ///
    /// The project's catalog, curve and offers files are not read: they are in page 08's format,
    /// which the road reads itself from the folders of `catalog_dirs`. The language's road takes
    /// [`Project::policy`]; this is what the old road and its branches build with.
    pub fn catalogs(&self) -> Result<Catalogs, String> {
        let mut catalogs = Catalogs::jlcpcb()
            .with_default_assembly(self.manifest.assembly.as_deref())
            .with_strict_guidelines(self.manifest.guidelines.as_deref() == Some("error"))
            .with_constraints_warn(self.manifest.constraints.as_deref() == Some("warn"))
            .with_series(series_of(self.manifest.series.as_deref()));
        if let Some(config) = &self.manifest.supply {
            catalogs = catalogs.with_channels(config.channel_list());
        }
        Ok(catalogs)
    }

    /// [`Project::catalogs`] on the old road, with the project's catalog, curve and offers
    /// files, for the old road's own tests until it is deleted.
    pub fn old_catalogs(&self) -> Result<Catalogs, String> {
        let mut catalogs = Catalogs::jlcpcb()
            .with_default_assembly(self.manifest.assembly.as_deref())
            .with_strict_guidelines(self.manifest.guidelines.as_deref() == Some("error"))
            .with_constraints_warn(self.manifest.constraints.as_deref() == Some("warn"))
            .with_series(series_of(self.manifest.series.as_deref()));
        for CatalogFile {
            name, file, path, ..
        } in self.all_catalog_files()?
        {
            let text = fs::read_to_string(&path).map_err(|e| format!("{MANIFEST}: {file}: {e}"))?;
            catalogs.add_file(&name, &file, &text)?;
        }
        for CurveFile {
            catalog,
            row,
            file,
            path,
        } in self.all_curve_files()?
        {
            let text = fs::read_to_string(&path).map_err(|e| format!("{MANIFEST}: {file}: {e}"))?;
            catalogs.add_curve(&catalog, &row, &file, &text)?;
        }
        for OfferFile {
            supplier,
            file,
            path,
        } in self.all_offer_files()?
        {
            let text = fs::read_to_string(&path).map_err(|e| format!("{MANIFEST}: {file}: {e}"))?;
            catalogs.add_offers_file(&supplier, &file, &text)?;
        }
        if let Some(preferred) = self.preferred_with(Some(catalogs.offers()))? {
            catalogs = catalogs.with_preferred(preferred);
        }
        if let Some(config) = &self.manifest.supply {
            catalogs = catalogs.with_channels(config.channel_list());
            let entries = config.part_channels();
            if !entries.is_empty() {
                catalogs = catalogs.with_part_channels(netsmith_solve::PartChannels {
                    entries,
                    declared: self.declared_units(),
                });
            }
            if config.provider.is_some() {
                catalogs = catalogs.with_availability(self.supply()?.into_availability());
            }
        }
        Ok(catalogs)
    }

    /// The names of the boards and systems the project's top-level files declare, read from
    /// their syntax alone: what an entry of `[supply.parts]` is checked against by the build of
    /// one file, which sees only its own. A file that cannot be read or parsed adds none; its
    /// own build says why.
    fn declared_units(&self) -> Vec<String> {
        let mut out = Vec::new();
        for file in &self.manifest.top_level {
            let Ok(text) = fs::read_to_string(self.root.join(file)) else {
                continue;
            };
            let Ok(parsed) = netsmith_lang::parse(&text) else {
                continue;
            };
            out.extend(
                parsed
                    .definitions
                    .iter()
                    .filter(|d| {
                        matches!(
                            d.kind,
                            netsmith_lang::ast::DefKind::Board
                                | netsmith_lang::ast::DefKind::System
                        )
                    })
                    .map(|d| d.name.name.clone()),
            );
        }
        out
    }

    /// The old standard library and this project's modules, for the old checker.
    pub fn old_loader(&self) -> Result<Loader, String> {
        self.old_loader_with(&HashMap::new())
    }

    /// [`Project::old_loader`], reading a module's text from `unsaved` instead of from disk
    /// where an editor holds a newer copy.
    pub fn old_loader_with(&self, unsaved: &HashMap<PathBuf, String>) -> Result<Loader, String> {
        let mut loader = Loader::std();
        for m in self.modules()? {
            let text = match unsaved.get(&m.path) {
                Some(text) => text.clone(),
                None => {
                    fs::read_to_string(&m.path).map_err(|e| format!("{}: {e}", m.path.display()))?
                }
            };
            let name = m.name(&self.root);
            loader.insert(&m.key, &name, &text);
            loader.attach_path(&name, &m.path);
            crate::physical::attach_old(&mut loader, &name, &m.path, unsaved)?;
        }
        for dependency in self.dependencies()? {
            loader.add_dependency(&dependency.name);
        }
        // A dependency's file is given no path (`Loader::attach_path`): the layout file beside
        // it is not the project's to write, so a board of it keeps the system's (issue #1327).
        for (m, name) in self.dependency_modules()? {
            let text = match unsaved.get(&m.path) {
                Some(text) => text.clone(),
                None => fs::read_to_string(&m.path).map_err(|e| format!("{name}: {e}"))?,
            };
            loader.insert(&m.key, &name, &text);
            crate::physical::attach_old(&mut loader, &name, &m.path, unsaved)?;
        }
        if let Some(spelled) = &self.manifest.environment {
            let (module, name) = environment_key(spelled, &self.manifest.dependencies)?;
            if !loader.modules().iter().any(|(key, _, _)| *key == module) {
                return Err(format!(
                    "{MANIFEST}: environment = {spelled:?} names the module `{module}`, which is not a module of the standard library, a file of `src/` or a module of a dependency"
                ));
            }
            loader = loader.with_default_environment(&module, &name);
        }
        Ok(loader)
    }
}

impl Target {
    /// What `import` can reach on the old road: the old standard library, and the project's
    /// `src/` if the files belong to a project. Read again on each call.
    pub fn old_loader(&self) -> Result<Loader, String> {
        self.old_loader_with(&HashMap::new())
    }

    /// [`Target::old_loader`] with the text of modules an editor has changed and not saved.
    pub fn old_loader_with(&self, unsaved: &HashMap<PathBuf, String>) -> Result<Loader, String> {
        let mut loader = match &self.project {
            Some(project) => project.old_loader_with(unsaved)?,
            None => Loader::std(),
        };
        // A top-level file may stand outside `src/`: it has its physical file all the same.
        for file in &self.files {
            loader.attach_path(&file.name, &file.path);
            crate::physical::attach_old(&mut loader, &file.name, &file.path, unsaved)?;
            crate::pins::attach(&mut loader, &file.name, &file.path, unsaved)?;
            // Its module path is the project's, not the spelling it was typed with: the
            // providers in it sort the same whichever way a person names the file (ADR 0068).
            if let Some(key) = self
                .project
                .as_ref()
                .and_then(|project| project.key_of(&file.path))
            {
                loader.attach_root_key(&file.name, &key);
            }
        }
        Ok(loader)
    }

    /// The catalogs the old road picks parts from: the standard ones, and the project's own if
    /// the files belong to a project. Read again on each call, like [`Self::old_loader`].
    pub fn catalogs(&self) -> Result<Catalogs, String> {
        match &self.project {
            Some(project) => project.catalogs(),
            None => Ok(Catalogs::jlcpcb().with_series(series_of(None))),
        }
    }
}
