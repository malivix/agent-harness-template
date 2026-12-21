//! Checks the two agent hook files against harness.md sections 5.1 and 5.2, and the shared
//! agent-file links of HAR-06.
//!
//! `.claude/settings.json` and `.codex/hooks.json` are read as JSON. Each hook command must
//! equal the command form of section 5.1 byte for byte, with only the hook name changed.

/// The helpers sit in a test module, so the test allowances of `clippy.toml` cover them.
#[cfg(test)]
mod tests {

    /// The nexo checkout this round-trip test reads, from `NEXO_DIR`. The tests are
    /// `#[ignore]`d so a plain `cargo test` lists them as ignored, never as passed; run them
    /// with `NEXO_DIR=<nexo checkout> cargo test -- --ignored`.
    fn nexo_dir() -> std::path::PathBuf {
        let dir =
            std::env::var_os("NEXO_DIR").expect("round-trip test: set NEXO_DIR to a nexo checkout");
        std::path::PathBuf::from(dir)
    }
    use std::path::PathBuf;

    use serde_json::Value;

    /// The command form of harness.md section 5.1, for every hook.
    const FORM: &str = "cd \"$(git rev-parse --path-format=absolute --git-common-dir)/..\" && cargo xtask hook format";

    /// The part of [`FORM`] that moves to the main checkout.
    const TO_MAIN: &str = "cd \"$(git rev-parse --path-format=absolute --git-common-dir)/..\"";

    /// The Claude Code edit tools of section 5.2.
    const CLAUDE_EDITS: &str = "Edit|Write|MultiEdit|NotebookEdit";
    /// The Claude Code edit tools of the `clippy` row of section 5.2.
    const CLAUDE_RUST_EDITS: &str = "Edit|Write|MultiEdit";
    /// The Codex edit tools of section 5.2.
    const CODEX_EDITS: &str = "^(apply_patch|Edit|Write)$";

    /// One row of the hook table of section 5.2, for both agents.
    struct Row {
        claude_event: &'static str,
        claude_matcher: Option<&'static str>,
        codex_event: &'static str,
        codex_matcher: Option<&'static str>,
        hook: &'static str,
        /// False when Claude Code has no hook for the row (owner decision 2026-11-30).
        claude_hooked: bool,
    }

    const ROWS: [Row; 4] = [
        Row {
            claude_event: "PostToolUse",
            claude_matcher: Some(CLAUDE_EDITS),
            codex_event: "PostToolUse",
            codex_matcher: Some(CODEX_EDITS),
            hook: "format",
            claude_hooked: true,
        },
        Row {
            claude_event: "PostToolUse",
            claude_matcher: Some(CLAUDE_RUST_EDITS),
            codex_event: "PostToolUse",
            codex_matcher: Some(CODEX_EDITS),
            hook: "clippy",
            claude_hooked: true,
        },
        Row {
            claude_event: "SessionStart",
            claude_matcher: Some("compact"),
            codex_event: "PostCompact",
            codex_matcher: None,
            hook: "pinned",
            claude_hooked: false,
        },
        Row {
            claude_event: "SessionStart",
            claude_matcher: Some("startup"),
            codex_event: "SessionStart",
            codex_matcher: Some("startup"),
            hook: "doctor",
            claude_hooked: true,
        },
    ];

    /// The Claude Code `test-runs` handlers of section 5.2: each event and `if` rule, on the
    /// `Bash` matcher. Codex has no `if` filter, so it has none.
    const TEST_RUNS: [(&str, &str); 4] = [
        ("PostToolUse", "Bash(cargo nextest *)"),
        ("PostToolUse", "Bash(cargo test *)"),
        ("PostToolUseFailure", "Bash(cargo nextest *)"),
        ("PostToolUseFailure", "Bash(cargo test *)"),
    ];

    /// One hook handler with the event and the matcher of its group.
    struct Hook {
        event: String,
        matcher: Option<String>,
        handler: Value,
    }

    impl Hook {
        fn command(&self) -> &str {
            self.handler["command"].as_str().unwrap()
        }
    }

    fn root() -> PathBuf {
        nexo_dir()
    }

    fn read(rel: &str) -> String {
        std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
    }

    fn json(rel: &str) -> Value {
        serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("parse {rel}: {e}"))
    }

    /// Every handler of the `hooks` object of `file`, in file order.
    fn hooks_of(file: &Value) -> Vec<Hook> {
        let mut found = Vec::new();
        for (event, groups) in file["hooks"].as_object().unwrap() {
            for group in groups.as_array().unwrap() {
                let matcher = group.get("matcher").map(|m| m.as_str().unwrap().to_owned());
                for handler in group["hooks"].as_array().unwrap() {
                    found.push(Hook {
                        event: event.clone(),
                        matcher: matcher.clone(),
                        handler: handler.clone(),
                    });
                }
            }
        }
        found
    }

    fn claude() -> Vec<Hook> {
        hooks_of(&json(".claude/settings.json"))
    }

    fn codex() -> Vec<Hook> {
        hooks_of(&json(".codex/hooks.json"))
    }

    /// The form of section 5.1 for `hook`.
    fn form(hook: &str) -> String {
        FORM.replace(" format", &format!(" {hook}"))
    }

    /// The one hook of `hooks` with `event`, `matcher` and the command of `name`.
    fn find<'a>(hooks: &'a [Hook], event: &str, matcher: Option<&str>, name: &str) -> &'a Hook {
        let found: Vec<&Hook> = hooks
            .iter()
            .filter(|hook| hook.event == event && hook.matcher.as_deref() == matcher)
            .filter(|hook| hook.handler["command"].as_str() == Some(form(name).as_str()))
            .collect();
        assert_eq!(found.len(), 1, "{event} {matcher:?} {name}");
        found[0]
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn form_is_copied_from_the_spec() {
        let spec = read("docs/standards/harness.md");
        assert!(spec.contains(&format!("```sh\n{FORM}\n```")));
    }

    /// A command with a cleared env: only `PATH`, a `HOME` of `home`, no global or system git
    /// config and no git walk above `ceiling`, so the user's hooks and signing stay out.
    fn isolated(
        program: &str,
        home: &std::path::Path,
        ceiling: &std::path::Path,
    ) -> std::process::Command {
        let mut command = std::process::Command::new(program);
        command.env_clear();
        if let Some(path) = std::env::var_os("PATH") {
            command.env("PATH", path);
        }
        command
            .env("HOME", home)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CEILING_DIRECTORIES", ceiling);
        command
    }

    /// Runs `git args` in `dir` of the fixture `fixture`, and panics with its stderr on failure.
    fn git(fixture: &std::path::Path, dir: &std::path::Path, args: &[&str]) {
        let out = isolated("git", fixture, fixture)
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// The folder `sh` is in after the move part of the form, run from `dir`.
    fn moved_from(fixture: &std::path::Path, dir: &std::path::Path) -> PathBuf {
        let out = isolated("sh", fixture, fixture)
            .args(["-c", &format!("{TO_MAIN} && pwd -P")])
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        PathBuf::from(String::from_utf8(out.stdout).unwrap().trim_end())
    }

    /// Planted fault, exact form: a hook started in a linked worktree runs from the main
    /// checkout; written another way: one started in a subfolder of the main checkout.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn form_moves_to_the_main_checkout() {
        assert!(FORM.starts_with(TO_MAIN));
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("hook-fixtures/form_moves_to_the_main_checkout");
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        let main = dir.join("main");
        std::fs::create_dir_all(main.join("sub")).unwrap();
        let dir = std::fs::canonicalize(&dir).unwrap();
        let main = std::fs::canonicalize(&main).unwrap();
        git(&dir, &main, &["init", "-q", "--template="]);
        git(
            &dir,
            &main,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "--no-verify",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        git(&dir, &main, &["worktree", "add", "-q", "../wt"]);
        assert_eq!(moved_from(&dir, &dir.join("wt")), main);
        assert_eq!(moved_from(&dir, &main.join("sub")), main);
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn claude_has_the_three_hooks_in_the_spec_form() {
        let hooks = claude();
        let hooked = ROWS.iter().filter(|row| row.claude_hooked).count();
        assert_eq!(hooked, 3);
        assert_eq!(hooks.len(), hooked + TEST_RUNS.len());
        for row in ROWS.iter().filter(|row| row.claude_hooked) {
            let hook = find(&hooks, row.claude_event, row.claude_matcher, row.hook);
            assert_eq!(hook.handler["type"], "command");
            assert_eq!(hook.command(), form(row.hook), "claude {}", row.hook);
        }
        assert!(!hooks.iter().any(|hook| hook.event == "Stop"));
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn claude_records_test_runs_only_for_test_commands() {
        let hooks = claude();
        let mut found: Vec<(String, String)> = hooks
            .iter()
            .filter(|hook| hook.command() == form("test-runs"))
            .map(|hook| {
                assert_eq!(hook.matcher.as_deref(), Some("Bash"));
                assert_eq!(hook.handler["type"], "command");
                let rule = hook.handler["if"].as_str().unwrap().to_owned();
                (hook.event.clone(), rule)
            })
            .collect();
        found.sort();
        let expected: Vec<(String, String)> = TEST_RUNS
            .iter()
            .map(|(event, rule)| ((*event).to_owned(), (*rule).to_owned()))
            .collect();
        assert_eq!(found, expected);
    }

    /// The Stop hook is gone (owner decision 2026-12-02); pre-commit and CI run the gate.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn codex_has_the_four_hooks_in_the_spec_form() {
        let hooks = codex();
        assert_eq!(hooks.len(), ROWS.len());
        for row in &ROWS {
            let hook = find(&hooks, row.codex_event, row.codex_matcher, row.hook);
            assert_eq!(hook.handler["type"], "command");
            assert_eq!(hook.command(), form(row.hook), "codex {}", row.hook);
        }
        assert!(!hooks.iter().any(|hook| hook.event == "Stop"));
    }

    /// The guard binary is gone (owner decision 2026-12-02), so no hook may call it or block a
    /// tool call.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn no_hook_calls_the_removed_guard_or_blocks_a_tool() {
        for hook in claude().iter().chain(codex().iter()) {
            assert_ne!(hook.event, "PreToolUse", "{}", hook.command());
            assert!(
                !hook.command().contains("harness-guard"),
                "{}",
                hook.command()
            );
            assert_eq!(hook.handler.get("onFailure"), None, "{}", hook.command());
        }
    }

    /// The deny lists of section 7 keep the owner-only and destructive commands, and the allow
    /// list holds no command that can run another command past them.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn deny_lists_keep_the_owner_only_commands() {
        let settings = json(".claude/settings.json");
        let list = |key: &str| -> Vec<String> {
            settings["permissions"][key]
                .as_array()
                .unwrap()
                .iter()
                .map(|rule| rule.as_str().unwrap().to_owned())
                .collect()
        };
        let deny = list("deny");
        for rule in [
            "Bash(git push --force *)",
            "Bash(git push --delete *)",
            "Bash(git push origin main *)",
            "Bash(git push origin +*)",
            "Bash(git commit --no-verify *)",
            "Bash(git reset --hard *)",
            "Bash(gh pr review --approve *)",
            "Bash(gh pr review -a *)",
            "Bash(gh pr merge --admin *)",
            "Bash(cargo publish *)",
            "Bash(git tag *)",
            "Bash(git push --tags *)",
            "Bash(gh release create *)",
            "Edit(**/.git/**)",
            "Edit(**/.env)",
        ] {
            assert!(deny.iter().any(|entry| entry == rule), "{rule}");
        }
        for runner in [
            "gh api", "find", "awk", "sed", "xargs", "sh", "bash", "python",
        ] {
            let prefix = format!("Bash({runner} ");
            assert!(
                !list("allow").iter().any(|entry| entry.starts_with(&prefix)),
                "{runner}"
            );
        }
        let rules = read(".codex/rules/project.rules");
        for words in [
            r#""git", "push", ["--force""#,
            r#""git", "push", "origin", ["main""#,
            r#""git", "reset", "--hard""#,
            r#""gh", "pr", "review", ["--approve", "-a"]"#,
            r#""gh", "pr", "merge", "--admin""#,
            r#""cargo", "publish""#,
            r#""git", "tag""#,
            r#""gh", "release", ["create""#,
        ] {
            assert!(rules.contains(words), "{words}");
        }
        let rule_count = rules.matches("prefix_rule(").count();
        assert_eq!(
            rules.matches(r#"decision = "forbidden""#).count(),
            rule_count
        );
    }

    /// HAR-06: `.claude/skills` and `.claude/agents` are symlinks into `.agents/`, so one copy
    /// serves Claude Code and Codex.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn claude_agent_dirs_link_to_the_shared_copy() {
        const LINKS: [(&str, &str); 2] = [
            (".claude/skills", "../.agents/skills"),
            (".claude/agents", "../.agents/agents"),
        ];
        for (link, target) in LINKS {
            let path = root().join(link);
            let meta = std::fs::symlink_metadata(&path).expect(link);
            assert!(meta.file_type().is_symlink(), "{link} is not a symlink");
            assert_eq!(
                std::fs::read_link(&path).expect(link),
                PathBuf::from(target),
                "{link}"
            );
        }
    }
}
