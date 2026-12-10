//! `harness hook <name>` of ruling R-93: the settings an older version wrote still call it.

#[cfg(test)]
mod tests {
    use std::process::Command;

    /// Exit 2 from a `PreToolUse` hook would block every tool call of the agent, so the retired
    /// command exits 0 and says nothing.
    #[test]
    fn a_retired_hook_passes_silently() {
        for args in [&["hook", "policy"][..], &["hook", "format"], &["hook"]] {
            let output = Command::new(env!("CARGO_BIN_EXE_harness"))
                .args(args)
                .current_dir(env!("CARGO_TARGET_TMPDIR"))
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(0), "{args:?}");
            assert_eq!(output.stdout, b"", "{args:?}");
            assert_eq!(output.stderr, b"", "{args:?}");
        }
    }
}
