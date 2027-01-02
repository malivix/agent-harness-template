//! Guard the public CLI's output boundary, including the few live notices.
#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn a_bad_option_cannot_start_a_second_diagnostic() {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_harness"))
            .args(["check-harness", "unexpected\n::error::not a command\x1b[0m"])
            .current_dir(env!("CARGO_TARGET_TMPDIR"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("unexpected"), "{text}");
        assert!(!text.contains('\x1b'));
        assert!(!text.lines().any(|line| line.starts_with("::")), "{text}");
    }

    fn inspect(folder: &Path, notices: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                inspect(&path, notices);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let name = path
                    .strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")))
                    .unwrap();
                let name = name.to_str().unwrap();
                let text = std::fs::read_to_string(&path).unwrap();
                if text.contains("output::show(") {
                    assert!(
                        name == "src/main.rs"
                            || name == "src/message.rs"
                            || name.starts_with("src/message/"),
                        "{name}"
                    );
                }
                if text.contains("output::progress(") {
                    notices.push(name.to_owned());
                }
                assert!(
                    !text.contains("output::line(") && !text.contains("output::error_line("),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn only_the_main_program_and_messages_write_results() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut notices = Vec::new();
        inspect(&root, &mut notices);
        inspect(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"),
            &mut notices,
        );
        notices.sort();
        assert_eq!(
            notices,
            [
                "src/commands/verify/base_run.rs",
                "src/commands/verify/run_lock.rs",
                "src/sync.rs",
                "src/verify/cancellation.rs",
            ]
        );
        assert!(
            std::fs::read_to_string(root.join("main.rs"))
                .unwrap()
                .contains("output::show(")
        );
    }
}
