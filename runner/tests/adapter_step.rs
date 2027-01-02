//! A step that asks an adapter: the real runner starts itself, and the answer reaches the profile.

#[cfg(test)]
#[cfg(unix)]
#[path = "support/mod.rs"]
mod support;

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::support::Scratch;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "measures"
check = "measures"
report_only = true
[[fast]]
id = "lint"
program = "sh"
args = ["-c", "rm -rf out && mkdir out && cp in/* out/"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
[[fast]]
id = "lint-report"
program = "harness"
args = ["adapter", "tool_reports"]
parser = "facts"
measure = "QM-01"
reports = ["out/lint.sarif"]
timeout_s = 30
report_only = true
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "lint-report"
tier = "fast"
mode = "report"
stage = "report"
threshold = "0"
direction = "down"
tool = "ruff"
[[row]]
qm = "QM-01"
step = "lint"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "ruff"
[[row]]
qm = "QM-96"
step = "agents-md"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "harness"
[[row]]
qm = "QM-82"
step = "links"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "harness"
"#;

    const MAP: &str = "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n## Commands\n\n\
         - `harness verify`\n\n## Where things live\n\n- Code in src.\n\n## How to work\n\n\
         1. Test first.\n\n## Done means\n\nNo FAIL row.\n";

    const FOUND: &str = r#"{"ruleId": "F841", "message": {"text": "never used"}, "locations":
        [{"physicalLocation": {"artifactLocation": {"uri": "src/a.txt"}, "region": {"startLine": 1}}}]}"#;

    fn log(results: &str) -> String {
        format!(
            r#"{{"version": "2.1.0", "runs": [{{"tool": {{"driver": {{"name": "ruff",
            "rules": [{{"id": "F841"}}]}}}}, "artifacts": [{{"location": {{"uri": "src/a.txt"}}}}],
            "invocations": [{{"executionSuccessful": true}}],
            "results": [{results}]}}]}}"#
        )
    }

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) -> String {
        let mut git = Command::new("git");
        git.current_dir(root).args(args);
        for role in ["AUTHOR", "COMMITTER"] {
            git.env(format!("GIT_{role}_NAME"), "t")
                .env(format!("GIT_{role}_EMAIL"), "t@example.invalid");
        }
        let done = git.output().unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
        String::from_utf8(done.stdout).unwrap().trim().to_owned()
    }

    /// Puts all files into a commit on `branch`. It takes no setting of the user for commits.
    fn commit(root: &Path, branch: &str, parent: Option<&str>) -> String {
        git(root, &["add", "-A"]);
        let tree = git(root, &["write-tree"]);
        let mut args = vec!["commit-tree", "-m", "feat: change", &tree];
        args.extend(parent.into_iter().flat_map(|parent| ["-p", parent]));
        let id = git(root, &args);
        git(root, &["update-ref", &format!("refs/heads/{branch}"), &id]);
        id
    }

    fn project() -> Scratch {
        let root = Scratch::new("adapter");
        let settings = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n";
        write(&root, "harness/project.toml", settings);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(
            &root,
            ".gitignore",
            ".harness/\n.artifacts/\ntarget/\nout/\nin/\n",
        );
        write(&root, "AGENTS.md", MAP);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        write(&root, "src/a.txt", "one\n");
        git(&root, &["init", "-q", "-b", "main"]);
        let base = commit(&root, "main", None);
        git(&root, &["symbolic-ref", "HEAD", "refs/heads/feat/a"]);
        write(&root, "src/a.txt", "two\n");
        commit(&root, "feat/a", Some(&base));
        root
    }

    /// All profiles below `folder`.
    fn profiles(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                profiles(&path, found);
            } else if path.ends_with("profile.json") {
                found.push(path);
            }
        }
    }

    /// The part of the profile about the row, and what the run printed.
    fn verify(root: &Path, steps: &[&str]) -> (String, String) {
        let (profile, text) = profile_of(root, steps);
        let profile = std::fs::read_to_string(profile).unwrap();
        // Each row is one line.
        let row = profile
            .lines()
            .find(|line| line.contains("\"row\":\"useless-operations\""));
        (row.expect("the row").to_owned(), text)
    }

    /// The path of the `profile.json` that the run wrote, and what it printed.
    fn profile_of(root: &Path, args: &[&str]) -> (PathBuf, String) {
        let mut old = Vec::new();
        profiles(root, &mut old);
        let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
        run.arg("verify")
            .args(args)
            .current_dir(root)
            .env_remove("CI");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GITHUB_") {
                run.env_remove(name);
            }
        }
        let done = run.output().unwrap();
        let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        let mut all = Vec::new();
        profiles(root, &mut all);
        all.retain(|path| !old.contains(path));
        assert_eq!(all.len(), 1, "{text}");
        (all.pop().unwrap(), text)
    }

    const PRICE: &str = "def total(items):\n    return sum(items)\n\n\n\
        def half(price):\n    if price < 0:\n        raise ValueError(price)\n    return price / 2\n";

    /// The tests ran `total` and never `half`. The error is thrown there.
    const RAN: &str = "TN:\nSF:src/price.py\nDA:1,1\nDA:2,3\nDA:5,1\nDA:6,0\nDA:7,0\nDA:8,0\n\
        end_of_record\n";

    fn schedule_reports(root: &Path) {
        let gates = root.join("harness/gates.toml");
        let steps = std::fs::read_to_string(&gates).unwrap();
        std::fs::write(&gates, steps.replace("[[fast]]", "[[scheduled]]")).unwrap();
        let quality = root.join("harness/quality.toml");
        let rows = std::fs::read_to_string(&quality).unwrap();
        std::fs::write(
            &quality,
            rows.replacen("tier = \"fast\"", "tier = \"scheduled\"", 2),
        )
        .unwrap();
    }

    mod browser;
    mod constraints;
    mod data_rows;
    mod operations;
    mod queries;
    mod service;

    #[test]
    fn what_a_coverage_report_says_reaches_the_page_for_people() {
        let root = project();
        let gates = GATES
            .replace("\"tool_reports\"", "\"coverage\"")
            .replace("out/lint.sarif", "out/lcov.info");
        write(&root, "harness/gates.toml", &gates);
        write(&root, "src/price.py", PRICE);
        write(&root, "in/lcov.info", RAN);
        let main = git(&root, &["rev-parse", "main"]);
        commit(&root, "feat/a", Some(&main));
        // CI takes the name of the default branch from the remote.
        git(&root, &["update-ref", "refs/remotes/origin/main", &main]);
        let head = ["refs/remotes/origin/HEAD", "refs/remotes/origin/main"];
        git(&root, &["symbolic-ref", head[0], head[1]]);
        let args = ["fast", "--ci"];
        let (profile, text) = profile_of(&root, &args);
        let page = std::fs::read_to_string(profile.with_file_name("profile.md")).unwrap();
        let rows = std::fs::read_to_string(&profile).unwrap();
        for (row, place) in [
            ("line-coverage", "[6,8]"),
            ("error-paths-tested", "[7,7]"),
            ("function-coverage", "[5,5]"),
        ] {
            let row = rows
                .lines()
                .find(|line| line.contains(&format!("\"row\":\"{row}\"")))
                .expect(row);
            assert!(row.contains("src/price.py"), "{row}\n{text}");
            assert!(row.contains(place), "{row}\n{text}");
        }
        assert!(
            page.contains("src/price.py:5 half\n")
                && page
                    .contains("Error paths run by a test, line 7: an error path that no test ran"),
            "{page}\n{text}"
        );

        // Without the report nothing is covered and nothing is a pass.
        std::fs::remove_file(root.join("in/lcov.info")).unwrap();
        write(&root, "in/other.txt", "");
        let (without, said) = profile_of(&root, &args);
        let all = std::fs::read_to_string(without).unwrap();
        let row = all
            .lines()
            .find(|line| line.contains("\"row\":\"error-paths-tested\""));
        let row = row.unwrap();
        assert!(row.contains("\"outcome\":\"unknown\""), "{row}\n{said}");
    }

    #[test]
    fn the_answer_of_an_adapter_reaches_the_profile_and_a_missing_report_is_no_pass() {
        let root = project();
        write(&root, "in/lint.sarif", &log(FOUND));
        write(&root, "in/lint.base.sarif", &log(""));
        let (row, text) = verify(&root, &[]);
        assert!(row.contains("never used"), "{row}\n{text}");
        // Both rows are weak, so only the step names them, each once.
        for name in ["type-and-lint-findings", "useless-operations"] {
            let line = format!("[lint-report]: {name}: F841: never used\n  --> src/a.txt:1\n");
            assert_eq!(text.matches(&line).count(), 1, "one place: {text}");
        }
        assert_eq!(text.matches("never used").count(), 2, "{text}");

        // The step that wrote the report has a pass for the same files, so the report counts.
        let (again, reused) = verify(&root, &[]);
        assert!(reused.contains("so not run again"), "{reused}");
        assert!(again.contains("never used"), "{again}\n{reused}");

        std::fs::remove_file(root.join("in/lint.sarif")).unwrap();
        let (open, lines) = verify(&root, &[]);
        assert!(!open.contains("never used"), "{open}\n{lines}");
        assert!(open.contains("unknown"), "{open}\n{lines}");
        let broke = "warning: lint-report: broke: ";
        let broke = lines.lines().find(|line| line.starts_with(broke));
        let broke = broke.expect(&lines);
        assert!(
            broke.contains("the tool is missing: out/lint.sarif"),
            "{lines}"
        );
        assert!(!lines.contains("request_hash"), "{lines}");
    }

    #[test]
    fn naming_measures_includes_extra_rows_without_starting_other_steps() {
        let root = project();
        write(&root, "in/lint.sarif", &log(""));
        write(&root, "in/lint.base.sarif", &log(""));
        let has_extra = |steps: &[&str]| {
            let (path, text) = profile_of(&root, steps);
            assert!(text.contains("verify passed"), "{text}");
            let json = std::fs::read_to_string(path).unwrap();
            json.contains(r#""row":"stable-error-codes""#)
        };
        assert!(!has_extra(&[]));
        std::fs::remove_dir_all(root.join("out")).unwrap();
        assert!(has_extra(&["measures"]));
        assert!(!root.join("out").exists());
    }

    /// The run of a tier has no list, so the row of the adapter keeps what it found.
    #[test]
    fn what_an_adapter_found_is_named_where_no_list_is() {
        let root = project();
        write(&root, "in/lint.sarif", &log(FOUND));
        write(&root, "in/lint.base.sarif", &log(""));
        let (_, text) = verify(&root, &["fast"]);
        let line = "[lint-report]: useless-operations: F841: never used\n  --> src/a.txt:1\n";
        assert!(text.contains(line), "{text}");
    }

    /// The file that is gone has no time that could tell that the report is older.
    #[test]
    fn a_report_that_no_step_of_the_run_wrote_is_no_answer() {
        let root = project();
        write(&root, "in/lint.sarif", &log(""));
        write(&root, "in/lint.base.sarif", &log(""));
        let (row, text) = verify(&root, &[]);
        assert!(row.contains(r#""outcome":"clear""#), "{row}\n{text}");

        std::fs::remove_file(root.join("src/a.txt")).unwrap();
        let (old, lines) = verify(&root, &["measures", "lint-report"]);
        assert!(
            old.contains("no step of this run wrote the report"),
            "{old}\n{lines}"
        );
        assert!(old.contains(r#""outcome":"unknown""#), "{old}\n{lines}");
        assert!(lines.contains("warning: lint-report: broke: "), "{lines}");
    }
}
