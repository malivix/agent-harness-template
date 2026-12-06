//! The policy hook as an agent runs it: the `harness hook policy` process reads a `PreToolUse`
//! payload on stdin and blocks a denied call with exit 2 (PR 6 review finding T1). Claude Code
//! blocks a call only on exit 2, so a crash or an abort of the process lets the call run.

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// A project with the template policy and no git checkout, under the test temp folder.
    fn project(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-hook-cli-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(root.join("harness")).unwrap();
        std::fs::write(
            root.join("harness/policy.toml"),
            include_str!("../../template/harness/policy.toml"),
        )
        .unwrap();
        std::fs::write(
            root.join("harness/project.toml"),
            "[workspace]\ndefault_branch = \"main\"\n",
        )
        .unwrap();
        root
    }

    /// Runs `harness hook policy` in `root` on the shell command `command`: the exit code
    /// (`None` when a signal ended the process), stderr, and how long it took.
    fn hook(root: &Path, command: &str) -> (Option<i32>, String, Duration) {
        let payload = serde_json::json!({
            "cwd": root,
            "tool_name": "Bash",
            "tool_input": {"command": command}
        })
        .to_string();
        let start = Instant::now();
        let mut child = Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["hook", "policy"])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
            start.elapsed(),
        )
    }

    #[test]
    fn a_denied_command_exits_two_and_an_allowed_one_zero() {
        let root = project("deny");
        let (code, err, _) = hook(&root, "gh release create v1");
        assert_eq!(code, Some(2), "{err}");
        assert!(err.contains("gh-release"), "{err}");
        let (allowed, quiet, _) = hook(&root, "git status");
        assert_eq!((allowed, quiet.as_str()), (Some(0), ""));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// PR 6 review finding B1: a line nested 100,000 deep, or one whose wrappers or runners
    /// fan out, exits 2, quickly, on the binary's own stack; it does not abort or hang.
    #[test]
    fn a_deeply_nested_line_exits_two_not_aborts() {
        let root = project("deep");
        let depth = 100_000;
        for line in [
            format!(
                "gh release create v1; echo {}x{}",
                "${a:-".repeat(depth),
                "}".repeat(depth)
            ),
            format!("echo {}x{}", "\"$(".repeat(depth), ")\"".repeat(depth)),
            format!("{}ls", "script x ".repeat(depth)),
            format!("{}gh release create v1", "tmux ".repeat(60)),
            format!("{}gh release create v1", "env ".repeat(65_000)),
        ] {
            let (code, err, took) = hook(&root, &line);
            assert_eq!(code, Some(2), "{err}");
            assert!(took < Duration::from_secs(10), "{took:?}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
