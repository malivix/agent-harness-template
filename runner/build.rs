//! Record the checkout HEAD for diagnostics. A source archive has no known revision.

#[path = "src/output/stdout.rs"]
mod stdout;

use std::io;
use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .output()
        .ok()?;
    let value = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| value.trim_end().to_owned())
}

fn watch(name: &str) -> io::Result<bool> {
    if let Some(path) = git(&["rev-parse", "--git-path", name])
        && Path::new(&path).exists()
        && !path.contains(['\n', '\r'])
    {
        stdout::line(&format!("cargo:rerun-if-changed={path}"))?;
        return Ok(true);
    }
    Ok(false)
}

fn revision() -> io::Result<Option<String>> {
    if !Path::new("../.git").exists()
        || git(&["rev-parse", "--show-prefix"]).as_deref() != Some("runner/")
    {
        return Ok(None);
    }
    // A linked worktree has its own HEAD and can share refs with another checkout.
    for name in ["HEAD", "packed-refs", "reftable/tables.list"] {
        watch(name)?;
    }
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"])
        && !watch(&branch)?
    {
        // The next commit can create a loose ref without changing packed-refs.
        watch("refs/heads")?;
    }
    Ok(git(&["rev-parse", "--verify", "HEAD"])
        .filter(|id| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())))
}

fn main() -> io::Result<()> {
    stdout::line("cargo:rerun-if-changed=build.rs")?;
    let head = revision()?;
    stdout::line(&format!(
        "cargo:rustc-env=HARNESS_BUILD_REVISION={}",
        head.as_deref().unwrap_or("unknown")
    ))
}
