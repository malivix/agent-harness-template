//! Check the counts that `harness stats` shows for local records and Git history.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use harness_runner::ledger::{self, Class, Entry};

    fn project(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("stats-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(root.join("harness")).unwrap();
        std::fs::write(root.join("harness/workspace.toml"), "version = 1\n").unwrap();
        root
    }

    fn run(root: &Path, program: &str, args: &[&str]) -> String {
        let mut command = Command::new(program);
        command.env_clear();
        for key in ["PATH", "SYSTEMROOT"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command
            .current_dir(root)
            .env("HOME", root)
            .env("HARNESS_SESSION", "note-only")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "fixture")
            .env("GIT_COMMITTER_NAME", "fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    const HARNESS: &str = env!("CARGO_BIN_EXE_harness");

    fn ten_sessions(root: &Path) {
        for id in 0..10 {
            let mut entry = Entry::new("run", "fast", Class::Run, 1_795_000_000);
            entry.session = Some(format!("s{id}"));
            ledger::append(root, &entry).unwrap();
        }
    }

    #[test]
    fn notes_do_not_change_rates_or_failure_counts() {
        let root = project("notes");
        ten_sessions(&root);
        let mut question = Entry::new("owner", "owner-queue", Class::Question, 1_795_000_000);
        question.session = Some("s0".to_owned());
        ledger::append(&root, &question).unwrap();
        let before = run(&root, HARNESS, &["stats"]);
        assert!(
            before.contains("questions per session: 0.10 (n=10)"),
            "{before}"
        );
        for class in ["question", "blocked", "policy-deny"] {
            run(
                &root,
                HARNESS,
                &[
                    "ledger",
                    "add",
                    "--class",
                    class,
                    "--check",
                    "test",
                    "--summary",
                    "note",
                ],
            );
        }
        let after = run(&root, HARNESS, &["stats"]);
        assert_eq!(before, after);
        assert!(after.contains("Owner contact is unknown."), "{after}");
    }

    #[test]
    fn unnamed_events_stay_visible_outside_session_rates() {
        let root = project("sessions");
        ten_sessions(&root);
        for (kind, class) in [("owner", Class::Question), ("verify", Class::PolicyDeny)] {
            ledger::append(&root, &Entry::new(kind, "test", class, 1_795_000_000)).unwrap();
        }
        let report = run(&root, HARNESS, &["stats"]);
        assert!(
            report.contains("questions per session: 0.00 (n=10)"),
            "{report}"
        );
        assert!(
            report.contains("denials per session: 0.00 (n=10)"),
            "{report}"
        );
        assert!(report.contains("policy-deny: 1"), "{report}");
        assert!(report.contains("Records without a session: 2"), "{report}");
    }

    fn commit(repo: &Path, subject: &str) {
        run(repo, "git", &["commit", "--allow-empty", "-m", subject]);
    }

    #[test]
    fn counts_distinct_pr_numbers_per_repository_on_the_first_parent() {
        let root = project("history");
        std::fs::write(
            root.join("harness/workspace.toml"),
            "version = 1\n[[repo]]\npath = 'one'\n[[repo]]\npath = 'two'\n",
        )
        .unwrap();
        for name in ["one", "two"] {
            run(&root, "git", &["init", "-b", "trunk", name]);
            commit(&root.join(name), "fix: first change (#3)");
        }
        let one = root.join("one");
        commit(&one, "fix: repeated reference (#3)");
        commit(&one, "Merge pull request #99 from example/fake");
        let before = run(&root, HARNESS, &["stats"]);
        assert!(before.contains("2 merged PRs"), "{before}");

        run(&one, "git", &["checkout", "-b", "topic"]);
        commit(&one, "fix: side commit (#5)");
        run(&one, "git", &["checkout", "trunk"]);
        run(
            &one,
            "git",
            &[
                "merge",
                "--no-ff",
                "topic",
                "-m",
                "Merge pull request #4 from example/topic",
            ],
        );
        let after = run(&root, HARNESS, &["stats"]);
        assert!(after.contains("3 merged PRs"), "{after}");
        assert!(after.contains("local Git history"), "{after}");
    }
}
