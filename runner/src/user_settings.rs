//! Keeps the commands that write project files away from the user's own agent settings. In the
//! home folder, `.claude/settings.json` holds the permissions of every project.

use std::path::{Path, PathBuf};

use crate::exit::HarnessError;

/// Per agent: its folder, the variable that moves the global one, its settings file, and the
/// folder of sessions that only the global one has.
const AGENTS: [[&str; 4]; 2] = [
    [".claude", "CLAUDE_CONFIG_DIR", "settings.json", "projects"],
    [".codex", "CODEX_HOME", "config.toml", "sessions"],
];

/// Refuses `root` when a write there can change the user's own agent settings.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for the root of the file system, the home folder, a parent
/// of it, and a folder that is or holds a global settings folder of an agent.
pub fn check(root: &Path) -> Result<(), HarnessError> {
    let Some(why) = reason(&real(root)) else {
        return Ok(());
    };
    Err(HarnessError::Usage(format!(
        "{} {why}; nothing was written. Run the command in a project folder, such as a new empty one",
        root.display()
    )))
}

/// Why the real path `root` is no project folder.
fn reason(root: &Path) -> Option<String> {
    if root.parent().is_none() {
        return Some("is the root of the file system".to_owned());
    }
    let home = std::env::home_dir().filter(|home| !home.as_os_str().is_empty());
    let home = home.map(|home| real(&home));
    let mut above = home.iter().flat_map(|home| home.ancestors());
    if above.any(|folder| same(folder, root)) {
        return Some("is your home folder or a parent of it".to_owned());
    }
    for [folder, variable, file, sessions] in AGENTS {
        let ours = root.join(folder);
        let named = std::env::var_os(variable).filter(|value| !value.is_empty());
        let usual = home.as_ref().map(|home| home.join(folder));
        let mut globals = named.map(|value| root.join(value)).into_iter().chain(usual);
        let is_global = globals.any(|global| {
            same(&global, root)
                || same(&global, &ours)
                || same(&global.join(file), &ours.join(file))
        });
        if is_global || ours.join(sessions).is_dir() {
            return Some(format!("holds your global {folder} settings"));
        }
    }
    None
}

/// `path` without links, also where its last parts do not exist yet.
fn real(path: &Path) -> PathBuf {
    path.canonicalize()
        .unwrap_or_else(|_| match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => real(parent).join(name),
            _ => path.to_path_buf(),
        })
}

/// True when both paths name one file or folder. The file system can give one folder two real
/// paths, such as `/Users` on macOS, so its identity counts too.
fn same(left: &Path, right: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let id = |path: &Path| path.metadata().ok().map(|meta| (meta.dev(), meta.ino()));
        if id(left).is_some_and(|left| id(right) == Some(left)) {
            return true;
        }
    }
    real(left) == real(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_of_the_file_system_is_no_project() {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().last();
        let said = check(top.unwrap()).unwrap_err().to_string();
        assert!(said.contains("the root of the file system"), "{said}");
    }

    #[test]
    fn a_missing_path_keeps_its_name() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let wanted = here.canonicalize().unwrap().join("no/such");
        assert_eq!(real(&here.join("src/../no/such")), wanted);
        assert_eq!(real(Path::new("no-such")), Path::new("no-such"));
    }
}
