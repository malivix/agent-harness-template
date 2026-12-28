//! Exercise the installer without a network or a package manager.

#[cfg(all(test, unix))]
mod support;

#[cfg(all(test, unix))]
#[path = "support/program.rs"]
mod program;

#[cfg(all(test, unix))]
mod tests {
    use super::program;
    use super::support::Scratch;
    use std::fmt::Write as _;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use harness_runner::commands::tools_install::record_path;
    use harness_runner::config::tools::binary_path;
    use harness_runner::hash::sha256_file;
    use harness_runner::scaffold::source::own_repo;

    fn project(name: &str, gates: &str, keys: &[&str]) -> Scratch {
        let root = Scratch::new(&format!("install-{}-{name}", std::process::id()));
        std::fs::create_dir_all(root.join("harness")).unwrap();
        std::fs::create_dir_all(root.join(".harness/tools/bin")).unwrap();
        std::fs::create_dir_all(root.join(".harness/tools/sha256")).unwrap();
        std::fs::write(
            root.join("harness/project.toml"),
            "[workspace]\nlayout = \"folder\"\nvcs = \"none\"\n",
        )
        .unwrap();
        let head = "version = 1\n[repo]\ndefault_branch = \"main\"\n";
        std::fs::write(root.join("harness/gates.toml"), format!("{head}{gates}")).unwrap();
        let mut tools = String::new();
        for key in keys {
            writeln!(
                tools,
                "[tool.{key}]\nversion = \"1.2.3\"\nsource = \"https://example.test/{key}\""
            )
            .unwrap();
            let path = binary_path(&root, key);
            let body = format!("#!/bin/sh\necho {key} >> probes\necho '{key} 1.2.3'\n");
            std::fs::write(&path, body).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::write(record_path(&root, key), sha256_file(&path).unwrap()).unwrap();
        }
        std::fs::write(root.join("harness/tools.toml"), tools).unwrap();
        root
    }

    fn install(root: &Path, args: &[&str], expected: &[&str]) -> String {
        std::fs::write(root.join("probes"), "").unwrap();
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .current_dir(root)
            .args(["tools", "install"])
            .args(args)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.status.success(), "{text}");
        let ran = std::fs::read_to_string(root.join("probes")).unwrap();
        assert_eq!(ran.lines().collect::<Vec<_>>(), expected, "{text}");
        text
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn install_worker(root: &Path) -> (PathBuf, String) {
        let program = binary_path(root, "fake");
        program::ready_copy(
            Path::new(env!("CARGO_BIN_EXE_step-probe")),
            &root.join("worker"),
        );
        std::fs::write(
            &program,
            "#!/bin/sh\necho fake 1.2.3\nif test -f release.lock; then ./worker lock & fi\n",
        )
        .unwrap();
        let digest = sha256_file(&program).unwrap();
        let record = record_path(root, "fake");
        std::fs::write(&record, &digest).unwrap();
        std::fs::write(root.join("build.lock"), "").unwrap();
        (record, digest)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn while_worker_is_blocked(root: &Path, check: impl FnOnce()) {
        let release = std::fs::File::create(root.join("release.lock")).unwrap();
        release.lock().unwrap();
        let (done, guard) = std::sync::mpsc::sync_channel(1);
        std::thread::scope(|scope| {
            let watchdog = scope.spawn(move || {
                let signal = guard.recv_timeout(std::time::Duration::from_secs(8));
                drop(release);
                signal
            });
            check();
            done.send(()).expect("guard released the worker");
            watchdog.join().unwrap().unwrap();
        });
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn stalled_probe(name: &str, args: &[&str]) {
        let root = project(
            name,
            "[[fast]]\nid='lint'\nprogram='fake'\ntool='fake'\ntimeout_s=1\n",
            &["fake"],
        );
        if args[0] == "init" {
            std::fs::remove_file(root.join("harness/project.toml")).unwrap();
        }
        let (record, digest) = install_worker(&root);
        let run = |command: &[&str]| {
            let mut process = Command::new(env!("CARGO_BIN_EXE_harness"));
            if args[0] == "init" {
                process.env_remove("CI").env_remove("GITHUB_ACTIONS");
            } else {
                process.env("CI", "true");
            }
            own_repo(&mut process)
                .current_dir(&root)
                .args(command)
                .output()
                .unwrap()
        };
        while_worker_is_blocked(&root, || {
            let output = run(args);
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(root.join("held").is_file(), "{text}");
            assert_eq!(output.status.code(), Some(4), "{text}");
            assert!(
                text.contains("fake") && text.contains("timed out"),
                "{text}"
            );
            if args[0] == "init" {
                assert!(root.join("harness/harness.lock").is_file(), "{text}");
                assert!(
                    text.contains("files installed")
                        && text.contains("tools install")
                        && text.contains("doctor"),
                    "{text}"
                );
            }
            std::fs::File::open(root.join("build.lock"))
                .unwrap()
                .try_lock()
                .expect("surviving version worker");
        });
        assert_eq!(std::fs::read_to_string(record).unwrap(), digest);
        std::fs::remove_file(root.join("release.lock")).unwrap();
        if args[0] == "init" {
            let install = run(&["tools", "install"]);
            assert!(install.status.success(), "{install:?}");
            let doctor = run(&["doctor"]);
            assert!(doctor.status.success(), "{doctor:?}");
        } else {
            let output = run(args);
            assert!(output.status.success(), "{output:?}");
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn ci_installer_rejects_a_stalled_probe() {
        stalled_probe("install-stall", &["tools", "install", "--skip-scheduled"]);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn doctor_rejects_a_stalled_probe() {
        stalled_probe("doctor-stall", &["doctor", "--quiet"]);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn init_reports_recovery_after_a_stalled_probe() {
        stalled_probe("init-stall", &["init", "--yes", "--vcs", "none"]);
    }

    fn client(root: &Path, name: &str, body: &str) {
        let path = root.join(name);
        let script = format!(
            "#!/bin/sh\necho {name} >> starts\nif test -n \"$GH_TOKEN\"; then echo {name} >> markers; fi\n{body}\n"
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn fresh_install(root: &Path, args: &[&str]) -> String {
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .current_dir(root)
            .env("PATH", root)
            .env("GH_TOKEN", "synthetic")
            .args(["tools", "install"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.stdout.is_empty(),
            "package progress on stdout: {output:?}"
        );
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(4), "{text}");
        assert!(!record_path(root, "fake").exists(), "{text}");
        text
    }

    const SOURCE: &str = r#"echo '{"crate":{"repository":"https://example.test/"}}'"#;
    const CARGO: &str = "[tool.fake]\nversion='1.2.3'\nsource='https://example.test/'\n";

    #[test]
    fn install_clients_drop_the_review_token_and_keep_diagnostics() {
        let root = project("clients", "", &[]);
        std::fs::write(root.join("harness/tools.toml"), CARGO).unwrap();
        client(&root, "curl", SOURCE);
        client(
            &root,
            "cargo",
            "echo progress; echo failed-build >&2; exit 33",
        );
        let text = fresh_install(&root, &[]);
        assert!(
            text.contains("progress") && text.contains("failed-build") && text.contains("33"),
            "{text}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("starts")).unwrap(),
            "curl\ncargo\n"
        );
        assert!(
            !root.join("markers").exists(),
            "an installer inherited GH_TOKEN"
        );
    }

    /// A report whose tool cannot be installed must not stop the checks of the same job.
    #[test]
    fn a_tool_of_reports_alone_never_fails_the_install() {
        let step = |keys: &str| {
            format!("[[fast]]\nid = \"audit\"\nprogram = \"fake\"\ntool = \"fake\"\n{keys}")
        };
        for (name, keys, code) in [("report", "report_only = true\n", 0), ("gate", "", 4)] {
            let root = project(&format!("broken-{name}"), &step(keys), &[]);
            std::fs::write(root.join("harness/tools.toml"), CARGO).unwrap();
            client(&root, "curl", SOURCE);
            client(&root, "cargo", "exit 33");
            let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .current_dir(&root)
                .env("PATH", &*root)
                .args(["tools", "install", "--skip-scheduled"])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(code), "{output:?}");
            assert!(!record_path(&root, "fake").exists());
            let said = String::from_utf8_lossy(&output.stdout);
            let line = "fake 1.2.3: not installed, so its report has no result: ";
            assert_eq!(said.contains(line), code == 0, "{output:?}");
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn registry_overflow_stops_a_worker_holding_stdout_open() {
        let root = project("registry-overflow", "", &[]);
        std::fs::write(root.join("harness/tools.toml"), CARGO).unwrap();
        // A valid reply cannot excuse an extra byte on stderr. The worker keeps
        // stdout open after the registry client exits.
        client(&root, "cargo", "exit 33");
        client(
            &root,
            "curl",
            &format!(
                "{SOURCE}\n/usr/bin/mkfifo held || exit 1\n./worker lock 2>&- &\n\
                 /bin/cat held > handshake || exit 1\n\
                 exec /usr/bin/head -c 134217729 /dev/zero >&2"
            ),
        );
        program::ready_copy(
            Path::new(env!("CARGO_BIN_EXE_step-probe")),
            &root.join("worker"),
        );
        let build = std::fs::File::create(root.join("build.lock")).unwrap();
        while_worker_is_blocked(&root, || {
            let text = fresh_install(&root, &["--timeout-s", "5"]);
            assert_eq!(std::fs::read(root.join("handshake")).unwrap(), b"ready");
            assert!(
                text.contains("curl") && text.contains("exceeded 128 MiB"),
                "{text}"
            );
            build.try_lock().expect("surviving registry worker");
            assert_eq!(
                std::fs::read_to_string(root.join("starts")).unwrap(),
                "curl\n"
            );
        });
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn install_build_timeout_stops_the_worker_and_removes_the_partial_binary() {
        let root = project("build-timeout", "", &[]);
        std::fs::write(root.join("harness/tools.toml"), CARGO).unwrap();
        client(&root, "curl", SOURCE);
        client(
            &root,
            "cargo",
            "echo partial > .harness/tools/bin/fake\n./worker lock &",
        );
        program::ready_copy(
            Path::new(env!("CARGO_BIN_EXE_step-probe")),
            &root.join("worker"),
        );
        let build = std::fs::File::create(root.join("build.lock")).unwrap();
        while_worker_is_blocked(&root, || {
            let text = fresh_install(&root, &["--skip-scheduled", "--timeout-s", "1"]);
            assert!(root.join("held").is_file(), "{text}");
            assert!(
                text.contains("cargo") && text.contains("timed out"),
                "{text}"
            );
            build.try_lock().expect("surviving package worker");
            assert!(!binary_path(&root, "fake").exists(), "{text}");
        });
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn install_download_timeout_removes_the_part_file_after_eof() {
        let root = project("download-timeout", "", &[]);
        let pin = format!(
            "{CARGO}url='https://example.test/download'\nsha256='{}'\n",
            "a".repeat(64)
        );
        std::fs::write(root.join("harness/tools.toml"), pin).unwrap();
        client(
            &root,
            "curl",
            "echo partial > .harness/tools/bin/fake.part\nexec ./worker lock >&- 2>&-",
        );
        program::ready_copy(
            Path::new(env!("CARGO_BIN_EXE_step-probe")),
            &root.join("worker"),
        );
        let build = std::fs::File::create(root.join("build.lock")).unwrap();
        while_worker_is_blocked(&root, || {
            let text = fresh_install(&root, &["--timeout-s", "1"]);
            assert!(root.join("held").is_file(), "{text}");
            assert!(
                text.contains("curl") && text.contains("timed out"),
                "{text}"
            );
            build.try_lock().expect("surviving download");
            assert!(
                !root.join(".harness/tools/bin/fake.part").exists(),
                "{text}"
            );
            assert!(!binary_path(&root, "fake").exists(), "{text}");
        });
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn system_digest_uses_the_system_program_when_available() {
        let root = project("system-digest", "", &["fake"]);
        client(&root, "openssl", "exit 4");
        let record = std::fs::read_to_string(record_path(&root, "fake")).unwrap();
        client(&root, "shasum", &format!("echo {}", record.trim()));
        for system in [true, false] {
            std::fs::write(root.join("starts"), "").unwrap();
            std::fs::write(root.join("probes"), "").unwrap();
            let mut folders = vec![root.as_ref()];
            if system {
                folders.push(Path::new("/usr/bin"));
            }
            let result = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .current_dir(&root)
                .env("PATH", std::env::join_paths(folders).unwrap())
                .env("GH_TOKEN", "synthetic")
                .args(["tools", "install"])
                .output()
                .unwrap();
            assert!(result.status.success(), "{result:?}");
            assert!(
                String::from_utf8_lossy(&result.stdout).contains("fake 1.2.3: already installed")
            );
            let starts = std::fs::read_to_string(root.join("starts")).unwrap();
            if system && Path::new("/usr/bin/openssl").is_file() {
                assert_eq!(starts, "");
            } else {
                assert_eq!(starts, "shasum\n");
            }
            assert!(!root.join("markers").exists());
            assert_eq!(
                std::fs::read_to_string(root.join("probes")).unwrap(),
                "fake\n"
            );
        }
    }

    #[test]
    fn installed_digest_matches_raw_path_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let root = project("escaped-file", "", &[]);
        let name = if cfg!(target_os = "linux") {
            std::ffi::OsStr::from_bytes(b"tool\\with\nbytes-\xff")
        } else {
            std::ffi::OsStr::new("tool\\with\nbytes-α")
        };
        let file = root.join(name);
        std::fs::write(&file, b"abc").unwrap();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&file).unwrap(), expected);
        harness_runner::commands::tools_install::verify_download(&file, expected).unwrap();
    }

    #[test]
    fn install_rename_failure_removes_the_executable_part() {
        let root = project("rename-failure", "", &[]);
        let hash = "a".repeat(64);
        let pin = format!("{CARGO}url='https://example.test/download'\nsha256='{hash}'\n");
        std::fs::write(root.join("harness/tools.toml"), pin).unwrap();
        client(&root, "shasum", &format!("echo {hash}"));
        client(
            &root,
            "curl",
            "echo script > .harness/tools/bin/fake.part\n/bin/mkdir .harness/tools/bin/fake",
        );
        let text = fresh_install(&root, &[]);
        assert!(text.contains("rename failed"), "{text}");
        assert!(
            !root.join(".harness/tools/bin/fake.part").exists(),
            "{text}"
        );
        assert!(binary_path(&root, "fake").is_dir());
    }

    #[test]
    fn install_reports_a_part_cleanup_failure() {
        let root = project("cleanup-failure", "", &[]);
        let pin = format!(
            "{CARGO}url='https://example.test/download'\nsha256='{}'\n",
            "a".repeat(64)
        );
        std::fs::write(root.join("harness/tools.toml"), pin).unwrap();
        client(
            &root,
            "curl",
            "/bin/mkdir .harness/tools/bin/fake.part\nexit 33",
        );
        let text = fresh_install(&root, &[]);
        assert!(text.contains("33") && text.contains("fake.part"), "{text}");
        assert!(root.join(".harness/tools/bin/fake.part").is_dir());
    }

    #[test]
    fn one_tier_preserves_shared_and_unassigned_tools() {
        let gates = r#"
[[fast]]
id = "test"
program = "cargo"
tool = "cargo-nextest"
timeout_s = 5

[[full]]
id = "all"
program = "cargo"
tool = "cargo-nextest"
timeout_s = 5

[[full]]
id = "licenses"
program = "cargo"
tool = "cargo-deny"
timeout_s = 5

[[scheduled]]
id = "docs"
program = "lychee"
tool = "lychee"
timeout_s = 5
"#;
        let keys = ["cargo-deny", "cargo-nextest", "lychee", "unassigned"];
        let root = project("tiers", gates, &keys);
        let fast = install(&root, &["--tier", "fast"], &["cargo-nextest", "unassigned"]);
        assert!(fast.contains("cargo-deny 1.2.3: deferred"), "{fast}");
        assert!(fast.contains("lychee 1.2.3: deferred"), "{fast}");
        assert!(fast.contains("tools install"), "{fast}");
        install(
            &root,
            &["--skip-scheduled"],
            &["cargo-deny", "cargo-nextest", "unassigned"],
        );
        install(&root, &[], &keys);
    }

    #[test]
    fn fast_keeps_indirect_calls_and_other_tiers_can_be_selected() {
        let gates = r#"
[[fast]]
id = "lint"
program = "ruff"
timeout_s = 5

[[fast]]
id = "licenses"
program = "cargo"
args = ["+stable", "deny", "check"]
timeout_s = 5

[[full]]
id = "all"
program = "cargo"
tool = "cargo-nextest"
timeout_s = 5

[[full]]
id = "all-lints"
program = "ruff"
tool = "ruff"
timeout_s = 5

[[scheduled]]
id = "advisories"
program = "cargo"
tool = "cargo-deny"
timeout_s = 5
"#;
        let keys = ["cargo-deny", "cargo-nextest", "ruff"];
        let root = project("indirect", gates, &keys);
        install(&root, &["--tier", "fast"], &["cargo-deny", "ruff"]);
        install(&root, &["--tier", "full"], &["cargo-nextest", "ruff"]);
        install(&root, &["--tier", "scheduled"], &["cargo-deny"]);
    }

    #[test]
    fn a_test_list_can_run_any_installed_tool() {
        let gates = r#"
[[fast]]
id = "list"
check = "test-lists"

[[full]]
id = "test"
program = "vitest"
tool = "vitest"
timeout_s = 5
"#;
        let root = project("lister", gates, &["vitest"]);
        install(&root, &["--tier", "fast"], &["vitest"]);
    }

    #[test]
    fn npm_scripts_can_use_tools_from_another_pack() {
        for (command, args) in [("test", r#"["test"]"#), ("lint", r#"["run", "lint"]"#)] {
            let gates = format!(
                r#"
[[fast]]
id = "app"
program = "npm"
args = {args}
timeout_s = 5

[[full]]
id = "licenses"
program = "cargo"
tool = "cargo-deny"
timeout_s = 5

[[scheduled]]
id = "external-links"
program = "lychee"
tool = "lychee"
timeout_s = 5
"#
            );
            let root = project(command, &gates, &["cargo-deny", "lychee"]);
            install(&root, &["--tier", "fast"], &["cargo-deny"]);
        }
    }

    #[test]
    fn linked_checkout_selects_steps_locally_and_pins_from_main() {
        let gates = r#"
[[full]]
id = "lint"
program = "ruff"
tool = "ruff"
timeout_s = 5
"#;
        let main = project("main", gates, &["ruff"]);
        let tree = main.with_extension("linked");
        std::fs::write(
            main.join("harness/project.toml"),
            "[workspace]\nlayout = \"repo\"\nvcs = \"git\"\n",
        )
        .unwrap();
        for args in [
            vec!["init", "-q", "-b", "main"],
            vec!["add", "harness"],
            vec![
                "-c",
                "user.name=Sample",
                "-c",
                "user.email=sample@example.test",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "feat: configure lint",
            ],
            vec![
                "worktree",
                "add",
                "--quiet",
                "--detach",
                tree.to_str().unwrap(),
            ],
        ] {
            let result = own_repo(&mut Command::new("git"))
                .current_dir(&main)
                .args(args)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        let path = tree.join("harness/gates.toml");
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("[[full]]", "[[fast]]");
        std::fs::write(path, text).unwrap();
        std::fs::write(tree.join("harness/tools.toml"), "").unwrap();
        install(&tree, &["--tier", "fast"], &["ruff"]);
        install(&main, &["--tier", "fast"], &[]);
        check_worktree_versions(&main, &tree);
    }

    fn check_worktree_versions(main: &Path, tree: &Path) {
        let path = tree.join("harness/gates.toml");
        let gates = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            path,
            format!("{gates}parser = \"exit-code\"\nmeasure = \"QM-05\"\n"),
        )
        .unwrap();
        std::fs::write(
            tree.join("harness/quality.toml"),
            r#"version = 1
[[row]]
qm = "QM-05"
step = "lint"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "ruff"
"#,
        )
        .unwrap();
        let verify = || {
            own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
                .current_dir(tree)
                .env_remove("CI")
                .env_remove("GITHUB_ACTIONS")
                .env_remove("HARNESS_ALLOW_UNPINNED_TOOLS")
                .env_remove("ACME_ALLOW_UNPINNED_TOOLS")
                .args(["verify", "fast", "--step", "lint"])
                .output()
                .unwrap()
        };
        let pins = std::fs::read_to_string(main.join("harness/tools.toml")).unwrap();
        let local = tree.join("harness/tools.toml");
        std::fs::write(&local, &pins).unwrap();
        install(tree, &["--tier", "fast"], &["ruff"]);
        let success = verify();
        assert!(success.status.success(), "{success:?}");
        assert!(
            String::from_utf8_lossy(&success.stdout).contains("verify passed: 1 check in "),
            "{success:?}"
        );

        std::fs::write(local, pins.replace("1.2.3", "1.2.4")).unwrap();
        let failure = verify();
        assert_eq!(failure.status.code(), Some(4), "{failure:?}");
        let report = String::from_utf8_lossy(&failure.stdout);
        assert!(
            report.contains("ruff reports 1.2.3, and harness/tools.toml wants 1.2.4"),
            "{failure:?}"
        );
        assert!(report.contains("main checkout pins ruff 1.2.3"), "{report}");
        assert!(!report.contains("tools install"), "{report}");
        assert_eq!(
            std::fs::read_to_string(main.join("harness/tools.toml")).unwrap(),
            pins
        );
    }
}
