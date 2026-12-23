//! Whether an agent runs this process (review finding 11). `init` asks.
//!
//! A session is an agent's when any of these is set, to anything: `CLAUDECODE`,
//! `HARNESS_AGENT`, a `CLAUDE_CODE_*` or a `CODEX_*` variable. An agent that clears its own
//! environment passes as a person (R-65). CI on the merge base is the boundary that holds.

use std::ffi::OsString;

/// The variables whose presence marks an agent session.
const NAMES: &[&str] = &["CLAUDECODE", "HARNESS_AGENT"];

/// The prefixes whose variables mark an agent session.
const PREFIXES: &[&str] = &["CLAUDE_CODE_", "CODEX_"];

/// True when `vars` show an agent session (see the module text).
#[must_use]
pub fn session(vars: &[(OsString, OsString)]) -> bool {
    vars.iter().any(|(key, _)| {
        let key = key.to_string_lossy();
        NAMES.contains(&key.as_ref()) || PREFIXES.iter().any(|prefix| key.starts_with(prefix))
    })
}

/// The environment of this process.
#[must_use]
pub fn process_vars() -> Vec<(OsString, OsString)> {
    std::env::vars_os().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str) -> Vec<(OsString, OsString)> {
        vec![(OsString::from(name), OsString::new())]
    }

    #[test]
    fn each_agent_variable_marks_a_session() {
        for name in [
            "CLAUDECODE",
            "HARNESS_AGENT",
            "CLAUDE_CODE_ENTRYPOINT",
            "CODEX_SANDBOX",
        ] {
            assert!(session(&one(name)), "{name}");
        }
        for name in ["CLAUDE", "CODEX", "PATH", "HARNESS_AGENTS_X"] {
            assert!(!session(&one(name)), "{name}");
        }
    }
}
