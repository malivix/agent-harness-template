//! Verify the evidence for a planted test with the runner's command line.

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use harness_runner::ledger::{self, Class, Entry};

    fn project(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("improve-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(root.join("harness")).unwrap();
        std::fs::write(
            root.join("harness/project.toml"),
            "[workspace]\nlayout = \"folder\"\nvcs = \"none\"\n",
        )
        .unwrap();
        root
    }

    fn run(root: &Path, args: &[&str]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_harness"));
        command.env_clear();
        for key in ["PATH", "SYSTEMROOT"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command
            .env("HOME", root)
            .env("HARNESS_SESSION", "trial")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn write_steps(root: &Path) {
        let mut gates = "version = 1\n[repo]\ndefault_branch = \"main\"\n".to_owned();
        let mut quality = "version = 1\n".to_owned();
        for (step, message, report) in [
            ("signal", "warning", false),
            ("control", "ok", false),
            ("advisory", "warning", true),
        ] {
            write!(
                gates,
                r#"
[[scheduled]]
id = "{step}"
report_only = {report}
program = "sh"
args = ["-c", "echo {message}"]
parser = "lines"
pattern = "^(?P<msg>warning)$"
measure = "QM-38"
timeout_s = 5
"#
            )
            .unwrap();
            write!(
                quality,
                r#"
[[row]]
qm = "QM-38"
step = "{step}"
tier = "scheduled"
mode = "report"
stage = "report"
threshold = "0"
direction = "down"
tool = "sh"
"#
            )
            .unwrap();
        }
        std::fs::write(root.join("harness/gates.toml"), gates).unwrap();
        std::fs::write(root.join("harness/quality.toml"), quality).unwrap();
    }

    #[test]
    fn one_warning_rules_out_a_planted_test_even_after_ten_clean_results() {
        let root = project("warnings");
        write_steps(&root);
        // All steps qualify before the run. Dropping a warning would
        // incorrectly leave the step eligible for a proposal.
        let mut history = Entry::new("run", "scheduled", Class::Run, 1_795_000_000);
        history.repo = ledger::repo_name(&root);
        history.steps = vec![
            ("signal".to_owned(), "clean".to_owned()),
            ("control".to_owned(), "clean".to_owned()),
            ("advisory".to_owned(), "clean".to_owned()),
        ];
        for _ in 0..10 {
            ledger::append(&root, &history).unwrap();
        }
        let flags = [
            "verify",
            "scheduled",
            "--step",
            "signal",
            "--step",
            "control",
            "--step",
            "advisory",
        ];
        run(&root, &flags);
        let rows = ledger::read_all(&root);
        assert_eq!(rows.len(), 11);
        assert_eq!(
            rows[10].entry.steps,
            [
                ("signal".to_owned(), "findings".to_owned()),
                ("control".to_owned(), "clean".to_owned()),
                ("advisory".to_owned(), "report".to_owned())
            ]
        );
        let first = run(&root, &["improve"]);
        assert!(first.contains("planted-test-run-control.md"), "{first}");
        assert!(!first.contains("planted-test-run-signal.md"), "{first}");
        assert!(!first.contains("planted-test-run-advisory.md"), "{first}");
        let again = run(&root, &["improve"]);
        assert!(again.contains("0 proposals written"), "{again}");
        assert!(again.contains("planted-test-run-control"), "{again}");
        assert!(again.contains("pending evidence"), "{again}");
        assert!(!again.contains("retire-run"), "{again}");
    }

    #[test]
    fn failures_without_an_identity_cannot_establish_recurrence() {
        let root = project("anonymous");
        let mut entry = Entry::new("verify", "unit", Class::TestFail, 1_795_000_000);
        entry.repo = "demo".into();
        entry.rules = vec!["QM-38".into()];
        for _ in 0..2 {
            ledger::append(&root, &entry).unwrap();
        }
        let report = run(&root, &["improve"]);
        assert!(report.contains("0 candidates"), "{report}");
        assert!(report.contains("identity unknown"), "{report}");
        entry.session = Some("one".into());
        ledger::append(&root, &entry).unwrap();
        let mixed = run(&root, &["improve"]);
        assert!(mixed.contains("0 candidates"), "{mixed}");
    }

    #[test]
    fn a_workspace_keeps_each_repository_proposal_across_reruns() {
        let root = project("scope");
        std::fs::write(
            root.join("harness/workspace.toml"),
            "version = 1\n[[repo]]\npath = 'one'\n[[repo]]\npath = 'two'\n",
        )
        .unwrap();
        for repo in ["one", "two"] {
            std::fs::create_dir(root.join(repo)).unwrap();
            for head in ["aa", "bb"] {
                let mut entry = Entry::new("verify", "unit", Class::TestFail, 1_795_000_000);
                entry.repo = repo.into();
                entry.rules = vec!["QM-38".into()];
                entry.head = Some(head.into());
                ledger::append(&root, &entry).unwrap();
            }
        }
        let first = run(&root, &["improve"]);
        assert!(first.contains("2 proposals written"), "{first}");
        let again = run(&root, &["improve"]);
        assert!(again.contains("0 proposals written"), "{again}");
        let proposals = std::fs::read_dir(root.join("docs/harness/proposals"))
            .unwrap()
            .map(|p| std::fs::read_to_string(p.unwrap().path()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(proposals.len(), 2);
        for repo in ["one", "two"] {
            assert_eq!(
                proposals
                    .iter()
                    .filter(|s| s.contains(&format!("Repository: {repo}\n")))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn older_pass_records_do_not_establish_a_clean_history() {
        let root = project("legacy");
        let mut entry = Entry::new("run", "scheduled", Class::Run, 1_795_000_000);
        entry.repo = "demo".to_owned();
        entry.steps = vec![("unit".to_owned(), "pass".to_owned())];
        for _ in 0..10 {
            ledger::append(&root, &entry).unwrap();
        }
        let report = run(&root, &["improve"]);
        assert!(report.contains("10 records read, 0 candidates"), "{report}");
    }
}
