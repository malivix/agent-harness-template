//! Checks the two git hook files under `.githooks/` in the repository.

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

    /// Each hook with its `exec` line (harness.md section 5.2).
    const HOOKS: [(&str, &str); 2] = [
        ("pre-commit", "exec cargo xtask verify fast --staged"),
        ("commit-msg", "exec cargo xtask commit-msg \"$1\""),
    ];

    fn hook_path(name: &str) -> PathBuf {
        nexo_dir().join(".githooks").join(name)
    }

    fn hook_text(name: &str) -> String {
        std::fs::read_to_string(hook_path(name)).expect("the hook file is readable")
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn each_hook_is_three_lines() {
        for (name, _) in HOOKS {
            let text = hook_text(name);
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), 3, "hook {name}");
            assert_eq!(lines[0], "#!/bin/sh", "hook {name}");
            assert_eq!(lines[1], "set -eu", "hook {name}");
        }
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn each_hook_is_executable() {
        use std::os::unix::fs::PermissionsExt;
        for (name, _) in HOOKS {
            let mode = std::fs::metadata(hook_path(name))
                .expect("the hook file exists")
                .permissions()
                .mode();
            assert_eq!(mode & 0o111, 0o111, "hook {name} mode {mode:o}");
        }
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn each_hook_has_unix_line_ends() {
        for (name, _) in HOOKS {
            let text = hook_text(name);
            assert!(!text.contains('\r'), "hook {name} holds a carriage return");
            assert!(text.ends_with('\n'), "hook {name} lacks a final newline");
        }
    }

    #[test]
    #[ignore = "round-trip: reads the original project checkout; run with NEXO_DIR=<nexo> cargo test -- --ignored"]
    fn each_hook_execs_cargo_xtask() {
        for (name, exec) in HOOKS {
            let text = hook_text(name);
            assert_eq!(text.lines().nth(2), Some(exec), "hook {name}");
        }
    }
}
