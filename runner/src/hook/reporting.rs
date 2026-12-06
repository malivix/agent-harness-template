//! The `format`, `pinned` and `doctor` hooks (harness.md section 5.2).
//!
//! They report and never decide, so each always exits 0. A problem is one line.

use std::path::{Path, PathBuf};

use super::format::{Formatted, format_file, target};
use super::payload;
use super::reply::Reply;
use super::safety::safety_section;
use super::state::{checkout_root, state_dir, worktree_slug};
use crate::commands::doctor;

/// The line printed above the Safety section, as `cargo xtask pinned` prints it.
const PINNED_HEADER: &str = "Hard rules from AGENTS.md, after compaction:";

/// Runs rustfmt on each edited `.rs` file of a `PostToolUse` payload. rustfmt's output goes
/// to a scratch pair under the state folder of `root`.
///
/// A path the hook skips, such as a `.toml` file, prints nothing. A rustfmt problem, or a
/// payload with no absolute `cwd`, prints one line on stderr: the hook process runs in the main
/// checkout, so a relative path cannot be placed.
pub(crate) fn format(root: &Path, bytes: &[u8]) -> Reply {
    let (cwd, paths) = match payload::edited_files(bytes) {
        Ok(found) => found,
        Err(e) => return Reply::err(vec![format!("format: {e}")]),
    };
    if paths.is_empty() {
        return Reply::default();
    }
    let Some(cwd) = cwd else {
        return Reply::err(vec![
            "format: the payload has no absolute `cwd`; nothing formatted".to_owned(),
        ]);
    };
    let Some(worktree) = checkout_root(&cwd) else {
        return Reply::err(vec![format!("format: no checkout holds {}", cwd.display())]);
    };
    let state = state_dir(root);
    // A missing folder is fine: the run falls back to a temp pair for rustfmt's output.
    let _made = std::fs::create_dir_all(&state);
    let logs = state.join(format!(
        "{}.{}.rustfmt",
        worktree_slug(&worktree),
        std::process::id()
    ));
    let mut reply = Reply::default();
    for path in &paths {
        let Ok(file) = target(&worktree, &cwd, path) else {
            continue;
        };
        match format_file(&worktree, &file, &logs) {
            Formatted::Rewritten | Formatted::Unchanged => {}
            Formatted::Skipped(reason) => reply.err.push(format!("format: {reason}")),
        }
    }
    reply
}

/// Prints the header line and the Safety section of the checkout's `AGENTS.md`, or one line
/// when the file or the section is missing. A payload with no absolute `cwd` reads the
/// process folder, the main checkout.
pub(crate) fn pinned(bytes: &[u8]) -> Reply {
    let cwd = payload::hook_cwd(bytes).unwrap_or_else(|| PathBuf::from("."));
    let worktree = checkout_root(&cwd).unwrap_or(cwd);
    let path = worktree.join("AGENTS.md");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    match safety_section(&text).filter(|section| !section.trim().is_empty()) {
        Some(section) => {
            let mut lines = vec![PINNED_HEADER.to_owned()];
            lines.extend(section.lines().map(str::to_owned));
            Reply::out(lines)
        }
        None => Reply::out(vec![format!(
            "pinned: {} is missing or has no `## Safety` section; reread AGENTS.md",
            path.display()
        )]),
    }
}

/// The quiet doctor report of the main checkout `root`: nothing when the checkout is
/// healthy (owner decision 2026-11-30), else one line that names each problem.
pub(crate) fn doctor(root: &Path) -> Reply {
    match doctor::collect(root) {
        Ok(facts) => Reply::out(doctor::quiet(&facts).0),
        Err(error) => Reply::out(vec![format!("doctor: {error}")]),
    }
}
