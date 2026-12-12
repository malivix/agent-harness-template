//! Protect the judges in a project that installs the runner (design D-7 item 5, ruling R-28).
//! The project has `[harness] crate_dir = ""`, so there is no harness crate to build at the
//! merge base. A branch that deletes the `commits` row of its gates file, makes it a report or
//! demotes its quality row is still judged by the default branch's copy: `commits` runs in its
//! default form and fails a bad commit header.

#[cfg(test)]
mod tests {
    use harness_runner::scaffold::source::own_repo;

    use std::path::{Path, PathBuf};
    use std::process::Command;

    const PROJECT: &str = r#"version = 1
[workspace]
layout = "repo"
vcs = "git"
default_branch = "trunk"

[harness]
crate = ""
crate_dir = ""
"#;

    const COMMITS: &str = "\n[[fast]]\nid = \"commits\"\ncheck = \"commits\"\n";

    const GATES: &str = r#"version = 1
[repo]
default_branch = "trunk"

[[fast]]
id = "check"
program = "sh"
args = ["-c", "true"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
"#;

    const QUALITY_COMMITS: &str = r#"
[[row]]
qm = "QM-91"
step = "commits"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "git harness"
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "check"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"

[[row]]
qm = "QM-96"
step = "agents-md"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "100 lines"
direction = "down"
tool = "harness"

[[row]]
qm = "QM-82"
step = "links"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0 broken links"
direction = "down"
tool = "harness"
"#;

    const AGENTS: &str = "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n\
                          ## Commands\n\n- `harness verify fast`\n\n## Where things live\n\n\
                          - Code in src.\n\n## How to work\n\n1. Test first.\n\n\
                          ## Done means\n\nNo FAIL row.\n";

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) {
        let status = own_repo(&mut Command::new("git"))
            .args(args)
            .current_dir(root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.test")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.test")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    /// A project whose default branch `trunk` gates `commits`, and a work branch `feat/x`.
    fn project(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-judges-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "--quiet", "--initial-branch", "trunk"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", &format!("{GATES}{COMMITS}"));
        write(
            &root,
            "harness/quality.toml",
            &format!("{QUALITY}{QUALITY_COMMITS}"),
        );
        write(&root, "AGENTS.md", AGENTS);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        write(&root, "src/lib.txt", "one\n");
        commit(&root, "chore: start the project");
        git(&root, &["switch", "--quiet", "--create", "feat/x"]);
        root
    }

    fn commit(root: &Path, message: &str) {
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "--message", message]);
    }

    fn verify(root: &Path) -> (Option<i32>, String) {
        verify_with(root, &["verify", "fast"], &[])
    }

    /// The run of `args` with the variables `vars`, outside any CI by default.
    fn verify_with(root: &Path, args: &[&str], vars: &[(&str, &str)]) -> (Option<i32>, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        own_repo(&mut command)
            .args(args)
            .current_dir(root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .env_remove("GITHUB_REF")
            .env_remove("GITHUB_REPOSITORY");
        for (name, value) in vars {
            command.env(name, value);
        }
        let output = command.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        (output.status.code(), text)
    }

    /// True when a `FAIL` row names the step `id`.
    fn fails(text: &str, id: &str) -> bool {
        text.lines()
            .any(|line| line.starts_with("FAIL") && line.contains(&format!(" {id}")))
    }

    /// The branch's edit of its own harness files, then a commit with a bad header.
    fn judged(name: &str, gates: &str, quality: &str) {
        let root = project(name);
        write(&root, "harness/gates.toml", gates);
        write(&root, "harness/quality.toml", quality);
        write(&root, "src/lib.txt", "two\n");
        commit(
            &root,
            "a header with no type\n\nThe branch weakens its own judge.\n\n\
             Harness-change: harness/gates.toml",
        );
        let (code, text) = verify(&root);
        assert_eq!(code, Some(1), "{text}");
        assert!(fails(&text, "commits"), "{text}");
        assert!(!text.contains("no Harness-change"), "{text}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_branch_that_deletes_the_commits_row_is_still_judged_by_it() {
        judged("deleted", GATES, QUALITY);
    }

    /// The CI pull request run of an installed runner builds nothing at the merge base: it
    /// names the installed engine and still runs `commits` in its default form.
    #[test]
    fn a_ci_pull_request_run_is_judged_by_the_default_copy() {
        let root = project("ci");
        write(&root, "harness/gates.toml", GATES);
        write(&root, "src/lib.txt", "two\n");
        commit(
            &root,
            "a header with no type\n\nThe branch weakens its own judge.\n\n\
             Harness-change: harness/gates.toml",
        );
        let (code, text) = verify_with(
            &root,
            &["verify", "fast", "--ci"],
            &[
                ("GITHUB_EVENT_NAME", "pull_request"),
                ("GITHUB_BASE_REF", "trunk"),
            ],
        );
        assert!(text.contains("installed runner"), "{text}");
        assert!(!text.contains("merge-base build"), "{text}");
        assert!(fails(&text, "commits"), "{text}");
        assert_eq!(code, Some(1), "{text}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_branch_that_makes_commits_a_report_is_still_judged_by_it() {
        let weak = COMMITS.replace(
            "check = \"commits\"",
            "check = \"commits\"\nreport_only = true",
        );
        let demoted = QUALITY_COMMITS.replace("stage = \"gate\"", "stage = \"report\"");
        judged(
            "report",
            &format!("{GATES}{weak}"),
            &format!("{QUALITY}{demoted}"),
        );
    }

    /// The default copy itself still passes a good header: the check is no blanket failure.
    #[test]
    fn a_good_header_passes() {
        let root = project("good");
        write(&root, "src/lib.txt", "two\n");
        commit(&root, "feat: change the source");
        let (code, text) = verify(&root);
        assert!(!fails(&text, "commits"), "{text}");
        assert_eq!(code, Some(0), "{text}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
