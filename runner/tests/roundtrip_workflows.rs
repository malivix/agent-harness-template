//! Reads the CI workflow files as text and checks the rules of harness.md section 15: actions
//! pinned by commit SHA, no gate logic in YAML, and read-only defaults.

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

    const FILES: &[&str] = &["ci.yml", "scheduled.yml"];

    /// The programs a `run:` line may start with. `cargo fetch --locked` fills the registry
    /// cache for every target, which the offline `deps-policy` step reads.
    const RUN_PREFIXES: &[&str] = &[
        "cargo xtask ",
        "cargo build --locked",
        "cargo fetch --locked",
        "gh ",
    ];

    /// The one `run:` line that is not a program call: the `required` job's check of the
    /// results of the jobs it needs.
    const REQUIRED_CHECK: &str = r#"test "$RESULTS" = "success success""#;

    fn text(name: &str) -> String {
        let path = nexo_dir().join(".github").join("workflows").join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("cannot read {}: {error}", path.display());
        })
    }

    /// The value of each line whose key is `key`, list dashes removed, comments cut.
    fn values(text: &str, key: &str) -> Vec<String> {
        let prefix = format!("{key}:");
        text.lines()
            .map(|line| line.trim_start().trim_start_matches("- ").trim_start())
            .filter_map(|line| line.strip_prefix(prefix.as_str()))
            .map(|value| {
                let value = value.split(" #").next().unwrap_or(value);
                value.trim().to_owned()
            })
            .collect()
    }

    /// The lines of the top-level block that starts at `key:` at column 0.
    fn top_level_block<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
        let start = format!("{key}:");
        let mut lines = text.lines().skip_while(|line| *line != start);
        let Some(first) = lines.next() else {
            return Vec::new();
        };
        let mut block = vec![first];
        block.extend(lines.take_while(|line| line.is_empty() || line.starts_with(' ')));
        block
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn every_uses_line_pins_a_40_hex_sha() {
        for name in FILES {
            let uses = values(&text(name), "uses");
            assert!(!uses.is_empty(), "{name} names no action");
            for value in uses {
                let (action, rev) = value
                    .split_once('@')
                    .unwrap_or_else(|| panic!("{name}: `{value}` has no @ pin"));
                assert!(action.contains('/'), "{name}: `{value}`");
                assert!(
                    rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()),
                    "{name}: `{value}` is not pinned to a 40-hex commit SHA"
                );
            }
        }
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn every_run_line_calls_an_allowed_program() {
        let mut exceptions = 0;
        for name in FILES {
            for value in values(&text(name), "run") {
                if value == REQUIRED_CHECK {
                    exceptions += 1;
                    continue;
                }
                assert!(
                    RUN_PREFIXES.iter().any(|prefix| value.starts_with(prefix)),
                    "{name}: `run: {value}` calls none of cargo xtask, cargo build \
                     --locked, cargo fetch --locked or gh"
                );
            }
        }
        assert_eq!(exceptions, 1, "the required job holds the one check line");
    }

    /// The shell operators that chain or pipe a second command onto a `run:` line.
    const SHELL_CHAINS: &[&str] = &[";", "&&", "||", "|"];

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn run_values_hold_no_shell_chain() {
        for name in FILES {
            for value in values(&text(name), "run") {
                for chain in SHELL_CHAINS {
                    assert!(
                        !value.contains(chain),
                        "{name}: `run: {value}` chains a command with `{chain}`"
                    );
                }
            }
        }
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn no_step_continues_on_error() {
        for name in FILES {
            assert!(
                !text(name).contains("continue-on-error"),
                "{name}: continue-on-error makes a failed job read as a success"
            );
        }
    }

    /// The first word after `cargo xtask` on each `run:` line of every workflow.
    fn xtask_commands() -> Vec<String> {
        FILES
            .iter()
            .flat_map(|name| values(&text(name), "run"))
            .filter_map(|value| {
                value
                    .strip_prefix("cargo xtask ")
                    .and_then(|rest| rest.split_whitespace().next())
                    .map(str::to_owned)
            })
            .collect()
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn every_xtask_command_exists() {
        let commands = xtask_commands();
        assert!(commands.iter().any(|command| command == "verify"));
        for command in commands {
            // A flag no command takes, so a known command stops at its own usage error.
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_harness"))
                .args([command.as_str(), "--nexo-no-such-flag"])
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                !stderr.contains("unknown command"),
                "a workflow calls `cargo xtask {command}`, which xtask does not have: {stderr}"
            );
        }
    }

    /// The step blocks of `text`: each starts at a `      - ` line of a job's `steps:` list.
    fn steps(text: &str) -> Vec<Vec<&str>> {
        let mut blocks: Vec<Vec<&str>> = Vec::new();
        for line in text.lines() {
            if line.starts_with("      - ") {
                blocks.push(vec![line]);
            } else if line.starts_with("        ") {
                if let Some(block) = blocks.last_mut() {
                    block.push(line);
                }
            } else if !line.trim().is_empty() {
                blocks.push(Vec::new());
            }
        }
        blocks.retain(|block| !block.is_empty());
        blocks
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn scheduled_token_sits_on_the_gh_step_only() {
        let file = text("scheduled.yml");
        let blocks = steps(&file);
        let in_steps: usize = blocks
            .iter()
            .map(|block| {
                block
                    .iter()
                    .filter(|line| line.contains("GH_TOKEN"))
                    .count()
            })
            .sum();
        assert_eq!(
            in_steps,
            file.matches("GH_TOKEN").count(),
            "GH_TOKEN is set outside a step"
        );
        for block in &blocks {
            if block.iter().any(|line| line.contains("GH_TOKEN")) {
                assert!(
                    block.iter().any(|line| line.trim().starts_with("run: gh ")),
                    "GH_TOKEN sits on a step that does not call gh: {block:#?}"
                );
            }
        }
    }

    /// In ci.yml only the `verify` steps hold the token, which xtask's own review read needs.
    /// The tools install, the cache and every other step never see it.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn ci_token_sits_on_the_verify_steps_only() {
        let file = text("ci.yml");
        let blocks = steps(&file);
        let in_steps: usize = blocks
            .iter()
            .map(|block| {
                block
                    .iter()
                    .filter(|line| line.contains("GH_TOKEN"))
                    .count()
            })
            .sum();
        assert_eq!(
            in_steps,
            file.matches("GH_TOKEN").count(),
            "GH_TOKEN is set outside a step"
        );
        for block in &blocks {
            if block.iter().any(|line| line.contains("GH_TOKEN")) {
                assert!(
                    block.iter().any(|line| {
                        line.trim()
                            .trim_start_matches("- ")
                            .starts_with("run: cargo xtask verify ")
                    }),
                    "GH_TOKEN sits on a step that does not run verify: {block:#?}"
                );
            }
        }
    }

    /// The condition of every cache save: a push to main. A pull request run never writes a
    /// cache that main or another pull request restores (harness.md section 15.3).
    const MAIN_PUSH: &str = "github.event_name == 'push' && github.ref == 'refs/heads/main'";

    /// The value of the first line of `block` whose key is `key`.
    fn block_value(block: &[&str], key: &str) -> Option<String> {
        values(&block.join("\n"), key).into_iter().next()
    }

    /// The value of `key` under the `env:` map of `block`, not under `with:` or elsewhere.
    fn env_value(block: &[&str], key: &str) -> Option<String> {
        let start = block.iter().position(|line| line.trim() == "env:")?;
        let indent = |line: &str| line.len() - line.trim_start().len();
        let env_indent = indent(block[start]);
        let map: Vec<&str> = block[start + 1..]
            .iter()
            .copied()
            .take_while(|line| line.trim().is_empty() || indent(line) > env_indent)
            .collect();
        block_value(&map, key)
    }

    /// The key of each `key: value` line of `block`.
    fn block_keys<'a>(block: &[&'a str]) -> Vec<&'a str> {
        block
            .iter()
            .filter_map(|line| line.trim().trim_start_matches("- ").split_once(':'))
            .map(|(key, _)| key)
            .collect()
    }

    fn uses_action(block: &[&str], action: &str) -> bool {
        block_value(block, "uses").is_some_and(|value| value.starts_with(&format!("{action}@")))
    }

    fn runs(block: &[&str], command: &str) -> bool {
        block_value(block, "run").is_some_and(|value| value == command)
    }

    /// The steps of each job of `text`, in order. A job's steps start at its checkout step.
    fn jobs_steps(text: &str) -> Vec<Vec<Vec<&str>>> {
        let mut jobs: Vec<Vec<Vec<&str>>> = Vec::new();
        for block in steps(text) {
            if uses_action(&block, "actions/checkout") || jobs.is_empty() {
                jobs.push(Vec::new());
            }
            if let Some(job) = jobs.last_mut() {
                job.push(block);
            }
        }
        jobs
    }

    /// Each `tools install` step follows a restore of `.harness/tools` and of the cargo
    /// cache in the same job, so a warm job neither builds the tools nor every dependency.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn every_tools_install_follows_both_cache_restores() {
        let mut installs = 0;
        for name in FILES {
            for job in jobs_steps(&text(name)) {
                let Some(install) = job
                    .iter()
                    .position(|block| runs(block, "cargo xtask tools install"))
                else {
                    continue;
                };
                installs += 1;
                let before = &job[..install];
                assert!(
                    before.iter().any(|block| {
                        uses_action(block, "actions/cache/restore")
                            && block_value(block, "path").as_deref() == Some(".harness/tools")
                    }),
                    "{name}: a tools install has no .harness/tools restore before it"
                );
                assert!(
                    before
                        .iter()
                        .any(|block| uses_action(block, "Swatinem/rust-cache")),
                    "{name}: a tools install has no cargo cache restore before it"
                );
            }
        }
        assert_eq!(installs, 3, "ci.yml has two installs and scheduled.yml one");
    }

    /// The tools cache key names the pin file and takes no partial match, so a changed pin
    /// never restores the old tools.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn tools_cache_key_names_the_pins_exactly() {
        let mut found = 0;
        for name in FILES {
            for block in steps(&text(name)) {
                let tools = block_value(&block, "path").as_deref() == Some(".harness/tools");
                if !tools {
                    continue;
                }
                found += 1;
                let key = block_value(&block, "key").unwrap_or_default();
                assert!(
                    key.contains("hashFiles('harness/tools.toml', 'rust-toolchain.toml')"),
                    "{name}: the tools cache key `{key}` does not hash the pins"
                );
                assert!(
                    block_value(&block, "restore-keys").is_none(),
                    "{name}: the tools cache takes a partial match: {block:#?}"
                );
            }
        }
        assert_eq!(found, 5, "three restores and two saves name .harness/tools");
    }

    /// No step saves a cache outside a push to main. The combined `actions/cache` action
    /// saves in a post step with no condition, so only the split restore and save are used.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn caches_save_only_on_a_main_push() {
        let mut saves = 0;
        for name in FILES {
            // The scheduled job restores only.
            let expected = if *name == "ci.yml" {
                format!("${{{{ {MAIN_PUSH} }}}}")
            } else {
                "\"false\"".to_owned()
            };
            for block in steps(&text(name)) {
                assert!(
                    !uses_action(&block, "actions/cache"),
                    "{name}: actions/cache saves with no condition: {block:#?}"
                );
                if uses_action(&block, "actions/cache/save") {
                    saves += 1;
                    let condition = block_value(&block, "if").unwrap_or_default();
                    assert_eq!(
                        condition,
                        format!("{MAIN_PUSH} && steps.tools-cache.outputs.cache-hit != 'true'"),
                        "{name}: a cache save runs on `{condition}`, not on a main push only"
                    );
                }
                if uses_action(&block, "Swatinem/rust-cache") {
                    let save = block_value(&block, "save-if").unwrap_or_default();
                    assert_eq!(save, expected, "{name}: rust-cache save-if");
                }
            }
        }
        assert_eq!(
            saves, 2,
            "each ci.yml job that installs the tools saves them"
        );
    }

    /// rust-cache keeps the runner's own `~/.cargo/bin` and never caches workspace crates.
    /// A cached workspace crate could look fresh to cargo's mtime check and hide a change.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn rust_cache_never_caches_runner_bin_nor_workspace_crates() {
        let mut found = 0;
        for name in FILES {
            for block in steps(&text(name)) {
                if !uses_action(&block, "Swatinem/rust-cache") {
                    continue;
                }
                found += 1;
                assert_eq!(
                    block_value(&block, "cache-bin").as_deref(),
                    Some("\"false\""),
                    "{name}: {block:#?}"
                );
                // Only these inputs are allowed, so no input widens what is cached.
                for key in block_keys(&block) {
                    assert!(
                        ["uses", "with", "cache-bin", "save-if", "env", "CARGO_HOME"]
                            .contains(&key),
                        "{name}: rust-cache sets {key}: {block:#?}"
                    );
                }
            }
        }
        assert_eq!(
            found, 3,
            "each job that installs the tools restores the cargo cache"
        );
    }

    /// The cargo cache and each `cargo xtask` step use a `CARGO_HOME` in the job's own temp
    /// folder. The runner's shared `~/.cargo` may hold changes from an earlier pull request
    /// job, and a save on main must never read it (harness.md section 15.3).
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn cargo_steps_use_the_job_cargo_home() {
        let mut found = 0;
        for name in FILES {
            for block in steps(&text(name)) {
                let cargo = uses_action(&block, "Swatinem/rust-cache")
                    || block_value(&block, "run").is_some_and(|value| value.starts_with("cargo "));
                if cargo {
                    found += 1;
                    assert_eq!(
                        env_value(&block, "CARGO_HOME").as_deref(),
                        Some("${{ runner.temp }}/cargo-home"),
                        "{name}: {block:#?}"
                    );
                }
            }
        }
        assert_eq!(
            found, 10,
            "three cargo cache steps, one cargo fetch step and six cargo xtask steps"
        );
    }

    /// In each job the tools save key equals the restore key, or every restore would miss.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn tools_save_key_matches_the_restore_key() {
        let mut found = 0;
        for name in FILES {
            for job in jobs_steps(&text(name)) {
                let key_of = |action: &str| {
                    job.iter()
                        .find(|block| uses_action(block, action))
                        .and_then(|block| block_value(block, "key"))
                };
                if let Some(save) = key_of("actions/cache/save") {
                    found += 1;
                    assert_eq!(Some(save), key_of("actions/cache/restore"), "{name}");
                }
            }
        }
        assert_eq!(found, 2, "each ci.yml job saves the tools");
    }

    /// rust-cache exports `CARGO_INCREMENTAL=0`, and a gate step never sees that variable.
    /// Each `cargo xtask` step sets it back to cargo's default, so xtask builds once. The
    /// runners export `RUSTC_WRAPPER=sccache`, which refuses an incremental build, and a gate
    /// step drops the wrapper, so each `cargo xtask` step sets it empty.
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn xtask_steps_keep_cargo_incremental_default() {
        let mut found = 0;
        for name in FILES {
            for block in steps(&text(name)) {
                let xtask = block_value(&block, "run")
                    .is_some_and(|value| value.starts_with("cargo xtask "));
                if xtask {
                    found += 1;
                    assert_eq!(
                        block_value(&block, "CARGO_INCREMENTAL").as_deref(),
                        Some("\"1\""),
                        "{name}: {block:#?}"
                    );
                    assert_eq!(
                        block_value(&block, "RUSTC_WRAPPER").as_deref(),
                        Some("\"\""),
                        "{name}: {block:#?}"
                    );
                }
            }
        }
        assert_eq!(found, 6, "each job runs tools install and one verify tier");
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn scheduled_issue_step_is_last() {
        let file = text("scheduled.yml");
        let blocks = steps(&file);
        let last = blocks.last().expect("scheduled.yml has steps");
        assert!(
            last.iter()
                .any(|line| line.trim().trim_start_matches("- ") == "if: failure()"),
            "the issue step is not last, so a failure after it opens no issue: {last:#?}"
        );
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn required_job_has_if_always() {
        let ci = text("ci.yml");
        let job: Vec<&str> = ci
            .lines()
            .skip_while(|line| *line != "  required:")
            .skip(1)
            .take_while(|line| line.is_empty() || line.starts_with("    "))
            .collect();
        assert!(!job.is_empty(), "ci.yml has no required job");
        assert!(job.contains(&"    if: always()"), "{job:#?}");
        let needs = job
            .iter()
            .find(|line| line.starts_with("    needs:"))
            .expect("the required job names its needs");
        assert_eq!(needs.trim(), "needs: [fast, full]");
        assert!(
            job.iter()
                .any(|line| line.trim() == format!("run: {REQUIRED_CHECK}"))
        );
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn no_pull_request_target() {
        for name in FILES {
            assert!(
                !text(name).contains("pull_request_target"),
                "{name} names pull_request_target"
            );
        }
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn top_level_permissions_are_read_only() {
        for name in FILES {
            let file = text(name);
            let block = top_level_block(&file, "permissions");
            assert!(
                block.iter().any(|line| line.trim() == "contents: read"),
                "{name}: {block:?}"
            );
            assert!(
                !block.iter().any(|line| line.contains("write")),
                "{name}: {block:?}"
            );
        }
    }
}
