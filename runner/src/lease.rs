//! Path leases: daemon-free safety for several agent sessions in one checkout or workspace
//! (local-harnesses.md section 6 item 6).
//!
//! A lease says "session S works on these paths until T". The file is
//! `.harness/state/leases.jsonl` at the lease root: the workspace root for a repo of a
//! workspace, else the main checkout ([`crate::ledger::root_for`]), so every worktree sees the
//! same leases. One JSON object per line; every write takes a lock, drops expired leases and
//! rewrites the file. The folder gets a `.gitignore` of `*`, so leases never show as a change.
//!
//! Paths are relative to the lease root, with `/`. In a workspace they start with the repo path
//! (`repo-a/src/calc.py`); a worktree's files are leased by their main-checkout path. A path
//! covers itself and everything below it; a glob (`*`, `?`, `**`) covers what it matches.
//!
//! `verify` marks a `FAIL` row `THEIRS` when every finding of the row names a path that another
//! live session leases (**Proposed**, docs/layouts.md): the row is never green, it does not fail
//! this session's run, and the verdict line says how many such rows there were. A row with a
//! finding on an unleased path, or with no path, stays `FAIL`; a run with no session ID and a
//! `--ci` run read no leases.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::exit::HarnessError;

/// The lease file, relative to the lease root.
pub const FILE: &str = ".harness/state/leases.jsonl";

/// The default time to live, in seconds: two hours.
pub const DEFAULT_TTL_S: u64 = 2 * 3600;

/// One lease.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lease {
    /// The session that holds it.
    pub session: String,
    /// The leased path or glob, relative to the lease root.
    pub path: String,
    /// When it was taken, Unix seconds.
    pub taken: u64,
    /// When it ends, Unix seconds.
    pub expires: u64,
}

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "check that .harness/state is writable".to_owned(),
    }
}

/// The live leases under `root` at `now`. A line that does not parse is dropped.
#[must_use]
pub fn live(root: &Path, now: u64) -> Vec<Lease> {
    let text = std::fs::read_to_string(root.join(FILE)).unwrap_or_default();
    text.lines()
        .filter_map(|line| serde_json::from_str::<Lease>(line).ok())
        .filter(|lease| lease.expires > now)
        .collect()
}

/// `path` in lease form: `/` between parts, no leading `./` or `/`, no trailing `/`.
#[must_use]
pub fn normal(path: &str) -> String {
    let text = path.replace('\\', "/");
    let text = text.trim_start_matches("./").trim_matches('/');
    text.to_owned()
}

/// True when the lease path `leased` covers the file `path` (both in lease form).
#[must_use]
pub fn covers(leased: &str, path: &str) -> bool {
    if leased.contains(['*', '?']) {
        return crate::walk::glob_matches(leased, path);
    }
    path == leased || path.starts_with(&format!("{leased}/"))
}

/// True when two lease paths can name one file.
fn overlap(left: &str, right: &str) -> bool {
    covers(left, right) || covers(right, left)
}

/// What [`take`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    /// Every path is now leased to the session.
    Granted,
    /// These leases of other sessions overlap; nothing was taken.
    Refused(Vec<Lease>),
}

/// Runs `change` on the live leases under the file lock and writes the result back.
fn with_leases<T>(
    root: &Path,
    now: u64,
    change: impl FnOnce(&mut Vec<Lease>) -> T,
) -> Result<T, HarnessError> {
    let path = root.join(FILE);
    let folder = path
        .parent()
        .map_or_else(|| root.to_path_buf(), Path::to_path_buf);
    std::fs::create_dir_all(&folder)
        .map_err(|error| environment(format!("cannot create {}: {error}", folder.display())))?;
    let ignore = folder.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n")
            .map_err(|error| environment(format!("cannot write {}: {error}", ignore.display())))?;
    }
    let lock_path = folder.join("leases.lock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|error| environment(format!("cannot open {}: {error}", lock_path.display())))?;
    lock.lock()
        .map_err(|error| environment(format!("cannot lock {}: {error}", lock_path.display())))?;
    let mut leases = live(root, now);
    let answer = change(&mut leases);
    let mut text = String::new();
    for lease in &leases {
        let line = serde_json::to_string(lease)
            .map_err(|error| environment(format!("cannot encode a lease: {error}")))?;
        text.push_str(&line);
        text.push('\n');
    }
    std::fs::write(&path, text)
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))?;
    Ok(answer)
}

/// Leases `paths` to `session` for `ttl_s` seconds from `now`, unless another session holds an
/// overlapping live lease. The session's own leases on the same paths are renewed.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be locked or written.
pub fn take(
    root: &Path,
    session: &str,
    paths: &[String],
    (now, ttl_s): (u64, u64),
) -> Result<Taken, HarnessError> {
    let wanted: Vec<String> = paths.iter().map(|path| normal(path)).collect();
    with_leases(root, now, |leases| {
        let clashes: Vec<Lease> = leases
            .iter()
            .filter(|lease| lease.session != session)
            .filter(|lease| wanted.iter().any(|path| overlap(&lease.path, path)))
            .cloned()
            .collect();
        if !clashes.is_empty() {
            return Taken::Refused(clashes);
        }
        leases.retain(|lease| !(lease.session == session && wanted.contains(&lease.path)));
        leases.extend(wanted.iter().map(|path| Lease {
            session: session.to_owned(),
            path: path.clone(),
            taken: now,
            expires: now.saturating_add(ttl_s),
        }));
        Taken::Granted
    })
}

/// Releases the leases of `session` on `paths`, or all of them when `paths` is empty. Returns
/// how many were released.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be locked or written.
pub fn release(
    root: &Path,
    session: &str,
    paths: &[String],
    now: u64,
) -> Result<usize, HarnessError> {
    let wanted: Vec<String> = paths.iter().map(|path| normal(path)).collect();
    with_leases(root, now, |leases| {
        let before = leases.len();
        leases.retain(|lease| {
            lease.session != session || !(wanted.is_empty() || wanted.contains(&lease.path))
        });
        before - leases.len()
    })
}

/// The other session that leases `path`, if any.
#[must_use]
pub fn holder<'a>(leases: &'a [Lease], path: &str, session: &str) -> Option<&'a str> {
    leases
        .iter()
        .find(|lease| lease.session != session && covers(&lease.path, path))
        .map(|lease| lease.session.as_str())
}

/// The lease root of the checkout `checkout` and the prefix that turns a checkout path into a
/// lease path: the repo path inside a workspace, else empty.
#[must_use]
pub fn root_and_prefix(checkout: &Path) -> (PathBuf, String) {
    let main = if checkout.join(".git").exists() {
        crate::git::main_checkout_of(checkout).unwrap_or_else(|_| checkout.to_path_buf())
    } else {
        checkout.to_path_buf()
    };
    match crate::workspace::enclosing(&main) {
        Some((workspace, repo)) => {
            let prefix = repo
                .dir
                .strip_prefix(&workspace.root)
                .map_or_else(|_| String::new(), |rest| normal(&rest.to_string_lossy()));
            (workspace.root, prefix)
        }
        None => (main, String::new()),
    }
}

/// `path` of a checkout as a lease path, with the checkout's `prefix`.
#[must_use]
pub fn lease_path(prefix: &str, path: &Path) -> String {
    let path = normal(&path.to_string_lossy());
    if prefix.is_empty() {
        path
    } else {
        format!("{prefix}/{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    const NOW: u64 = 1_795_000_000;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn overlapping_leases_of_another_session_are_refused() {
        let fixture = Fixture::new("lease_take");
        let root = fixture.root();
        assert_eq!(
            take(root, "s1", &paths(&["./src/a/", "docs/x.md"]), (NOW, 60)).unwrap(),
            Taken::Granted
        );
        match take(root, "s2", &paths(&["src/a/b.py"]), (NOW, 60)).unwrap() {
            Taken::Refused(clashes) => assert_eq!(clashes[0].path, "src/a"),
            Taken::Granted => panic!("an overlapping lease was granted"),
        }
        match take(root, "s2", &paths(&["src"]), (NOW, 60)).unwrap() {
            Taken::Refused(clashes) => assert_eq!(clashes.len(), 1),
            Taken::Granted => panic!("a covering lease was granted"),
        }
        assert_eq!(
            take(root, "s2", &paths(&["src/ab.py"]), (NOW, 60)).unwrap(),
            Taken::Granted
        );
        assert_eq!(
            take(root, "s1", &paths(&["src/a"]), (NOW, 60)).unwrap(),
            Taken::Granted
        );
        assert_eq!(live(root, NOW).len(), 3);
    }

    #[test]
    fn expired_leases_drop_and_release_frees_paths() {
        let fixture = Fixture::new("lease_release");
        let root = fixture.root();
        take(root, "s1", &paths(&["a", "b"]), (NOW, 60)).unwrap();
        assert_eq!(live(root, NOW + 61), Vec::new());
        assert_eq!(
            take(root, "s2", &paths(&["a"]), (NOW + 61, 60)).unwrap(),
            Taken::Granted
        );
        assert_eq!(release(root, "s1", &[], NOW + 61).unwrap(), 0);
        assert_eq!(release(root, "s2", &paths(&["a"]), NOW + 61).unwrap(), 1);
        assert_eq!(live(root, NOW + 61), Vec::new());
    }

    #[test]
    fn holder_names_only_other_sessions() {
        let leases = vec![Lease {
            session: "s1".to_owned(),
            path: "repo-a/src/**".to_owned(),
            taken: NOW,
            expires: NOW + 1,
        }];
        assert_eq!(holder(&leases, "repo-a/src/x/y.py", "s2"), Some("s1"));
        assert_eq!(holder(&leases, "repo-a/src/x/y.py", "s1"), None);
        assert_eq!(holder(&leases, "repo-a/tests/t.py", "s2"), None);
        assert_eq!(
            lease_path("repo-a", Path::new("src/x.py")),
            "repo-a/src/x.py"
        );
        assert_eq!(lease_path("", Path::new("./src/x.py")), "src/x.py");
    }
}
