//! Acceptance of stages S5 and S6 on `fixtures/multi-repo` (design D-4, D-7): a workspace root
//! with no git, `repo-a` (git, with a bare `origin`) and `repo-b` (no git). It needs `python3`
//! and `git`.
//!
//! One test walks the whole story, because each step reads what the one before wrote:
//! one report with a section per repo; `workon` refuses the no-git repo and makes a worktree
//! of the git repo; a failing commit in that worktree is a `FAIL` attributed to
//! `repo-a@fix/subtract`; the ledger holds the failures.

#[cfg(test)]
mod support;

#[cfg(test)]
#[path = "support/toolchain.rs"]
mod toolchain;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    const NULL_DEVICE: &str = "/dev/null";

    /// Clears the env of `command` and refills what git, python and the runner need.
    fn isolate(command: &mut Command, home: &Path) {
        command.env_clear();
        command.envs(std::env::var_os("PATH").map(|value| ("PATH", value)));
        command
            .env("HOME", home)
            .env("LANG", "C")
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .env("HARNESS_SESSION", "accept-1");
        super::toolchain::share(command);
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
    fn setup() -> (Scratch, PathBuf) {
        let python = Command::new("python3").arg("--version").output();
        assert!(
            python.is_ok_and(|out| out.status.success()),
            "multi_repo: python3 is not on PATH; install it to run this test"
        );
        let base = Scratch::new(&format!("harness-multi-repo-{}", std::process::id()));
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
    fn workspace_story_from_report_to_ledger() {
        let (home, root) = setup();
        first_report_has_a_section_per_repo(&home, &root);
        the_command_for_the_rest_names_its_repo(&home, &root);
        a_step_that_waits_for_ci_is_named_after_a_full_run(&home, &root);
        a_step_without_a_result_gives_no_pass(&home, &root);
        let tree = workon_makes_a_worktree_of_the_git_repo_only(&home, &root);
        a_failing_commit_fails_its_worktree_twice(&home, &root, &tree);
        ledger_holds_both_failures(&root);
    }

    fn first_report_has_a_section_per_repo(home: &Path, root: &Path) {
        let (listed, preview) = harness(home, root, &["verify", "--list"]);
        assert_eq!(listed.status.code(), Some(0), "{preview}");
        for name in ["repo-a", "repo-b"] {
            assert!(preview.contains(&format!("== repo {name} ==")), "{preview}");
            assert!(!root.join(name).join(".artifacts/verify").exists());
        }
        assert!(preview.contains("compile  Run python3"), "{preview}");
        let (first, first_text) = harness(home, root, &["verify", "fast"]);
        assert_eq!(first.status.code(), Some(0), "{first_text}");
        assert!(
            first_text.contains("note: did not run: repo-a (no change in these repos)\n"),
            "{first_text}"
        );
        assert!(first_text.contains("== repo repo-b =="), "{first_text}");
        assert!(
            first_text.ends_with("\nverify passed: 1 of 2 repos ran\n"),
            "{first_text}"
        );
    }

    /// The other repo has no such step, so the command fails at the workspace root.
    fn the_command_for_the_rest_names_its_repo(home: &Path, root: &Path) {
        let gates = root.join("repo-b/harness/gates.toml");
        let old = std::fs::read_to_string(&gates).unwrap();
        let heavy = "\n[[full]]\nid = \"heavy\"\nprogram = \"true\"\nparser = \"exit-code\"\n\
                     measure = \"QM-01\"\ntimeout_s = 30\n";
        std::fs::write(&gates, format!("{old}{heavy}")).unwrap();
        let (_, text) = harness(home, root, &["verify"]);
        let line = text.lines().find(|line| line.contains("no CI runs these"));
        let line = line.unwrap_or_default();
        assert!(line.contains(" heavy` (in "), "{text}");
        assert!(line.ends_with("/repo-b)"), "{text}");
        // The first run moved the snapshot of the fast tier. The step still did not run.
        let (_, again) = harness(home, root, &["verify"]);
        assert!(again.contains(" heavy` (in "), "{again}");
        std::fs::write(&gates, old).unwrap();
        let (_, idle) = harness(home, root, &["verify", "nosuch", "--repo", "repo-a"]);
        assert!(idle.contains("no such check: `nosuch`"), "{idle}");
    }

    /// `verify full` moves the snapshot and leaves the step to a CI that this repo does not have.
    fn a_step_that_waits_for_ci_is_named_after_a_full_run(home: &Path, root: &Path) {
        let gates = root.join("repo-b/harness/gates.toml");
        let old = std::fs::read_to_string(&gates).unwrap();
        let audit = "\n[[fast]]\nid = \"audit\"\nprogram = \"true\"\nparser = \"exit-code\"\n\
                     measure = \"QM-01\"\ntimeout_s = 30\ndefer_to_ci = true\n";
        std::fs::write(&gates, format!("{old}{audit}")).unwrap();
        for args in [&["verify"][..], &["verify", "full"], &["verify"]] {
            let (done, text) = harness(home, root, args);
            assert_eq!(done.status.code(), Some(0), "{text}");
            let named = text.contains(" audit` (in ");
            assert_eq!(named, args.len() == 1, "{args:?}: {text}");
        }
        std::fs::write(&gates, &old).unwrap();
        // With no such step, a full run leaves nothing open.
        for args in [&["verify"][..], &["verify", "full"]] {
            harness(home, root, args);
        }
        let (_, idle) = harness(home, root, &["verify"]);
        assert!(
            idle.contains("did not run: ") && idle.contains("repo-b"),
            "{idle}"
        );
    }

    fn a_step_without_a_result_gives_no_pass(home: &Path, root: &Path) {
        let gates = root.join("repo-b/harness/gates.toml");
        let old = std::fs::read_to_string(&gates).unwrap();
        let broken = old.replacen("program = \"python3\"", "program = \"no-such-tool\"", 1);
        std::fs::write(&gates, broken).unwrap();
        let step = ["verify", "compile", "--repo", "repo-b", "--report-only"];
        let (done, text) = harness(home, root, &step);
        assert_eq!(done.status.code(), Some(0), "{text}");
        assert!(
            text.contains("verify failed: repo-b") && text.contains("1 of 1 repo ran"),
            "{text}"
        );
        std::fs::write(&gates, old).unwrap();
        let (_, ran) = harness(home, root, &step);
        assert!(ran.ends_with("\nverify passed: 1 of 1 repo ran\n"), "{ran}");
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
                red_text.contains("== repo repo-a@fix/subtract ==\nerror[unit]: "),
                "{red_text}"
            );
            assert!(
                red_text.contains("\nerror: verify failed: repo-a@fix/subtract"),
                "{red_text}"
            );
        }
    }

    fn ledger_holds_both_failures(root: &Path) {
        let ledger = std::fs::read_to_string(root.join(".harness/ledger/verify.jsonl")).unwrap();
        assert_eq!(
            ledger.matches("\"class\":\"test-fail\"").count(),
            2,
            "{ledger}"
        );
        assert!(ledger.contains("\"repo\":\"repo-a\""), "{ledger}");
        assert!(ledger.contains("\"session\":\"accept-1\""), "{ledger}");
    }
}
