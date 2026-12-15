//! Ruling R-19: a fast tier whose `timeout_s` values sum past the 480 s deadline is not
//! refused. `verify` runs the steps it plans, notes the overrun, and keeps the deadline.
//! R-298: a local reader can receive one provisional result while the gate continues.

#[cfg(test)]
mod tests {
    use harness_runner::scaffold::source::own_repo;

    use std::path::{Path, PathBuf};
    use std::process::Command;

    const PROJECT: &str = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"none\"\n";

    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "one"
program = "sh"
args = ["-c", "true"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 300

[[fast]]
id = "two"
program = "sh"
args = ["-c", "true"]
parser = "exit-code"
measure = "QM-01"
timeout_s = 300
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "one"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"

[[row]]
qm = "QM-01"
step = "two"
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

    fn folder(case: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("harness-fast-budget-{case}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(&root, "AGENTS.md", AGENTS);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        root
    }

    #[test]
    fn an_over_budget_fast_tier_runs_and_says_so() {
        let root = folder("default");
        let (code, text) = fast(&root);
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains("budget: the planned fast steps allow 600 s"),
            "{text}"
        );
        assert!(text.contains("4 passed"), "{text}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn fast(root: &Path) -> (Option<i32>, String) {
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(["verify", "fast"])
            .current_dir(root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    #[test]
    fn fast_deadline_changes_the_warning_and_the_actual_clock() {
        let root = folder("deadline");
        let project = |limit| format!("{PROJECT}[repo]\nfast_deadline_s = {limit}\n");
        write(&root, "harness/project.toml", &project(600));
        let (code, text) = fast(&root);
        assert_eq!(code, Some(0), "{text}");
        assert!(!text.contains("budget:"), "{text}");
        assert!(text.contains("4 passed"), "{text}");

        write(&root, "harness/project.toml", &project(1));
        write(
            &root,
            "harness/gates.toml",
            &GATES.replacen("\"true\"", "\"exec sleep 3\"", 1),
        );
        let (timeout_code, summary) = fast(&root);
        assert_eq!(timeout_code, Some(1), "{summary}");
        assert!(summary.contains("over the 1 s deadline"), "{summary}");
        assert!(summary.contains("timeout"), "{summary}");
        assert!(summary.contains("did not start"), "{summary}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    mod notice {
        use super::{GATES, folder, own_repo, write};
        use std::os::unix::fs::DirBuilderExt;
        use std::os::unix::net::UnixDatagram;
        use std::path::{Path, PathBuf};
        use std::process::{Command, Stdio};
        use std::time::Duration;

        fn listen(name: &str) -> (PathBuf, UnixDatagram) {
            // Keep the address shorter than the Unix socket path limit on macOS.
            let dir = Path::new("/tmp").join(format!("harness-{name}-{}", std::process::id()));
            std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
            let path = dir.join("notice");
            let receiver = UnixDatagram::bind(&path).unwrap();
            (path, receiver)
        }

        fn close(path: &Path) {
            std::fs::remove_file(path).unwrap();
            std::fs::remove_dir(path.parent().unwrap()).unwrap();
        }

        fn command(root: &Path, path: &Path) -> Command {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_harness"));
            own_repo(&mut cmd)
                .current_dir(root)
                .env_remove("CI")
                .env_remove("GITHUB_ACTIONS")
                .env("HARNESS_SESSION", "reader")
                .env("HARNESS_NOTICE_SOCKET", path)
                .args(["verify", "fast"]);
            cmd
        }

        #[test]
        fn first_notice_precedes_the_next_steps_end_and_does_not_replace_the_gate() {
            let root = folder("notice");
            let (path, receiver) = listen("notice");
            receiver
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let gates = GATES
                .replacen("true", "echo private-detail; exit 1", 1)
                .replace("true", "i=0; while [ $i -lt 100 ]; do if test -f ack; then touch observed; break; fi; i=$((i+1)); sleep 0.02; done; exit 1");
            write(&root, "harness/gates.toml", &gates);
            let child = command(&root, &path)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut buf = [0; 128];
            let message = receiver.recv(&mut buf);
            if message.is_ok() {
                write(&root, "ack", "");
            }
            let output = child.wait_with_output().unwrap();
            close(&path);
            let text = String::from_utf8_lossy(&output.stdout);
            assert_eq!(output.status.code(), Some(1), "{text}");
            assert!(text.contains("2 failed"), "{text}");
            assert!(!text.contains("provisional"), "{text}");
            assert_eq!(&buf[..message.unwrap()], b"provisional FAIL one");
            assert!(root.join("observed").is_file());
            receiver.set_nonblocking(true).unwrap();
            assert_eq!(
                receiver.recv(&mut buf).unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            std::fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn disconnected_reader_leaves_a_diagnostic_and_does_not_skip_the_next_step() {
            let root = folder("closed");
            let (path, receiver) = listen("closed");
            drop(receiver);
            write(
                &root,
                "harness/gates.toml",
                &GATES
                    .replacen("true", "exit 1", 1)
                    .replace("true", "touch done"),
            );
            let output = command(&root, &path).output().unwrap();
            close(&path);
            assert_eq!(output.status.code(), Some(1));
            assert!(root.join("done").exists());
            let mut runs = std::fs::read_dir(root.join(".artifacts/verify")).unwrap();
            let run = runs.next().unwrap().unwrap().path();
            let note = std::fs::read_to_string(run.join("notice.log")).unwrap();
            assert!(note.starts_with("1 notice unavailable"));
            assert!(!note.contains(&path.to_string_lossy()[..]));
            std::fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn stale_advisory_and_assignable_results_stay_quiet() {
            let root = folder("quiet");
            let (path, receiver) = listen("quiet");
            receiver.set_nonblocking(true).unwrap();
            write(
                &root,
                ".harness/out/quality/one.json",
                r#"{"state":"fail","step":"one","examined":1,"findings":[]}"#,
            );
            let clean = command(&root, &path).output().unwrap();
            assert!(clean.status.success());
            let failed = GATES.replacen("true", "exit 1", 1);
            write(&root, "harness/gates.toml", &failed);
            let report = command(&root, &path).arg("--report-only").output().unwrap();
            assert!(report.status.success());
            let ci = command(&root, &path).env("CI", "true").output().unwrap();
            assert_eq!(ci.status.code(), Some(1));
            let advisory = failed.replacen("id = \"one\"", "id = \"one\"\nreport_only = true", 1);
            write(&root, "harness/gates.toml", &advisory);
            let report_step = command(&root, &path).output().unwrap();
            assert!(report_step.status.success(), "{report_step:?}");
            let named = failed
                .replace("exit 1", "echo src/a:issue; exit 1")
                .replacen(
                    "parser = \"exit-code\"",
                    "parser = \"lines\"\npattern = '^(?P<path>[^:]+):(?P<msg>.+)$'",
                    1,
                );
            write(&root, "harness/gates.toml", &named);
            let lease = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .current_dir(&root)
                .args(["lease", "take", "src/a", "--session", "other"])
                .output()
                .unwrap();
            assert!(lease.status.success());
            let assigned = command(&root, &path).output().unwrap();
            assert!(String::from_utf8_lossy(&assigned.stdout).contains("1 THEIRS"));
            close(&path);
            assert_eq!(
                receiver.recv(&mut [0; 128]).unwrap_err().kind(),
                std::io::ErrorKind::WouldBlock
            );
            std::fs::remove_dir_all(&root).unwrap();
        }
    }
}
