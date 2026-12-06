//! The `format` and `lint` hooks of the language packs: `[[hooks.format]]` and
//! `[[hooks.lint]]` of `harness/project.toml`, one program per glob, run on each edited file
//! that matches. The rust pack's rules name `rustfmt` and `cargo-clippy`, whose built-in hooks
//! (`hook::reporting::format`, `hook::clippy::clippy`) run instead.
//!
//! `format` rewrites in place and reports a failed run on stderr. `lint` hands the program's
//! output back to the agent as `additionalContext`, cut to `[hooks] lint_max_chars`. Both exit 0.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::child::{GateOutcome, program, run_limited};
use super::payload;
use super::reply::Reply;
use super::state::{checkout_root, state_dir};
use crate::config::project::{FileRule, Project};

/// Which rule list a hook runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `[[hooks.format]]`.
    Format,
    /// `[[hooks.lint]]`.
    Lint,
}

/// The programs whose built-in hooks run instead of a generic rule.
const BUILT_IN: &[&str] = &["rustfmt", "cargo-clippy"];

/// How long one format run may take.
const FORMAT_LIMIT: Duration = Duration::from_secs(30);

/// Runs the rules of `kind` on the edited files of a `PostToolUse` payload.
#[must_use]
pub fn run(kind: Kind, root: &Path, bytes: &[u8]) -> Reply {
    let name = match kind {
        Kind::Format => "format",
        Kind::Lint => "lint",
    };
    let Ok((Some(cwd), paths)) = payload::edited_files(bytes) else {
        return Reply::default();
    };
    let Some(worktree) = crate::repo::harness_root(&cwd).or_else(|| checkout_root(&cwd)) else {
        return Reply::default();
    };
    let Ok(project) = Project::load(&worktree) else {
        return Reply::err(vec![format!("{name}: harness/project.toml does not load")]);
    };
    let rules = match kind {
        Kind::Format => &project.hooks.format,
        Kind::Lint => &project.hooks.lint,
    };
    let limit = match kind {
        Kind::Format => FORMAT_LIMIT,
        Kind::Lint => Duration::from_secs(project.hooks.lint_limit_s),
    };
    let mut reply = Reply::default();
    let mut found = Vec::new();
    let logs = state_dir(root).join(format!("{name}.{}", std::process::id()));
    let _made = std::fs::create_dir_all(state_dir(root));
    for path in &paths {
        let Some(relative) = inside(&worktree, &cwd.join(path)) else {
            continue;
        };
        for rule in rules.iter().filter(|rule| applies(rule, &relative)) {
            let mut args: Vec<&str> = rule.args.iter().map(String::as_str).collect();
            let shown = relative.to_string_lossy().replace('\\', "/");
            args.push(&shown);
            let ran = run_limited(program(&rule.program, &args, &worktree), &logs, limit);
            match (kind, ran.outcome) {
                (Kind::Format | Kind::Lint, GateOutcome::Exited(0)) => {}
                (Kind::Format, outcome) => reply
                    .err
                    .push(format!("format: {} {shown}: {outcome:?}", rule.program)),
                (Kind::Lint, _) => {
                    found.extend(ran.stdout_text().lines().map(str::to_owned));
                    found.extend(ran.stderr_text().lines().map(str::to_owned));
                }
            }
        }
    }
    super::child::remove_logs(&logs);
    found.retain(|line| !line.trim().is_empty());
    if !found.is_empty() {
        let mut text = format!(
            "the lint hook reports after this edit:\n{}",
            found.join("\n")
        );
        if text.len() > project.hooks.lint_max_chars {
            let mut cut = project.hooks.lint_max_chars;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
        }
        reply.out.push(
            serde_json::json!({
                "hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": text}
            })
            .to_string(),
        );
    }
    reply
}

/// True when `rule` is generic and its glob matches `relative`.
fn applies(rule: &FileRule, relative: &Path) -> bool {
    !BUILT_IN.contains(&rule.program.as_str())
        && globset::Glob::new(&rule.glob)
            .is_ok_and(|glob| glob.compile_matcher().is_match(relative))
}

/// `file` relative to `worktree` when it is a regular file inside it.
fn inside(worktree: &Path, file: &Path) -> Option<PathBuf> {
    let real_root = std::fs::canonicalize(worktree).ok()?;
    let real = std::fs::canonicalize(file).ok()?;
    let meta = std::fs::symlink_metadata(&real).ok()?;
    if !meta.is_file() {
        return None;
    }
    real.strip_prefix(&real_root).ok().map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn a_failing_lint_rule_hands_its_output_back() {
        let fixture = Fixture::new("hook_rules_lint");
        fixture.write(
            "harness/project.toml",
            "[[hooks.lint]]\nglob = \"**/*.py\"\nprogram = \"sh\"\nargs = [\"-c\", \"echo bad: $0; exit 1\"]\n\
             [[hooks.lint]]\nglob = \"**/*.rs\"\nprogram = \"cargo-clippy\"\n",
        );
        fixture.write("src/a.py", "x = 1\n");
        fixture.write("src/b.txt", "x\n");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_name": "Write",
            "tool_input": {"file_path": "src/a.py"}
        });
        let reply = run(Kind::Lint, fixture.root(), payload.to_string().as_bytes());
        assert_eq!(reply.out.len(), 1, "{reply:?}");
        assert!(reply.out[0].contains("bad: src/a.py"), "{}", reply.out[0]);
        let other = serde_json::json!({
            "cwd": fixture.root(),
            "tool_input": {"file_path": "src/b.txt"}
        });
        let quiet = run(Kind::Lint, fixture.root(), other.to_string().as_bytes());
        assert_eq!((quiet.out.len(), quiet.err.len()), (0, 0));
    }
}
