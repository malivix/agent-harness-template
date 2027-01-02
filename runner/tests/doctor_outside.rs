//! `harness doctor` in a folder with no project, the first command the README gives.

#[cfg(test)]
mod support;

#[cfg(test)]
#[path = "support/toolchain.rs"]
mod toolchain;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use harness_runner::scaffold::source::own_repo;
    use std::path::Path;
    use std::process::{Command, Output};

    /// Runs `harness` with `args` in `folder`.
    fn harness(folder: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(args)
            .current_dir(folder)
            .output()
            .unwrap()
    }

    /// Commits the files of `root` on `main`, then switches to a new branch.
    fn commit_on_main_then_branch(root: &Path) {
        for args in [
            &["init", "--template=", "-b", "main"][..],
            &["add", "."],
            &[
                "-c",
                "user.name=trial",
                "-c",
                "user.email=trial@example.test",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                "base",
            ],
            &["switch", "-c", "topic"],
        ] {
            let output = own_repo(&mut Command::new("git"))
                .current_dir(root)
                .env("GIT_CONFIG_GLOBAL", root.join("empty"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
        }
    }

    #[test]
    fn runner_identity_and_help_work_outside_a_project() {
        let folder = std::env::temp_dir();
        for flag in ["--version", "version"] {
            let result = harness(&folder, &[flag]);
            assert!(result.status.success(), "{result:?}");
            let text = String::from_utf8(result.stdout).unwrap();
            assert!(
                text.contains(concat!(
                    "harness ",
                    env!("CARGO_PKG_VERSION"),
                    " (build revision "
                )),
                "{text}"
            );
            let revision = text
                .trim()
                .trim_end_matches(')')
                .split_whitespace()
                .last()
                .unwrap();
            assert!(
                revision == "unknown"
                    || (matches!(revision.len(), 40 | 64)
                        && revision.bytes().all(|b| b.is_ascii_hexdigit())),
                "{revision}"
            );
        }
        for flag in ["help", "--help", "-h"] {
            let result = harness(&folder, &[flag]);
            assert!(result.status.success(), "{result:?}");
            let text = String::from_utf8(result.stdout).unwrap();
            assert!(
                text.contains("Usage: harness <command>") && text.contains("version"),
                "{text}"
            );
        }
    }

    /// The folder is outside this checkout, which is itself a project.
    #[test]
    fn doctor_works_where_there_is_no_project() {
        let folder =
            std::env::temp_dir().join(format!("harness-doctor-outside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let output = harness(&folder, &["doctor"]);
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let quiet = harness(&folder, &["doctor", "--quiet"]);
        let usage = harness(&folder, &["nonsense"]);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(text.contains("no harness project here"), "{text}");
        assert!(text.contains("harness init"), "{text}");
        assert_eq!(quiet.status.code(), Some(0), "{quiet:?}");
        assert!(quiet.stdout.is_empty(), "{quiet:?}");
        let error = String::from_utf8_lossy(&usage.stderr).into_owned();
        assert!(
            error.contains("no such command: `nonsense`") && error.contains("`harness --help`"),
            "{error}"
        );
    }

    #[test]
    fn help_and_typo_messages_use_the_right_stream_without_a_project() {
        let folder = Scratch::new("help_outside");
        for (args, file, status) in [
            (&["verfy"][..], "08", 2),
            (&["--help"], "13", 0),
            (&["verify", "--help"], "14", 0),
            (&["help", "verify"], "14", 0),
        ] {
            let done = harness(&folder, args);
            assert_eq!(done.status.code(), Some(status), "{done:?}");
            let (output, empty) = if status == 0 {
                (done.stdout, done.stderr)
            } else {
                (done.stderr, done.stdout)
            };
            assert!(empty.is_empty(), "{args:?}");
            let text = String::from_utf8(output).unwrap();
            let expected = std::fs::read_to_string(format!("tests/data/output/{file}.txt"))
                .unwrap_or_default();
            assert_eq!(format!("{text}exit code: {status}\n"), expected);
        }
    }

    #[test]
    fn every_command_has_short_standalone_help() {
        let folder = Scratch::new("help_all");
        for name in [
            "verify",
            "check-harness",
            "check",
            "doctor",
            "tools",
            "workon",
            "blocked",
            "init",
            "sync",
            "upgrade",
            "workspace",
            "stats",
            "version",
            "help",
            "adapter",
        ] {
            let shown = harness(&folder, &[name, "--help"]);
            let other = harness(&folder, &["help", name]);
            assert!(shown.status.success() && other.status.success(), "{name}");
            assert!(shown.stderr.is_empty() && other.stderr.is_empty(), "{name}");
            assert_eq!(shown.stdout, other.stdout, "{name}");
            let text = String::from_utf8(shown.stdout).unwrap();
            assert!(
                !text.starts_with("Usage:") && text.contains(&format!("Usage: harness {name}")),
                "{text}"
            );
            assert!(
                text.contains("Example") && text.contains("Options"),
                "{text}"
            );
            assert!(
                text.lines().count() <= 45 && text.lines().all(|line| line.chars().count() <= 80),
                "{text}"
            );
        }
    }

    #[test]
    fn doctor_explains_the_worker_read_requirement_without_echoing_urls() {
        let root = Scratch::new("doctor_private");
        std::fs::create_dir_all(root.join("harness")).unwrap();
        let pin = "f".repeat(40);
        let project = format!(
            "[workspace]\nvcs = 'none'\n[harness]\ncrate_dir = ''\n\
        template_repo = 'https://example.invalid/private'\nrunner_rev = '{pin}'\n"
        );
        std::fs::write(root.join("harness/project.toml"), project).unwrap();
        let result = harness(&root, &["doctor"]);

        assert!(result.status.success(), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(
            text.contains("worker read access")
                && text.contains(&pin)
                && !text.contains("example.invalid"),
            "{text}"
        );
    }

    /// A project that installs the runner (`crate_dir = ''`) gets one notice; exit 0 stays.
    #[test]
    fn doctor_reports_a_runner_other_than_the_pinned_version() {
        let other = format!(
            "{}.0.0",
            env!("CARGO_PKG_VERSION_MAJOR").parse::<u64>().unwrap() + 1
        );
        let notice = format!("pins runner_version {other}. Install that runner and check again");
        for (crate_dir, reported) in [("", true), ("runner", false)] {
            let root = Scratch::new("doctor_version");
            std::fs::create_dir_all(root.join("harness")).unwrap();
            let project = format!(
                "[project]\nrunner_version = '{other}'\n[workspace]\nvcs = 'none'\n[harness]\n\
                crate_dir = '{crate_dir}'\ntemplate_repo = 'https://example.invalid/private'\n"
            );
            std::fs::write(root.join("harness/project.toml"), project).unwrap();
            for args in [&["doctor"][..], &["doctor", "--quiet"]] {
                let result = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                    .current_dir(&root)
                    .args(args)
                    .output()
                    .unwrap();
                assert_eq!(result.status.code(), Some(0), "{result:?}");
                let text = String::from_utf8(result.stdout).unwrap();
                let found = text.lines().filter(|line| line.contains(&notice)).count();
                assert_eq!(
                    found,
                    usize::from(reported),
                    "{crate_dir:?} {args:?}: {text}"
                );
                assert!(!text.contains("example.invalid"), "{text}");
                assert!(
                    !args.contains(&"--quiet") || text.lines().count() == found,
                    "{text}"
                );
            }
        }
    }

    /// The full report for a project that pins the runner `pinned` and is upgraded to `locked`.
    fn pinned_report(name: &str, pinned: &str, locked: &str) -> String {
        let root = Scratch::new(name);
        std::fs::create_dir_all(root.join("harness")).unwrap();
        let project = format!(
            "[project]\nrunner_version = '{pinned}'\n[workspace]\nvcs = 'none'\n[harness]\n\
             crate_dir = ''\ntemplate_repo = 'https://example.invalid/t'\nrunner_rev = '{}'\n",
            "a".repeat(64)
        );
        std::fs::write(root.join("harness/project.toml"), project).unwrap();
        let lock = format!("version = 1\ntemplate_version = \"{locked}\"\npacks = []\n");
        std::fs::write(root.join("harness/harness.lock"), lock).unwrap();
        String::from_utf8(harness(&root, &["doctor"]).stdout).unwrap()
    }

    /// After an upgrade the pin is old, not the runner: nobody must install the older one.
    #[test]
    fn doctor_asks_for_a_new_pin_after_an_upgrade() {
        let text = pinned_report("doctor_upgraded", "0.0.1", env!("CARGO_PKG_VERSION"));
        assert!(text.contains("pins runner_version 0.0.1"), "{text}");
        assert!(text.contains("change the pin"), "{text}");
        assert!(!text.contains("Install"), "{text}");
    }

    /// The first pull request of the next upgrade is merged: its pin is right, this runner is old.
    #[test]
    fn doctor_asks_for_the_pinned_runner_when_the_pin_is_newer() {
        let text = pinned_report("doctor_newer_pin", "99.10.0", env!("CARGO_PKG_VERSION"));
        assert!(text.contains("Install that runner"), "{text}");
        assert!(!text.contains("change the pin"), "{text}");
        assert!(!text.contains("harness upgrade"), "{text}");
        let before = pinned_report("doctor_not_upgraded", "0.0.1", "0.0.1");
        assert!(before.contains("Install that runner"), "{before}");
        // The new program is the first step of an upgrade, so that way is open too.
        assert!(before.contains("harness upgrade --check"), "{before}");
    }

    /// Without a version pin nothing says that the commit pin is old, so the report compares it.
    #[test]
    fn doctor_compares_the_build_when_the_project_pins_no_version() {
        let text = pinned_report("doctor_no_pin", "", env!("CARGO_PKG_VERSION"));
        assert!(text.contains(&"a".repeat(64)), "{text}");
    }

    /// A branch that did what the report asks gets no second request, and the report reads the
    /// settings of the folder it runs in.
    #[test]
    fn doctor_reads_the_settings_of_the_worktree_it_runs_in() {
        let root = Scratch::new("doctor_worktree");
        std::fs::create_dir(root.join("harness")).unwrap();
        let running = env!("CARGO_PKG_VERSION");
        let lock = format!("version = 1\ntemplate_version = \"{running}\"\npacks = []\n");
        std::fs::write(root.join("harness/harness.lock"), lock).unwrap();
        let old = "[project]\nrunner_version = '0.0.1'\n[workspace]\nvcs = 'git'\n\
                   default_branch = 'main'\n[harness]\ncrate_dir = ''\n[docs]\nplans = 'x'\n";
        std::fs::write(root.join("harness/project.toml"), old).unwrap();
        commit_on_main_then_branch(&root);
        let added = own_repo(&mut Command::new("git"))
            .current_dir(&root)
            .args(["worktree", "add", "--quiet", "tree"])
            .status()
            .unwrap();
        assert!(added.success());
        let tree = root.join("tree");
        let report = || {
            let result = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .current_dir(&tree)
                .arg("doctor")
                .output()
                .unwrap();
            String::from_utf8(result.stdout).unwrap()
        };
        let before = report();
        assert!(before.contains("change the pin"), "{before}");
        assert!(before.contains("nothing reads docs.plans"), "{before}");
        let new = old
            .replace("0.0.1", running)
            .replace("[docs]\nplans = 'x'\n", "");
        std::fs::write(tree.join("harness/project.toml"), new).unwrap();
        let after = report();
        assert!(!after.contains("runner_version"), "{after}");
        assert!(!after.contains("nothing reads"), "{after}");
    }

    #[test]
    fn doctor_compares_with_the_trusted_pin_until_merge() {
        let root = Scratch::new("doctor_trusted");
        let pin = "f".repeat(40);
        let proposed = "a".repeat(40);
        let file = root.join("harness/project.toml");
        std::fs::create_dir(root.join("harness")).unwrap();
        let project = format!(
            "[project]\nrunner_version = '0.0.1'\n\
            [workspace]\nvcs = 'git'\ndefault_branch = 'main'\n[harness]\n\
            crate_dir = ''\ntemplate_repo = 'https://example.invalid/private'\nrunner_rev = '{pin}'\n"
        );
        std::fs::write(&file, &project).unwrap();
        commit_on_main_then_branch(&root);
        let branch = project.replace(&pin, &proposed).replace("0.0.1", "0.0.2");
        std::fs::write(file, branch).unwrap();
        let result = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .current_dir(&root)
            .arg("doctor")
            .output()
            .unwrap();
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(text.contains(&pin) && !text.contains(&proposed), "{text}");
        assert!(
            text.contains("pins runner_version 0.0.1") && !text.contains("runner_version 0.0.2"),
            "{text}"
        );
    }

    /// `--quiet` is the session start notice: a base copy that does not parse must not fail it.
    #[test]
    fn quiet_doctor_keeps_its_report_when_the_base_project_file_does_not_parse() {
        let root = Scratch::new("doctor_base");
        let file = root.join("harness/project.toml");
        std::fs::create_dir(root.join("harness")).unwrap();
        let project = "[workspace]\nvcs = 'git'\ndefault_branch = 'main'\n[harness]\n";
        std::fs::write(&file, format!("{project}bogus = 1\n")).unwrap();
        commit_on_main_then_branch(&root);
        std::fs::write(file, project).unwrap();
        let set = own_repo(&mut Command::new("git"))
            .current_dir(&root)
            .args(["config", "core.hooksPath", "~/.githooks"])
            .status()
            .unwrap();
        assert!(set.success());
        let mut doctor = Command::new(env!("CARGO_BIN_EXE_harness"));
        super::toolchain::share(&mut doctor);
        let result = own_repo(&mut doctor)
            .current_dir(&root)
            .env("HOME", &*root)
            .args(["doctor", "--quiet"])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(0), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        // The value is read as git reads it, with `~` for the home folder.
        let shown = format!("core.hooksPath is {}", root.join(".githooks").display());
        assert!(text.contains(&shown), "{text}");
    }
}
