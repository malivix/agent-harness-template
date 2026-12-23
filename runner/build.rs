//! Record the checkout HEAD for diagnostics. A source archive has no known revision.

#[path = "src/child.rs"]
mod child;
#[path = "src/output/stdout.rs"]
mod stdout;

use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const GIT_LIMIT: Duration = Duration::from_secs(1);
const MAX_LINE: u64 = 4096;

fn git(args: &[&str]) -> Option<String> {
    let start = Instant::now();
    let mut process = Command::new("git")
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let pipe = process.stdout.take()?;
    let (writer, reader) = std::sync::mpsc::sync_channel(1);
    // A descendant can inherit the pipe. Bound the read independently of Git's exit.
    let worker = std::thread::Builder::new().spawn(move || {
        let mut line = String::new();
        if pipe.take(MAX_LINE + 1).read_to_string(&mut line).is_ok()
            && line.len() as u64 <= MAX_LINE
        {
            let _sent = writer.send(line);
        }
    });
    if worker.is_err() {
        let _stopped = child::stop_child(&mut process);
        return None;
    }
    match child::poll(&mut process, start, GIT_LIMIT) {
        Ok(Some(status)) if status.success() => reader
            .recv_timeout(GIT_LIMIT.saturating_sub(start.elapsed()))
            .ok()
            .map(|line| line.trim_end().to_owned()),
        Ok(Some(_)) => None,
        _ => {
            let _stopped = child::stop_child(&mut process);
            None
        }
    }
}

/// Cargo checks missing inputs again on the next build. A regular file
/// cannot have a child, even if the checkout contains extra metadata.
fn retry() -> io::Result<()> {
    stdout::line("cargo:rerun-if-changed=build.rs/retry-revision")
}

fn watch(name: &str) -> io::Result<bool> {
    let Some(path) = git(&["rev-parse", "--git-path", name])
        .filter(|path| !path.is_empty() && !path.contains(['\n', '\r']))
    else {
        retry()?;
        return Ok(false);
    };
    match Path::new(&path).try_exists() {
        Ok(true) => {
            stdout::line(&format!("cargo:rerun-if-changed={path}"))?;
            Ok(true)
        }
        Ok(false) => Ok(false),
        Err(_) => {
            retry()?;
            Ok(false)
        }
    }
}

fn revision() -> io::Result<Option<String>> {
    if git(&["rev-parse", "--show-prefix"]).as_deref() != Some("runner/") {
        return Ok(None);
    }
    // A linked worktree has its own HEAD and can share refs with another checkout.
    for name in ["HEAD", "packed-refs", "reftable/tables.list"] {
        watch(name)?;
    }
    // A detached checkout returns HEAD. A failed query must not leave
    // a known commit cached without a watch on the branch that advances.
    match git(&["rev-parse", "--symbolic-full-name", "HEAD"]).as_deref() {
        Some("HEAD") => {}
        Some(branch) if branch.starts_with("refs/") => {
            if !watch(branch)? {
                // A new loose ref can appear without changing packed-refs.
                watch("refs/heads")?;
            }
        }
        _ => retry()?,
    }
    Ok(git(&["rev-parse", "--verify", "HEAD"])
        .filter(|id| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())))
}

/// The revision of a test build, which no project pins.
const TEST_REVISION: &str = "0000000000000000000000000000000000000000";

fn main() -> io::Result<()> {
    stdout::line("cargo:rerun-if-changed=build.rs")?;
    // Only a release build names its commit. Else each commit rebuilds the crate and its tests.
    let release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let checkout = release && Path::new("../.git").exists();
    let head = if checkout { revision()? } else { None };
    if checkout && head.is_none() {
        retry()?;
    }
    let missing = if release { "unknown" } else { TEST_REVISION };
    stdout::line(&format!(
        "cargo:rustc-env=HARNESS_BUILD_REVISION={}",
        head.as_deref().unwrap_or(missing)
    ))
}
