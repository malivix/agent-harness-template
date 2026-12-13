//! Ratchet files (harness.md section 12.1): `harness/ratchets/<name>.toml`.
//!
//! A ratchet file holds numbers that may only move in their good direction. An entry that is
//! missing stands for 0. [`compare`] says where a current number stands against its entry.
//!
//! A step that checks a ratchet reports each number that differs from its entry as one
//! finding. Its `path` is the entry scope, `value` the measured number and `limit` the entry.
//! [`finding_message`] writes its message and [`measured_entry`] reads the entry key and the
//! measured number back, so `cargo xtask ratchet update` reads the step record and nothing
//! else. A number equal to its entry has no finding.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::quality::Direction;
use crate::exit::HarnessError;
use crate::record::Finding;

mod ratchet_file;
pub use ratchet_file::RatchetFile;

/// Where a current number stands against its recorded one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RatchetResult {
    /// The same number.
    Equal,
    /// A number in the bad direction. It fails.
    Worse,
    /// A number in the good direction. It also fails, until `ratchet update` records it.
    Better,
}

/// Compares `current` with `recorded`. `direction` is the way a number gets better.
#[must_use]
pub fn compare(current: u64, recorded: u64, direction: Direction) -> RatchetResult {
    match (current.cmp(&recorded), direction) {
        (Ordering::Equal, _) => RatchetResult::Equal,
        (Ordering::Greater, Direction::Down) | (Ordering::Less, Direction::Up) => {
            RatchetResult::Worse
        }
        (Ordering::Less, Direction::Down) | (Ordering::Greater, Direction::Up) => {
            RatchetResult::Better
        }
    }
}

/// The message of a ratchet finding: `<scope>: <current> <kind>, recorded <recorded>`, or
/// `<scope>: <current>, recorded <recorded>` for an entry keyed by its scope alone.
#[must_use]
pub fn finding_message(scope: &str, current: &str, kind: Option<&str>, recorded: &str) -> String {
    match kind {
        Some(kind) => format!("{scope}: {current} {kind}, recorded {recorded}"),
        None => format!("{scope}: {current}, recorded {recorded}"),
    }
}

/// The entry key and the measured number of a ratchet finding written by
/// [`finding_message`]: `<scope>:<kind>`, or the scope alone when the message has no kind.
/// `None` for any other finding.
#[must_use]
pub fn measured_entry(finding: &Finding) -> Option<(String, f64)> {
    let scope = finding.path.as_ref()?.to_str()?.replace('\\', "/");
    let value = finding.value.as_deref()?;
    let limit = finding.limit.as_deref()?;
    let measured: f64 = value.parse().ok()?;
    let rest = finding
        .message
        .strip_prefix(&format!("{scope}: {value}"))?
        .strip_suffix(&format!(", recorded {limit}"))?;
    if rest.is_empty() {
        return Some((scope, measured));
    }
    let kind = rest.strip_prefix(' ')?;
    (!kind.is_empty() && !kind.contains(char::is_whitespace))
        .then(|| (format!("{scope}:{kind}"), measured))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    version: u32,
    #[serde(default)]
    entries: BTreeMap<String, u64>,
}

/// The error with its path shown relative to the checkout.
fn relabel(error: HarnessError, shown: &std::path::Path) -> HarnessError {
    match error {
        HarnessError::Config { line, message, .. } => HarnessError::Config {
            path: shown.to_path_buf(),
            line,
            message,
        },
        other @ (HarnessError::Usage(_)
        | HarnessError::PendingCopy(_)
        | HarnessError::Environment { .. }) => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn equal_passes() {
        assert_eq!(compare(3, 3, Direction::Down), RatchetResult::Equal);
        assert_eq!(compare(0, 0, Direction::Up), RatchetResult::Equal);
    }

    #[test]
    fn worse_fails() {
        assert_eq!(compare(4, 3, Direction::Down), RatchetResult::Worse);
        assert_eq!(compare(2, 3, Direction::Up), RatchetResult::Worse);
    }

    #[test]
    fn better_fails_with_update_hint() {
        assert_eq!(compare(2, 3, Direction::Down), RatchetResult::Better);
        assert_eq!(compare(4, 3, Direction::Up), RatchetResult::Better);
    }

    fn ratchet_finding(path: &str, message: String, value: &str, limit: &str) -> Finding {
        Finding {
            qm: "QM-30".to_owned(),
            path: Some(std::path::PathBuf::from(path)),
            line: None,
            value: Some(value.to_owned()),
            limit: Some(limit.to_owned()),
            message,
            fix: "run cargo xtask ratchet update".to_owned(),
        }
    }

    #[test]
    fn measured_entry_reads_finding_message() {
        let message = finding_message("crates/a", "3", Some("expect"), "5");
        assert_eq!(message, "crates/a: 3 expect, recorded 5");
        let found = ratchet_finding("crates/a", message, "3", "5");
        assert_eq!(
            measured_entry(&found),
            Some(("crates/a:expect".to_owned(), 3.0))
        );
        let floor = ratchet_finding(
            "xtask",
            finding_message("xtask", "0.84", None, "0.8"),
            "0.84",
            "0.8",
        );
        assert_eq!(measured_entry(&floor), Some(("xtask".to_owned(), 0.84)));
        let other = ratchet_finding("crates/a", "crates/a: 3 expect".to_owned(), "3", "5");
        assert_eq!(measured_entry(&other), None);
    }

    #[test]
    fn loads_a_ratchet_file() {
        let fixture = Fixture::new("ratchet_loads_entries");
        fixture.write(
            "harness/ratchets/suppressions.toml",
            "version = 1\n[entries]\n\"crates/a:expect\" = 2\n",
        );
        let file = RatchetFile::load(fixture.root(), "suppressions").unwrap();
        assert_eq!(file.entries.get("crates/a:expect"), Some(&2));
        fixture.write("harness/ratchets/bad.toml", "version = 2\n");
        let error = RatchetFile::load(fixture.root(), "bad").unwrap_err();
        assert_eq!(
            error.to_string(),
            "harness/ratchets/bad.toml: version 2 is not supported; use 1"
        );
        let missing = RatchetFile::load(fixture.root(), "absent").unwrap_err();
        assert!(
            missing
                .to_string()
                .starts_with("harness/ratchets/absent.toml: cannot read"),
            "{missing}"
        );
    }
}
