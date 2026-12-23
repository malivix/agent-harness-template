//! Language packs (design D-5): `packs/<name>/pack.toml` and the files beside it. The schema
//! is `docs/packs.md`. [`merge`] turns the chosen packs into the text of `harness/gates.toml`,
//! `quality.toml` and `tools.toml`, and the keys they set in `harness/project.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::exit::HarnessError;

pub mod merge;
pub mod render;

/// The file name of a pack's manifest.
pub const FILE: &str = "pack.toml";

/// `[pack]`: the pack's identity and how `init` finds it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// The pack name, equal to its folder name.
    pub name: String,
    /// The pack version.
    pub version: String,
    /// One sentence.
    pub description: String,
    /// Files whose presence suggests the pack.
    #[serde(default)]
    pub detect: Vec<String>,
    /// True when the pack applies once per unit; false when one setup at the root covers every
    /// unit (the rust pack's cargo workspace).
    #[serde(default)]
    pub per_unit: bool,
    /// Paths that mark every unit as changed.
    #[serde(default)]
    pub build_inputs: Vec<String>,
    /// Install paths of `[files]` and `[merge]` that only a new project gets: they change what
    /// the project's own commands do. One with a `detect` file already, at the root or one or two
    /// folders down, is not new.
    #[serde(default)]
    pub new_only: Vec<String>,
}

/// `[project]`: keys the pack adds to `harness/project.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ProjectKeys {
    /// `[commits] code_globs`.
    pub code_globs: Vec<String>,
    /// `[docs] path_extensions`.
    pub path_extensions: Vec<String>,
    /// `[doctor] probes`.
    pub doctor_probes: Vec<Vec<String>>,
    /// `[ci] rust_components`.
    pub ci_components: Vec<String>,
    /// `[ci] setup`.
    pub ci_setup: Vec<String>,
}

/// Where a pack file installs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Target {
    /// Always at this path.
    Path(String),
    /// At `to`, only when the folder `when_dir` exists in the project.
    When {
        /// The install path.
        to: String,
        /// The folder that must exist.
        when_dir: String,
    },
}

/// A folder of the pack.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dir {
    /// The folder, relative to the pack.
    pub dir: String,
}

/// `[test_list]`: the command whose lines are test names.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestListCommand {
    /// The argv.
    pub argv: Vec<String>,
    /// A regex with the group `name`.
    #[serde(default)]
    pub pattern: Option<String>,
}

/// `[gates]`: steps per tier, in the `harness/gates.toml` schema plus `note` and `requires`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Gates {
    /// Fast-tier steps.
    pub fast: Vec<toml::Table>,
    /// Full-tier steps.
    pub full: Vec<toml::Table>,
    /// Scheduled steps.
    pub scheduled: Vec<toml::Table>,
}

/// One loaded pack.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    /// The manifest version, 1.
    pub version: u32,
    /// `[pack]`.
    #[serde(rename = "pack")]
    pub meta: Meta,
    /// `[project]`.
    #[serde(default)]
    pub project: ProjectKeys,
    /// `[files]`: pack path to install target.
    #[serde(default)]
    pub files: BTreeMap<String, Target>,
    /// `[merge]`: fragment path to the project file it merges into.
    #[serde(default)]
    pub merge: BTreeMap<String, String>,
    /// `[standards]`: installs under `docs/standards/<pack>/` (ruling R-2).
    #[serde(default)]
    pub standards: Option<Dir>,
    /// `[rules]`: installs under `.claude/rules/`.
    #[serde(default)]
    pub rules: Option<Dir>,
    /// `[hooks]`: rules of the agent hooks that ruling R-93 deleted; kept so an older pack loads.
    #[serde(default)]
    pub hooks: crate::config::Retired,
    /// `[test_list]`.
    #[serde(default)]
    pub test_list: Option<TestListCommand>,
    /// `[gates]`.
    #[serde(default)]
    pub gates: Gates,
    /// `[[quality]]`: rows in the `harness/quality.toml` schema.
    #[serde(default)]
    pub quality: Vec<toml::Table>,
    /// `[[tools]]`: pins in the `harness/tools.toml` schema, with the key as `name`.
    #[serde(default)]
    pub tools: Vec<toml::Table>,
    /// The pack folder; set by [`load`].
    #[serde(skip)]
    pub dir: PathBuf,
}

/// Loads `packs/<name>/pack.toml` under `packs_dir`.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when the pack is missing, invalid, or names another pack.
pub fn load(packs_dir: &Path, name: &str) -> Result<Pack, HarnessError> {
    let dir = packs_dir.join(name);
    let path = dir.join(FILE);
    let plain = crate::scaffold::lock::is_inside(name) && !name.contains('/');
    if !plain || !path.is_file() {
        return Err(HarnessError::Config {
            path,
            line: None,
            message: format!(
                "no pack `{name}`; the packs are the folders of {}",
                packs_dir.display()
            ),
        });
    }
    let mut pack: Pack = crate::config::parse_toml(&crate::config::read(&path)?, &path)?;
    if pack.version != 1 || pack.meta.name != name {
        return Err(HarnessError::Config {
            path,
            line: None,
            message: format!("`version` must be 1 and `[pack] name` must be `{name}`"),
        });
    }
    pack.dir = dir;
    Ok(pack)
}

/// Every pack folder name under `packs_dir`, sorted.
#[must_use]
pub fn names(packs_dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(packs_dir).map_or_else(
        |_| Vec::new(),
        |entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().join(FILE).is_file())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        },
    );
    found.sort();
    found
}

/// True when one of the pack's `detect` files exists in `folder`.
#[must_use]
pub fn detected(pack: &Pack, folder: &Path) -> bool {
    pack.meta
        .detect
        .iter()
        .any(|file| folder.join(file).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packs_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../packs")
    }

    #[test]
    fn every_shipped_pack_loads() {
        let names = names(&packs_dir());
        assert_eq!(
            names,
            [
                "core",
                "docs",
                "go",
                "python",
                "rust",
                "standards",
                "typescript"
            ]
        );
        for name in names {
            let pack = load(&packs_dir(), &name).unwrap();
            assert_eq!(pack.meta.name, name);
        }
        // A project file can name a pack; the pack comes from the template only.
        load(&packs_dir(), "../packs/core").unwrap_err();
    }
}
