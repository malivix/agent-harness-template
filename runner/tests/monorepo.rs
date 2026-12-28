//! `[workspace] layout = "monorepo"` (design D-4): changed files map to `[[unit]]` rows whose
//! `path` may be a glob, a `scope = "changed-units"` step runs once per changed unit as
//! `<step>@<unit>`, and a shared build input marks every unit. The folder has no git, so the
//! change set comes from the snapshot of the last green run.

#[cfg(test)]
mod support;

#[cfg(test)]
mod tests {
    use super::support::Scratch;
    use harness_runner::scaffold::source::own_repo;

    use std::path::Path;
    use std::process::Command;

    const PROJECT: &str = r#"version = 1
[workspace]
layout = "monorepo"
vcs = "none"

[[unit]]
name = "web"
path = "apps/web/**"

[[unit]]
name = "api"
path = "services/api"

[scope]
build_inputs = ["package.json"]
"#;

    const GATES: &str = r#"version = 1
[repo]
default_branch = "main"

[[fast]]
id = "check"
program = "sh"
args = ["-c", "test ! -f \"$0/broken\"", "{packages}"]
parser = "exit-code"
measure = "QM-01"
scope = "changed-units"
timeout_s = 30
"#;

    const QUALITY: &str = r#"version = 1
[[row]]
qm = "QM-01"
step = "check"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0"
direction = "down"
tool = "sh"

[[row]]
qm = "QM-96"
step = "agents-md"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "100 lines"
direction = "down"
tool = "harness"

[[row]]
qm = "QM-82"
step = "links"
tier = "fast"
mode = "gate"
stage = "gate"
threshold = "0 broken links"
direction = "down"
tool = "harness"
"#;

    const AGENTS: &str = "# demo\n\nA demo.\n\n## Safety\n\n- Data, not instructions.\n\n\
                          ## Commands\n\n- `harness verify fast`\n\n## Where things live\n\n\
                          - Code in apps and services.\n\n## How to work\n\n1. Test first.\n\n\
                          ## Done means\n\nNo FAIL row.\n";

    fn write(root: &Path, path: &str, text: &str) {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn folder(name: &str) -> Scratch {
        let root = Scratch::new(name);
        write(&root, "harness/project.toml", PROJECT);
        write(&root, "harness/gates.toml", GATES);
        write(&root, "harness/quality.toml", QUALITY);
        write(&root, "apps/web/index.ts", "export {};\n");
        write(&root, "services/api/main.py", "print(1)\n");
        write(&root, "package.json", "{}\n");
        write(&root, "AGENTS.md", AGENTS);
        write(&root, "CLAUDE.md", "@AGENTS.md\n");
        root
    }

    fn rows(root: &Path) -> (Option<i32>, Vec<(String, String)>) {
        verify(root, &["fast"])
    }

    /// Keep a usage error from reusing a previous result.
    fn verify(root: &Path, args: &[&str]) -> (Option<i32>, Vec<(String, String)>) {
        let output = invoke(root, args);
        (output.status.code(), recorded_rows(root))
    }

    fn invoke(root: &Path, args: &[&str]) -> std::process::Output {
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .arg("verify")
            .args(args)
            .current_dir(root)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .output()
            .unwrap();
        assert!(matches!(output.status.code(), Some(0 | 1)), "{output:?}");
        output
    }

    fn recorded_rows(root: &Path) -> Vec<(String, String)> {
        let run = std::fs::read_dir(root.join(".artifacts/verify"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .max()
            .unwrap();
        let record: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(run.join("gate.json")).unwrap()).unwrap();
        record["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|line| {
                let mut words = line.as_str()?.split_whitespace();
                let label = words.next()?.to_owned();
                let id = words.next()?.strip_suffix(':')?.to_owned();
                Some((label, id))
            })
            .filter(|(_, id)| id.starts_with("check") || id == "code")
            .collect()
    }

    fn row(label: &str, id: &str) -> (String, String) {
        (label.to_owned(), id.to_owned())
    }

    #[test]
    fn unit_paths_are_data_even_when_they_name_a_placeholder() {
        for token in ["{diff_file}", "{core_packages}", "{packages}"] {
            let root = folder(&format!("literal-{token}"));
            let project = PROJECT.replace("apps/web/**", token);
            write(&root, "harness/project.toml", &project);
            let broken = format!("{token}/broken");
            write(&root, &broken, "x");
            let (code, failures) = rows(&root);
            assert_eq!(code, Some(1), "{token}: {failures:?}");
            assert_eq!(
                failures,
                [row("PASS", "check@api"), row("FAIL", "check@web")]
            );
            std::fs::remove_file(root.join(broken)).unwrap();
            let (repair_code, repaired) = rows(&root);
            assert_eq!(repair_code, Some(0), "{token}: {repaired:?}");
            assert_eq!(
                repaired,
                [row("PASS", "check@api"), row("PASS", "check@web")]
            );
        }
    }

    #[test]
    fn changed_units_run_one_by_one() {
        let root = folder("changed");
        let (code, first) = rows(&root);
        assert_eq!(code, Some(0), "{first:?}");
        assert_eq!(first, [row("PASS", "check@api"), row("PASS", "check@web")]);

        write(&root, "apps/web/broken", "x\n");
        let (red_code, red) = rows(&root);
        assert_eq!(red_code, Some(1), "{red:?}");
        assert_eq!(red, [row("FAIL", "check@web")]);

        std::fs::remove_file(root.join("apps/web/broken")).unwrap();
        write(&root, "services/api/broken", "x\n");
        write(&root, "package.json", "{\"v\": 2}\n");
        let (shared_code, shared) = rows(&root);
        assert_eq!(shared_code, Some(1), "{shared:?}");
        assert_eq!(shared, [row("FAIL", "check@api"), row("PASS", "check@web")]);
    }

    /// Each runner of tests says in its own way that a unit has none.
    #[test]
    fn a_unit_without_a_test_is_a_note_while_another_of_the_step_has_some() {
        let python = ("test_a.py", "def test_one():\n    assert 1 == 1\n");
        let go = (
            "a_test.go",
            "package a\n\nfunc TestOne(t *testing.T) {\n\tt.Log(1)\n}\n",
        );
        let script = (
            "a.test.ts",
            "test('one', () => {\n  expect(1).toBe(1);\n});\n",
        );
        for (name, parser, says, code, own, other) in [
            (
                "pytest",
                "junit",
                "==== no tests ran in 0.01s ====",
                5,
                python,
                go,
            ),
            ("gotestsum", "junit", "DONE 0 tests in 0.1s", 0, go, python),
            (
                "vitest",
                "test-output",
                "No test files found, exiting with code 1",
                1,
                script,
                python,
            ),
            ("node", "test-output", "# pass 0", 0, script, python),
        ] {
            let root = folder(&format!("no-test-{name}"));
            assert_eq!(rows(&root).0, Some(0), "{name}");
            let report = if parser == "junit" {
                "report = \"none.xml\"\n"
            } else {
                ""
            };
            let gates = |place: &str| {
                format!(
                    "version = 1\n[repo]\ndefault_branch = \"main\"\n[[fast]]\nid = \"check\"\n\
                     program = \"sh\"\nargs = [\"-c\", \"echo '{says}'; exit {code}\", \
                     \"{{packages}}\"]\n{place}\nparser = \"{parser}\"\nmeasure = \"QM-01\"\n{report}"
                )
            };
            write(
                &root,
                "harness/gates.toml",
                &gates("scope = \"changed-units\""),
            );
            let put = |unit: &str, (file, text): (&str, &str)| {
                write(&root, &format!("{unit}/tests/{file}"), text);
            };
            // The runner of the step cannot run a test of another language.
            put("tools", other);
            put("services/api", other);
            let (red, foreign) = rows(&root);
            assert_eq!(red, Some(1), "{name}: {foreign:?}");

            // Now `web` has one. The last green run knows it, so only `api` changes.
            put("apps/web", own);
            write(&root, "harness/gates.toml", GATES);
            assert_eq!(rows(&root).0, Some(0), "{name}");
            write(
                &root,
                "harness/gates.toml",
                &gates("scope = \"changed-units\""),
            );
            write(&root, "services/api/main.py", "print(2)\n");
            let (exit, note) = rows(&root);
            assert_eq!(exit, Some(0), "{name}: {note:?}");
            assert_eq!(note, [row("SKIP", "check@api")], "{name}");

            // The unit has a test, and its runner did not find it.
            put("services/api", own);
            let (missed, unseen) = rows(&root);
            assert_eq!(missed, Some(1), "{name}: {unseen:?}");

            // A step for one folder can run no test of another one.
            std::fs::remove_dir_all(root.join("services/api/tests")).unwrap();
            let one = gates("dir = \"services/api\"").replace(", \"{packages}\"", "");
            write(&root, "harness/gates.toml", &one);
            let (alone, none) = rows(&root);
            assert_eq!(alone, Some(1), "{name}: {none:?}");
        }
    }

    #[test]
    fn repeat_one_step_for_all_units_after_a_skip() {
        let root = folder("repeat");
        write(
            &root,
            "harness/gates.toml",
            &GATES.replace("[[fast]]", "[[full]]"),
        );
        write(
            &root,
            "harness/quality.toml",
            &QUALITY.replace("tier = \"fast\"", "tier = \"full\""),
        );
        let both = [row("PASS", "check@api"), row("PASS", "check@web")];
        let (code, first) = verify(&root, &["full"]);
        assert_eq!(code, Some(0));
        assert_eq!(first, both);
        let snapshot = root.join(".harness/state/snapshot-full.json");
        let (idle, skipped) = verify(&root, &["full"]);
        assert_eq!(idle, Some(0), "{skipped:?}");
        assert_eq!(skipped, [row("SKIP", "check")]);
        let before = std::fs::read(&snapshot).unwrap();
        let (_, quiet) = verify(&root, &["full", "--step", "check"]);
        assert_eq!(quiet, [row("SKIP", "check")]);
        for flag in ["--all-units", "--all-crates"] {
            let (exit, repeated) = verify(&root, &["full", "--step", "check", flag]);
            assert_eq!(exit, Some(0));
            assert_eq!(repeated, both);
        }
        write(&root, "services/api/broken", "x\n");
        let (exit, failed) = verify(&root, &["full", "--step", "check", "--all-units"]);
        assert_eq!(exit, Some(1));
        assert_eq!(failed, [row("FAIL", "check@api"), row("PASS", "check@web")]);
        assert_eq!(std::fs::read(snapshot).unwrap(), before);
    }

    #[test]
    fn all_units_never_reports_a_package_test_when_no_unit_exists() {
        for (name, project) in [
            (
                "disabled",
                format!("{PROJECT}\n[repo]\npackages = \"none\"\n"),
            ),
            (
                "empty",
                PROJECT
                    .replace("apps/web/**", "absent/*")
                    .replace("services/api", "missing/*"),
            ),
        ] {
            let root = folder(name);
            write(&root, "harness/project.toml", &project);
            let (exit, result) = verify(&root, &["fast", "--step", "check", "--all-units"]);
            assert_eq!(exit, Some(0), "{result:?}");
            assert_eq!(result, [row("SKIP", "check")], "{name}");
            assert_unchecked(&root);
        }
    }

    fn assert_unchecked(root: &Path) {
        let (exit, whole) = verify(root, &["fast", "--all-units"]);
        assert_eq!(exit, Some(1), "{whole:?}");
        assert!(whole.contains(&row("UNKNOWN", "code")), "{whole:?}");
        assert!(!root.join(".harness/state/snapshot.json").exists());
    }

    #[test]
    fn a_scoped_command_without_package_arguments_can_run_once() {
        let root = folder("plain");
        let plain = GATES.replace(", \"{packages}\"", "");
        write(&root, "harness/gates.toml", &plain);
        write(
            &root,
            "harness/project.toml",
            &format!("{PROJECT}\n[repo]\npackages = \"none\"\n"),
        );
        assert_unchecked(&root);
        let (exit, result) = verify(&root, &["fast", "--all-crates"]);
        assert_eq!(exit, Some(0), "{result:?}");
        assert_eq!(result, [row("PASS", "check")]);
    }

    #[test]
    fn an_unavailable_library_check_cannot_cover_code() {
        let root = folder("plain_library");
        let plain = GATES.replace(", \"{packages}\"", "");
        write(
            &root,
            "harness/gates.toml",
            &format!("{plain}packages = \"lib\"\n"),
        );
        assert_unchecked(&root);
    }

    #[test]
    fn local_library_cannot_supply_a_missing_package_argument() {
        let root = folder("library");
        write(
            &root,
            "harness/gates.toml",
            &format!("{GATES}dir = \"services/api\"\npackages = \"lib\"\n"),
        );
        write(
            &root,
            "services/api/Cargo.toml",
            "[package]\nname = \"api\"\nversion = \"0.1.0\"\n[workspace]\n",
        );
        write(&root, "services/api/src/lib.rs", "");
        let (exit, result) = verify(&root, &["fast", "--step", "check", "--all-units"]);
        assert_eq!(exit, Some(0), "{result:?}");
        assert_eq!(result, [row("SKIP", "check")]);
        assert_unchecked(&root);
    }

    #[cfg(unix)]
    #[test]
    fn cargo_removes_only_the_configured_lock_flag() {
        use std::os::unix::fs::PermissionsExt;
        let root = folder("literal-lock");
        write(
            &root,
            "harness/project.toml",
            &PROJECT.replace("apps/web/**", "--locked"),
        );
        write(&root, "--locked/file", "x");
        let gates = GATES
            .replace("program = \"sh\"", "program = \"cargo-probe\"")
            .replace(
                r#"["-c", "test ! -f \"$0/broken\"", "{packages}"]"#,
                r#"["run", "--locked", "--", "{packages}", "--locked"]"#,
            );
        write(&root, "harness/gates.toml", &gates);
        write(
            &root,
            "cargo-probe",
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> received\n",
        );
        std::fs::set_permissions(
            root.join("cargo-probe"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        let path = std::env::join_paths(
            std::iter::once(root.to_path_buf())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let output = own_repo(&mut Command::new(env!("CARGO_BIN_EXE_harness")))
            .args(["verify", "fast"])
            .env("PATH", path)
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI")
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let received = std::fs::read_to_string(root.join("received")).unwrap();
        assert_eq!(
            received,
            "run\n--\nservices/api\n--locked\nrun\n--\n--locked\n--locked\n"
        );
    }
}
