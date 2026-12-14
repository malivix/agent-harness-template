//! A new project reaches rows with no git setup (ruling R-16). With no `origin/HEAD`, a local
//! `verify fast` takes the default branch from `harness/project.toml`. On that branch, on a
//! work branch at the same commit, or before the first commit, the run is a first run against
//! an empty base: every step runs, and a step that needs a merge base reports `SKIP` with its
//! reason, never `PASS`.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use harness_runner::scaffold::source::own_repo;

    use std::path::Path;
    use std::process::Command;

    const PROJECT: &str = r#"version = 1
[workspace]
layout = "repo"
vcs = "git"
default_branch = "trunk"
"#;

    // The gates file names another default branch; the project file wins, so a work branch
    // finds its merge base with `trunk`.
    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "commits"
check = "commits"

[[fast]]
id = "check"
program = "sh"
args = ["-c", "test ! -f broken"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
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

    /// A git repository on branch `trunk` with no commit, holding a harness and a source file.
    fn project(name: &str) -> Scratch {
        let root = Scratch::new(&format!("harness-first-run-{name}-{}", std::process::id()));
        git(&root, &["init", "--quiet", "--initial-branch", "trunk"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(&root, "AGENTS.md", AGENTS);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        write(&root, "src/lib.txt", "one\n");
        root
    }

    fn commit(root: &Path, message: &str) {
        git(root, &["add", "--all"]);
        git(root, &["commit", "--quiet", "--message", message]);
    }

    #[test]
    fn staged_fault_survives_an_unstaged_deletion() {
        let root = project("staged-fault");
        commit(&root, "base");
        write(&root, "broken", "fault");
        git(&root, &["add", "broken"]);
        std::fs::remove_file(root.join("broken")).unwrap();
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(["verify", "fast", "--staged", "--step", "check"])
            .current_dir(&root)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("FAIL      check:"));
        assert!(String::from_utf8_lossy(&output.stdout).contains("private copy of the index"));
        assert!(!root.join("broken").exists());
        git(&root, &["cat-file", "-e", ":broken"]);
    }

    #[test]
    fn sync_can_fail_on_held_settings_without_writing_files() {
        let root = project("sync-held");
        write(
            &root,
            "harness/policy.toml",
            include_str!("../../template/harness/policy.toml"),
        );
        let sync = |args: &[&str], code| {
            let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .arg("sync")
                .args(args)
                .current_dir(&root)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(code), "{output:?}");
        };
        let strict = ["--check", "--fail-held"];
        sync(&[], 0);
        commit(&root, "base");
        git(&root, &["switch", "-q", "-c", "trial"]);
        sync(&strict, 0);
        write(
            &root,
            "harness/project.toml",
            &format!("{PROJECT}\n[ci]\nsetup = [\"echo trial\"]\n"),
        );
        commit(&root, "change setup");
        sync(&["--check"], 0);
        sync(&strict, 1);
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        sync(&strict, 1);
        sync(&["--fail-held"], 2);
        git(&root, &["diff", "--exit-code"]);
        sync(&[], 0);
        sync(&strict, 0);
    }

    /// A `(label, id, detail)` row of `gate.json`.
    type GateRow = (String, String, String);

    /// The exit code, the printed text, and the rows of `gate.json`.
    fn verify(root: &Path) -> (Option<i32>, String, Vec<GateRow>) {
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(["verify", "fast"])
            .current_dir(root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let Ok(runs) = std::fs::read_dir(root.join(".artifacts/verify")) else {
            return (output.status.code(), text, Vec::new());
        };
        let run = runs.map(|entry| entry.unwrap().path()).max().unwrap();
        let record: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(run.join("gate.json")).unwrap()).unwrap();
        let rows = record["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|line| {
                let line = line.as_str()?;
                let (label, rest) = line.split_once(' ')?;
                let (id, detail) = rest.trim_start().split_once(": ")?;
                Some((label.to_owned(), id.to_owned(), detail.to_owned()))
            })
            .collect();
        (output.status.code(), text, rows)
    }

    fn label_of<'a>(rows: &'a [GateRow], id: &str) -> Option<&'a str> {
        rows.iter()
            .find(|(_, step, _)| step == id)
            .map(|(label, _, _)| label.as_str())
    }

    fn assert_first_run(root: &Path) {
        let (code, text, rows) = verify(root);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("first run"), "{text}");
        assert_eq!(label_of(&rows, "check"), Some("PASS"), "{rows:?}");
        assert_eq!(label_of(&rows, "agents-md"), Some("PASS"), "{rows:?}");
        // `commits` reads the merge base: a first run skips it with a reason.
        let commits = rows.iter().find(|(_, step, _)| step == "commits");
        let (label, _, detail) = commits.expect("a commits row");
        assert_eq!(label, "SKIP", "{rows:?}");
        assert!(detail.contains("merge base"), "{detail}");
    }

    #[test]
    fn a_finished_project_leaves_no_files_and_keeps_its_peer() {
        let peer = project("repeat");
        write(&peer, "marker", "live");
        let finished = {
            let root = project("repeat");
            assert_eq!(peer.file_name(), root.file_name());
            root.parent().unwrap().to_path_buf()
        };
        assert!(!finished.try_exists().unwrap());
        assert_eq!(
            std::fs::read_to_string(peer.join("marker")).unwrap(),
            "live"
        );
    }

    #[test]
    fn occupied_names_stop_allocation_without_removing_files() {
        use std::sync::atomic::AtomicUsize;
        let root = Scratch::new("occupied");
        let next = AtomicUsize::new(0);
        let names = (0..100)
            .map(|id| root.join(format!("case-{}-{id}", std::process::id())))
            .collect::<Vec<_>>();
        for path in &names {
            std::fs::write(path, "keep").unwrap();
        }
        let error = super::support::reserve(&root, &next).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        for path in &names {
            assert_eq!(std::fs::read(path).unwrap(), b"keep");
        }
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 100);
    }

    #[test]
    fn before_the_first_commit() {
        let root = project("unborn");
        assert_first_run(&root);
    }

    #[test]
    fn on_the_default_branch() {
        let root = project("default");
        commit(&root, "chore: start the project");
        assert_first_run(&root);
    }

    #[test]
    fn on_a_work_branch_at_the_default_tip() {
        let root = project("work");
        commit(&root, "chore: start the project");
        git(&root, &["switch", "--quiet", "--create", "feat/x"]);
        assert_first_run(&root);
    }

    /// Once the work branch has its own commit, it has a merge base with the project file's
    /// default branch, and the run is an ordinary one: `commits` runs.
    #[test]
    fn a_work_branch_with_a_commit_has_a_merge_base() {
        let root = project("based");
        commit(&root, "chore: start the project");
        git(&root, &["switch", "--quiet", "--create", "feat/x"]);
        write(&root, "src/lib.txt", "two\n");
        commit(&root, "feat: change the source");
        let (code, text, rows) = verify(&root);
        assert!(!text.contains("first run"), "{text}");
        assert_eq!(label_of(&rows, "commits"), Some("PASS"), "{text} {rows:?}");
        assert_eq!(code, Some(0), "{text}");
    }

    /// A failing step still fails on a first run: the empty base hides nothing.
    #[test]
    fn a_first_run_still_fails_a_broken_step() {
        let root = project("broken");
        write(&root, "broken", "x\n");
        commit(&root, "chore: start the project");
        let (code, text, rows) = verify(&root);
        assert_eq!(code, Some(1), "{text}");
        assert_eq!(label_of(&rows, "check"), Some("FAIL"), "{rows:?}");
    }
}
