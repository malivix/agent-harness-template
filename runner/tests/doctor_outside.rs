//! `harness doctor` in a folder with no project, the first command the README gives.

#[cfg(test)]
mod support;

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
                text.contains("usage: harness <") && text.contains("version"),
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
        assert!(error.contains("usage: harness <"), "{error}");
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

    /// After an upgrade the pin is old, not the runner: nobody must install the older one.
    #[test]
    fn doctor_asks_for_a_new_pin_after_an_upgrade() {
        let root = Scratch::new("doctor_upgraded");
        std::fs::create_dir_all(root.join("harness")).unwrap();
        let running = env!("CARGO_PKG_VERSION");
        let project = "[project]\nrunner_version = '0.0.1'\n[workspace]\nvcs = 'none'\n[harness]\ncrate_dir = ''\n";
        std::fs::write(root.join("harness/project.toml"), project).unwrap();
        let lock = format!("version = 1\ntemplate_version = \"{running}\"\npacks = []\n");
        std::fs::write(root.join("harness/harness.lock"), lock).unwrap();
        let result = harness(&root, &["doctor"]);
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(text.contains("pins runner_version 0.0.1"), "{text}");
        assert!(text.contains("change the pin"), "{text}");
        assert!(!text.contains("Install that runner"), "{text}");
    }

    #[test]
    fn doctor_keeps_the_trusted_pin_when_a_branch_proposes_another() {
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
        let result = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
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
