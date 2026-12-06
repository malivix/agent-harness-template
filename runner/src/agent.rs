//! Whether an agent runs this process (review finding 11): one test for `init`, `trust` and
//! `improve`, so each reads the same variables.
//!
//! A session is an agent's when any of these is set, to anything: `CLAUDECODE`,
//! `HARNESS_AGENT`, a `CLAUDE_CODE_*` or a `CODEX_*` variable. An agent that clears its own
//! environment and runs under a pseudo-terminal (`script -q /dev/null harness trust`) passes
//! as a person; that limit is ruling R-65's, and CI on the merge base with the forge's required
//! code-owner review is the boundary that holds. **Proposed** (R-65).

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
