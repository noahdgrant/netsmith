//! std as every build reads it (13 4.1.1): `std/`, loaded as the module root `std` with its
//! catalogs `std/catalogs`, embedded in the binary by `build.rs` ([`std_sources`]).
//! `NETSMITH_STD` names a checkout to read it from instead ([`std_set`]), for the tests; the
//! name it had before, `NETSMITH_RESET_STD`, is read too.

use std::path::Path;
use std::sync::OnceLock;

use netsmith_semantics::source::ModulePath;
use netsmith_semantics::{CatalogOrigin, LangItems, Options, SourceFile, SourceSet};

/// The folder of std in a checkout, loaded as the module root [`STD`].
pub const STD_DIR: &str = "std";

/// The module root of std (13 4.1.1): `std::env`, `std::sources`, `std::parts::passive`.
pub const STD: &str = "std";

/// std's files, embedded by `build.rs`: each `.nsm` file's path below [`STD_DIR`] and its text.
const STD_FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/std_next_files.rs"));

// std's catalogs, embedded by `netsmith-catalog`: each file of `std/catalogs` by its family.
use netsmith_catalog::rows::STD_CATALOGS;

/// The environment variable that names a checkout to read std from, for the tests.
pub const STD_VAR: &str = "NETSMITH_STD";

/// [`STD_VAR`]'s name before the language had one road, read when [`STD_VAR`] is not set, so a
/// setting that worked keeps working.
pub const OLD_STD_VAR: &str = "NETSMITH_RESET_STD";

/// std: the one embedded in the binary ([`embedded_std`]), or, with [`STD_VAR`] (or
/// [`OLD_STD_VAR`]) naming the root of a checkout, the one of its [`STD_DIR`] folder
/// ([`std_set`]), for the tests.
pub fn std_sources() -> Result<SourceSet, String> {
    match std::env::var_os(STD_VAR).or_else(|| std::env::var_os(OLD_STD_VAR)) {
        Some(root) => std_set(Path::new(&root)),
        None => Ok(embedded_std().clone()),
    }
}

/// std as `build.rs` embedded it: the set [`std_set`] reads from the folder it was built from.
pub fn embedded_std() -> &'static SourceSet {
    static SET: OnceLock<SourceSet> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = SourceSet::default();
        for &(relative, text) in STD_FILES {
            let stem = relative.strip_suffix(".nsm").expect("a .nsm file");
            let mut path = vec![STD.to_string()];
            path.extend(stem.split('/').map(str::to_string));
            set.modules.insert(
                ModulePath(path),
                SourceFile {
                    name: format!("{STD}/{relative}"),
                    text: text.to_string(),
                },
            );
        }
        for &(family, text) in STD_CATALOGS {
            set.catalogs.push(netsmith_semantics::CatalogFile {
                family: family.to_string(),
                // std's file, named apart from a project's file of the family (08 4.1).
                name: format!("{STD_DIR}/catalogs/{family}.csv"),
                text: text.to_string(),
                origin: CatalogOrigin::Std,
            });
        }
        set
    })
}

/// std in the checkout at `root`: the files of [`STD_DIR`] as `std`, and the
/// catalogs of its `catalogs/` folder as std's (08 4.2.1).
pub fn std_set(root: &Path) -> Result<SourceSet, String> {
    let dir = root.join(STD_DIR);
    let mut set =
        SourceSet::from_dir(&dir, STD).map_err(|e| format!("std: {}: {e}", dir.display()))?;
    let catalogs = dir.join("catalogs");
    set.add_catalogs(&catalogs, CatalogOrigin::Std)
        .map_err(|e| format!("std: {}: {e}", catalogs.display()))?;
    for file in &mut set.catalogs {
        file.name = format!("{STD_DIR}/catalogs/{}.csv", file.family);
    }
    Ok(set)
}

/// What a check of std is run with: `Part`, `Board` and `Mating` std's
/// ([`LangItems::std`]).
pub fn options() -> Options {
    Options {
        lang: LangItems::std(),
    }
}
