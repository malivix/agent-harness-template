//! Recognizes a clone that does not hold all old files, and asks Git without fetching them.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Index, environment, run};
use crate::exit::HarnessError;

/// The settings that make a clone partial.
const KEYS: &str = r"^(extensions\.partialclone|remote\..*\.(promisor|partialclonefilter))$";

/// True when the clone at `root` fetches old files only when somebody reads them. There a list of
/// changed lines would fetch each of them, one by one.
///
/// # Errors
///
/// When Git cannot be asked.
pub fn is_partial(root: &Path) -> Result<bool, HarnessError> {
    let output = run(root, &["config", "-z", "--get-regexp", KEYS])?;
    match output.status.code() {
        Some(0) => Ok(output.stdout.split(|byte| *byte == 0).any(says_partial)),
        // No such key.
        Some(1) => Ok(false),
        _ => Err(environment(format!(
            "git config failed in {}: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))),
    }
}

/// One setting, as `git config -z` prints it: the key, a line end and the value. A key alone
/// means "true".
fn says_partial(setting: &[u8]) -> bool {
    let end = setting.iter().position(|byte| *byte == b'\n');
    let (key, value) = setting.split_at(end.unwrap_or(setting.len()));
    let is_off = matches!(
        value.to_ascii_lowercase().as_slice(),
        b"\n" | b"\nfalse" | b"\nno" | b"\noff" | b"\n0"
    );
    !key.is_empty() && !is_off
}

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

/// The path that Git prints as `bytes`. On Unix a name can be any bytes.
pub(crate) fn path_from(bytes: &[u8]) -> PathBuf {
    super::path_of(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_clone_with_a_filter_is_partial() {
        let fixture = Fixture::new("partial_clone_is_seen");
        fixture.git_init();
        assert!(!is_partial(fixture.root()).unwrap());
        fixture.git(&["config", "remote.origin.promisor", "false"]);
        assert!(!is_partial(fixture.root()).unwrap());
        fixture.git(&["config", "remote.origin.partialCloneFilter", "blob:none"]);
        assert!(is_partial(fixture.root()).unwrap());
    }

    #[test]
    fn each_key_alone_is_enough() {
        for (key, value) in [
            ("remote.a.b.promisor", "true"),
            ("extensions.partialClone", "origin"),
        ] {
            let fixture = Fixture::new("partial_clone_by_one_key");
            fixture.git_init();
            fixture.git(&["config", key, value]);
            assert!(is_partial(fixture.root()).unwrap(), "{key}");
        }
        assert!(says_partial(b"remote.origin.promisor"), "no value is true");
        assert!(!says_partial(b""));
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
