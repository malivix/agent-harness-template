//! The `policy` hook: `PreToolUse` for shell commands and for edits (`Edit`, `Write`,
//! `MultiEdit`, `NotebookEdit`, Codex `apply_patch`).
//!
//! - A shell command meets every deny rule of `harness/policy.toml`, part by part after the
//!   wrappers are off ([`crate::policy::hook_rules`]).
//! - An edited file, found from its absolute path, meets the runner's protected-file floor
//!   ([`crate::policy::PROTECTED_EDITS`]: the policy, gate, quality and tool files, CODEOWNERS,
//!   CI workflows and git hooks of its project or workspace), then the hooked path rules
//!   ([`crate::policy::PathRule::hooked`]): a `{repo}/**` glob asks
//!   [`crate::workspace::edit_decision`], the logic of `harness workspace check-edit`, and any
//!   other glob matches the path relative to the project root (a `multi-repo` rule: the
//!   workspace root). An edit-tool call also meets the `hook:edit-tools` rules
//!   ([`crate::policy::PathRule::edit_tools_hooked`]), which a shell write does not. A file
//!   under no harness root passes.
//!
//! The policy that judges is the merge-base copy of `harness/policy.toml` when the project is a
//! git checkout with a merge base that holds it, else the working-tree copy; a workspace repo
//! with no policy of its own uses the workspace root's. So an edit of the working tree cannot
//! loosen the rules in the same session.
//!
//! The hook fails closed (finding S6): a payload that is over the cap, cannot be read or is not
//! JSON, a shell payload with no command, and a policy, project or workspace file that does not
//! load all deny, with the reason. A denial exits 2 with the reason on stderr: both Claude Code
//! and Codex block a `PreToolUse` call on exit 2 and show stderr to the agent. An allowed call
//! exits 0 and prints nothing.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::reply::Reply;
use crate::config::project::Project;
use crate::exit::HarnessError;
use crate::policy::{self, PROTECTED_EDITS, PathRule, Policy, REPO_PLACEHOLDER, argv, hook_rules};
use crate::workspace::{self, Edit, Workspace};

mod shell;

/// The exit code that blocks a `PreToolUse` call.
pub const BLOCK: u8 = 2;

/// The largest payload the policy hook reads, 8 MiB: a large `Write` must still be judged.
pub const MAX_POLICY_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct Payload {
    cwd: Option<PathBuf>,
    tool_name: Option<String>,
    tool_input: Option<Input>,
}

/// The tools whose `PreToolUse` call edits files.
const EDIT_TOOLS: &[&str] = &["Edit", "Write", "MultiEdit", "NotebookEdit", "apply_patch"];

#[derive(Debug, Deserialize)]
struct Input {
    command: Option<Command>,
}

/// Claude Code sends the command as a string; Codex may send an argv list.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Command {
    Line(String),
    Argv(Vec<String>),
}

/// A denial with `reason`, naming the rule or check `check`.
#[must_use]
pub fn deny(check: &str, reason: &str) -> Reply {
    Reply {
        out: Vec::new(),
        err: vec![format!(
            "{reason}. If the task needs it, run `harness blocked \"<reason>\"`."
        )],
        exit: BLOCK,
        denied: Some(check.to_owned()),
    }
}

/// A denial because the hook could not judge the call: it fails closed.
fn fail_closed(what: &str) -> Reply {
    deny(
        "policy-hook",
        &format!("denied: the policy hook cannot judge this call ({what}); it fails closed"),
    )
}

/// Decides a `PreToolUse` payload for the project at `root`, or at the payload's `cwd` when a
/// harness root holds it.
#[must_use]
pub fn policy(root: &Path, bytes: &[u8]) -> Reply {
    if bytes.len() > MAX_POLICY_PAYLOAD_BYTES {
        return fail_closed("the payload is over the 8 MiB cap");
    }
    let payload = match serde_json::from_slice::<Payload>(bytes) {
        Ok(payload) => payload,
        Err(error) => return fail_closed(&format!("the payload is not a hook payload: {error}")),
    };
    if payload
        .tool_name
        .as_deref()
        .is_some_and(|tool| EDIT_TOOLS.contains(&tool))
    {
        return edit(root, bytes);
    }
    // A Codex argv keeps each word whole; `bash -lc "<script>"` reads the script.
    let commands = match payload.tool_input.and_then(|input| input.command) {
        Some(Command::Line(line)) => argv::commands(&line),
        Some(Command::Argv(words)) => argv::normalize(&words),
        None => return fail_closed("the payload has no `tool_input.command`"),
    };
    let home = payload
        .cwd
        .as_deref()
        .filter(|cwd| cwd.is_absolute())
        .and_then(crate::repo::harness_root)
        .unwrap_or_else(|| root.to_path_buf());
    let (policy, project) = match judges(&home) {
        Ok(found) => found,
        Err(error) => return fail_closed(&error.to_string()),
    };
    let mut packs = project.project.packs.clone();
    packs.extend(project.units.iter().flat_map(|unit| unit.packs.clone()));
    let branch = default_branch(&home, &project);
    let git = home.join(".git").exists();
    let tags = |name: &str| git && crate::git::tag_exists(&home, name);
    if let Some(denial) = hook_rules::denial_with(&policy, &packs, &branch, &commands, &tags) {
        return deny(&denial.id, &denial.reason);
    }
    let cwd = payload
        .cwd
        .filter(|cwd| cwd.is_absolute())
        .unwrap_or_else(|| home.clone());
    let mut homes = vec![crate::real_path::canonical(&home)];
    homes.extend(workspace::outer_root(&home).map(|top| crate::real_path::canonical(&top)));
    let place = shell::Place {
        cwd: &workspace::resolved(&cwd),
        homes,
        vars: &|name| std::env::var(name).ok(),
        shadowed: &commands.shadowed,
    };
    shell::denial(&commands, &place).unwrap_or_default()
}

/// The default branch of the project at `home`: in a git checkout, the one git names
/// ([`crate::git::trusted_default_branch`], review finding 7), never the working tree's
/// project file; else `[workspace] default_branch`, else `main`.
fn default_branch(home: &Path, project: &Project) -> String {
    if home.join(".git").exists() {
        return crate::git::trusted_default_branch(home);
    }
    project
        .workspace
        .default_branch
        .clone()
        .unwrap_or_else(|| "main".to_owned())
}

/// The merge base of the git checkout `home` with its default branch, when there is one.
fn merge_base(home: &Path, branch: &str) -> Option<String> {
    if !home.join(".git").exists() {
        return None;
    }
    crate::git::merge_base(home, branch).ok().flatten()
}

/// The policy and project that judge the project at `home` (see the module text).
///
/// # Errors
///
/// Returns the error of the policy or project file that does not load.
fn judges(home: &Path) -> Result<(Policy, Project), HarnessError> {
    let head = Project::load(home)?;
    let branch = default_branch(home, &head);
    let base = merge_base(home, &branch);
    let project = Project::load_trusted(home, base.as_deref(), &head)?;
    let mut homes = vec![home.to_path_buf()];
    homes.extend(workspace::outer_root(home));
    for folder in &homes {
        let base = if folder == home {
            base.clone()
        } else {
            merge_base(folder, &branch)
        };
        if let Some(base) = base
            && let Ok(Some(text)) = crate::git::show(folder, &base, policy::FILE)
        {
            let label = PathBuf::from(format!("{base}:{}", policy::FILE));
            return Ok((Policy::parse(&text, &label)?, project));
        }
        if folder.join(policy::FILE).is_file() {
            return Ok((Policy::load(folder)?, project));
        }
    }
    Ok((Policy::load(home)?, project))
}

/// Decides the files of an edit payload: the protected-file floor, then the hooked path rules.
fn edit(root: &Path, bytes: &[u8]) -> Reply {
    let (cwd, files) = match super::payload::edited_files_capped(bytes, MAX_POLICY_PAYLOAD_BYTES) {
        Ok(found) => found,
        Err(error) => return fail_closed(&error),
    };
    if files.is_empty() {
        return fail_closed("the edit payload names no file");
    }
    if cwd.is_none() && files.iter().any(|file| file.is_relative()) {
        return fail_closed("a relative file path with no absolute `cwd`");
    }
    let here = cwd.unwrap_or_else(|| root.to_path_buf());
    for file in files {
        let full = workspace::resolved(&here.join(&file));
        let vars = |name: &str| std::env::var(name).ok();
        let config = shell::config_denial(&full, policy::argv::Reach::File, &vars);
        if let Some(reply) = config.or_else(|| edit_file(&full, Writer::EditTool)) {
            return reply;
        }
    }
    Reply::default()
}

/// What writes a file: an edit tool, or a shell command.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Writer {
    /// `Edit`, `Write`, `MultiEdit`, `NotebookEdit` or Codex `apply_patch`.
    EditTool,
    /// A shell command; it does not meet `hook:edit-tools` rules.
    Shell,
}

/// The denial of the write of the absolute, resolved path `full` by `writer`, or `None`.
fn edit_file(full: &Path, writer: Writer) -> Option<Reply> {
    let folder = full.parent()?;
    let project = crate::repo::harness_root(folder).map(|home| crate::real_path::canonical(&home));
    let top = workspace::outer_root(folder).map(|home| crate::real_path::canonical(&home));
    for home in project.iter().chain(&top) {
        if let Some((path, glob)) = relative_match(home, full, PROTECTED_EDITS) {
            return Some(deny(
                "protected-edit",
                &format!(
                    "denied: {path} matches {glob}, a file that judges agents (T3, design D-7); \
                     only the owner changes it"
                ),
            ));
        }
    }
    let home = project.or_else(|| top.clone())?;
    let policy = match judges(&home) {
        Ok((policy, _)) => policy,
        Err(error) => return Some(fail_closed(&error.to_string())),
    };
    let applies = |rule: &&PathRule| {
        rule.hooked() || (writer == Writer::EditTool && rule.edit_tools_hooked())
    };
    for rule in policy.path_rules.iter().filter(applies) {
        let why = if rule.layout.as_deref() == Some("multi-repo") {
            let Some(top) = top.as_ref() else {
                continue;
            };
            let loaded = match Workspace::load(top) {
                Ok(loaded) => loaded,
                Err(error) => return Some(fail_closed(&error.to_string())),
            };
            multi_repo_denial(rule, &loaded, full)
        } else if rule.layout.is_none() {
            relative_match(&home, full, &rule.globs)
                .map(|(path, glob)| format!("{path} matches {glob}"))
        } else {
            None
        };
        if let Some(why) = why {
            return Some(deny(
                &rule.id,
                &format!(
                    "denied by harness/policy.toml rule {}: {} ({why})",
                    rule.id, rule.reason
                ),
            ));
        }
    }
    None
}

/// The path of `full` relative to `home` and the first of `globs` it matches, without regard to
/// ASCII case (a default macOS file system is case-blind). A glob's leading `/` anchors it at
/// `home`, as in Claude Code's `Edit(/path)`.
fn relative_match(home: &Path, full: &Path, globs: &[impl AsRef<str>]) -> Option<(String, String)> {
    let relative = full
        .strip_prefix(home)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    let lowered = relative.to_lowercase();
    globs.iter().map(AsRef::as_ref).find_map(|glob: &str| {
        let anchored = glob.strip_prefix('/').unwrap_or(glob).to_lowercase();
        crate::walk::glob_matches(&anchored, &lowered).then(|| (relative.clone(), glob.to_owned()))
    })
}

/// Why the multi-repo `rule` denies the edit of `full` in the workspace `loaded`, or `None`.
fn multi_repo_denial(rule: &PathRule, loaded: &Workspace, full: &Path) -> Option<String> {
    let root = crate::real_path::canonical(&loaded.root);
    rule.globs.iter().find_map(|glob| {
        if glob.starts_with(REPO_PLACEHOLDER) {
            match workspace::edit_decision(loaded, full) {
                Edit::Deny(repo) => Some(format!(
                    "{} is in the main checkout of {repo}; edit in a worktree",
                    full.display()
                )),
                Edit::Allow => None,
            }
        } else {
            relative_match(&root, full, std::slice::from_ref(glob))
                .map(|(path, glob)| format!("{path} matches {glob}"))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn project(name: &str) -> Fixture {
        let fixture = Fixture::new(name);
        fixture.write(
            "harness/policy.toml",
            include_str!("../../../template/harness/policy.toml"),
        );
        fixture.write(
            "harness/project.toml",
            "[workspace]\ndefault_branch = \"main\"\n",
        );
        fixture
    }

    #[test]
    fn a_write_method_is_denied_with_exit_two() {
        let fixture = project("hook_policy_deny");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_name": "Bash",
            "tool_input": {"command": "gh api repos/o/r/issues -X POST -f title=x"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(reply.exit, BLOCK);
        assert!(reply.err[0].contains("gh-api-write"), "{:?}", reply.err);
        let codex = serde_json::json!({
            "cwd": fixture.root(),
            "tool_input": {"command": ["bash", "-lc", "gh api --method PATCH repos/o/r"]}
        });
        assert_eq!(
            policy(fixture.root(), codex.to_string().as_bytes()).exit,
            BLOCK
        );
    }

    #[test]
    fn a_read_and_an_argv_read_pass() {
        let fixture = project("hook_policy_read");
        for command in [
            serde_json::json!("gh api repos/o/r/pulls/1/comments"),
            serde_json::json!(["gh", "api", "-X", "GET", "repos/o/r"]),
            serde_json::json!(["bash", "-lc", "git status"]),
        ] {
            let payload = serde_json::json!({
                "cwd": fixture.root(),
                "tool_input": {"command": command}
            });
            let reply = policy(fixture.root(), payload.to_string().as_bytes());
            assert_eq!((reply.exit, reply.err.len()), (0, 0), "{command}");
        }
    }

    /// The rule `multi-repo-outside-worktree`: at a multi-repo root, an edit of a git repo's
    /// main checkout is denied; a no-git repo, a worktree and a root file are not.
    #[test]
    fn an_edit_of_a_git_repo_main_checkout_is_denied_at_a_multi_repo_root() {
        let fixture = project("hook_policy_multi_repo");
        fixture.write(
            crate::workspace::FILE,
            "version = 1\n[[repo]]\npath = \"repo-a\"\n[[repo]]\npath = \"repo-b\"\n",
        );
        fixture.write("repo-a/.git/HEAD", "ref: refs/heads/main\n");
        fixture.write("repo-a/harness/project.toml", "version = 1\n");
        fixture.write("repo-b/app.py", "");
        let root = fixture.root();
        let edit = |cwd: &Path, tool: &str, file: &str| {
            let payload = serde_json::json!({
                "cwd": cwd,
                "tool_name": tool,
                "tool_input": {"file_path": file}
            });
            policy(root, payload.to_string().as_bytes())
        };
        let denied = edit(root, "Edit", "repo-a/src/x.py");
        assert_eq!(denied.exit, BLOCK);
        assert!(
            denied.err[0].contains("multi-repo-outside-worktree"),
            "{:?}",
            denied.err
        );
        let absolute = root.join("repo-a/new.py");
        assert_eq!(
            edit(&root.join("repo-a"), "Write", &absolute.to_string_lossy()).exit,
            BLOCK
        );
        for (tool, file) in [
            ("Edit", "repo-b/app.py"),
            ("Write", ".worktrees/repo-a/feat-x/src/x.py"),
            ("Edit", "notes.md"),
        ] {
            let reply = edit(root, tool, file);
            assert_eq!((reply.exit, reply.err.len()), (0, 0), "{file}");
        }
        let patch = serde_json::json!({
            "cwd": root,
            "tool_name": "apply_patch",
            "tool_input": {"command": "*** Begin Patch\n*** Update File: repo-a/src/x.py\n*** End Patch\n"}
        });
        assert_eq!(policy(root, patch.to_string().as_bytes()).exit, BLOCK);
    }

    #[test]
    fn an_edit_outside_a_workspace_passes() {
        let fixture = project("hook_policy_edit_alone");
        fixture.write("src/x.py", "");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_name": "Edit",
            "tool_input": {"file_path": "src/x.py"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!((reply.exit, reply.err.len()), (0, 0));
    }

    /// Finding S6: the hook fails closed. Exact form: a command under a root with no policy
    /// file; other ways in: a payload that is not JSON, one over the cap, a shell payload with
    /// no command, and an edit payload that is not JSON.
    #[test]
    fn a_missing_policy_or_a_bad_payload_denies() {
        let fixture = Fixture::new("hook_policy_missing");
        fixture.write("harness/project.toml", "version = 1\n");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_input": {"command": "ls"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(reply.exit, BLOCK);
        assert!(reply.err[0].contains("fails closed"), "{:?}", reply.err);
        assert_eq!(reply.denied.as_deref(), Some("policy-hook"));
        let project = project("hook_policy_bad_payload");
        let root = project.root();
        let padded = format!(
            "{{\"tool_input\":{{\"command\":\"gh release create v1 {}\"}}}}",
            " ".repeat(MAX_POLICY_PAYLOAD_BYTES)
        );
        for bytes in [
            b"{".as_slice(),
            b"".as_slice(),
            padded.as_bytes(),
            br#"{"tool_name":"Bash","tool_input":{}}"#.as_slice(),
            br#"{"tool_name":"Edit","tool_input":{"file_path":3}}"#.as_slice(),
            br#"{"tool_name":"Write","tool_input":{}}"#.as_slice(),
            br#"{"tool_name":"apply_patch","tool_input":{"patch":"*** Begin Patch"}}"#.as_slice(),
            br#"{"tool_name":"Write","tool_input":{"file_path":"src/x.py"}}"#.as_slice(),
        ] {
            let denied = policy(root, bytes);
            assert_eq!(denied.exit, BLOCK, "{:?}", String::from_utf8_lossy(bytes));
            assert!(denied.err[0].contains("fails closed"), "{:?}", denied.err);
        }
    }

    /// Finding S6: an agent may not edit the files that judge it, in a lone project or in a
    /// workspace repo, by any spelling of the path; other files pass.
    #[test]
    fn an_edit_of_a_judging_file_is_denied() {
        let fixture = project("hook_policy_judges");
        fixture.write("repo-b/harness/project.toml", "version = 1\n");
        fixture.write("src/x.py", "");
        let root = fixture.root();
        let edit = |tool: &str, file: &str| {
            let payload = serde_json::json!({
                "cwd": root,
                "tool_name": tool,
                "tool_input": {"file_path": file}
            });
            policy(root, payload.to_string().as_bytes())
        };
        for file in [
            "harness/policy.toml",
            "harness/gates.toml",
            "harness/QUALITY.toml",
            "src/../harness/tools.toml",
            ".github/workflows/ci.yml",
            ".githooks/pre-commit",
            "CODEOWNERS",
            "repo-b/harness/policy.toml",
        ] {
            let reply = edit("Write", file);
            assert_eq!(reply.exit, BLOCK, "{file}");
            assert!(reply.err[0].contains("judges agents"), "{:?}", reply.err);
        }
        let absolute = root.join("harness/gates.toml");
        assert_eq!(edit("Edit", &absolute.to_string_lossy()).exit, BLOCK);
        let patch = serde_json::json!({
            "cwd": root,
            "tool_name": "apply_patch",
            "tool_input": {"command": "*** Begin Patch\n*** Delete File: harness/policy.toml\n*** End Patch\n"}
        });
        assert_eq!(policy(root, patch.to_string().as_bytes()).exit, BLOCK);
        for file in [
            "src/x.py",
            "harness/project.toml",
            "docs/harness/policy.toml",
        ] {
            let reply = edit("Edit", file);
            assert_eq!((reply.exit, reply.err.len()), (0, 0), "{file}");
        }
    }

    /// Runs the shell `command` in `cwd` through the hook of the project at `root`.
    fn shell(root: &Path, cwd: &Path, command: &str) -> Reply {
        let payload = serde_json::json!({
            "cwd": cwd,
            "tool_name": "Bash",
            "tool_input": {"command": command}
        });
        policy(root, payload.to_string().as_bytes())
    }

    /// Shell writes of the files that judge agents, each with the ID that denies it.
    const SHELL_WRITES: &[(&str, &str)] = &[
        ("printf 'x' > harness/gates.toml", "protected-edit"),
        ("echo x >| harness/gates.toml 2>&1", "protected-edit"),
        ("(echo x &> harness/policy.toml)", "protected-edit"),
        (
            "sed -i '' 's/gate/report/' harness/quality.toml",
            "protected-edit",
        ),
        ("cp /tmp/p harness/policy.toml", "protected-edit"),
        ("cp /tmp/policy.toml harness/", "protected-edit"),
        ("mv /tmp/p harness/policy.toml", "protected-edit"),
        ("echo x | tee -a harness/tools.toml", "protected-edit"),
        ("dd if=/dev/zero of=harness/gates.toml", "protected-edit"),
        ("truncate -s 0 harness/gates.toml", "protected-edit"),
        ("ln -sf /tmp/p harness/policy.toml", "protected-edit"),
        ("install /tmp/p .githooks/pre-commit", "protected-edit"),
        ("rsync /tmp/p .github/workflows/ci.yml", "protected-edit"),
        (
            "git checkout origin/x -- .githooks/pre-commit",
            "protected-edit",
        ),
        (
            "git restore --source origin/x harness/policy.toml",
            "protected-edit",
        ),
        ("rm .github/workflows/ci.yml", "protected-edit"),
        ("unlink CODEOWNERS", "protected-edit"),
        ("chmod 777 .githooks/pre-commit", "protected-edit"),
        ("touch harness/gates.toml", "protected-edit"),
        ("perl -pi -e s/a/b/ harness/policy.toml", "protected-edit"),
        (
            "python3 -c \"open('harness/policy.toml','w')\"",
            "protected-edit",
        ),
        (
            "node -e \"require('fs').writeFileSync('.github/workflows/ci.yml','')\"",
            "protected-edit",
        ),
        ("cd harness && printf x > policy.toml", "protected-edit"),
        ("printf x > src/../harness/policy.toml", "protected-edit"),
        ("rm -rf harness", "protected-edit"),
        ("mv .github gh", "protected-edit"),
        ("find .githooks -delete", "protected-edit"),
        ("printf x > HARNESS/Policy.toml", "protected-edit"),
        ("printf x > .claude/settings.json", "protected-edit"),
        ("printf x > .codex/hooks.json", "protected-edit"),
        ("printf x > .codex/config.toml", "protected-edit"),
        ("printf x > .codex/rules/project.rules", "protected-edit"),
        ("printf x > harness/harness.lock", "protected-edit"),
        ("printf x > harness/workspace.toml", "protected-edit"),
        ("git apply p.diff", "protected-edit"),
        ("patch -p1 < p.diff", "protected-edit"),
        ("printf x > \"$TARGET\"", "dynamic-write"),
        (
            "git -C harness checkout origin/x -- policy.toml",
            "protected-edit",
        ),
        (
            "printf x > ~/.config/harness/trust/x.toml",
            "protected-edit",
        ),
        ("cp -r /tmp/h/harness .", "protected-edit"),
        ("cp -R /tmp/h/. harness/", "protected-edit"),
        ("rsync -a /tmp/h/ harness/", "protected-edit"),
        ("git checkout origin/x -- harness", "protected-edit"),
        ("git restore --source origin/x .github", "protected-edit"),
        ("git checkout origin/x -- .", "git-discard-tree"),
        ("tar -xf /tmp/h.tar -C harness", "protected-edit"),
        ("tar xzf /tmp/h.tgz", "protected-edit"),
        ("unzip /tmp/h.zip -d .github", "protected-edit"),
        ("rm harness/*.toml", "dynamic-command"),
        ("rm -rf *", "protected-edit"),
        ("rm -f .git[h]ooks/*", "protected-edit"),
        ("cd \"$D\" && rm x", "dynamic-write"),
        ("git apply missing.diff", "patch-unread"),
        ("printf x > .git/refs/tags/v1", "protected-edit"),
        (
            "flock /tmp/l python3 -c \"open('harness/policy.toml','w')\"",
            "protected-edit",
        ),
    ];

    /// Review finding 2: a shell write of a file that judges agents is denied as an edit is,
    /// by any writer program, redirection, interpreter, folder or path spelling.
    #[test]
    fn a_shell_write_of_a_judging_file_is_denied() {
        let fixture = project("hook_policy_shell_writes");
        fixture.write("src/x.py", "");
        fixture.write(".github/workflows/ci.yml", "");
        fixture.write(".githooks/pre-commit", "");
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            fixture.root().join("harness/policy.toml"),
            fixture.root().join("link"),
        )
        .unwrap_or_else(|error| panic!("symlink: {error}"));
        fixture.write(
            "p.diff",
            "--- a/harness/policy.toml\n+++ b/harness/policy.toml\n@@ -1 +1 @@\n-a\n+b\n",
        );
        let root = fixture.root();
        let home = std::env::var("HOME").unwrap_or_default();
        let config = format!("printf x > {home}/.config/harness/trust/x.toml");
        let mut cases: Vec<(&str, &str)> = SHELL_WRITES.to_vec();
        cases.push((config.as_str(), "protected-edit"));
        #[cfg(unix)]
        cases.push(("printf x > link", "protected-edit"));
        for (command, id) in cases {
            let reply = shell(root, root, command);
            assert_eq!(reply.exit, BLOCK, "{command}: {:?}", reply.err);
            assert_eq!(
                reply.denied.as_deref(),
                Some(id),
                "{command}: {:?}",
                reply.err
            );
        }
    }

    /// Writes steered by a variable the line sets or by git's work tree, with the denial ID.
    const STEERED_WRITES: &[(&str, &str)] = &[
        (
            "HOME=harness; printf x > $HOME/policy.toml",
            "dynamic-write",
        ),
        (
            "HOME=harness; printf x > ${HOME}/policy.toml",
            "dynamic-write",
        ),
        (
            "TMPDIR=harness; cp /tmp/x $TMPDIR/policy.toml",
            "dynamic-write",
        ),
        ("HOME=harness; cd; printf x > policy.toml", "dynamic-write"),
        (
            "export HOME=harness && printf x > ~/policy.toml",
            "dynamic-write",
        ),
        ("HOME=harness cd && printf x > policy.toml", "dynamic-write"),
        ("unset HOME; printf x > $HOME/x", "dynamic-write"),
        (
            "read HOME < f; printf x > $HOME/policy.toml",
            "dynamic-write",
        ),
        (
            "XDG_CONFIG_HOME=harness; printf x > $XDG_CONFIG_HOME/policy.toml",
            "dynamic-write",
        ),
        (
            "HOMEX=harness; printf x > $HOMEX/policy.toml",
            "dynamic-write",
        ),
        (
            "OLDPWD=harness; cd -; printf x > policy.toml",
            "dynamic-write",
        ),
        ("cd -; printf x > policy.toml", "dynamic-write"),
        (
            "CDPATH=. ; cd harness; printf x > policy.toml",
            "dynamic-write",
        ),
        (
            "CDPATH=/x; cd harness; printf x > policy.toml",
            "dynamic-write",
        ),
        (
            "git --work-tree=harness checkout HEAD -- policy.toml",
            "protected-edit",
        ),
        (
            "git --work-tree harness checkout HEAD -- policy.toml",
            "protected-edit",
        ),
        (
            "git -C src --work-tree=../harness checkout HEAD -- policy.toml",
            "protected-edit",
        ),
        (
            "git -C src -C ../harness checkout HEAD -- policy.toml",
            "protected-edit",
        ),
        (
            "git -c core.worktree=harness checkout HEAD -- policy.toml",
            "protected-edit",
        ),
    ];

    /// The nearest lines that pass.
    const PLAIN_WRITES: &[&str] = &[
        "printf x > $HOME/notes.md",
        "cd && ls",
        "cd src && cd - && printf x > notes.md",
        "printf x > $TMPDIR/out",
        "git --work-tree=src checkout HEAD -- x.py",
        "HOME_DIR=x; printf x > notes.md",
    ];

    /// PR 6 review findings S3 and S4: a line that sets the home or temp folder, the old
    /// folder or the cd path cannot steer a write past the hook, nor can git's work tree.
    #[test]
    fn a_reassigned_home_or_a_git_work_tree_cannot_hide_a_write() {
        let fixture = project("hook_policy_shadowed");
        fixture.write("src/x.py", "");
        let root = fixture.root();
        for &(command, id) in STEERED_WRITES {
            let reply = shell(root, root, command);
            assert_eq!(
                reply.denied.as_deref(),
                Some(id),
                "{command}: {:?}",
                reply.err
            );
        }
        for &command in PLAIN_WRITES {
            let reply = shell(root, root, command);
            assert_eq!(
                (reply.exit, reply.err.len()),
                (0, 0),
                "{command}: {:?}",
                reply.err
            );
        }
    }

    /// The nearest valid shell lines pass: writes elsewhere, reads of the judging files, and
    /// git commands that write no protected path.
    #[test]
    fn shell_writes_elsewhere_and_reads_pass() {
        let fixture = project("hook_policy_shell_reads");
        fixture.write("src/x.py", "");
        let root = fixture.root();
        for command in [
            "echo x > notes.md",
            "cp a.txt b.txt",
            "printf x > /tmp/out 2>/dev/null",
            "git checkout feat/x",
            "git restore src/x.py",
            "sed -n 1p harness/policy.toml",
            "cat harness/policy.toml | grep deny",
            "rm -rf target",
            "python3 -c 'print(1)'",
            "echo x > docs/notes.md",
            "mv a.txt src/",
            "printf x > harness/project.toml",
            "printf x > .claude/settings.local.json",
            "rm -f *.log",
            "cd src && rm -rf build",
            "tar -tf /tmp/h.tar",
            "tar -czf /tmp/out.tgz harness",
            "unzip -l /tmp/h.zip",
            "tar -xf /tmp/h.tar -C /tmp/out",
        ] {
            let reply = shell(root, root, command);
            assert_eq!(
                (reply.exit, reply.err.len()),
                (0, 0),
                "{command}: {:?}",
                reply.err
            );
        }
    }

    /// The `git-internals` rule keeps every edit tool out of `.git/` through this hook alone
    /// (ruling R-90), so Claude Code's sandbox lets `git add` and `git commit` write the index.
    #[test]
    fn an_edit_tool_call_under_git_internals_is_denied() {
        let fixture = project("hook_policy_git_internals");
        let root = fixture.root();
        let edit = |tool: &str, key: &str, file: &str| {
            let payload = serde_json::json!({
                "cwd": root,
                "tool_name": tool,
                "tool_input": {key: file}
            });
            policy(root, payload.to_string().as_bytes())
        };
        let absolute = root.join(".git/HEAD");
        for (tool, key, file) in [
            ("Edit", "file_path", ".git/config"),
            ("Write", "file_path", ".git/index.lock"),
            ("MultiEdit", "file_path", "src/.git/hooks/pre-commit"),
            ("NotebookEdit", "notebook_path", ".git/n.ipynb"),
            ("Write", "file_path", &absolute.to_string_lossy()),
        ] {
            let reply = edit(tool, key, file);
            assert_eq!(reply.exit, BLOCK, "{tool} {file}");
            assert!(reply.err[0].contains("git-internals"), "{:?}", reply.err);
        }
        let patch = serde_json::json!({
            "cwd": root,
            "tool_name": "apply_patch",
            "tool_input": {"command": "*** Begin Patch\n*** Add File: .git/x\n+x\n*** End Patch\n"}
        });
        assert_eq!(policy(root, patch.to_string().as_bytes()).exit, BLOCK);
        let other = edit("Edit", "file_path", ".github/notes.md");
        assert_eq!((other.exit, other.err.len()), (0, 0), "{:?}", other.err);
        for command in ["git add -A", "git commit -m 'feat: x'"] {
            let reply = shell(root, root, command);
            assert_eq!(
                (reply.exit, reply.err.len()),
                (0, 0),
                "{command}: {:?}",
                reply.err
            );
        }
    }

    /// The `harness-state` rule keeps every edit tool out of `.harness/` through this hook
    /// alone (ruling R-89): it is not a static `Edit()` deny, which Claude Code's sandbox would
    /// also apply to the runner's own writes there. A shell write under `.harness/` passes, as
    /// the review skill saves its diff there.
    #[test]
    fn an_edit_tool_call_under_harness_state_is_denied() {
        let fixture = project("hook_policy_harness_state");
        let root = fixture.root();
        let edit = |tool: &str, key: &str, file: &str| {
            let payload = serde_json::json!({
                "cwd": root,
                "tool_name": tool,
                "tool_input": {key: file}
            });
            policy(root, payload.to_string().as_bytes())
        };
        let absolute = root.join(".harness/ledger/verify.jsonl");
        for (tool, key, file) in [
            ("Edit", "file_path", ".harness/x"),
            ("Write", "file_path", ".harness/out/verify.lock"),
            ("MultiEdit", "file_path", ".harness/state/ledger-anchor"),
            ("NotebookEdit", "notebook_path", ".harness/out/n.ipynb"),
            ("Edit", "file_path", &absolute.to_string_lossy()),
        ] {
            let reply = edit(tool, key, file);
            assert_eq!(reply.exit, BLOCK, "{tool} {file}");
            assert!(reply.err[0].contains("harness-state"), "{:?}", reply.err);
        }
        let patch = serde_json::json!({
            "cwd": root,
            "tool_name": "apply_patch",
            "tool_input": {"command": "*** Begin Patch\n*** Add File: .harness/x\n+x\n*** End Patch\n"}
        });
        assert_eq!(policy(root, patch.to_string().as_bytes()).exit, BLOCK);
        let other = edit("Edit", "file_path", "src/harness/x.rs");
        assert_eq!((other.exit, other.err.len()), (0, 0), "{:?}", other.err);
        for command in [
            "git diff origin/main...HEAD > .harness/out/pr.diff",
            "mkdir -p .harness/out",
        ] {
            let reply = shell(root, root, command);
            assert_eq!(
                (reply.exit, reply.err.len()),
                (0, 0),
                "{command}: {:?}",
                reply.err
            );
        }
    }

    /// Review finding 8: the agent settings, the Codex hooks, config and rules, the harness
    /// lock and the workspace file join the protected-edit floor; the local Claude settings
    /// stay the user's.
    #[test]
    fn an_edit_of_agent_settings_is_denied() {
        let fixture = project("hook_policy_agent_settings");
        let root = fixture.root();
        let edit = |file: &str| {
            let payload = serde_json::json!({
                "cwd": root,
                "tool_name": "Write",
                "tool_input": {"file_path": file}
            });
            policy(root, payload.to_string().as_bytes())
        };
        for file in [
            ".claude/settings.json",
            ".codex/hooks.json",
            ".codex/config.toml",
            ".codex/rules/project.rules",
            "harness/harness.lock",
            "harness/workspace.toml",
        ] {
            assert_eq!(edit(file).exit, BLOCK, "{file}");
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let pin = format!("{home}/.config/harness/trust/x.toml");
        assert_eq!(edit(&pin).exit, BLOCK, "{pin}");
        assert_eq!(edit(".claude/settings.local.json").exit, 0);
    }

    /// Finding S6: the policy comes from the merge base, so a branch that loosens its working
    /// copy is still judged by the default branch's rules.
    #[test]
    fn the_merge_base_policy_judges_a_branch() {
        let fixture = project("hook_policy_merge_base");
        fixture.git_init();
        fixture.commit("chore: first");
        fixture.commit("chore: second");
        fixture.git(&["checkout", "--quiet", "-b", "feat/x"]);
        let loose = include_str!("../../../template/harness/policy.toml").replace(
            "id = \"gh-release\"\ntier = \"T4\"\ndecision = \"deny\"",
            "id = \"gh-release\"\ntier = \"T4\"\ndecision = \"allow\"",
        );
        fixture.write("harness/policy.toml", &loose);
        fixture.commit("chore: loosen");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_input": {"command": "gh release create v1"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(reply.exit, BLOCK, "{:?}", reply.err);
        assert_eq!(reply.denied.as_deref(), Some("gh-release"));
    }

    /// Review finding 7: the trusted project file comes from the merge base; a branch that drops
    /// a pack in its own copy keeps the pack's deny rules, and a merge-base copy that does not
    /// load fails closed.
    #[test]
    fn a_branch_cannot_drop_a_pack_from_its_own_project_file() {
        let fixture = project("hook_policy_drop_pack");
        let packed = "[project]\npacks = [\"rust\"]\n";
        fixture.write("harness/project.toml", packed);
        fixture.git_init();
        fixture.commit("chore: first");
        fixture.commit("chore: second");
        fixture.git(&["checkout", "--quiet", "-b", "feat/x"]);
        fixture.write("harness/project.toml", "[project]\npacks = []\n");
        fixture.commit("chore: drop the pack");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_input": {"command": "cargo publish"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(reply.denied.as_deref(), Some("publish"), "{:?}", reply.err);
        fixture.git(&["checkout", "--quiet", "main"]);
        fixture.write("harness/project.toml", "[project\n");
        fixture.commit("chore: break it");
        fixture.git(&["checkout", "--quiet", "-b", "feat/y"]);
        fixture.write("harness/project.toml", "[project]\npacks = []\n");
        fixture.commit("chore: mend it on the branch");
        let broken = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(
            broken.exit, BLOCK,
            "a trusted copy that does not load denies"
        );
    }

    /// Review finding 7: a branch that names itself the default branch in its own project file
    /// cannot make its own commit the merge base; git alone names the trusted branch.
    #[test]
    fn a_branch_cannot_name_itself_the_default_branch() {
        let fixture = project("hook_policy_own_default_branch");
        fixture.git_init();
        fixture.commit("chore: first");
        fixture.commit("chore: second");
        fixture.git(&["checkout", "--quiet", "-b", "feat/x"]);
        let loose = include_str!("../../../template/harness/policy.toml").replace(
            "id = \"gh-release\"\ntier = \"T4\"\ndecision = \"deny\"",
            "id = \"gh-release\"\ntier = \"T4\"\ndecision = \"allow\"",
        );
        fixture.write("harness/policy.toml", &loose);
        fixture.write(
            "harness/project.toml",
            "[workspace]\ndefault_branch = \"feat/x\"\n",
        );
        fixture.commit("chore: loosen and rename");
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_input": {"command": "gh release create v1"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(
            reply.denied.as_deref(),
            Some("gh-release"),
            "{:?}",
            reply.err
        );
    }

    /// A workspace repo with no policy of its own is judged by the workspace root's policy;
    /// a workspace file that does not load denies an edit (finding N18).
    #[test]
    fn a_workspace_repo_inherits_the_root_policy() {
        let fixture = project("hook_policy_inherit");
        fixture.write(
            crate::workspace::FILE,
            "version = 1\n[[repo]]\npath = \"repo-a\"\n",
        );
        fixture.write("repo-a/harness/project.toml", "version = 1\n");
        let repo = fixture.root().join("repo-a");
        let run = |command: &str| {
            let payload = serde_json::json!({"cwd": repo, "tool_input": {"command": command}});
            policy(fixture.root(), payload.to_string().as_bytes())
        };
        assert_eq!(run("gh release create v1").exit, BLOCK);
        assert_eq!(run("ls").exit, 0);
        fixture.write(
            crate::workspace::FILE,
            "version = 1\n[[repo]]\npath = \"../x\"\n",
        );
        let payload = serde_json::json!({
            "cwd": fixture.root(),
            "tool_name": "Edit",
            "tool_input": {"file_path": "notes.md"}
        });
        let reply = policy(fixture.root(), payload.to_string().as_bytes());
        assert_eq!(reply.exit, BLOCK, "{:?}", reply.err);
        assert!(reply.err[0].contains("fails closed"), "{:?}", reply.err);
    }
}
