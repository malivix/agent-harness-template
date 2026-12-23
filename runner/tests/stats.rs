//! Check the counts that `harness stats` shows for local records and Git history.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use std::path::Path;
    use std::process::Command;

    use harness_runner::ledger::{self, Class, Entry};

    fn project(name: &str) -> Scratch {
        let root = Scratch::new(&format!("stats-{name}-{}", std::process::id()));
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

    #[test]
    fn notes_do_not_count() {
        let root = project("notes");
        let failed = Entry::new("verify", "unit", Class::TestFail, 1_795_000_000);
        ledger::append(&root, &failed).unwrap();
        let before = run(&root, HARNESS, &["stats"]);
        assert!(before.contains("failures by step: unit 1\n"), "{before}");
        for class in ["question", "blocked", "policy-deny"] {
            let note = [
                "ledger",
                "add",
                "--class",
                class,
                "--check",
                "test",
                "--summary",
                "note",
            ];
            run(&root, HARNESS, &note);
        }
        assert_eq!(before, run(&root, HARNESS, &["stats"]));
    }

    fn commit(repo: &Path, subject: &str) {
        run(repo, "git", &["commit", "--allow-empty", "-m", subject]);
    }

    #[test]
    fn counts_the_first_parent_commits_of_each_repository() {
        let root = project("history");
        std::fs::write(
            root.join("harness/workspace.toml"),
            "version = 1\n[[repo]]\npath = 'one'\n[[repo]]\npath = 'two'\n",
        )
        .unwrap();
        for name in ["one", "two"] {
            run(&root, "git", &["init", "-b", "trunk", name]);
            commit(&root.join(name), "feat: no number");
        }
        let one = root.join("one");
        run(&one, "git", &["checkout", "-b", "topic"]);
        commit(&one, "fix: first side commit");
        commit(&one, "fix: second side commit");
        run(&one, "git", &["checkout", "trunk"]);
        run(
            &one,
            "git",
            &["merge", "--no-ff", "topic", "-m", "Merge topic"],
        );
        let report = run(&root, HARNESS, &["stats"]);
        assert!(report.contains("merged changes: 3 on "), "{report}");
    }
}
