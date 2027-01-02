//! `harness verify` with no tier is the one local command, and `harness verify <step>...` runs
//! only the steps that it names.

#[cfg(test)]
#[cfg(unix)]
#[path = "support/mod.rs"]
mod support;

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::support::Scratch;
    use std::fmt::Write as _;
    use std::path::Path;
    use std::process::Command;

    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "lint"
program = "sh"
args = ["-c", "echo lint >> .harness/runs"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
[[fast]]
id = "other-files"
program = "sh"
args = ["-c", "echo other >> .harness/runs"]
when_changed = ["other/**"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
[[fast]]
id = "audit"
program = "sh"
args = ["-c", "echo audit >> .harness/runs"]
defer_to_ci = true
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
[[full]]
id = "test-integrity"
check = "test-integrity"
[[full]]
id = "protected-diff"
check = "protected-diff"
defer_to_ci = true
[[full]]
id = "heavy"
program = "sh"
args = ["-c", "echo heavy >> .harness/runs"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 900
[[full]]
id = "other-heavy"
program = "sh"
args = ["-c", "echo other-heavy >> .harness/runs"]
when_changed = ["other/**"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 900
[[full]]
id = "fast"
program = "sh"
args = ["-c", "echo named-fast >> .harness/runs"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
[[scheduled]]
id = "weekly"
program = "sh"
args = ["-c", "echo weekly >> .harness/runs"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 30
"#;

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn git(root: &Path, args: &[&str]) {
        let done = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}: {done:?}");
    }

    fn project() -> Scratch {
        project_of(GATES, |quality| quality)
    }

    /// A project with the text `gates` on `main` and one more commit on a branch. Git names
    /// `main` as the default branch of the remote, as in a CI job.
    fn project_of(gates: &str, quality_of: impl Fn(String) -> String) -> Scratch {
        let root = Scratch::new("app");
        let mut quality = "version = 1\n".to_owned();
        let rows = [
            ("lint", "QM-01"),
            ("other-files", "QM-01"),
            ("audit", "QM-01"),
            ("heavy", "QM-01"),
            ("other-heavy", "QM-01"),
            ("fast", "QM-01"),
            ("weekly", "QM-01"),
            ("agents-md", "QM-96"),
            ("links", "QM-82"),
            ("test-integrity", "QM-40"),
        ];
        for (step, qm) in rows {
            write!(
                quality,
                "[[row]]\nqm = \"{qm}\"\nstep = \"{step}\"\ntier = \"fast\"\nmode = \"gate\"\n\
                 stage = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"sh\"\n"
            )
            .unwrap();
        }
        write(
            &root,
            "harness/project.toml",
            if gates.contains("{packages}") {
                "version = 1\n[workspace]\nlayout = \"monorepo\"\nvcs = \"git\"\n\
                 [[unit]]\nname = \"src\"\npath = \"src\"\n"
            } else {
                "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"git\"\n"
            },
        );
        write(&root, "harness/gates.toml", gates);
        write(&root, "harness/quality.toml", &quality_of(quality));
        write(&root, ".gitignore", ".harness/\n.artifacts/\ntarget/\n");
        write(
            &root,
            "AGENTS.md",
            "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n## Commands\n\n\
             - `harness verify`\n\n## Where things live\n\n- Code in src.\n\n## How to work\n\n\
             1. Test first.\n\n## Done means\n\nNo FAIL row.\n",
        );
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        write(&root, "src/a.txt", "one\n");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: start"]);
        git(&root, &["switch", "-q", "-c", "feat/a"]);
        write(&root, "src/a.txt", "two\n");
        git(&root, &["commit", "-q", "-a", "-m", "feat: change"]);
        write(&root, ".harness/keep", "");
        root
    }

    /// The exit code, the output and the steps that ran in this call.
    fn verify(root: &Path, args: &[&str]) -> (Option<i32>, String, Vec<String>) {
        verify_with(root, args, &[])
    }

    fn verify_with(
        root: &Path,
        args: &[&str],
        vars: &[(&str, &str)],
    ) -> (Option<i32>, String, Vec<String>) {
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
        let done = run.envs(vars.iter().copied()).output().unwrap();
        let file = root.join(".harness/runs");
        let ran = std::fs::read_to_string(&file).unwrap_or_default();
        drop(std::fs::remove_file(file));
        let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        (
            done.status.code(),
            text,
            ran.lines().map(str::to_owned).collect(),
        )
    }

    #[test]
    fn the_plain_command_runs_the_local_steps_and_names_the_rest() {
        let root = project();
        let (code, text, ran) = verify(&root, &[]);
        assert_eq!((code, ran), (Some(0), vec!["lint".to_owned()]), "{text}");
        let lines: Vec<&str> = text.lines().rev().take(3).collect();
        assert!(lines[0].starts_with("verify passed: "), "{text}");
        assert!(
            lines[1..].contains(&"note: only CI runs: audit, protected-diff, heavy, fast"),
            "{text}"
        );
        let record = root.join(".harness/out/quality/test-integrity.json");
        assert!(record.is_file(), "a built-in check of [[full]] runs too");

        let (_, again, reran) = verify(&root, &[]);
        assert!(
            reran.is_empty() && again.contains("so not run again: lint"),
            "{again}"
        );
    }

    #[test]
    fn terminal_color_options_keep_a_pipe_plain() {
        let root = project();
        for color in ["auto", "always", "never"] {
            let (code, text, _) = verify(&root, &["lint", "--color", color]);
            assert_eq!(code, Some(0), "{text}");
            assert!(text.contains("verify passed"), "{text}");
            assert!(!text.contains('\x1b'), "{text}");
        }
        let (code, text, _) = verify(&root, &["--color", "blue"]);
        assert_eq!(code, Some(2));
        assert!(text.contains("auto, always or never"), "{text}");
    }

    #[test]
    fn actions_get_locations_and_one_summary_without_terminal_commands() {
        let gates = GATES
            .replacen(
                "echo lint >> .harness/runs",
                "echo 'src/a.txt:1:2: unknown %25, name'; exit 1",
                1,
            )
            .replacen(
                "parser = \"exit-code\"",
                r#"parser = "lines"
pattern = "^(?P<path>[^:]+):(?P<line>[0-9]+):[0-9]+: (?P<msg>.+)$""#,
                1,
            );
        let root = project_of(&gates, |quality| quality);
        name_the_default_branch(&root);
        let file = root.join(".harness/summary");
        std::fs::write(&file, "existing\n").unwrap();
        let vars = [
            ("GITHUB_EVENT_NAME", "workflow_dispatch"),
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_STEP_SUMMARY", file.to_str().unwrap()),
        ];
        let (code, text, _) = verify_with(&root, &["fast", "--ci"], &vars);
        assert_eq!(code, Some(1), "{text}");
        assert!(
            text.contains("::error file=src/a.txt,line=1,col=2,title=lint::unknown %2525, name"),
            "{text}"
        );
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("error: verify failed"),
            "{text}"
        );
        let summary = std::fs::read_to_string(&file).unwrap();
        assert!(summary.starts_with("existing\n"), "{summary}");
        assert_eq!(summary.matches("verify failed").count(), 1, "{summary}");
        assert!(summary.contains("src/a.txt:1:2"), "{summary}");
        assert!(!summary.contains("::error") && !summary.contains('\x1b'));
    }

    #[test]
    fn actions_escape_command_text_and_limit_locations_to_ten() {
        let gates = GATES
            .replacen("echo lint >> .harness/runs",
                "for i in 1 2 3 4 5 6 7 8 9 10 11; do echo a,b.txt:$i: '##[error] ::error::été'; done; exit 1", 1)
            .replacen("parser = \"exit-code\"",
                r#"parser = "lines"
pattern = "^(?P<path>[^:]+):(?P<line>[0-9]+): (?P<msg>.+)$""#, 1);
        let root = project_of(&gates, |quality| quality);
        name_the_default_branch(&root);
        write(&root, "a,b.txt", "a\n");
        let (code, text, _) = verify_with(
            &root,
            &["fast", "--ci"],
            &[
                ("GITHUB_EVENT_NAME", "workflow_dispatch"),
                ("GITHUB_ACTIONS", "true"),
            ],
        );
        assert_eq!(code, Some(1), "{text}");
        let commands = text.lines().filter(|line| line.starts_with("::error "));
        assert_eq!(commands.clone().count(), 10, "{text}");
        assert!(
            commands
                .into_iter()
                .all(|line| line.contains("file=a%2Cb.txt,") && line.contains("été"))
        );
        assert!(!text.contains("##[error]"), "{text}");
    }

    #[test]
    fn an_error_is_visible_before_the_next_check_and_printed_once() {
        let gates = GATES
            .replace("echo lint >> .harness/runs", "echo broken >&2; exit 1")
            .replace(
                "echo other >> .harness/runs",
                "grep -F 'error[lint]' .harness/output > .harness/early",
            )
            .replace("when_changed = [\"other/**\"]", "");
        let root = project_of(&gates, |quality| quality);
        let file = root.join(".harness/output");
        let output = Command::new(env!("CARGO_BIN_EXE_harness"))
            .current_dir(&root)
            .args(["verify", "lint", "other-files"])
            .env_remove("CI")
            .env_remove("GITHUB_ACTIONS")
            .stdout(std::fs::File::create(&file).unwrap())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let text = std::fs::read_to_string(file).unwrap();
        let early = std::fs::read_to_string(root.join(".harness/early")).unwrap();
        assert!(early.contains("error[lint]"), "{text}");
        assert_eq!(text.matches("error[lint]").count(), 1);
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("error: verify failed: lint")
        );
        let parent = root.parent().unwrap();
        write(
            parent,
            "harness/workspace.toml",
            "version=1\n[[repo]]\npath=\"app\"\n",
        );
        let out = root.join(".harness/output");
        let both = Command::new(env!("CARGO_BIN_EXE_harness"))
            .current_dir(parent)
            .args(["verify", "lint", "other-files", "--all-repos", "--rerun"])
            .env_remove("CI")
            .env_remove("GITHUB_ACTIONS")
            .stdout(std::fs::File::create(&out).unwrap())
            .output()
            .unwrap();
        let result = std::fs::read_to_string(out).unwrap();
        assert_eq!(both.status.code(), Some(1), "{both:?}");
        assert_eq!(result.matches("== repo app ==").count(), 1, "{result}");
        assert_eq!(result.matches("error[lint]").count(), 1, "{result}");
        assert!(!result.contains("error[other-files]"), "{result}");
        assert!(
            std::fs::read_to_string(root.join(".harness/early"))
                .unwrap()
                .contains("error[lint]")
        );
    }

    #[test]
    fn a_failed_run_names_the_check_last() {
        let root = project();
        let gates = GATES.replace("echo lint", "echo oops; exit 3; echo lint");
        write(&root, "harness/gates.toml", &gates);
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(1), "{text}");
        let last = text.lines().last().unwrap();
        assert!(
            last.starts_with("error: verify failed: lint (exit code 3); "),
            "{text}"
        );
        assert!(
            text.contains("\nhelp: run only this check again: `harness verify lint`\n"),
            "{text}"
        );
        assert!(text.contains("\nnote: only CI runs: "), "{text}");
    }

    /// The text of a real run, byte for byte. Only the time and the folder of the run differ.
    #[track_caller]
    fn assert_whole(name: &str, code: Option<i32>, text: &str) {
        let run = regex::Regex::new(r"verify/[0-9]{8}T[0-9]{6}\.[0-9]{3}Z").unwrap();
        let time = regex::Regex::new(r" in [0-9]+\.[0-9] s").unwrap();
        let text = run.replace_all(text, "verify/<time>");
        let text = time.replace_all(&text, " in <seconds> s");
        let text = format!("{text}exit code: {}\n", code.unwrap());
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/output");
        let path = format!("{folder}/{name}.txt");
        let wanted = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(text, wanted, "{path} differs; the new text is:\n{text}");
    }

    #[test]
    fn a_real_run_prints_the_agreed_text() {
        let root = project();
        let (passed, text, _) = verify(&root, &[]);
        assert_whole("real-passed", passed, &text);

        let findings = "echo 'src/a.txt:1: the price is negative'; exit 1; echo lint";
        let gates = GATES
            .replace("echo lint", findings)
            .replacen(
                "\"exit-code\"",
                "\"lines\"\npattern = '^(?P<path>[^:]+):(?P<line>[0-9]+): (?P<msg>.+)$'",
                1,
            )
            .replace(
                "echo other-heavy",
                "echo 'cannot open the database' >&2; exit 3; echo x",
            );
        write(&root, "harness/gates.toml", &gates);
        let (failed, errors, _) = verify(&root, &["lint", "other-heavy", "heavy"]);
        assert_whole("real-failed", failed, &errors);

        write(
            &root,
            "harness/gates.toml",
            &gates.replace("[[scheduled]]", "[[sheduled]]"),
        );
        let (stopped, reason, _) = verify(&root, &[]);
        assert_whole("real-stopped", stopped, &reason);
    }

    fn locked_sample(root: &Path) {
        use harness_runner::clock;
        let date = clock::utc_time(clock::now());
        let list = serde_json::json!({
            "format":1,"date":&date[..10],"complete":true,
            "packages":[{"registry":"npm","name":"@scope/sample","releases":[
                {"version":"1.0.0","date":"2024-02-29","stable":true,"withdrawn":false},
                {"version":"2.0.0","date":"2024-03-01","stable":true,"withdrawn":false}
            ]}]
        });
        write(root, ".git/harness/releases.json", &list.to_string());
        let decision = serde_json::json!({
            "format":1,"date":&date[..10],"complete":true,
            "records":[{"package":"npm/@scope/sample@1.0.0","source":"registry","published":"2024-02-29","state":"available"}]
        });
        write(root, ".git/harness/admission.json", &decision.to_string());
        let name = "github.com/synthetic-context/sample";
        let checks = serde_json::json!({"format":1,"date":&date[..10],"complete":true,"project":name,"revision":"a".repeat(40),
            "reports":[{"date":"2025-01-30T12:00:00Z","repo":{"name":name,"commit":"a".repeat(40)},
            "scorecard":{"version":"v5.0.0","commit":"b".repeat(40)},"checks":[{"name":"Maintenance","score":0}]}]});
        write(root, ".git/harness/scorecard.json", &checks.to_string());
        let url = "https://github.com/synthetic-context/sample";
        let indicators = serde_json::json!({"format":1,"date":&date[..10],"complete":true,"observed":"2025-01-30","version":"v2.1.0",
 "records":[{"package":"npm/@scope/sample@1.0.0","project":url,"report":{"repo":{"url":url},"default_score":"0.41567"}}]});
        write(
            root,
            ".git/harness/criticality.json",
            &indicators.to_string(),
        );
        write(
            root,
            "package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"node_modules/@scope/sample":{"version":"1.0.0","resolved":"https://registry.npmjs.org/@scope/sample/-/sample-1.0.0.tgz","integrity":"sha256-YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE="}}}"#,
        );
        git(root, &["add", "package-lock.json"]);
    }

    fn release_sample() -> Scratch {
        let gate = r#"
[[scheduled]]
id = "release-dates"
program = "harness"
args = ["adapter", "outside_lists"]
parser = "facts"
measure = "QM-63.lag"
report_only = true
timeout_s = 60
[[scheduled]]
id = "measures"
check = "measures"
report_only = true
"#;
        let root = project_of(&format!("{GATES}{gate}"), |mut quality| {
            quality.push_str(
                r#"
[[row]]
qm = "QM-63.lag"
step = "release-dates"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "no increase in days behind the latest stable publication"
direction = "down"
tool = "harness"
"#,
            );
            quality
        });
        name_the_default_branch(&root);
        locked_sample(&root);
        root
    }

    #[test]
    fn published_checks_do_not_require_a_readable_submodule() {
        let root = release_sample();
        git(
            &root,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "160000,aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,vend",
            ],
        );
        let bin = Path::new(env!("CARGO_BIN_EXE_harness")).parent().unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let (code, text, _) =
            verify_with(&root, &["release-dates", "measures"], &[("PATH", &path)]);
        assert_eq!(code, Some(0), "{text}");
        let report = release_profile(&root);
        let rows = report["rows"].as_array().unwrap();
        let checks = rows.iter().find(|r| r["row"] == "scorecard").unwrap();
        assert_eq!(checks["found"][0]["item"], "Maintenance", "{checks}");
        assert_eq!(checks["open"], serde_json::json!([]));
    }

    fn release_profile(root: &Path) -> serde_json::Value {
        let profiles = std::fs::read_dir(root.join(".artifacts/verify")).unwrap();
        let mut files = profiles.filter_map(|run| {
            std::fs::read_to_string(run.unwrap().path().join("profile.json")).ok()
        });
        serde_json::from_str(&files.next().expect("profile")).unwrap()
    }

    #[test]
    fn ordinary_verification_leaves_package_reports_out() {
        let measures = r#"
[[fast]]
id = "measures"
check = "measures"
report_only = true
"#;
        let root = project_of(&format!("{GATES}{measures}"), |quality| quality);
        name_the_default_branch(&root);
        locked_sample(&root);
        write(
            &root,
            "package.json",
            r#"{"dependencies":{"@scope/sample":"1.0.0"}}"#,
        );
        git(&root, &["add", "package.json"]);
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        let report = release_profile(&root);
        let rows = report["rows"].as_array().unwrap();
        assert!(
            rows.iter()
                .any(|row| row["row"] == "dependency-graph-counts")
        );
        for name in ["new-dependency-admission", "look-alike-package"] {
            assert!(
                rows.iter().all(|row| row["row"] != name),
                "{name} ran without a report step"
            );
        }
    }

    #[test]
    fn a_large_lock_cannot_hide_a_supplied_scorecard() {
        let root = release_sample();
        let name = "package-lock.json";
        let mut data = std::fs::read_to_string(root.join(name)).unwrap();
        data.push_str(&" ".repeat(160_000));
        write(&root, name, &data);
        git(&root, &["add", name]);
        let bin = Path::new(env!("CARGO_BIN_EXE_harness")).parent().unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let (code, text, _) =
            verify_with(&root, &["release-dates", "measures"], &[("PATH", &path)]);
        assert_eq!(code, Some(0), "{text}");
        let report = release_profile(&root);
        let rows = report["rows"].as_array().unwrap();
        let score = rows.iter().find(|r| r["row"] == "scorecard").unwrap();
        assert_eq!(score["found"][0]["item"], "Maintenance", "{score}");
        assert_eq!(score["open"], serde_json::json!([]));
        let dates = rows.iter().find(|r| r["row"] == "technical-lag").unwrap();
        assert_eq!(dates["outcome"], "unknown", "{dates}");
    }

    #[test]
    fn release_step_and_profile_read_the_same_lock_file() {
        let root = release_sample();
        let (imported, notice, _) = verify(&root, &["fetch-lists"]);
        assert_eq!(imported, Some(0), "{notice}");
        let bin = Path::new(env!("CARGO_BIN_EXE_harness")).parent().unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let (code, text, _) =
            verify_with(&root, &["release-dates", "measures"], &[("PATH", &path)]);
        assert_eq!(code, Some(0), "{text}");
        assert!(!text.contains("warning[release-dates]"), "{text}");
        let report = release_profile(&root);
        let rows = report["rows"].as_array().unwrap();
        let lag = rows.iter().find(|r| r["row"] == "technical-lag").unwrap();
        let found = lag["found"].as_array().unwrap();
        let sample = found
            .iter()
            .find(|f| f["item"] == "npm/@scope/sample@1.0.0")
            .unwrap();
        assert_eq!(sample["value"]["text"], "1");
        assert_eq!(sample["path"], "package-lock.json");
        let admission = rows
            .iter()
            .find(|r| r["row"] == "new-dependency-admission")
            .unwrap();
        assert_eq!(admission["outcome"], "clear");
        let recorded = rows
            .iter()
            .find(|r| r["row"] == "ossf-criticality")
            .unwrap();
        let item = &recorded["found"][0];
        assert_eq!(item["item"], "npm/@scope/sample@1.0.0");
        assert!(item["text"].as_str().unwrap().contains("0.41567"));
        let checks = rows.iter().find(|r| r["row"] == "scorecard").unwrap();
        assert_eq!(checks["found"][0]["item"], "Maintenance");
        std::fs::remove_file(root.join(".git/harness/admission.json")).unwrap();
        let (again, missing, _) =
            verify_with(&root, &["release-dates", "measures"], &[("PATH", &path)]);
        assert_eq!(again, Some(0), "{missing}");
        assert!(missing.contains("warning[release-dates]"), "{missing}");
        assert!(
            missing.contains("admission: npm/@scope/sample@1.0.0"),
            "{missing}"
        );
    }

    #[test]
    fn only_a_named_import_updates_release_dates() {
        use harness_runner::{clock, store};
        let root = project();
        name_the_default_branch(&root);
        let git_dir = root.join(".git");
        let store = store::StoreFolder::below(&git_dir);
        let latest = || store::newest(&store, "registry-releases-v1").unwrap();
        let export = |date: &str| {
            serde_json::json!({
                "format": 1, "date": date, "complete": true,
                "packages": [{"registry":"npm", "name":"@scope/sample",
                    "releases":[{"version":"1.0.0","date":"2024-02-29","stable":true,"withdrawn":false}]}]
            })
        };
        let date = clock::utc_time(clock::now());
        let list = export(&date[..10]);
        let file = "harness/releases.json";
        write(&root, file, &list.to_string());
        assert_ne!(verify(&root, &["fetch-lists"]).0, Some(0));
        write(&git_dir, file, &list.to_string());
        for args in [&[][..], &["fast"], &["scheduled"], &["--ci"]] {
            let (code, text, _) = verify(&root, args);
            assert_eq!(code, Some(0), "{args:?} {text}");
            assert!(latest().is_none());
        }
        let (mixed, why, started) = verify(&root, &["fetch-lists", "lint"]);
        assert_eq!((mixed, started.len()), (Some(2), 0), "{why}");
        assert!(latest().is_none());
        let publish = |stamp: &str| {
            write(&git_dir, file, &export(&stamp[..10]).to_string());
            verify(&root, &["fetch-lists"])
        };
        // One call can straddle midnight. Retry only if the UTC date actually changed.
        let first = publish(&date);
        let after = clock::utc_time(clock::now());
        let ((code, text, ran), expected) = if first.0 != Some(0) && date[..10] != after[..10] {
            (publish(&after), &after[..10])
        } else {
            (first, &date[..10])
        };
        assert_eq!((code, ran.len()), (Some(0), 0), "{text}");
        let snapshot = latest().unwrap();
        assert_eq!(snapshot.date, expected);
        assert_eq!(snapshot.rows.len(), 1);
        write(&git_dir, file, "{");
        assert_ne!(verify(&root, &["fetch-lists"]).0, Some(0));
        assert_eq!(snapshot.rows.context(), latest().unwrap().rows.context());
    }

    #[test]
    fn a_project_step_cannot_stand_in_for_the_release_import() {
        let root = project_of(&GATES.replace("lint", "fetch-lists"), |q| {
            q.replace("lint", "fetch-lists")
        });
        let (code, text, ran) = verify(&root, &["fetch-lists"]);
        assert!(ran.is_empty(), "{text}");
        assert_ne!(code, Some(0), "{text}");
        assert!(text.contains("fetch-lists"), "{text}");
    }

    #[test]
    fn a_core_step_from_the_base_cannot_stand_in_for_the_release_import() {
        let gates = format!("{GATES}\n[[fast]]\nid='fetch-lists'\ncheck='secrets'\n");
        let root = project_of(&gates, |quality| quality);
        name_the_default_branch(&root);
        write(&root, "harness/gates.toml", GATES);
        let (code, text, _) = verify(&root, &["fetch-lists"]);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("fetch-lists"), "{text}");
    }

    #[test]
    fn a_project_step_cannot_stand_in_for_the_release_import_in_ci() {
        let root = project_of(&GATES.replace("lint", "fetch-lists"), |q| {
            q.replace("lint", "fetch-lists")
        });
        name_the_default_branch(&root);
        let (code, text, ran) = verify(&root, &["fetch-lists", "--ci"]);
        assert!(ran.is_empty(), "{text}");
        assert_eq!(code, Some(2), "{text}");
    }

    #[test]
    fn an_ignored_project_cannot_publish_into_its_parent() {
        use harness_runner::{clock, store};
        let root = project();
        let nested = root.join("target/nested");
        for name in ["harness/gates.toml", "harness/quality.toml"] {
            write(
                &nested,
                name,
                &std::fs::read_to_string(root.join(name)).unwrap(),
            );
        }
        write(
            &nested,
            "harness/project.toml",
            "version=1\n[workspace]\nlayout='folder'\nvcs='none'\n",
        );
        let time = clock::utc_time(clock::now());
        let list = serde_json::json!({"format":1, "date":&time[..10], "complete":true,
            "packages":[{"registry":"cargo", "name":"demo", "releases":[
                {"version":"1","date":"2026-01-01","stable":true,"withdrawn":false}]}]});
        write(&root, ".git/harness/releases.json", &list.to_string());
        let (code, text, _) = verify(&nested, &["fetch-lists"]);
        let folder = store::StoreFolder::below(&root.join(".git"));
        assert!(
            store::newest(&folder, "registry-releases-v1")
                .unwrap()
                .is_none(),
            "{text}"
        );
        assert_ne!(code, Some(0), "{text}");
        assert!(text.contains("Git checkout"), "{text}");
    }

    #[test]
    fn named_steps_come_from_any_tier() {
        let root = project();
        let (code, text, ran) = verify(&root, &["heavy", "lint", "weekly"]);
        assert_eq!(code, Some(0), "{text}");
        assert_eq!(ran, ["lint", "heavy", "weekly"], "{text}");
        assert!(text.contains("verify passed: 3 checks in "), "{text}");
        assert!(!text.contains("only CI runs"), "{text}");
        // A scheduled step looks outside the checkout, so it runs each time.
        assert_eq!(verify(&root, &["weekly", "lint"]).2, ["weekly"]);
        assert_eq!(verify(&root, &["--step", "fast"]).2, ["named-fast"]);
        // The caller asked for it, so it does not wait for CI and then count as a pass.
        let (_, deferred, audit) = verify(&root, &["audit"]);
        assert_eq!(audit, ["audit"], "{deferred}");
        assert!(
            deferred.contains("verify passed: 1 check in "),
            "{deferred}"
        );
    }

    /// Without CI, nobody runs the steps that a plain run leaves out.
    #[test]
    fn a_project_without_ci_gets_the_command_for_the_rest() {
        let root = project();
        let settings = std::fs::read_to_string(root.join("harness/project.toml")).unwrap();
        let settings = format!("{settings}[forge]\nkind = \"none\"\n");
        write(&root, "harness/project.toml", &settings);
        git(&root, &["commit", "-q", "-a", "-m", "chore: no forge"]);
        let (_, preview, _) = verify(&root, &["--list"]);
        assert!(
            preview
                .lines()
                .any(|line| line.starts_with("protected-diff ") && line.contains("needs CI")),
            "{preview}"
        );
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        assert!(!text.contains("only CI runs"), "{text}");
        let (_, rest) = text
            .split_once("no CI runs these checks, so run them yourself: `harness verify ")
            .unwrap();
        let ids: Vec<&str> = rest.split_once('`').unwrap().0.split(' ').collect();
        assert!(
            ids.contains(&"heavy") && !ids.contains(&"protected-diff"),
            "{text}"
        );
        let (named, output, ran) = verify(&root, &ids);
        assert_eq!(named, Some(0), "{output}");
        assert!(ran.contains(&"heavy".to_owned()), "{output}");
    }

    fn step(tier: &str, id: &str, command: &str, keys: &str) -> String {
        format!(
            "[[{tier}]]\nid = \"{id}\"\nprogram = \"sh\"\nargs = [\"-c\", \"{command}\"]\n\
             parser = \"exit-code\"\nmeasure = \"QM-01\"\ntimeout_s = 90\n{keys}"
        )
    }

    /// One of the two would hide the other, and the run would pass.
    #[test]
    fn two_different_steps_with_one_id_are_refused() {
        let root = project();
        let twins = [
            step("full", "lint", "exit 1", ""),
            step("full", "links", "exit 1", ""),
            step("fast", "agents-md", "exit 1", "defer_to_ci = true\n"),
            step("scheduled", "lint", "exit 1", ""),
        ];
        for twin in &twins {
            write(&root, "harness/gates.toml", &format!("{GATES}{twin}"));
            for args in [&[][..], &["heavy"], &["--skip", "heavy"]] {
                let (code, text, ran) = verify(&root, args);
                assert_eq!((code, ran.len()), (Some(3), 0), "{text}");
                assert!(text.contains("give the step its own ID"), "{text}");
            }
            assert_ne!(verify(&root, &["full", "--step", "heavy"]).0, Some(3));
            let mut check = Command::new(env!("CARGO_BIN_EXE_harness"));
            let said = check
                .arg("check-harness")
                .current_dir(&*root)
                .output()
                .unwrap();
            let said = String::from_utf8(said.stdout).unwrap();
            assert!(
                said.contains("note: ") && said.contains("its own ID"),
                "{said}"
            );
        }
        // The same command with another limit examines the same.
        let same = step(
            "full",
            "lint",
            "echo lint >> .harness/runs",
            "ci_env = { A = \"1\" }\n",
        );
        write(&root, "harness/gates.toml", &format!("{GATES}{same}"));
        let (code, text, ran) = verify(&root, &[]);
        assert_eq!((code, ran), (Some(0), vec!["lint".to_owned()]), "{text}");
        assert!(!text.contains("runs: lint"), "{text}");
    }

    /// A named step that did not run is no pass, whatever the reason.
    #[test]
    fn a_named_step_that_did_not_run_gives_no_pass() {
        let root = project();
        let gates = GATES.replacen("[[fast]]\nid = \"lint\"", "[[fast]]\nid = \"lint-2\"", 1);
        write(&root, "harness/gates.toml", &gates);
        let (code, text, ran) = verify(&root, &["lint"]);
        assert_eq!((code, ran.len()), (Some(1), 0), "{text}");
        let reason = "note: did not run: lint (this branch removed it)";
        assert!(
            text.contains(reason)
                && text.contains("\nerror: verify incomplete: 1 check did not run (lint); "),
            "{text}"
        );
        assert!(!text.contains("verify passed"), "{text}");
        assert!(!text.contains("only this check ran"), "{text}");
        let run = std::fs::read_dir(root.join(".artifacts/verify"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(run.join("gate.json")).unwrap()).unwrap();
        assert_eq!(saved["code"], 1, "{saved}");
        assert!(saved["lines"].to_string().contains("lint"), "{saved}");

        for (args, said) in [
            // The check skips itself after it started: this project has no policy file.
            (
                &["generated-drift"][..],
                "did not run: generated-drift (no harness/policy.toml",
            ),
            (
                &["heavy", "--pre-commit"],
                "did not run: heavy (`--pre-commit` leaves it out)",
            ),
        ] {
            let (status, output, _) = verify(&root, args);
            assert_eq!(status, Some(1), "{output}");
            assert!(
                output.contains(said) && !output.contains("verify passed"),
                "{output}"
            );
        }
    }

    #[test]
    fn a_pass_does_not_hide_an_unanswered_request() {
        let root = project();
        let (status, report, ran) = verify(&root, &["lint", "generated-drift"]);
        assert_eq!(ran, ["lint"], "{report}");
        assert_eq!(status, Some(1), "{report}");
        assert!(
            report.contains(
                "error: verify incomplete: 1 check did not run (generated-drift); 1 check passed"
            ),
            "{report}"
        );
    }

    /// The tool of a report-only step broke. Its row fails no run, and it is no pass either.
    #[test]
    fn a_named_report_that_did_not_finish_gives_no_pass() {
        let root = project();
        let quality = std::fs::read_to_string(root.join("harness/quality.toml")).unwrap();
        let quality = quality.replacen("stage = \"gate\"", "stage = \"report\"", 1);
        write(&root, "harness/quality.toml", &quality);
        let report = "parser = \"exit-code\"\npattern = \"^Found: (?P<msg>.+)$\"\n\
                      report_only = true";
        let with = |command: &str| {
            let gates = GATES.replacen("echo lint >> .harness/runs", command, 1);
            let gates = gates.replacen("parser = \"exit-code\"", report, 1);
            write(&root, "harness/gates.toml", &gates);
        };
        with("echo no network; exit 1");
        for args in [&["lint"][..], &["lint", "--report-only"]] {
            let (code, text, _) = verify(&root, args);
            assert_eq!(code, Some(0), "{text}");
            assert!(
                text.contains("verify incomplete: 1 check did not run (lint); ")
                    && text.contains("[lint]: did not finish, so it checked nothing")
                    && !text.contains("verify passed"),
                "{text}"
            );
        }
        // A finding is a result.
        with("echo Found: one; exit 1");
        let (_, found, _) = verify(&root, &["lint"]);
        assert!(
            found.contains("verify passed with warnings: lint (1 finding); ")
                && !found.contains("did not run: lint"),
            "{found}"
        );
        // A tier keeps its output.
        with("echo no network; exit 1");
        let (code, tier, _) = verify(&root, &["fast", "--step", "lint", "--report-only"]);
        assert_eq!(code, Some(0), "{tier}");
        assert!(
            !tier.contains("incomplete") && !tier.contains("did not run: lint"),
            "{tier}"
        );
    }

    /// `--report-only` fails no run, so its last line must name what gave no result.
    #[test]
    fn a_report_only_run_names_a_step_without_a_result() {
        let root = project();
        let skipped = "did not run: generated-drift (no harness/policy.toml";
        let (code, text, _) = verify(&root, &["generated-drift", "--report-only"]);
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains(skipped) && text.contains("verify incomplete: "),
            "{text}"
        );
        let gates = GATES.replacen("program = \"sh\"", "program = \"no-such-tool\"", 1);
        write(&root, "harness/gates.toml", &gates);
        let (_, absent, _) = verify(&root, &["lint", "--report-only"]);
        assert!(
            absent.contains("verify failed: lint (did not start); "),
            "{absent}"
        );
        write(&root, "harness/gates.toml", GATES);
        let (_, ran, _) = verify(&root, &["lint", "--report-only"]);
        assert!(ran.contains("verify passed: 1 check in "), "{ran}");
    }

    /// The last line says how each step ended, so none without a result passed.
    #[test]
    fn a_step_without_a_result_is_not_counted_as_passed() {
        let root = project();
        let lint = |from: &str, to: &str| GATES.replacen(from, to, 1);
        let run = "echo lint >> .harness/runs";
        for (gates, result) in [
            (
                lint("program = \"sh\"", "program = \"no-such-tool\""),
                "verify failed: lint (did not start); ",
            ),
            (
                lint(run, "kill -9 $$"),
                "verify failed: lint (stopped by signal 9 (SIGKILL)); ",
            ),
            (
                lint("id = \"lint\"", "id = \"lint-2\""),
                "verify incomplete: 1 check did not run (lint); ",
            ),
            (
                GATES.to_owned(),
                "verify incomplete: 1 check did not run (generated-drift); ",
            ),
        ] {
            write(&root, "harness/gates.toml", &gates);
            let step = if result.contains("lint") {
                "lint"
            } else {
                "generated-drift"
            };
            let (code, text, _) = verify(&root, &[step, "heavy", "--report-only"]);
            assert_eq!(code, Some(0), "{text}");
            let last = text.lines().last().unwrap();
            assert!(
                last.starts_with(result) && last.contains("; 1 check passed in "),
                "{text}"
            );
        }
    }

    /// CI is down, so it is no help to say that only CI runs the rest.
    #[test]
    fn an_outage_of_ci_gives_the_command() {
        let root = project();
        let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
        let run = run.arg("verify").current_dir(&*root).env_remove("CI");
        let done = run.env("HARNESS_CI_UNAVAILABLE", "1").output().unwrap();
        let text = String::from_utf8(done.stdout).unwrap();
        assert!(
            text.contains(
                "no CI runs these checks, so run them yourself: `harness verify audit heavy"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_run_that_skips_a_step_still_names_the_rest() {
        let root = project();
        let (code, text, ran) = verify(&root, &["--skip", "lint", "--skip", "agents-md"]);
        assert_eq!((code, ran.len()), (Some(0), 0), "{text}");
        assert!(
            text.contains("note: only CI runs: audit, protected-diff, heavy, fast\n"),
            "{text}"
        );
    }

    /// The first run moves the snapshot of the fast tier. The full steps still did not run.
    #[test]
    fn without_git_the_reminder_stays() {
        let root = project();
        std::fs::remove_dir_all(root.join(".git")).unwrap();
        let settings = "version = 1\n[project]\nrunner = \"tool\"\n[workspace]\n\
                        layout = \"folder\"\nvcs = \"none\"\n";
        write(&root, "harness/project.toml", settings);
        let gates = GATES.replacen(
            "id = \"heavy\"",
            "id = \"heavy\"\nwhen_changed = [\"src/**\"]",
            1,
        );
        write(&root, "harness/gates.toml", &gates);
        for _ in 0..3 {
            let (code, text, _) = verify(&root, &[]);
            assert_eq!(code, Some(0), "{text}");
            let line = text.lines().find(|line| line.contains("no CI runs these"));
            let line = line.unwrap_or_default();
            assert!(
                line.contains(": `tool verify ") && line.contains(" heavy"),
                "{text}"
            );
        }
    }

    /// As the checkout of a CI job has it.
    fn name_the_default_branch(root: &Path) {
        git(root, &["update-ref", "refs/remotes/origin/main", "main"]);
        let head = ["refs/remotes/origin/HEAD", "refs/remotes/origin/main"];
        git(root, &["symbolic-ref", head[0], head[1]]);
    }

    /// The one CI job runs the steps of both tiers, those of `[[fast]]` first, each once.
    #[test]
    fn the_ci_form_runs_each_step_of_both_tiers_once() {
        let twice = "[[full]]\nid = \"lint\"\nprogram = \"sh\"\n\
                     args = [\"-c\", \"echo lint >> .harness/runs\"]\n\
                     parser = \"exit-code\"\nmeasure = \"QM-01\"\n[[scheduled]]";
        let root = project_of(&GATES.replace("[[scheduled]]", twice), |quality| quality);
        name_the_default_branch(&root);
        let vars = [("GITHUB_EVENT_NAME", "workflow_dispatch")];
        let (code, text, ran) = verify_with(&root, &["--ci"], &vars);
        assert_eq!(ran, ["lint", "audit", "heavy", "named-fast"], "{text}");
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains("other-files, other-heavy (no matching file changed)"),
            "{text}"
        );
        let (one, said, only) = verify_with(&root, &["--ci", "--step", "heavy"], &vars);
        assert_eq!((one, only), (Some(0), vec!["heavy".to_owned()]), "{said}");
    }

    /// A project from before the one CI job tests the changed crates and then all crates.
    #[test]
    fn the_ci_form_runs_no_test_twice() {
        let tests = |tier: &str, id: &str, keys: &str, which: &str| {
            format!(
                "[[{tier}]]\nid = \"{id}\"\nprogram = \"sh\"\n\
                 args = [\"-c\", \"echo {id} >> .harness/runs\", \"{which}\"]\n{keys}\
                 parser = \"exit-code\"\nmeasure = \"QM-01\"\n"
            )
        };
        let gates = format!(
            "version = 1\n[repo]\ndefault_branch = \"main\"\n{}{}",
            tests("fast", "part", "scope = \"changed-crates\"\n", "{packages}")
                .replace("echo part", "echo run"),
            tests("full", "every", "", "--workspace").replace("echo every", "echo run"),
        );
        let root = project_of(&gates, |quality| {
            quality
                .replace("\"lint\"", "\"part\"")
                .replace("\"heavy\"", "\"every\"")
        });
        name_the_default_branch(&root);
        let vars = [("GITHUB_EVENT_NAME", "workflow_dispatch")];
        let (code, text, ran) = verify_with(&root, &["--ci"], &vars);
        assert_eq!(code, Some(0), "{text}");
        assert_eq!(ran.len(), 1, "{ran:?}: {text}");
        assert!(text.contains("did not run: every"), "{text}");
        // The tier forms stay as they were.
        let (_, full, all) = verify_with(&root, &["full", "--ci"], &vars);
        assert_eq!(all.len(), 1, "{full}");
    }

    /// A pass must not stand on a named step that examined nothing.
    #[test]
    fn a_named_step_runs_when_no_changed_file_selects_it() {
        let root = project();
        let (code, text, ran) = verify(&root, &["other-files"]);
        assert_eq!((code, ran), (Some(0), vec!["other".to_owned()]), "{text}");
    }

    /// The plan marks the step as removed from the local run. The reader must still see that
    /// nobody ran it here.
    #[test]
    fn a_step_that_the_branch_moved_to_ci_is_named() {
        let root = project();
        let gates = GATES.replace("[[fast]]\nid = \"lint\"", "[[full]]\nid = \"lint\"");
        write(&root, "harness/gates.toml", &gates);
        let (_, text, ran) = verify(&root, &[]);
        assert!(ran.is_empty(), "{text}");
        let line = text
            .lines()
            .find(|line| line.starts_with("note: only CI runs: "));
        assert!(line.is_some_and(|line| line.contains(" lint")), "{text}");
    }

    #[test]
    fn a_wrong_word_is_a_usage_error_that_points_to_the_list() {
        let root = project();
        let (code, text, _) = verify(&root, &["lnit"]);
        assert_eq!(code, Some(2), "{text}");
        assert!(
            text.contains("no such check: `lnit`; nothing ran"),
            "{text}"
        );
        assert!(
            text.contains("`harness verify lint`") && text.contains("`harness verify --list`"),
            "{text}"
        );
        for args in [&["--from-base"][..], &["--staged", "fast"]] {
            let (other, said, ran) = verify(&root, args);
            assert_eq!((other, ran.len()), (Some(2), 0), "{args:?}: {said}");
        }
    }

    #[test]
    fn listing_checks_explains_the_selection_without_running_any() {
        let root = project();
        let (code, text, ran) = verify(&root, &["--list"]);
        assert_eq!((code, ran.len()), (Some(0), 0), "{text}");
        for (id, reason) in [
            ("lint", "sh"),
            ("other-files", "no matching file changed"),
            ("other-heavy", "no matching file changed"),
            ("audit", "CI"),
            ("heavy", "CI"),
            ("weekly", "scheduled"),
            ("mutants", "name"),
            ("links", "link"),
        ] {
            assert!(
                text.lines()
                    .any(|line| line.starts_with(id) && line.contains(reason)),
                "{id}: {text}"
            );
        }
        assert!(!root.join(".artifacts/verify").exists());
        assert!(
            !text.contains("echo lint") && !text.contains("verify passed"),
            "{text}"
        );
        let (wrong, _, unexpected) = verify(&root, &["--list", "lint"]);
        assert_eq!((wrong, unexpected.len()), (Some(2), 0));
    }

    #[test]
    fn a_reserved_check_name_needs_the_explicit_option_in_a_suggestion() {
        let root = project();
        let (code, text, ran) = verify(&root, &["fas"]);
        assert_eq!((code, ran.len()), (Some(2), 0), "{text}");
        assert!(text.contains("`harness verify --step fast`"), "{text}");
    }

    #[test]
    fn a_check_covered_by_another_is_not_offered_for_manual_execution() {
        let root = project();
        let gates = GATES.replacen(
            "id = \"lint\"",
            "id = \"lint\"\nuses = [\"!other.toml\"]",
            1,
        );
        write(&root, "harness/gates.toml", &gates);
        write(&root, "other.toml", "");
        let (code, text, ran) = verify(&root, &["--list"]);
        assert_eq!((code, ran.len()), (Some(0), 0), "{text}");
        assert!(
            text.contains("lint  Run sh  [another check covers it]"),
            "{text}"
        );
    }

    #[test]
    fn preview_keeps_required_checks_from_the_default_branch() {
        let root = project();
        let gates = GATES
            .replace("[[full]]\nid = \"test-integrity\"\ncheck = \"test-integrity\"\n", "")
            .replace("[[full]]\nid = \"protected-diff\"\ncheck = \"protected-diff\"\ndefer_to_ci = true\n", "")
            .replace("id = \"lint\"", "id = \"lint-2\"");
        write(&root, "harness/gates.toml", &gates);
        let (code, text, ran) = verify(&root, &["--list"]);
        assert_eq!((code, ran.len()), (Some(0), 0), "{text}");
        for (id, when) in [
            ("test-integrity", "selected locally"),
            ("protected-diff", "CI"),
            ("lint", "removed on this branch"),
        ] {
            let lines: Vec<_> = text
                .lines()
                .filter(|line| line.split_whitespace().next() == Some(id))
                .collect();
            assert_eq!(lines.len(), 1, "{id}: {text}");
            assert!(lines[0].contains(when), "{id}: {text}");
        }
    }

    #[test]
    fn a_tier_keeps_its_steps_and_its_output() {
        let root = project();
        let (_, fast, ran) = verify(&root, &["fast"]);
        assert_eq!(ran, ["lint"], "{fast}");
        assert!(
            fast.contains("only CI runs: audit\n") && !fast.contains("slowest checks"),
            "{fast}"
        );
        let (_, full, all) = verify(&root, &["full"]);
        assert_eq!(all, ["heavy", "named-fast"], "{full}");
        let (_, one, step) = verify(&root, &["full", "--step", "heavy", "--rerun"]);
        assert_eq!(step, ["heavy"], "{one}");
        assert_eq!(verify(&root, &["fast", "--step", "heavy"]).0, Some(2));
    }

    /// Stands in each line about what the change made worse.
    const WORSE: &str = "warning: new type escape: ";

    /// How a run says that it cannot judge the change.
    const UNKNOWN: &str = "note: what this change made worse is not known: ";

    /// The word and the exit code stay: the view informs, it does not judge.
    #[test]
    fn the_run_shows_what_the_change_made_worse() {
        let root = project();
        let clean = verify(&root, &[]).1;
        assert!(!clean.contains(WORSE), "{clean}");
        write(&root, "src/a.ts", "export const a = b as any;\n");
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|line| line.starts_with(WORSE));
        let at = at.unwrap_or_else(|| panic!("{text}"));
        assert_eq!(lines[at], "warning: new type escape: src/a.ts:1 `any`");
        assert!(
            lines
                .last()
                .unwrap()
                .starts_with("verify passed with warnings: this change (1 finding); "),
            "{text}"
        );
        for args in [&["lint"][..], &["fast"], &["full"]] {
            let (_, other, _) = verify(&root, args);
            assert!(!other.contains(WORSE), "{args:?}: {other}");
        }
        // A failing step comes first.
        let gates = GATES.replace("echo lint", "exit 3; echo lint");
        write(&root, "harness/gates.toml", &gates);
        let (wrong, failed, _) = verify(&root, &[]);
        assert_eq!(wrong, Some(1), "{failed}");
        assert!(!failed.contains(WORSE), "{failed}");
    }

    /// A wrong file at the merge base gives one line, not the whole report of the TOML reader.
    #[test]
    fn a_wrong_measures_file_is_one_line() {
        let root = project();
        git(&root, &["switch", "-q", "main"]);
        write(&root, "harness/measures.toml", "\"new copy\" = {\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "chore: measures"]);
        git(&root, &["switch", "-q", "-C", "feat/a"]);
        write(&root, "src/a.ts", "export const a = b as any;\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "feat: a"]);
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        let lines: Vec<&str> = text.lines().collect();
        let about = |line: &&&str| line.contains("harness/measures.toml");
        let named: Vec<_> = lines.iter().filter(about).collect();
        assert_eq!(named.len(), 1, "{text}");
        assert!(named[0].starts_with(UNKNOWN), "{text}");
        assert!(!text.contains(WORSE), "{text}");
        assert!(
            lines.last().unwrap().starts_with("verify passed: "),
            "{text}"
        );
    }

    /// Without a commit to compare with, silence would look like a good change.
    #[test]
    fn a_missing_merge_base_is_not_measured() {
        let root = project();
        git(&root, &["switch", "-q", "--orphan", "feat/b"]);
        git(&root, &["checkout", "-q", "feat/a", "--", "."]);
        write(&root, "src/a.ts", "export const a = b as any;\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "feat: other history"]);
        let (_, text, _) = verify(&root, &[]);
        let why = "(nothing to compare with: no merge base with main)";
        assert_eq!(text.matches(why).count(), 1, "{text}");
        assert!(!text.contains(WORSE), "{text}");

        // Without a check that says it, the run does.
        let integrity = "[[full]]\nid = \"test-integrity\"\ncheck = \"test-integrity\"\n";
        let gates = GATES.replace(integrity, "");
        for branch in ["main", "feat/b"] {
            git(&root, &["switch", "-q", branch]);
            write(&root, "harness/gates.toml", &gates);
            git(&root, &["commit", "-q", "-a", "-m", "ci: drop a check"]);
        }
        let (_, alone, _) = verify(&root, &[]);
        let shown = alone.lines().filter(|line| line.starts_with(UNKNOWN));
        assert_eq!(shown.count(), 1, "{alone}");
        assert!(!alone.contains(WORSE), "{alone}");
    }

    /// One more step of `[[fast]]`, with the row of its measure.
    fn add_step(root: &Path, step: &str, qm: &str, stage: &str) {
        let add = |path: &str, text: &str| {
            let old = std::fs::read_to_string(root.join(path)).unwrap();
            write(root, path, &format!("{old}{text}"));
        };
        add("harness/gates.toml", &format!("[[fast]]\n{step}\n"));
        let id = step.split('"').nth(1).unwrap();
        add(
            "harness/quality.toml",
            &format!(
                "[[row]]\nqm = \"{qm}\"\nstep = \"{id}\"\ntier = \"fast\"\nmode = \"{stage}\"\n\
                 stage = \"{stage}\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"sh\"\n"
            ),
        );
    }

    /// Makes what stands in the checkout the state of `main`, and starts the branch from it.
    fn settle(root: &Path) {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", "chore: settle"]);
        git(root, &["branch", "-q", "-f", "main"]);
        write(root, "src/a.txt", "three\n");
        git(root, &["commit", "-q", "-a", "-m", "feat: next"]);
    }

    /// The findings about the change itself, which no check has.
    fn listed(text: &str) -> Vec<&str> {
        let own = |line: &&str| line.starts_with("warning: ") && !line.contains("do not block");
        text.lines().filter(own).collect()
    }

    const VET: &str = "id = \"vet\"\nprogram = \"sh\"\nargs = [\"vet.sh\"]\nparser = \"lines\"\n\
                       pattern = \"^(?P<path>[^:]+):(?P<line>[0-9]+): (?P<msg>.+)$\"\n\
                       measure = \"QM-02\"\nreport_only = true\ntimeout_s = 30";

    /// A tool that looks at the whole repository, or that broke, says nothing about the change.
    #[test]
    fn a_report_step_keeps_its_row_and_stays_out_of_the_list() {
        let root = project();
        add_step(&root, VET, "QM-02", "report");
        let old = "for n in 1 2 3 4 5; do echo \"src/a.txt:$n: weak part $n\"; done; exit 1\n";
        write(&root, "vet.sh", old);
        settle(&root);
        write(&root, "src/a.ts", "export const a = b as any;\n");
        let (code, text, _) = verify(&root, &["--rerun"]);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("warning[vet]: 5 findings\n"), "{text}");
        assert!(text.contains("  --> src/a.txt:3: weak part 3\n"), "{text}");
        assert!(text.contains("vet.log"), "{text}");
        let new = ["warning: new type escape: src/a.ts:1 `any`"];
        assert_eq!(listed(&text), new, "{text}");

        write(&root, "vet.sh", "echo cannot reach the service; exit 1\n");
        let (broken_code, broken, _) = verify(&root, &["--rerun"]);
        assert_eq!(broken_code, Some(0), "{broken}");
        let row = "warning[vet]: did not finish, so it checked nothing";
        assert!(
            broken.contains(row) && broken.contains("vet.log"),
            "{broken}"
        );
        assert_eq!(listed(&broken), new, "{broken}");
    }

    #[test]
    fn a_secret_that_a_trailer_excuses_keeps_its_row() {
        let root = project();
        add_step(
            &root,
            "id = \"secrets\"\ncheck = \"secrets\"",
            "QM-214",
            "gate",
        );
        let quality = std::fs::read_to_string(root.join("harness/quality.toml")).unwrap();
        let row = quality.rsplit("[[row]]").next().unwrap();
        let row = row
            .replace("QM-214", "QM-214.disclosed")
            .replace("\"gate\"", "\"report\"");
        let quality = format!("{quality}[[row]]{row}");
        write(&root, "harness/quality.toml", &quality);
        settle(&root);
        write(&root, "src/k.py", "KEY = \"\"\n");
        git(&root, &["add", "-A"]);
        let why = "feat: key\n\nNot-a-secret: src/k.py a made-up value for the parser of the demo";
        git(&root, &["commit", "-q", "-m", why]);
        // In two parts, so that this file holds no such text. No commit gets it.
        let key = format!("KEY = \"AKIA{}\"\n", "Q3ZT7WLM2XKD5VBN");
        write(&root, "src/k.py", &key);
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("warning[secrets]: new secret"), "{text}");
        assert!(text.contains("  --> src/k.py:1\n"), "{text}");
        assert!(text.contains("trailer calls this a false alarm"), "{text}");
        assert!(listed(&text).is_empty(), "{text}");
    }

    /// The list has the copy. Only the row knows that a file was not compared.
    #[test]
    fn a_copy_in_the_list_does_not_hide_an_unread_file() {
        let root = project();
        add_step(
            &root,
            "id = \"duplicates\"\ncheck = \"duplicates\"",
            "QM-22",
            "report",
        );
        settle(&root);
        let body = "\
fn load(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(\"names.txt\")).unwrap_or_default();
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        names.push(line.to_ascii_lowercase());
    }
    names.sort();
    names
}
";
        write(&root, "src/one.rs", body);
        write(&root, "src/two.rs", body);
        let (_, whole, _) = verify(&root, &[]);
        let copies = |text: &str| text.matches("new copy: ").count();
        assert_eq!(copies(&whole), 1, "{whole}");
        assert!(!whole.contains("[duplicates]"), "said twice: {whole}");

        write(&root, "src/big.py", &"#".repeat(9 << 20));
        let (code, text, _) = verify(&root, &[]);
        assert_eq!(code, Some(0), "{text}");
        assert_eq!(copies(&text), 1, "{text}");
        assert_eq!(text.matches("[duplicates]: ").count(), 1, "{text}");
        assert!(
            text.contains("warning[duplicates]: 1 of 3 files was not read\n"),
            "{text}"
        );
        assert!(text.contains("too large: src/big.py"), "{text}");
        assert!(text.contains("duplicates.log"), "{text}");
    }

    /// The step only reports, so a project whose one source file has no readable text stays green.
    #[test]
    fn a_project_without_a_readable_source_file_stays_green() {
        type Make = fn(&Path);
        let cases: [(&str, Make); 4] = [
            ("not readable as text: src/a.py", |root| {
                std::fs::write(root.join("src/a.py"), b"NAME = 'caf\xe9'\n").unwrap();
            }),
            ("too large: src/a.py", |root| {
                write(root, "src/a.py", &"#".repeat(9 << 20));
            }),
            ("Git hides edits of this file: src/a.py", |root| {
                write(root, "src/a.py", "A = 1\n");
            }),
            // Its target is no code of this project, and the change left it alone.
            ("", |root| {
                std::os::unix::fs::symlink("a.txt", root.join("src/a.py")).unwrap();
            }),
        ];
        for (named, make) in cases {
            let root = project();
            let gates = std::fs::read_to_string(root.join("harness/gates.toml")).unwrap();
            let step = "[[fast]]\nid = \"measures\"\ncheck = \"measures\"\nreport_only = true\n";
            write(&root, "harness/gates.toml", &format!("{gates}{step}"));
            make(&root);
            settle(&root);
            if named.starts_with("Git hides") {
                git(&root, &["update-index", "--skip-worktree", "src/a.py"]);
                std::fs::remove_file(root.join("src/a.py")).unwrap();
            }
            write(&root, "notes.md", "# Notes\n\nA note.\n");
            let (code, text, _) = verify(&root, &[]);
            assert_eq!(code, Some(0), "{named}: {text}");
            let note = named
                .split_once(": ")
                .map_or_else(String::new, |(why, file)| {
                    format!("1 file was not read in full: {file} ({why}); more: ")
                });
            assert!(text.contains(&note), "{named}: {text}");
            assert_eq!(
                text.contains("not read in full"),
                !named.is_empty(),
                "{text}"
            );
            assert!(!text.contains("[duplicates] skip"), "{named}: {text}");
        }
    }

    /// `harness verify | head -1` closes the pipe early. The exit code still says how the run ended.
    #[test]
    fn a_reader_that_leaves_changes_no_exit_code() {
        let root = project();
        for (check, wanted) in [("lint", 0), ("broken", 1)] {
            let gates = GATES.replace(
                "id = \"other-files\"\nprogram = \"sh\"\nargs = [\"-c\", \"echo other",
                "id = \"broken\"\nprogram = \"sh\"\nargs = [\"-c\", \"exit 1; echo other",
            );
            write(&root, "harness/gates.toml", &gates);
            let mut run = Command::new(env!("CARGO_BIN_EXE_harness"));
            run.args(["verify", check])
                .current_dir(&root)
                .env_remove("CI")
                .env_remove("GITHUB_ACTIONS")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            let mut child = run.spawn().unwrap();
            drop(child.stdout.take());
            let done = child.wait_with_output().unwrap();
            let said = String::from_utf8(done.stderr).unwrap();
            assert_eq!((done.status.code(), &*said), (Some(wanted), ""), "{check}");
        }
    }

    /// A staged run reads a copy that is gone afterwards. A person needs the file in the project, and
    /// the line that is staged.
    #[test]
    fn a_linter_shows_the_column_and_line_from_the_tree_it_checked() {
        let gates = GATES
            .replacen(
                "echo lint >> .harness/runs",
                "echo 'src/a.txt:2:5: unknown name'; exit 1",
                1,
            )
            .replacen(
                "parser = \"exit-code\"",
                r#"parser = "lines"
pattern = "^(?P<path>[^:]+):(?P<line>[0-9]+):[0-9]+: (?P<msg>.+)$""#,
                1,
            );
        let root = project_of(&gates, |quality| quality);
        write(&root, "src/a.txt", "first\n    in_index()\n");
        git(&root, &["add", "src/a.txt"]);
        write(&root, "src/a.txt", "first\n    on_disk()\n");
        for (args, present, absent) in [
            (&["lint", "--staged"][..], "in_index()", "on_disk()"),
            (&["lint"], "on_disk()", "in_index()"),
        ] {
            let (code, text, _) = verify(&root, args);
            assert_eq!(code, Some(1), "{text}");
            let frame = format!("  --> src/a.txt:2:5\n  |\n2 |     {present}\n  |     ^\n");
            assert!(text.contains(&frame) && !text.contains(absent), "{text}");
        }
    }

    #[test]
    fn a_broken_staged_link_marks_the_target_after_unicode_text() {
        let root = project();
        write(&root, "README.md", "# Demo\n\nÉ [guide](gone.md)\n");
        git(&root, &["add", "README.md"]);
        write(&root, "README.md", "# Demo\n");
        let (code, text, _) = verify(&root, &["links", "--staged"]);
        assert_eq!(code, Some(1), "{text}");
        assert!(
            text.contains(
                "  --> README.md:3:11\n  |\n3 | É [guide](gone.md)\n  |           ^^^^^^^\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_wrong_staged_setting_names_the_file_of_the_project() {
        let root = project();
        write(
            &root,
            "harness/gates.toml",
            &GATES.replacen("program", "progam", 1),
        );
        git(&root, &["add", "-A"]);
        write(&root, "harness/gates.toml", GATES);
        let (code, text, _) = verify(&root, &["--staged"]);
        assert_eq!(code, Some(3), "{text}");
        assert!(
            text.contains("  --> harness/gates.toml:6:1\n  |\n6 | progam = \"sh\"\n"),
            "{text}"
        );
        assert!(
            text.ends_with("verify did not run: harness/gates.toml is not valid\n"),
            "{text}"
        );
        assert!(!text.contains("harness-staged"), "{text}");
    }
}
