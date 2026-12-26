//! Asks Git without fetching anything and without a program of the repository, and recognizes a
//! clone that does not hold all old files.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use super::{Index, environment, run};
use crate::exit::HarnessError;

/// A Git command that reads what the clone holds: it fetches nothing, so a missing old file is
/// an error at once. It leaves the index file as it is, and it never climbs above `root` when a
/// damaged `.git` stands there.
pub(crate) fn offline(root: &Path) -> Command {
    let mut command = super::command(root, Index::Drop);
    command
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        // With other values Git can miss an edit, or name a file whose text is the same.
        .args(["-c", "core.trustctime=true"])
        .args(["-c", "core.checkStat=default"])
        .args(["-c", "diff.autoRefreshIndex=true"]);
    if root.join(".git").symlink_metadata().is_ok()
        && let Ok(full) = root.canonicalize()
        && let Some(above) = full.parent()
    {
        command.env("GIT_CEILING_DIRECTORIES", above);
    }
    command
}

/// The settings that name a program for a filter, or make a file without it an error.
const FILTERS: &str = r"^filter\..*\.(clean|process|required)$";

/// [`offline`] without the filters that the attributes name. To compare a file, Git would start
/// their programs, and a filter could also hide an edit.
pub(crate) fn unfiltered(root: &Path) -> Result<Command, HarnessError> {
    const EMPTY: &str = "HARNESS_EMPTY";
    let output = run(
        root,
        &["config", "-z", "--name-only", "--get-regexp", FILTERS],
    )?;
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(environment(format!(
            "git config failed in {}: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let mut command = offline(root);
    command.env(EMPTY, "");
    let names = output.stdout.split(|byte| *byte == 0);
    let names = names.filter_map(|name| std::str::from_utf8(name).ok()?.rsplit_once('.'));
    let names: BTreeSet<&str> = names.map(|(name, _)| name).collect();
    for name in names {
        for key in ["clean", "process", "required"] {
            // The name can have a `=`, which `-c` takes for the end of the key.
            command.arg(format!("--config-env={name}.{key}={EMPTY}"));
        }
    }
    Ok(command)
}

/// True when the clone at `root` got files from a server that sends the others only when somebody
/// reads them: Git marks each pack from there. It costs no start of Git.
///
/// # Errors
///
/// When a folder cannot be read.
pub fn is_partial(root: &Path) -> std::io::Result<bool> {
    let Some((_, common)) = super::folders(root) else {
        return Ok(false);
    };
    has_promised_packs(&common)
}

/// As [`is_partial`], for the Git folder that all worktrees share.
pub(crate) fn has_promised_packs(common: &Path) -> std::io::Result<bool> {
    let packs = match std::fs::read_dir(common.join("objects/pack")) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        packs => packs?,
    };
    for pack in packs {
        let path = pack?.path();
        if path.extension().is_some_and(|ending| ending == "promisor") {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_clone_with_a_filter_is_partial_also_without_its_settings() {
        let fixture = Fixture::new("partial_clone_is_seen");
        fixture.git_init();
        fixture.write("a", "a\n");
        fixture.commit("a");
        assert!(!is_partial(fixture.root()).unwrap());
        fixture.git(&["config", "uploadpack.allowFilter", "true"]);
        let url = format!("file://{}", fixture.root().display());
        fixture.git(&["clone", "-q", "--filter=blob:none", &url, "clone"]);
        let clone = fixture.root().join("clone");
        let at = clone.to_str().unwrap();
        fixture.git(&["-C", at, "worktree", "add", "-q", "tree"]);
        fixture.git(&["-C", at, "config", "--remove-section", "remote.origin"]);
        assert!(is_partial(&clone).unwrap());
        assert!(is_partial(&clone.join("tree")).unwrap());
        assert!(!is_partial(&fixture.root().join("nowhere")).unwrap());
    }

    #[test]
    fn a_damaged_git_folder_does_not_lead_to_the_repository_above() {
        let fixture = Fixture::new("damaged_git_folder");
        fixture.git_init();
        fixture.write("inner/.git/HEAD", "damaged");
        let inner = fixture.root().join("inner");
        let output = offline(&inner).args(["ls-files"]).output().unwrap();
        assert!(!output.status.success(), "{output:?}");
    }
}
