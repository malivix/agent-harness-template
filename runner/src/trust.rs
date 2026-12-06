//! The policy pin of a project with no version control (design D-4, N15, ruling R-31).
//!
//! With no git there is no merge base to read the policy from, so a branch-free agent could
//! edit the files that judge it. `harness trust`, run by a person at a terminal, records the
//! sha256 of each file of [`FILES`] in the user's config folder:
//! `$XDG_CONFIG_HOME/harness/trust/<root hash>.toml`, else `$HOME/.config/harness/trust/...`.
//! That folder sits outside the project, where the agent's sandbox does not write. A no-VCS
//! `verify` compares the files with the record: equal digests make the verdict
//! [`PINNED`]; a missing record or any change makes it [`NOT_PINNED`].

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::exit::HarnessError;

/// The files whose digests the pin records: the policy and the judges' config.
pub const FILES: &[&str] = &[
    "harness/policy.toml",
    "harness/gates.toml",
    "harness/quality.toml",
];

/// The verdict note of a no-VCS run whose policy matches the pin.
pub const PINNED: &str = "no VCS, policy pinned";

/// The verdict note of a no-VCS run with no pin, or a policy that differs from it.
pub const NOT_PINNED: &str = "advisory: no VCS, policy not pinned";

/// The digest a missing file records.
const MISSING: &str = "missing";

/// Whether the policy of a root matches its pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Every file of [`FILES`] has the recorded digest.
    Pinned,
    /// No record, no config folder, or a file that changed; the text says which.
    NotPinned(String),
}

impl Status {
    /// The verdict note of the status.
    #[must_use]
    pub fn note(&self) -> &'static str {
        match self {
            Self::Pinned => PINNED,
            Self::NotPinned(_) => NOT_PINNED,
        }
    }
}

/// The user's config folder: `XDG_CONFIG_HOME` when it is absolute, else `HOME/.config`.
#[must_use]
pub fn config_home(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(xdg) = var("XDG_CONFIG_HOME").map(PathBuf::from)
        && xdg.is_absolute()
    {
        return Some(xdg);
    }
    var("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".config"))
}

/// The config folder of this process, as [`config_home_in`] says.
#[must_use]
pub fn process_config_home() -> Option<PathBuf> {
    config_home_in(&crate::agent::process_vars())
}

/// The config folder for the environment `vars`, as [`config_home`] says, except that an agent
/// session ([`crate::agent::session`]) cannot move it with `XDG_CONFIG_HOME` to a folder it
/// writes (review finding 11). **Proposed** (R-65).
#[must_use]
pub fn config_home_in(vars: &[(OsString, OsString)]) -> Option<PathBuf> {
    let agent = crate::agent::session(vars);
    config_home(|name| {
        if agent && name == "XDG_CONFIG_HOME" {
            return None;
        }
        vars.iter()
            .find(|(key, _)| key.as_os_str() == name)
            .map(|(_, value)| value.clone())
    })
}

/// The record file of `root` under the config folder `home`. The name is the first 16 hex
/// digits of the sha256 of the root's canonical path.
#[must_use]
pub fn record_path(home: &Path, root: &Path) -> PathBuf {
    let canonical = crate::real_path::canonical(root);
    let hash = crate::sha256::hex(canonical.to_string_lossy().as_bytes());
    home.join("harness")
        .join("trust")
        .join(format!("{}.toml", hash.get(..16).unwrap_or(&hash)))
}

/// The digest of each file of [`FILES`] under `root`, [`MISSING`] for a file that is not there.
fn digests(root: &Path) -> Vec<(&'static str, String)> {
    FILES
        .iter()
        .map(|file| {
            let digest = std::fs::read(root.join(file))
                .map_or_else(|_| MISSING.to_owned(), |bytes| crate::sha256::hex(&bytes));
            (*file, digest)
        })
        .collect()
}

/// The record text of `root`.
fn render(root: &Path) -> String {
    let canonical = crate::real_path::canonical(root);
    let rows: Vec<String> = digests(root)
        .into_iter()
        .map(|(file, digest)| format!("{} = \"{digest}\"\n", toml::Value::String(file.to_owned())))
        .collect();
    format!(
        "# Written by `harness trust`. A no-VCS verify compares these digests.\nversion = 1\nroot = {}\n\n[sha256]\n{}",
        toml::Value::String(canonical.to_string_lossy().into_owned()),
        rows.concat()
    )
}

/// Writes the pin of `root` under `home` and returns its path.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written.
pub fn write(home: &Path, root: &Path) -> Result<PathBuf, HarnessError> {
    let path = record_path(home, root);
    crate::sync::write_file(&path, &render(root))?;
    Ok(path)
}

/// Whether the files under `root` match the pin under `home`.
#[must_use]
pub fn status(home: Option<&Path>, root: &Path) -> Status {
    let Some(home) = home else {
        return Status::NotPinned("no user config folder (set HOME)".to_owned());
    };
    let path = record_path(home, root);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Status::NotPinned(format!(
            "no pin at {}; a person runs harness trust",
            path.display()
        ));
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return Status::NotPinned(format!("the pin at {} does not parse", path.display()));
    };
    let recorded = table.get("sha256").and_then(toml::Value::as_table);
    for (file, digest) in digests(root) {
        let pinned = recorded
            .and_then(|sha256| sha256.get(file))
            .and_then(toml::Value::as_str);
        if pinned != Some(digest.as_str()) {
            return Status::NotPinned(format!("{file} differs from the pin"));
        }
    }
    Status::Pinned
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_pin_matches_until_a_judged_file_changes() {
        let fixture = Fixture::new("trust_pin_matches");
        fixture.write("project/harness/policy.toml", "version = 1\n");
        fixture.write("project/harness/gates.toml", "version = 1\n");
        let root = fixture.root().join("project");
        let home = fixture.root().join("config");
        assert!(matches!(status(Some(&home), &root), Status::NotPinned(_)));
        let path = write(&home, &root).unwrap();
        assert!(path.starts_with(home.join("harness").join("trust")));
        assert_eq!(status(Some(&home), &root), Status::Pinned);
        fixture.write("project/harness/quality.toml", "version = 1\n");
        assert_eq!(
            status(Some(&home), &root),
            Status::NotPinned("harness/quality.toml differs from the pin".to_owned())
        );
        write(&home, &root).unwrap();
        fixture.write("project/harness/policy.toml", "version = 1\n# looser\n");
        assert_eq!(status(Some(&home), &root).note(), NOT_PINNED);
        assert!(matches!(status(None, &root), Status::NotPinned(_)));
    }

    #[test]
    fn the_config_folder_prefers_an_absolute_xdg_path() {
        // Absolute on every host, Windows included.
        let base = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (xdg, home) = (base.join("x"), base.join("h"));
        let vars = |pairs: Vec<(&'static str, PathBuf)>| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.clone().into_os_string())
            }
        };
        assert_eq!(
            config_home(vars(vec![
                ("XDG_CONFIG_HOME", xdg.clone()),
                ("HOME", home.clone())
            ])),
            Some(xdg)
        );
        assert_eq!(
            config_home(vars(vec![
                ("XDG_CONFIG_HOME", PathBuf::from("rel")),
                ("HOME", home.clone())
            ])),
            Some(home.join(".config"))
        );
        assert_eq!(config_home(vars(Vec::new())), None);
    }

    /// Review finding 11: an agent session cannot point the pin at a folder of its own with
    /// `XDG_CONFIG_HOME`.
    #[test]
    fn an_agent_session_ignores_xdg_config_home() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (xdg, home) = (base.join("x"), base.join("h"));
        let mut vars = vec![
            (
                OsString::from("XDG_CONFIG_HOME"),
                xdg.clone().into_os_string(),
            ),
            (OsString::from("HOME"), home.clone().into_os_string()),
        ];
        assert_eq!(config_home_in(&vars), Some(xdg));
        vars.push((OsString::from("CODEX_SANDBOX"), OsString::from("seatbelt")));
        assert_eq!(config_home_in(&vars), Some(home.join(".config")));
    }
}
