//! Acceptance of stages S5 and S6 on `fixtures/multi-repo` (design D-4, D-7): a workspace root
//! with no git, `repo-a` (git, with a bare `origin`) and `repo-b` (no git). It needs `python3`
//! and `git`.
//!
//! One test walks the whole story, because each step reads what the one before wrote:
//! one report with a section per repo; `workon` refuses the no-git repo and makes a worktree
//! of the git repo; a failing commit in that worktree is a `FAIL` attributed to
//! `repo-a@fix/subtract`; the ledger holds the failures and its chain verifies; `improve`
//! proposes a reproduction after two failures on one commit; `owner-queue ask` prints one
//! question.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    #[cfg(not(windows))]
    const NULL_DEVICE: &str = "/dev/null";
    #[cfg(windows)]
    const NULL_DEVICE: &str = "NUL";

    /// Clears the env of `command` and refills what git, python and the runner need.
    fn isolate(command: &mut Command, home: &Path) {
        command.env_clear();
        for name in ["PATH", "SYSTEMROOT"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            .env("HOME", home)
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .env("HARNESS_SESSION", "accept-1");
    }

    fn git(home: &Path, dir: &Path, args: &[&str]) {
        let mut command = Command::new("git");
        isolate(&mut command, home);
        let output = command.current_dir(dir).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn harness(home: &Path, dir: &Path, args: &[&str]) -> (Output, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        isolate(&mut command, home);
        let output = command
            .current_dir(dir)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        (output, text)
    }

    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            if [
                ".harness",
                ".artifacts",
                "__pycache__",
                ".worktrees",
                ".git",
            ]
            .iter()
            .any(|skip| name == *skip)
            {
                continue;
            }
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &to.join(&name));
            } else {
                std::fs::copy(entry.path(), to.join(&name)).unwrap();
            }
        }
    }

    /// A copy of the fixture with repo-a under git and a bare origin. Returns (home, root).
    fn setup() -> (PathBuf, PathBuf) {
        let python = Command::new("python3").arg("--version").output();
        assert!(
            python.is_ok_and(|out| out.status.success()),
            "multi_repo: python3 is not on PATH; install it to run this test"
        );
        let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-multi-repo-{}", std::process::id()));
        if base.exists() {
            std::fs::remove_dir_all(&base).unwrap();
        }
        let root = base.join("ws");
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/multi-repo"),
            &root,
        );
        let repo = root.join("repo-a");
        let origin = base.join("origin-a.git");
        let origin_text = origin.to_string_lossy().into_owned();
        git(&base, &repo, &["init", "-q", "-b", "main", "--template="]);
        git(&base, &repo, &["add", "-A"]);
        git(
            &base,
            &repo,
            &["commit", "-q", "--no-verify", "-m", "chore: start repo-a"],
        );
        git(&base, &repo, &["clone", "-q", "--bare", ".", &origin_text]);
        git(&base, &repo, &["remote", "add", "origin", &origin_text]);
        git(&base, &repo, &["fetch", "-q", "origin"]);
        git(&base, &repo, &["remote", "set-head", "origin", "main"]);
        (base, root)
    }

    const BROKEN: &str = "def add(left, right):\n    return left - right\n";

    #[test]
    fn workspace_story_from_report_to_proposal() {
        let (home, root) = setup();
        first_report_has_a_section_per_repo(&home, &root);
        let tree = workon_makes_a_worktree_of_the_git_repo_only(&home, &root);
        a_failing_commit_fails_its_worktree_twice(&home, &root, &tree);
        ledger_holds_and_improve_proposes(&home, &root);
        owner_gets_one_question(&home, &root);
    }

    fn first_report_has_a_section_per_repo(home: &Path, root: &Path) {
        let (first, first_text) = harness(home, root, &["verify", "fast"]);
        assert_eq!(first.status.code(), Some(0), "{first_text}");
        assert!(
            first_text.contains("== repo repo-a ==\nSKIP  repo-a (unchanged)"),
            "{first_text}"
        );
        assert!(first_text.contains("== repo repo-b =="), "{first_text}");
        assert!(first_text.contains("advisory: no VCS"), "{first_text}");
        assert!(
            first_text.ends_with("workspace: PASS; 1 of 2 repos ran\n"),
            "{first_text}"
        );
    }

    fn workon_makes_a_worktree_of_the_git_repo_only(home: &Path, root: &Path) -> PathBuf {
        let (refused, refused_text) = harness(home, root, &["workon", "repo-b", "fix/x"]);
        assert_eq!(refused.status.code(), Some(1), "{refused_text}");
        assert!(refused_text.contains("repo-b has no git"), "{refused_text}");
        let (made, made_text) = harness(home, root, &["workon", "repo-a", "fix/subtract"]);
        assert_eq!(made.status.code(), Some(0), "{made_text}");
        let tree = root.join(".worktrees/repo-a/fix-subtract");
        assert!(tree.join("src/calc.py").is_file(), "{made_text}");
        let (denied, _) = harness(
            home,
            root,
            &["workspace", "check-edit", "repo-a/src/calc.py"],
        );
        assert_eq!(denied.status.code(), Some(1));
        tree
    }

    fn a_failing_commit_fails_its_worktree_twice(home: &Path, root: &Path, tree: &Path) {
        std::fs::write(tree.join("src/calc.py"), BROKEN).unwrap();
        git(
            home,
            tree,
            &["commit", "-q", "--no-verify", "-am", "fix(calc): probe"],
        );
        for _ in 0..2 {
            let (red, red_text) = harness(home, root, &["verify", "fast"]);
            assert_eq!(red.status.code(), Some(1), "{red_text}");
            assert!(
                red_text.contains("== repo repo-a@fix/subtract ==\nFAIL      unit"),
                "{red_text}"
            );
            assert!(
                red_text.contains("failed: repo-a@fix/subtract"),
                "{red_text}"
            );
        }
    }

    fn ledger_holds_and_improve_proposes(home: &Path, root: &Path) {
        let (chain, chain_text) = harness(home, root, &["ledger", "verify"]);
        assert_eq!(chain.status.code(), Some(0), "{chain_text}");
        let ledger = std::fs::read_to_string(root.join(".harness/ledger/verify.jsonl")).unwrap();
        assert_eq!(
            ledger.matches("\"class\":\"test-fail\"").count(),
            2,
            "{ledger}"
        );
        assert!(ledger.contains("\"repo\":\"repo-a\""), "{ledger}");
        assert!(ledger.contains("\"session\":\"accept-1\""), "{ledger}");

        let (improve, improve_text) = harness(home, root, &["improve"]);
        assert_eq!(improve.status.code(), Some(0), "{improve_text}");
        assert!(
            improve_text.contains("1 proposals written"),
            "{improve_text}"
        );
        let proposals: Vec<PathBuf> = std::fs::read_dir(root.join("docs/harness/proposals"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(proposals.len(), 1);
        let proposal = std::fs::read_to_string(&proposals[0]).unwrap();
        assert!(proposal.contains("Rule: QM-38"), "{proposal}");
        assert!(proposal.contains("## Prediction"), "{proposal}");
        assert!(proposal.contains("Ladder: reproduce"), "{proposal}");
        assert!(proposal.contains("one commit"), "{proposal}");
        assert!(
            !proposal.contains("Write `QM-38` down as a rule"),
            "{proposal}"
        );
    }

    fn owner_gets_one_question(home: &Path, root: &Path) {
        for item in ["make QM-38 a gate", "raise a timeout"] {
            let args = [
                "owner-queue",
                "add",
                "--item",
                item,
                "--why",
                "w",
                "--proposed",
                "p",
            ];
            assert_eq!(harness(home, root, &args).0.status.code(), Some(0));
        }
        let (ask, ask_text) = harness(home, root, &["owner-queue", "ask"]);
        assert_eq!(ask.status.code(), Some(0), "{ask_text}");
        assert_eq!(ask_text.matches('?').count(), 1, "{ask_text}");
        assert!(
            ask_text.contains("- OQ-001: make QM-38 a gate"),
            "{ask_text}"
        );
        assert!(ask_text.contains("- OQ-002: raise a timeout"), "{ask_text}");
    }
}
