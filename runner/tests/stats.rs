//! Check the counts that `harness stats` shows for local records and Git history.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use std::path::Path;
    use std::process::Command;
    use std::time::Duration;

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
            .env("LANG", "C")
            .env("HARNESS_SESSION", "note-only")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_COMMITTER_DATE", "2026-01-05T00:00:00Z")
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

    /// A commit that adds a code file.
    fn commit(repo: &Path, subject: &str) {
        std::fs::write(repo.join(format!("{}.rs", subject.len())), "one\n").unwrap();
        run(repo, "git", &["add", "-A"]);
        run(repo, "git", &["commit", "-m", subject]);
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
        let report = run(&root, HARNESS, &["stats", "--since", "2026-01-01"]);
        assert!(report.contains("(n=3)"), "{report}");
        assert!(
            report.contains("not measured: no session files"),
            "{report}"
        );
    }

    /// A line of a session file, with the text that the report must never show.
    fn line(id: usize, day: &str, kind: &str, rest: &str) -> String {
        format!(
            r#"{{"type":"{kind}","uuid":"u{id}","timestamp":"2026-01-{day}T10:00:00.000Z",{rest}}}"#
        ) + "\n"
    }

    #[test]
    fn counts_the_sessions_of_this_checkout_without_their_text() {
        let root = project("sessions");
        std::fs::remove_file(root.join("harness/workspace.toml")).unwrap();
        run(&root, "git", &["init", "-b", "trunk", "."]);
        std::fs::write(root.join(".gitignore"), "/.claude/\n").unwrap();
        for at in 0..10 {
            commit(&root, &format!("feat: {}", "x".repeat(at)));
        }
        let person = r#""origin":{"kind":"human"},"message":{"content":"PRIVATE"}"#;
        let answer = |id: &str, tokens: usize| {
            format!(r#""message":{{"id":"{id}","usage":{{"output_tokens":{tokens}}}}}"#)
        };
        let mut main = line(1, "02", "user", person);
        for (id, kind, rest) in [
            (2, "user", person.to_owned()),
            (2, "user", person.to_owned()),
            (3, "attachment", format!(r#""attachment":{{{person}}}"#)),
            (4, "user", format!(r#""isMeta":true,{person}"#)),
            (5, "user", r#""origin":{"kind":"coordinator"}"#.to_owned()),
            (
                6,
                "user",
                r#""message":{"content":[{"type":"tool_result"}]}"#.to_owned(),
            ),
            (7, "assistant", answer("m1", 100)),
            (8, "assistant", answer("m1", 100)),
        ] {
            main += &line(id, "05", kind, &rest);
        }
        main += "{\"type\":\"user\",\"origin\":{\"kind\":\"human\"";
        let name = root.canonicalize().unwrap();
        let name = name
            .to_str()
            .unwrap()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let projects = root.join(".claude/projects");
        let agents = projects.join(&name).join("PRIVATE/subagents/workflows/one");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::create_dir_all(projects.join("other")).unwrap();
        std::fs::write(projects.join(&name).join("PRIVATE.jsonl"), &main).unwrap();
        std::fs::write(projects.join("other/a.jsonl"), &main).unwrap();
        let agent = line(9, "05", "user", person) + &line(10, "05", "assistant", &answer("m2", 23));
        std::fs::write(agents.join("agent.jsonl"), agent).unwrap();
        // Written on 5 January, from 2 January on. Claude Code can have deleted the files that
        // nobody used since then, so an old line does not show that all are there.
        let used = |path: &Path, day: u64| {
            let time = std::time::UNIX_EPOCH + Duration::from_secs(1_767_225_600 + day * 86_400);
            let file = std::fs::File::options().append(true).open(path).unwrap();
            file.set_modified(time).unwrap();
        };
        used(&projects.join(&name).join("PRIVATE.jsonl"), 4);
        used(&agents.join("agent.jsonl"), 4);
        let partly = run(&root, HARNESS, &["stats", "--since", "2026-01-03"]);
        assert!(
            partly.contains("not measured: files from 2026-01-05"),
            "{partly}"
        );
        let old = projects.join(&name).join("old.jsonl");
        std::fs::write(&old, line(11, "02", "user", person)).unwrap();
        used(&old, 1);

        let report = run(&root, HARNESS, &["stats", "--since", "2026-01-03"]);
        let row = |start: &str| {
            let found = report.lines().find(|line| line.starts_with(start));
            found.unwrap_or_else(|| panic!("{report}")).to_owned()
        };
        assert!(row("2 ").contains("| 0.2 (n=10) "), "{report}");
        assert!(row("3 ").contains("| 12.3 (n=10) "), "{report}");
        assert!(row("3 ").ends_with("| too few"), "{report}");
        assert!(
            report.contains("Skipped 1 broken session lines."),
            "{report}"
        );
        assert!(!report.contains("PRIVATE"), "{report}");

        // The files do not reach back to the start: no number, and never 0.
        let early = run(&root, HARNESS, &["stats", "--since", "2026-01-01"]);
        assert!(
            early.contains("not measured: files from 2026-01-02"),
            "{early}"
        );
        assert!(!early.contains(" 0.0 "), "{early}");
    }

    #[test]
    fn compares_the_waits_of_two_periods() {
        let root = project("waits");
        // A run of some steps has no time, and the full tier is another wait.
        let wait = |day: &str, check: &str, time: &str| {
            format!(
                r#"{{"ts":"2026-01-{day}T10:00:00Z","session":"s","repo":"r","harness_version":"1","kind":"run","check":"{check}","rules":[],"class":"run","summary":"x"{time}}}"#
            ) + "\n"
        };
        let runs = wait("02", "fast", r#","wall_ms":9000"#).repeat(10)
            + &wait("05", "fast", r#","wall_ms":4000"#).repeat(10)
            + &wait("05", "fast", "").repeat(20)
            + &wait("05", "full", r#","wall_ms":900000"#).repeat(20);
        std::fs::create_dir_all(root.join(".harness/ledger")).unwrap();
        std::fs::write(root.join(".harness/ledger/run.jsonl"), runs).unwrap();
        let report = run(&root, HARNESS, &["stats", "--since", "2026-01-03"]);
        let four = report.lines().find(|line| line.starts_with("4 ")).unwrap();
        assert!(four.contains("| 4.0 s, 5 % above 4.0 s (n=10) "), "{four}");
        assert!(four.contains("| 9.0 s, 5 % above 9.0 s (n=10) "), "{four}");
        assert!(four.ends_with("| better"), "{four}");
    }
}
