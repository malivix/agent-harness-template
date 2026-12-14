//! `harness doctor` in a folder with no project, the first command the README gives.

#[cfg(test)]
mod tests {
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
        let root = std::env::temp_dir().join(format!("doctor-private-{}", std::process::id()));
        std::fs::create_dir_all(root.join("harness")).unwrap();
        let pin = "f".repeat(40);
        let project = format!(
            "[workspace]\nvcs = 'none'\n[harness]\ncrate_dir = ''\n\
        template_repo = 'https://example.invalid/private'\nrunner_rev = '{pin}'\n"
        );
        std::fs::write(root.join("harness/project.toml"), project).unwrap();
        let result = harness(&root, &["doctor"]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(result.status.success(), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(
            text.contains("worker read access")
                && text.contains(&pin)
                && !text.contains("example.invalid"),
            "{text}"
        );
    }
}
