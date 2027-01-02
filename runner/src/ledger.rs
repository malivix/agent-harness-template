//! The ledger (design D-7 item 1): append-only JSONL records under `.harness/ledger/<kind>.jsonl`.
//!
//! `verify` appends one record per failing or unknown row, and one `run` record per gate run;
//! `blocked` appends one record per report. Each record carries a class from the closed list of
//! [`Class`], chosen by rule first ([`classify`]).
//!
//! The records are local and unsigned: a local writer can change them. The security boundary is
//! CI and the merge base.
//!
//! The ledger lives at the workspace root when the checkout is a repo of a workspace, else at
//! the main checkout, so records from linked worktrees add up in one place ([`root_for`]). The
//! folder holds a `.gitignore` of `*`, so the records never show as a change to git.
//!
//! Writing a record never changes the outcome of the command that writes it: the callers
//! ignore the error of [`append`] (report-first, design D-7).

mod cache_probe;
pub use cache_probe::CacheProbe;
pub mod classify;
pub mod task;
mod test_failures;
pub use test_failures::TestFailures;
mod test_receipt;
pub use test_receipt::TestReceipt;
pub mod verdicts;
pub mod work;

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::exit::HarnessError;

pub use classify::Class;

/// The ledger folder, relative to its root.
pub const FOLDER: &str = ".harness/ledger";

/// The variables that name the agent session, first set one wins.
pub const SESSION_VARS: &[&str] = &[
    "HARNESS_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_SESSION_ID",
];

/// The record kinds, each one file. A folder can also hold the `hook`, `owner` and `note` files
/// of an older version, which nothing reads.
pub const KINDS: &[&str] = &["verify", "run", "blocked", "value"];

/// One ledger record. A key it does not know is ignored: an older record has a `prev` hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// UTC time, RFC 3339.
    pub ts: String,
    /// The agent session, from [`SESSION_VARS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The repo name: the folder name of its checkout.
    pub repo: String,
    /// The runner version that wrote it.
    pub harness_version: String,
    /// The record kind, one of [`KINDS`].
    pub kind: String,
    /// The step, check, hook rule or command the record is about.
    pub check: String,
    /// The rule IDs and QM IDs involved.
    #[serde(default)]
    pub rules: Vec<String>,
    /// The class from the closed list.
    pub class: Class,
    /// One line on what happened.
    pub summary: String,
    /// The commit measured, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// True when a finding carries a value and a limit: a directional measure.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub measured: bool,
    /// Step outcomes for a `run` record: `clean`, `findings`, `report`, `unverified`,
    /// `fail` or `unknown`. Older `pass` records do not distinguish warnings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<(String, String)>,
    /// The time a `run` record's whole tier took. A run of only some steps has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_ms: Option<u64>,
    /// The Git tree of the files that a `run` record is about, open edits included. It is missing
    /// when a file changed during the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// The time of each step of a `run` record that ran to its end. One that reused an earlier pass
    /// has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub step_ms: Vec<(String, u64)>,
    /// Named tests that failed during a completed full run, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failures: Option<TestFailures>,
    /// Failed checks that finished and examined their inputs. A failure
    /// alone can also mean the step never ran or did not finish.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed_stops: Vec<String>,
    /// Whether a build folder came into being during the run. `None` when the runner knows none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cold: Option<bool>,
    /// The compiler of that build folder, such as `rustc 1.100.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// For a `value` record: the row, the item and the value of each measure that is compared with
    /// its own past.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<(String, String, serde_json::Value)>,
}

impl Entry {
    /// A record of `kind` about `check`, stamped `now`, with the rest empty.
    #[must_use]
    pub fn new(kind: &str, check: &str, class: Class, now: u64) -> Self {
        Self {
            ts: crate::clock::utc_time(now),
            session: None,
            repo: String::new(),
            harness_version: env!("CARGO_PKG_VERSION").to_owned(),
            kind: kind.to_owned(),
            check: check.to_owned(),
            rules: Vec::new(),
            class,
            summary: String::new(),
            head: None,
            measured: false,
            steps: Vec::new(),
            wall_ms: None,
            tree: None,
            step_ms: Vec::new(),
            failures: None,
            completed_stops: Vec::new(),
            cold: None,
            tool: None,
            values: Vec::new(),
        }
    }
}

/// A line of the ledger, with where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The kind file.
    pub kind: String,
    /// The 1-based line number.
    pub number: usize,
    /// The parsed record.
    pub entry: Entry,
}

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "check that .harness/ledger is writable".to_owned(),
    }
}

/// The session named by the environment `vars`, if any.
#[must_use]
pub fn session_of(vars: &[(OsString, OsString)]) -> Option<String> {
    SESSION_VARS.iter().find_map(|wanted| {
        vars.iter()
            .find(|(key, _)| key == wanted)
            .and_then(|(_, value)| value.to_str())
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

/// The folder that holds the ledger of the checkout `checkout`: the enclosing workspace root,
/// else the main checkout of a git repo, else `checkout` itself.
#[must_use]
pub fn root_for(checkout: &Path) -> PathBuf {
    location_for(checkout, None).0
}

/// The repo name of the checkout `checkout`: the workspace repo name, else the folder name of
/// its main checkout.
#[must_use]
pub fn repo_name(checkout: &Path) -> String {
    location_for(checkout, None).1
}

/// Resolve both ledger fields from the same checkout and workspace.
/// A workspace member without its own Git metadata keeps its identity
/// even if it borrows the outer repository's tools.
pub(crate) fn location_for(checkout: &Path, resolved: Option<&Path>) -> (PathBuf, String) {
    if !checkout.join(".git").exists() {
        return location_at(checkout);
    }
    if let Some(main) = resolved {
        return location_at(main);
    }
    let main = crate::git::main_checkout_of(checkout).ok();
    location_at(main.as_deref().unwrap_or(checkout))
}

fn location_at(main: &Path) -> (PathBuf, String) {
    if let Some((workspace, repo)) = crate::workspace::enclosing(main) {
        return (workspace.root, repo.name);
    }
    let name = main
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    (main.to_path_buf(), name)
}

fn kind_path(root: &Path, kind: &str) -> Result<PathBuf, HarnessError> {
    if !KINDS.contains(&kind) {
        return Err(HarnessError::Usage(format!(
            "`{kind}` is no ledger kind; use one of {}",
            KINDS.join(", ")
        )));
    }
    Ok(root.join(FOLDER).join(format!("{kind}.jsonl")))
}

/// True when the file at `path` ends inside a line, after a torn write.
fn is_torn(path: &Path) -> io::Result<bool> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if file.seek(SeekFrom::End(0))? == 0 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

/// Appends `entry` to the `entry.kind` file under the ledger root `root`. One lock file
/// serialises writers.
///
/// A last line with no line break (a torn write) is closed first, so the new record starts on
/// its own line (finding N19).
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for an unknown kind and [`HarnessError::Environment`] when
/// the folder, the lock or the file cannot be written.
pub fn append(root: &Path, entry: &Entry) -> Result<(), HarnessError> {
    append_from(root, entry, std::time::Instant::now())
}

/// All entries from a single verification report share its lock wait budget.
pub(crate) fn append_from(
    root: &Path,
    entry: &Entry,
    started: std::time::Instant,
) -> Result<(), HarnessError> {
    let path = kind_path(root, &entry.kind)?;
    // The ledger can be in another checkout than the one that the command checked.
    crate::own_paths::check(root)?;
    let folder = root.join(FOLDER);
    std::fs::create_dir_all(&folder)
        .map_err(|error| environment(format!("cannot create {}: {error}", folder.display())))?;
    let ignore = folder.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n")
            .map_err(|error| environment(format!("cannot write {}: {error}", ignore.display())))?;
    }
    let lock_path = folder.join("ledger.lock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|error| environment(format!("cannot open {}: {error}", lock_path.display())))?;
    crate::verify::cancellation::wait_for_lock(
        &lock,
        crate::verify::cancellation::Lock::Ledger(started),
    )
    .map_err(|error| environment(format!("cannot lock {}: {error}", lock_path.display())))?;
    let torn = is_torn(&path)
        .map_err(|error| environment(format!("cannot read {}: {error}", path.display())))?;
    let mut entry = entry.clone();
    // Hints in a summary name the project's runner, as the printed output does.
    entry.summary = crate::runner_name::rename(&entry.summary).into_owned();
    let line = serde_json::to_string(&entry)
        .map_err(|error| environment(format!("cannot encode a ledger record: {error}")))?;
    let written = format!("{}{line}\n", if torn { "\n" } else { "" });
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(written.as_bytes()))
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))
}

/// Visit the records that parse, with their line numbers. Raw lines, so a cut inside a UTF-8
/// character affects only that record.
pub(crate) fn visit_kind(root: &Path, kind: &str, mut visit: impl FnMut(usize, Entry)) {
    let Some(file) = kind_path(root, kind)
        .ok()
        .and_then(|path| std::fs::File::open(path).ok())
    else {
        return;
    };
    let lines = BufReader::new(file).split(b'\n').map_while(Result::ok);
    for (index, bytes) in lines.enumerate() {
        if let Ok(entry) = serde_json::from_slice(&bytes) {
            visit(index + 1, entry);
        }
    }
}

/// The last records of the `kind` file under `root`, oldest first, from at most its last `bytes`,
/// and how many lines there do not parse. A file that is not there holds no record.
///
/// # Errors
///
/// When a file is there and cannot be read.
pub(crate) fn recent(
    root: &Path,
    kind: &str,
    bytes: u64,
) -> Result<(Vec<Entry>, usize), HarnessError> {
    let path = kind_path(root, kind)?;
    let read = || -> io::Result<Vec<u8>> {
        let mut file = match std::fs::File::open(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            file => file?,
        };
        let start = file.metadata()?.len().saturating_sub(bytes);
        // One byte more tells whether a line starts there.
        file.seek(SeekFrom::Start(start.saturating_sub(1)))?;
        let mut text = Vec::new();
        file.take(bytes.saturating_add(1)).read_to_end(&mut text)?;
        if start > 0 {
            let end = text.iter().position(|byte| *byte == b'\n');
            text.drain(..end.map_or(text.len(), |end| end + 1));
        }
        Ok(text)
    };
    let text =
        read().map_err(|error| environment(format!("cannot read {}: {error}", path.display())))?;
    let (mut entries, mut damaged) = (Vec::new(), 0);
    for line in text
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        match serde_json::from_slice(line) {
            Ok(entry) => entries.push(entry),
            Err(_error) => damaged += 1,
        }
    }
    Ok((entries, damaged))
}

/// Every record of every kind under `root`, in kind order then file order. A line that does not
/// parse is skipped.
#[must_use]
pub fn read_all(root: &Path) -> Vec<Line> {
    let mut found = Vec::new();
    for kind in KINDS {
        visit_kind(root, kind, |number, entry| {
            found.push(Line {
                kind: (*kind).to_owned(),
                number,
                entry,
            });
        });
    }
    found
}

/// Read an explicitly supplied local snapshot. A partial input must never
/// make a missing judgment or test look conclusive.
pub(crate) fn snapshot<T: serde::de::DeserializeOwned>(
    root: &Path,
    name: &str,
    bytes: u64,
    keep: impl Fn(&T) -> bool,
) -> Result<Vec<T>, crate::engine::answer::Reason> {
    use crate::engine::answer::Reason;
    let path = root.join(FOLDER).join(name);
    match path.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(info) if info.is_file() => (),
        _ => return Err(Reason::Unreadable),
    }
    let file = std::fs::File::open(path).map_err(|_io| Reason::Unreadable)?;
    let mut data = Vec::new();
    let size = file
        .take(bytes.saturating_add(1))
        .read_to_end(&mut data)
        .map_err(|_io| Reason::Unreadable)?;
    if size as u64 > bytes {
        return Err(Reason::TooLarge);
    }
    let mut all = Vec::new();
    for line in data
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let item: T = serde_json::from_slice(line).map_err(|_json| Reason::PartUnread)?;
        if keep(&item) {
            all.push(item);
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    fn entry(check: &str, class: Class) -> Entry {
        let mut entry = Entry::new("verify", check, class, 1_795_000_000);
        entry.repo = "demo".to_owned();
        entry.rules = vec!["QM-01".to_owned()];
        entry.summary = "1 failing finding".to_owned();
        entry
    }

    #[test]
    fn appended_records_read_back_and_so_does_an_older_one() {
        let fixture = Fixture::new("ledger_append");
        let root = fixture.root();
        append(root, &entry("fmt", Class::Fmt)).unwrap();
        let path = root.join(".harness/ledger/verify.jsonl");
        // An older version wrote the hash of the line before, and a CRLF checkout is possible.
        let text = std::fs::read_to_string(&path).unwrap();
        let older = text
            .replacen('{', "{\"prev\":\"00\",", 1)
            .replace('\n', "\r\n");
        std::fs::write(&path, older).unwrap();
        append(root, &entry("unit", Class::TestFail)).unwrap();
        let checks: Vec<String> = read_all(root)
            .into_iter()
            .map(|line| line.entry.check)
            .collect();
        assert_eq!(checks, ["fmt", "unit"]);
        assert_eq!(
            std::fs::read_to_string(root.join(".harness/ledger/.gitignore")).unwrap(),
            "*\n"
        );
    }

    /// Old and newer records, a damaged line and a file longer than what is read.
    #[test]
    fn the_last_records_are_read_and_damage_is_counted() {
        let fixture = Fixture::new("ledger_recent");
        let root = fixture.root();
        assert_eq!(recent(root, "verify", 100).unwrap(), (Vec::new(), 0));
        for check in ["a", "b", "c"] {
            append(root, &entry(check, Class::Lint)).unwrap();
        }
        let path = root.join(".harness/ledger/verify.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let checks = |bytes| -> (Vec<String>, usize) {
            let (all, damaged) = recent(root, "verify", bytes).unwrap();
            (all.into_iter().map(|own| own.check).collect(), damaged)
        };
        let line = u64::try_from(text.len() / 3).unwrap();
        assert_eq!(
            checks(1 << 20),
            (vec!["a".into(), "b".into(), "c".into()], 0)
        );
        // Exactly two lines, and one byte less.
        assert_eq!(checks(2 * line), (vec!["b".into(), "c".into()], 0));
        assert_eq!(checks(2 * line - 1), (vec!["c".into()], 0));
        let newer = text
            .replacen('{', "{\"later\":[1],", 1)
            .replacen("\"b\"", "\"b", 1);
        std::fs::write(&path, newer).unwrap();
        assert_eq!(checks(1 << 20), (vec!["a".into(), "c".into()], 1));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        recent(root, "verify", 100).unwrap_err();
    }

    #[test]
    fn unknown_kind_is_refused() {
        let fixture = Fixture::new("ledger_unknown_kind");
        let mut bad = entry("a", Class::Lint);
        bad.kind = "../x".to_owned();
        assert!(matches!(
            append(fixture.root(), &bad),
            Err(HarnessError::Usage(_))
        ));
    }

    #[test]
    fn session_comes_from_the_first_set_variable() {
        let vars = |pairs: &[(&str, &str)]| -> Vec<(OsString, OsString)> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect()
        };
        assert_eq!(session_of(&vars(&[])), None);
        assert_eq!(
            session_of(&vars(&[
                ("CLAUDE_CODE_SESSION_ID", "c1"),
                ("HARNESS_SESSION", "h1")
            ])),
            Some("h1".to_owned())
        );
        assert_eq!(
            session_of(&vars(&[
                ("HARNESS_SESSION", ""),
                ("CLAUDE_CODE_SESSION_ID", "c1")
            ])),
            Some("c1".to_owned())
        );
    }

    #[test]
    fn ledger_of_a_workspace_repo_is_the_root() {
        let fixture = Fixture::new("ledger_root_for");
        fixture.write(crate::workspace::FILE, "[[repo]]\npath = \"b\"\n");
        fixture.write("b/harness/gates.toml", "");
        assert_eq!(root_for(&fixture.root().join("b")), fixture.root());
        assert_eq!(repo_name(&fixture.root().join("b")), "b");
        let alone = Fixture::new("ledger_root_for_alone");
        assert_eq!(root_for(alone.root()), alone.root());
    }

    /// Finding N19: a torn last line is closed before the next record, even when the cut is
    /// inside a UTF-8 character, so that record parses.
    #[test]
    fn a_torn_last_line_is_closed_before_the_next_record() {
        let fixture = Fixture::new("ledger_torn");
        let root = fixture.root();
        append(root, &entry("a", Class::Lint)).unwrap();
        let path = root.join(".harness/ledger/verify.jsonl");
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend(b"{\"summary\":\"\xe2\x82");
        std::fs::write(&path, &bytes).unwrap();
        append(root, &entry("b", Class::Lint)).unwrap();
        let lines = read_all(root);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].number, 3);
        assert_eq!(lines[1].entry.check, "b");
    }
}
