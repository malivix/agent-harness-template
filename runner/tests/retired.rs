//! The retired commands and checks: older installs still name them (`src/retired.rs`).

#[cfg(test)]
mod tests {
    use std::process::Command;

    /// Exit 2 from an agent hook would block every tool call, and a hook's stdout can reach the
    /// agent, so a retired command exits 0 with one line on stderr alone. A command that gave a
    /// verdict exits 2: a gate that still calls it must not pass without a result.
    #[test]
    fn a_retired_command_prints_one_line_and_passes_no_gate() {
        for (line, code) in [
            ("hook policy", 0),
            ("hook", 0),
            ("pinned", 0),
            ("trust", 0),
            ("improve --max 0", 0),
            ("upstream a.md", 0),
            ("link-locations", 0),
            ("commit-msg .git/COMMIT_EDITMSG", 0),
            ("bench", 2),
            ("bench --help", 2),
            ("accept M1", 2),
            ("ledger list --kind run", 0),
            ("ledger add --check a --class lint --summary b", 0),
            ("ledger verify", 2),
            ("owner-queue add --item a --why b --proposed c", 2),
            ("owner-queue list", 2),
            ("lease take src --ttl 2h", 2),
            ("ratchet update", 2),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_harness"))
                .args(line.split(' '))
                .current_dir(env!("CARGO_TARGET_TMPDIR"))
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(code), "{line}");
            assert_eq!(output.stdout, b"", "{line}");
            let text = String::from_utf8(output.stderr).unwrap();
            assert_eq!(text.lines().count(), 1, "{line}: {text}");
            assert!(text.contains("is retired"), "{line}: {text}");
            if line.starts_with("commit-msg ") {
                assert_eq!(text, include_str!("data/output/commit-msg.txt"));
            }
        }
    }

    #[test]
    fn a_retired_check_still_loads_from_an_older_gates_file() {
        for id in ["fails-first", "in-flight"] {
            let entry = harness_runner::checks::find(harness_runner::checks::CHECKS, id).unwrap();
            assert!(!entry.harness && !entry.needs_merge_base, "{id}");
        }
    }
}
