//! This repo's own harness (the dogfood in `harness/`) keeps the judges of its runner: the
//! merge-base build of `runner/` runs the core checks, the runner, packs and template harness
//! files are core paths. CI reports paths and rejects local state or unapproved ADR acceptance.

#[cfg(test)]
mod tests {
    use harness_runner::config::gates::{Action, GatesFile, Overlap, PassReuse, Step};

    const GATES: &str = include_str!("../../harness/gates.toml");
    const PROJECT: &str = include_str!("../../harness/project.toml");
    const POLICY: &str = include_str!("../../harness/policy.toml");
    const QUALITY: &str = include_str!("../../harness/quality.toml");

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    /// The `[harness]` crate names `runner/`, so `verify --ci` builds the merge base.
    #[test]
    fn the_runner_is_built_at_the_merge_base() {
        let project = table(PROJECT);
        let harness = project["harness"].as_table().unwrap();
        assert_eq!(harness["crate_dir"].as_str(), Some("runner"));
        assert_eq!(harness["crate"].as_str(), Some("harness-runner"));
        assert_eq!(harness["binary"].as_str(), Some("harness"));
    }

    #[test]
    fn only_ci_turns_off_incremental_output_for_clippy_and_tests() {
        let gates = GatesFile::from_toml(GATES).unwrap();
        for id in ["runner-clippy", "runner-build", "runner-test"] {
            let step = gates.fast.iter().find(|step| step.id == id).unwrap();
            // The optimizer level is that of `ci-branch.py`: with another one Cargo builds all
            // crates again.
            for name in ["CARGO_INCREMENTAL", "CARGO_PROFILE_DEV_OPT_LEVEL"] {
                assert!(!step.env.contains_key(name), "{id}");
                let value = step.ci_env.get(name).map(String::as_str);
                assert_eq!(value, Some("0"), "{id}: {name}");
            }
        }
    }

    /// After a complete rebuild the tests need all of their own time. So the build is a step
    /// before them with a limit of its own, and what it builds is what the tests start.
    #[test]
    fn the_build_does_not_take_the_time_of_the_tests() {
        let gates = GatesFile::from_toml(GATES).unwrap();
        let at = |id| gates.fast.iter().position(|step| step.id == id).unwrap();
        let (build, test) = (
            &gates.fast[at("runner-build")],
            &gates.fast[at("runner-test")],
        );
        assert!(at("runner-build") < at("runner-test"));
        assert_eq!(build.when_changed, test.when_changed);
        assert_eq!(build.dir, test.dir);
        // Beside clippy it would wait for the lock of the build folder, and beside the tests
        // they would wait for it.
        assert_eq!(build.overlap, Overlap::Never);
        // A kept pass does not say that the build folder is still there.
        assert_eq!(build.reuse, PassReuse::Never);
        let args = |step: &Step| match &step.action {
            Action::Program { args, .. } => args.clone(),
            Action::Check(id) => panic!("{id} is no program"),
        };
        let cargo_args = args(test);
        let split = cargo_args.iter().position(|arg| arg == "--").unwrap();
        let expected = [&["test".to_owned()], &cargo_args[split + 1..]].concat();
        assert_eq!(
            args(build),
            [expected, vec!["--no-run".to_owned()]].concat()
        );
    }

    #[test]
    fn runner_tests_cover_the_configuration_they_embed() {
        let gates = GatesFile::from_toml(GATES).unwrap();
        let step = gates
            .fast
            .iter()
            .find(|step| step.id == "runner-test")
            .unwrap();
        let matches = |path| {
            step.when_changed
                .iter()
                .any(|pattern| harness_runner::walk::glob_matches(pattern, path))
        };
        for path in [
            "harness/gates.toml",
            "harness/policy.toml",
            "harness/project.toml",
            "harness/quality.toml",
        ] {
            assert!(matches(path), "{path}");
        }
        assert!(!matches("docs/guide/ci-tools.md"));
    }

    #[test]
    fn the_engine_and_what_it_installs_are_core_paths() {
        let policy = table(POLICY);
        let paths: Vec<&str> = policy["core"]["paths"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        for wanted in ["runner/**", "packs/**", "template/harness/**"] {
            assert!(paths.contains(&wanted), "{wanted} in {paths:?}");
        }
    }

    /// The reporting change applies only to path findings.
    #[test]
    fn path_changes_report_and_content_still_gates() {
        let quality = table(QUALITY);
        let rows = quality["row"].as_array().unwrap();
        let stage = |qm: &str| {
            rows.iter()
                .find(|row| row["qm"].as_str() == Some(qm))
                .and_then(|row| row["stage"].as_str())
                .map(str::to_owned)
        };
        assert_eq!(stage("QM-108").as_deref(), Some("gate"));
        assert_eq!(stage("QM-108.unapproved").as_deref(), Some("report"));
        assert_eq!(stage("QM-108.core").as_deref(), Some("report"));
        assert_eq!(stage("QM-108.core-local").as_deref(), Some("report"));
    }

    /// The hosted job uses Linux process groups and a private temporary folder.
    #[cfg(target_os = "linux")]
    mod branch {
        use std::{
            fs,
            path::{Path, PathBuf},
            process::Command,
        };

        fn workspace() -> PathBuf {
            let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "branch job {} {:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&root).unwrap();
            fs::create_dir_all(root.join("runner/src")).unwrap();
            fs::write(
                root.join("runner/Cargo.toml"),
                "[workspace]\n[package]\nname='harness'\nversion='0.1.0'\nedition='2024'\n\
                 [profile.harness-ci]\ninherits='release'\nopt-level=0\n\
                 [profile.dev]\nopt-level=1\n",
            )
            .unwrap();
            fs::write(
                root.join("runner/Cargo.lock"),
                "version = 4\n\n[[package]]\nname='harness'\nversion='0.1.0'\n",
            )
            .unwrap();
            fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("ci-branch.py"),
                root.join("runner/ci-branch.py"),
            )
            .unwrap();
            fs::write(
                root.join("runner/src/main.rs"),
                "fn main() { println!(\"{}\", cfg!(debug_assertions)); }",
            )
            .unwrap();
            root
        }

        // A restored checkout can be older than the test executable. Read both inputs at run time.
        fn install_line() -> String {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../harness/project.toml");
            let project = super::table(&fs::read_to_string(path).unwrap());
            project["ci"]["install_harness"]
                .as_str()
                .unwrap()
                .to_owned()
        }

        fn install(root: &Path, job: &str, line: &str) -> Command {
            let shared = root.join("shared");
            let mut command = Command::new("sh");
            command.env_clear();
            for key in [
                "PATH",
                "HOME",
                "RUSTUP_HOME",
                "RUSTUP_TOOLCHAIN",
                "CARGO_HOME",
            ] {
                if let Some(value) = std::env::var_os(key) {
                    command.env(key, value);
                }
            }
            command
                .args(["-ec", line])
                .current_dir(root)
                .env("RUNNER_TEMP", root)
                .env("GITHUB_JOB", job)
                .env("GITHUB_ENV", root.join("env"))
                .env("GITHUB_PATH", root.join("path"))
                .env("CARGO_INSTALL_ROOT", &shared)
                .env("CARGO_TARGET_DIR", &shared)
                .env("CARGO_BUILD_TARGET_DIR", &shared)
                .env("CARGO_BUILD_BUILD_DIR", &shared)
                .env("CARGO_NET_OFFLINE", "true");
            command
        }

        #[test]
        fn branch_install_shares_only_the_fast_jobs_own_target() {
            let root = workspace();
            let line = install_line();
            let mut targets = Vec::new();
            for (job, expected) in [("fast", "true\n"), ("full", "false\n")] {
                let result = install(&root, job, &line).output().unwrap();
                assert!(result.status.success(), "{result:?}");
                assert!(!root.join("shared").exists(), "used shared Cargo output");
                let path = fs::read_to_string(root.join("path")).unwrap();
                let bin = Path::new(path.trim());
                assert!(bin.starts_with(&root));
                let binary = Command::new(bin.join("harness")).output().unwrap();
                assert!(binary.status.success());
                assert_eq!(binary.stdout, expected.as_bytes());
                targets.push(bin.parent().unwrap().join("target"));
                fs::remove_file(root.join("path")).unwrap();
                if job == "fast" {
                    check_fast_paths(&root, &targets[0]);
                    fs::remove_file(root.join("env")).unwrap();
                }
            }
            assert_ne!(targets[0], targets[1]);
            assert!(!root.join("env").exists());
            fs::remove_dir_all(&root).unwrap();
        }

        /// The settings of a fast step that builds the program again, as the steps of this
        /// repository do.
        const GATES: &str = r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "again"
program = "cargo"
args = ["build", "--locked", "--offline", "--verbose"]
dir = "runner"
ci_env = { CARGO_INCREMENTAL = "0", CARGO_PROFILE_DEV_OPT_LEVEL = "0" }
parser = "exit-code"
measure = "QM-01"
timeout_s = 120
"#;

        const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "again"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "cargo"
"#;

        #[test]
        fn the_steps_of_the_fast_job_build_nothing_again() {
            let root = workspace();
            // As on a hosted worker, the build is not inside of the checkout.
            let temp = root.with_extension("temp");
            fs::create_dir(&temp).unwrap();
            let mut install = install(&root, "fast", &install_line());
            let result = install.env("RUNNER_TEMP", &temp).output().unwrap();
            assert!(result.status.success(), "{result:?}");
            let layout = "version = 1\n[workspace]\nlayout = \"folder\"\nvcs = \"none\"\n";
            fs::create_dir(root.join("harness")).unwrap();
            for (name, text) in [("project", layout), ("gates", GATES), ("quality", QUALITY)] {
                fs::write(root.join(format!("harness/{name}.toml")), text).unwrap();
            }
            let vars = fs::read_to_string(root.join("env")).unwrap();
            let mut verify = Command::new(env!("CARGO_BIN_EXE_harness"));
            // In CI these name the pull request of this repository, not of the made project.
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().starts_with("GITHUB_") {
                    verify.env_remove(name);
                }
            }
            let done = verify
                .args(["verify", "fast", "--ci", "--step", "again"])
                .current_dir(&root)
                .env_remove("CARGO_PROFILE_DEV_OPT_LEVEL")
                .envs(vars.lines().filter_map(|line| line.split_once('=')))
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
            let runs = fs::read_dir(root.join(".artifacts/verify")).unwrap();
            let logs = runs.map(|run| run.unwrap().path().join("again.log"));
            let logs: Vec<String> = logs
                .filter_map(|log| fs::read_to_string(log).ok())
                .collect();
            let [log] = &*logs else {
                panic!("one run and not {logs:?}");
            };
            assert!(log.contains("Fresh harness v0.1.0"), "{log}");
            assert!(!log.contains("Compiling"), "{log}");
            fs::remove_dir_all(&temp).unwrap();
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn branch_can_repeat_the_build_path_without_reusing_an_existing_target() {
            let root = workspace();
            let line = install_line();
            fs::create_dir(root.join("runner/src/bin")).unwrap();
            fs::write(
                root.join("runner/src/bin/step-probe.rs"),
                "compile_error!(\"test helper must not be installed\");",
            )
            .unwrap();
            let preferred = root.join("branch.build/bin");
            for first in [true, false] {
                let result = install(&root, "fast", &line).output().unwrap();
                assert!(result.status.success(), "{result:?}");
                let path = fs::read_to_string(root.join("path")).unwrap();
                let bin = Path::new(path.trim());
                assert_eq!(bin == preferred, first);
                assert!(bin.join("harness").is_file());
                assert!(!bin.join("step-probe").exists());
                fs::remove_file(root.join("path")).unwrap();
            }
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn branch_install_exports_nothing_on_compiler_error() {
            let root = workspace();
            let line = install_line();
            fs::write(
                root.join("runner/src/main.rs"),
                "compile_error!(\"planted\");",
            )
            .unwrap();
            let failure = install(&root, "fast", &line).output().unwrap();
            assert!(!failure.status.success());
            assert!(String::from_utf8_lossy(&failure.stderr).contains("planted"));
            assert!(!root.join("path").exists());
            assert!(!root.join("env").exists());
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn branch_install_stops_a_stalled_worker_before_returning() {
            use std::os::unix::fs::PermissionsExt;

            let root = workspace();
            let cargo = root.join("cargo");
            // The FIFO has no writer. Bound the reader even if only the installer shell dies.
            fs::write(
                &cargo,
                r#"#!/bin/sh
if [ "$#" -gt 0 ]; then
    sh "$0" &
    wait
    exit 1
fi
trap '' TERM
mkfifo wait || exit 1
echo started
timeout --foreground -s KILL 3 cat wait
echo late
"#,
            )
            .unwrap();
            fs::set_permissions(&cargo, fs::Permissions::from_mode(0o700)).unwrap();
            let line = install_line();
            let short = line.replace(" 480", " 0.3");
            assert_ne!(short, line);
            let result = install(&root, "fast", &short)
                .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
                .output()
                .unwrap();
            assert!(!result.status.success());
            assert_eq!(result.stdout, b"started\n");
            assert!(!root.join("path").exists());
            assert!(!root.join("env").exists());
            fs::remove_dir_all(&root).unwrap();
        }

        #[test]
        fn branch_install_distinguishes_a_missing_binary_from_a_cargo_error() {
            use std::os::unix::fs::PermissionsExt;

            let root = workspace();
            let cargo = root.join("cargo");
            fs::write(&cargo, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(&cargo, fs::Permissions::from_mode(0o700)).unwrap();
            let result = install(&root, "fast", &install_line())
                .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
                .output()
                .unwrap();
            assert!(!result.status.success());
            let error = String::from_utf8_lossy(&result.stderr);
            assert!(error.starts_with("branch-binary:"), "{error}");
            assert!(error.contains("\nhelp: "), "{error}");
            assert!(!root.join("path").exists());
            assert!(!root.join("env").exists());
            fs::remove_dir_all(&root).unwrap();
        }

        fn check_fast_paths(root: &Path, target: &Path) {
            let vars = fs::read_to_string(root.join("env")).unwrap();
            assert!(target.join("debug/harness").is_file());
            for key in [
                "CARGO_TARGET_DIR",
                "CARGO_BUILD_TARGET_DIR",
                "CARGO_BUILD_BUILD_DIR",
            ] {
                assert!(
                    vars.lines()
                        .any(|line| line == format!("{key}={}", target.display()))
                );
            }
        }
    }
}
