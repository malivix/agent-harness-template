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
        assert!(String::from_utf8_lossy(&output.stdout).contains("error[check]: "));
        assert!(String::from_utf8_lossy(&output.stdout).contains("private copy of the index"));
        assert!(!root.join("broken").exists());
        git(&root, &["cat-file", "-e", ":broken"]);
    }

    fn sync_project(name: &str) -> Scratch {
        let root = project(name);
        write(
            &root,
            "harness/policy.toml",
            include_str!("../../template/harness/policy.toml"),
        );
        root
    }

    fn assert_sync(root: &Path, args: &[&str], code: i32) {
        let output = workflow_sync(root, args);
        assert_eq!(output.status.code(), Some(code), "{output:?}");
    }

    fn workflow_sync(root: &Path, args: &[&str]) -> std::process::Output {
        own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .arg("sync")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap()
    }

    #[test]
    fn only_the_required_job_can_use_the_result_worker() {
        let root = sync_project("sync-result-worker");
        let project_file = "harness/project.toml";
        let initial = format!(
            "{PROJECT}\n[forge]\nkind='github'\nci_runner=['self-hosted','linux','build']\nrequired_job='check'\n"
        );
        write(&root, project_file, &initial);
        let read = |file: &str| {
            std::fs::read_to_string(root.join(".github/workflows").join(file)).unwrap()
        };
        assert_sync(&root, &[], 0);
        let original = read("ci.yml");
        let scheduled = read("scheduled.yml");
        let (build, result) = original.split_once("\n  check:\n").unwrap();
        let labels = "runs-on: [self-hosted, linux, build]";
        assert!(build.matches(labels).count() >= 2 && scheduled.contains(labels));
        assert!(result.contains(labels) && result.contains("needs: [fast, full]"));
        assert!(result.contains("test \"$RESULTS\" = \"success success\""));
        commit(&root, "original worker pool");
        git(&root, &["switch", "-q", "-c", "trial"]);
        let edited =
            format!("{initial}required_runner=['self-hosted', 'linux', \"team's results\"]\n");
        write(&root, project_file, &edited);
        commit(&root, "route the result job");
        let strict = ["--check", "--fail-held"];
        assert_sync(&root, &strict, 1);
        assert_sync(&root, &[], 0);
        assert_eq!(read("ci.yml"), original);
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        assert_sync(&root, &strict, 1);
        assert_sync(&root, &[], 0);
        assert_sync(&root, &strict, 0);
        let expected = result.replace(
            labels,
            "runs-on: ['self-hosted', 'linux', 'team''s results']",
        );
        assert_eq!(read("ci.yml"), format!("{build}\n  check:\n{expected}"));
        assert_eq!(read("scheduled.yml"), scheduled);
        commit(&root, "apply the label");
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        write(&root, project_file, &initial);
        commit(&root, "return to the shared pool");
        assert_sync(&root, &strict, 1);
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        assert_sync(&root, &[], 0);
        assert_sync(&root, &strict, 0);
        assert_eq!(read("ci.yml"), original);
    }

    #[test]
    fn sync_refuses_invalid_result_worker_labels_before_writing() {
        let root = sync_project("sync-invalid-result-worker");
        let file = root.join(".github/workflows/ci.yml");
        for labels in [
            "[]",
            "['']",
            "['self-hosted', '   ']",
            "['linux', ' other']",
            "['${{ github.ref }}']",
            "['pool-${{ vars.TEAM }}']",
            r#"["worker\nnext"]"#,
            r#"["worker\u2028next"]"#,
        ] {
            write(
                &root,
                "harness/project.toml",
                &format!("{PROJECT}\n[forge]\nrequired_runner={labels}\n"),
            );
            let out = workflow_sync(&root, &[]);
            assert_eq!(out.status.code(), Some(3), "accepted labels {labels}");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("required_runner"),
                "{out:?}"
            );
            assert!(!file.exists(), "wrote a workflow for {labels}");
        }
    }

    fn workflow_project(revision: &str) -> String {
        format!(
            "{PROJECT}\n[forge]\nkind='github'\n[harness]\ncrate_dir=''\n\
             template_repo='https://example.test/t'\nrunner_rev='{revision}'\n"
        )
    }

    #[test]
    fn pinned_sync_requires_a_valid_matching_revision_before_any_write() {
        let root = sync_project("sync-revision");
        let project = "harness/project.toml";
        for pin in ["", "not-a-commit", &"1".repeat(40), &"2".repeat(64)] {
            write(&root, project, &workflow_project(pin));
            let result = workflow_sync(&root, &["--pinned"]);
            assert_eq!(result.status.code(), Some(1), "{result:?}");
            let text = String::from_utf8(result.stdout).unwrap();
            assert!(text.contains("no files written"), "{text}");
            if pin.len() >= 40 {
                assert!(text.contains(pin) && text.contains("revision"), "{text}");
            } else {
                assert!(
                    text.contains("`runner_rev`") && text.contains("\nhelp:"),
                    "{text}"
                );
            }
            assert!(!root.join(".github").exists());
            assert_eq!(
                std::fs::read_to_string(root.join("AGENTS.md")).unwrap(),
                AGENTS
            );
        }
    }

    #[test]
    fn pinned_sync_does_not_send_the_upgrade_back_to_the_old_runner() {
        let root = sync_project("sync-stale");
        let project = "harness/project.toml";
        write(&root, project, &workflow_project(&"1".repeat(40)));
        assert_sync(&root, &[], 0);
        commit(&root, "old runner");
        git(&root, &["switch", "-q", "-c", "trial"]);
        let next = workflow_project(&"2".repeat(64));
        write(&root, project, &next);
        commit(&root, "upgrade");
        let held = workflow_sync(&root, &["--pinned"]);
        assert_eq!(held.status.code(), Some(1), "{held:?}");
        let text = String::from_utf8(held.stdout).unwrap();
        assert!(text.contains("harness.runner_rev"), "{text}");
        assert!(!text.contains("Install runner"), "{text}");
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        let stale = workflow_sync(&root, &["--pinned"]);
        assert_eq!(stale.status.code(), Some(1), "{stale:?}");
        assert!(
            String::from_utf8(stale.stdout)
                .unwrap()
                .contains(&"2".repeat(64))
        );
        git(&root, &["diff", "--exit-code"]);
    }

    fn assert_archive_refuses_write(root: &Path) {
        assert!(
            !Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../.git")
                .exists(),
            "a Git build must stamp the runner to exercise the migration"
        );
        let pin = "f".repeat(64);
        write(root, "harness/project.toml", &workflow_project(&pin));
        let archive = workflow_sync(root, &["--pinned"]);
        assert_eq!(archive.status.code(), Some(1), "{archive:?}");
        let report = String::from_utf8(archive.stdout).unwrap();
        assert!(
            report.contains("revision unknown") && report.contains(&pin),
            "{report}"
        );
        assert!(!root.join(".github").exists());
    }

    #[test]
    fn pinned_sync_waits_for_the_settings_merge_and_checks_the_result() {
        let root = sync_project("sync-migration");
        let build = env!("HARNESS_BUILD_REVISION");
        let project = "harness/project.toml";
        let initial = workflow_project(build);
        write(&root, project, &initial);
        write(
            &root,
            "harness/harness.lock",
            "version=1\ntemplate_version='0.1.0'\n",
        );
        let pinned = ["--pinned"];
        if build == "unknown" {
            assert_archive_refuses_write(&root);
            return;
        }
        assert_sync(&root, &pinned, 0);
        commit(&root, "current settings");
        git(&root, &["switch", "-q", "-c", "trial"]);
        write(
            &root,
            project,
            &format!("{initial}\n[ci]\nsetup=['echo trial-marker']\n"),
        );
        commit(&root, "change setup");
        let ci = ".github/workflows/ci.yml";
        let scheduled = ".github/workflows/scheduled.yml";
        let before = std::fs::read(root.join(scheduled)).unwrap();
        std::fs::remove_file(root.join(scheduled)).unwrap();
        let held = workflow_sync(&root, &pinned);
        assert_eq!(held.status.code(), Some(1), "{held:?}");
        let text = String::from_utf8(held.stdout).unwrap();
        assert!(
            text.contains("ci.setup") && !text.contains("trial-marker"),
            "{text}"
        );
        assert!(!root.join(scheduled).exists());
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        let original = std::fs::read(root.join(ci)).unwrap();
        write(&root, ci, "local edits\n");
        let edited = workflow_sync(&root, &pinned);
        assert_eq!(edited.status.code(), Some(1), "{edited:?}");
        let error = String::from_utf8(edited.stdout).unwrap();
        assert!(
            error.contains(&format!("`{ci}`")) && error.contains("\nhelp:"),
            "{error}"
        );
        assert!(!root.join(scheduled).exists());
        assert_eq!(std::fs::read(root.join(ci)).unwrap(), b"local edits\n");
        git(
            &root,
            &["diff", "--exit-code", "--", "harness/harness.lock"],
        );
        std::fs::write(root.join(ci), original).unwrap();
        let written = workflow_sync(&root, &pinned);
        assert!(written.status.success(), "{written:?}");
        let report = String::from_utf8(written.stdout).unwrap();
        assert!(report.contains("generated files up to date"), "{report}");
        assert_ne!(std::fs::read(root.join(scheduled)).unwrap(), before);
        assert!(
            std::fs::read_to_string(root.join(ci))
                .unwrap()
                .contains("trial-marker")
        );
        assert_sync(&root, &["--check", "--fail-held"], 0);
        commit(&root, "regenerate workflows");
        assert_sync(&root, &pinned, 0);
        git(&root, &["diff", "--exit-code"]);
    }

    #[test]
    fn sync_can_fail_on_held_settings_without_writing_files() {
        let root = sync_project("sync-held");
        let strict = ["--check", "--fail-held"];
        assert_sync(&root, &[], 0);
        commit(&root, "base");
        git(&root, &["switch", "-q", "-c", "trial"]);
        assert_sync(&root, &strict, 0);
        write(
            &root,
            "harness/project.toml",
            &format!("{PROJECT}\n[ci]\nsetup = [\"echo trial\"]\n"),
        );
        commit(&root, "change setup");
        assert_sync(&root, &["--check"], 0);
        assert_sync(&root, &strict, 1);
        git(&root, &["branch", "-f", "trunk", "HEAD"]);
        assert_sync(&root, &strict, 1);
        assert_sync(&root, &["--fail-held"], 2);
        git(&root, &["diff", "--exit-code"]);
        assert_sync(&root, &[], 0);
        assert_sync(&root, &strict, 0);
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
        assert!(
            text.contains("did not run: commits (nothing to compare with: "),
            "{text}"
        );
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
