//! The commands and checks the harness no longer has. Older installs still name them in
//! generated workflows, Git hooks, agent settings and `harness/gates.toml`, so a retired
//! command prints one line and exits 0, and a retired step skips. A command whose exit code was
//! a verdict exits 2: a gate that still calls it must not pass without a result. So does
//! `owner-queue`: exit 0 of its `add` meant that the item is on the page.

use crate::checks::{CheckEntry, CheckOutput};
use crate::exit::ExitCode;

/// Every retired command. A two-word entry retires one verb of a command that stays.
const COMMANDS: &[&str] = &[
    "hook",
    "pinned",
    "trust",
    "improve",
    "upstream",
    "link-locations",
    "ledger",
    "commit-msg",
];

/// Every retired command whose exit 0 a caller relies on.
const VERDICTS: &[&str] = &[
    "accept",
    "bench",
    "lease",
    "ledger verify",
    "owner-queue",
    "ratchet",
];

/// Every retired check.
const CHECKS: &[CheckEntry] = &[retired("fails-first"), retired("in-flight")];

/// The reason of a retired step.
const SKIP: &str = "retired step, no result; leave it, the owner removes it";

/// The entry of the retired check `id`: it skips.
const fn retired(id: &'static str) -> CheckEntry {
    CheckEntry {
        id,
        run: |_ctx, _| {
            Ok(CheckOutput {
                skipped: Some(SKIP.to_owned()),
                ..CheckOutput::default()
            })
        },
        harness: false,
        needs_merge_base: false,
    }
}

/// The line and the exit code of a retired command that `args` name.
#[must_use]
pub fn command(args: &[String]) -> Option<(String, ExitCode)> {
    let named = |name: &&&str| {
        let words = name.split(' ');
        words.clone().count() <= args.len() && words.zip(args).all(|(word, arg)| word == arg)
    };
    let verdict = VERDICTS.iter().find(named);
    let found = *verdict.or_else(|| COMMANDS.iter().find(named))?;
    let instead = match found {
        "owner-queue" => "name the decision in your report",
        "ledger" => "read the files in .harness/ledger/ of the main checkout",
        _ => "remove the call",
    };
    let line = format!("`{found}` is retired and does nothing; {instead}");
    let code = verdict.map_or(ExitCode::Success, |_| ExitCode::Usage);
    Some((line, code))
}

/// The entry of the retired check `id`.
#[must_use]
pub fn check(id: &str) -> Option<&'static CheckEntry> {
    CHECKS.iter().find(|entry| entry.id == id)
}
