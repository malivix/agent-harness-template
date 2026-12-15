//! The failure ledger (design D-7 item 1): hash-chained JSONL records under
//! `.harness/ledger/<kind>.jsonl`.
//!
//! `verify` appends one record per failing or unknown row, and one `run` record per gate run;
//! `blocked` appends one record per report; the policy hook appends one `hook` record per denial;
//! the owner queue appends its items and questions. `harness ledger add` writes only `note`
//! records, an agent's own notes, which `improve` does not count as evidence. Each record carries
//! a class from the closed list of [`Class`], chosen by rule first ([`classify`]).
//!
//! Chain: each line is one JSON object whose `prev` is the lowercase hex SHA-256 of the line
//! before it, as written (without its newline), and [`GENESIS`] for the first line. A changed,
//! removed or reordered line breaks the `prev` of the line after it, which
//! `harness ledger verify` reports. The tail anchor ([`ANCHOR`], finding S9) records the line
//! count and last hash of each kind, so a truncated or removed kind file shows too.
//!
//! The chain and the anchor have no key: they show accidents and casual edits, not a determined
//! local agent, which can rewrite both. The security boundary is CI and the merge base.
//!
//! The ledger lives at the workspace root when the checkout is a repo of a workspace, else at
//! the main checkout, so records from linked worktrees add up in one place ([`root_for`]). The
//! folder holds a `.gitignore` of `*`, so the records never show as a change to git.
//!
//! Writing a record never changes the outcome of the command that writes it: the callers
//! ignore the error of [`append`] (report-first, design D-7).

pub mod classify;

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::exit::HarnessError;

pub use classify::Class;

/// The ledger folder, relative to its root.
pub const FOLDER: &str = ".harness/ledger";

/// The `prev` of the first record.
pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The variables that name the agent session, first set one wins.
pub const SESSION_VARS: &[&str] = &[
    "HARNESS_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_SESSION_ID",
];

/// The record kinds, each one file. Only the runner writes the first five; `note` is the one
/// kind `harness ledger add` takes, for an agent's own notes.
pub const KINDS: &[&str] = &["verify", "run", "hook", "blocked", "owner", "note"];

/// The kind `harness ledger add` writes.
pub const NOTE: &str = "note";

/// The tail anchor, relative to the ledger root.
pub const ANCHOR: &str = ".harness/state/ledger-anchor";

/// One ledger record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    /// The SHA-256 of the line before, or [`GENESIS`].
    #[serde(default)]
    pub prev: String,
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
            prev: String::new(),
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

/// The tail of one kind file: how many lines it has and the hash of the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tail {
    /// The line count.
    pub count: usize,
    /// The SHA-256 of the last line, or [`GENESIS`] for an empty file.
    pub last: String,
}

/// The tail anchor of every kind file (finding S9): `.harness/state/ledger-anchor`, rewritten
/// under the ledger lock after each append. A truncated file, a removed kind file and lines
/// added past the anchor all show in [`verify_chain`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    /// The tail of each kind that has records.
    pub kinds: std::collections::BTreeMap<String, Tail>,
}

/// State at the end of one file. A torn line still participates in the chain.
struct Scan {
    tail: Tail,
    torn: bool,
}

/// Visit raw lines so a cut inside a UTF-8 character affects only that record.
/// Keep the final line for its digest. Appends need no other line in memory.
fn scan(path: &Path, mut visit: impl FnMut(usize, &[u8])) -> io::Result<Scan> {
    let mut reader = BufReader::new(std::fs::File::open(path)?);
    let mut bytes = Vec::new();
    let mut count = 0;
    let mut torn = false;
    while !reader.fill_buf()?.is_empty() {
        bytes.clear();
        reader.read_until(b'\n', &mut bytes)?;
        torn = !bytes.ends_with(b"\n");
        if !torn {
            bytes.pop();
        }
        // A cut between CR and LF must give the same digest after repair.
        if bytes.ends_with(b"\r") {
            bytes.pop();
        }
        count += 1;
        visit(count, &bytes);
    }
    let last = if count == 0 {
        GENESIS.to_owned()
    } else {
        crate::sha256::hex(&bytes)
    };
    Ok(Scan {
        tail: Tail { count, last },
        torn,
    })
}

/// The anchor under the ledger root `root`, `None` when there is none, or the reason it does
/// not parse.
///
/// # Errors
///
/// Returns the reason, on one line, for an anchor file that is not an anchor.
pub fn anchor(root: &Path) -> Result<Option<Anchor>, String> {
    let path = root.join(ANCHOR);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{ANCHOR}: cannot read the ledger anchor: {error}")),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| format!("{ANCHOR}: not a ledger anchor: {error}"))
}

/// Writes `anchor` under `root` through a temporary file, so a reader never sees half of it.
fn write_anchor(root: &Path, anchor: &Anchor) -> Result<(), HarnessError> {
    let path = root.join(ANCHOR);
    let folder = path.parent().unwrap_or(root);
    std::fs::create_dir_all(folder)
        .map_err(|error| environment(format!("cannot create {}: {error}", folder.display())))?;
    let ignore = folder.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n")
            .map_err(|error| environment(format!("cannot write {}: {error}", ignore.display())))?;
    }
    let text = serde_json::to_string(anchor)
        .map_err(|error| environment(format!("cannot encode the ledger anchor: {error}")))?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, format!("{text}\n"))
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))
}

/// Appends `entry` to the `entry.kind` file under the ledger root `root`, with `prev` set from
/// the last line, and moves the tail anchor. One lock file serialises writers.
///
/// A last line with no line break (a torn write) is closed first, so the new record starts on
/// its own line (finding N19); `ledger verify` reports the torn line once and the chain goes on
/// from it.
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
    let prior = anchor(root);
    let want = prior
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .and_then(|found| found.kinds.get(&entry.kind));
    let mut holds = want.is_none_or(|tail| tail.count == 0);
    let state = match scan(&path, |number, bytes| {
        if let Some(tail) = want
            && number == tail.count
        {
            holds = crate::sha256::hex(bytes) == tail.last;
        }
    }) {
        Ok(state) => state,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Scan {
            tail: Tail {
                count: 0,
                last: GENESIS.to_owned(),
            },
            torn: false,
        },
        Err(error) => {
            return Err(environment(format!(
                "cannot read {}: {error}",
                path.display()
            )));
        }
    };
    let mut chained = entry.clone();
    chained.prev = state.tail.last;
    // Hints in a summary name the project's runner, as the printed output does.
    chained.summary = crate::runner_name::rename(&chained.summary).into_owned();
    let line = serde_json::to_string(&chained)
        .map_err(|error| environment(format!("cannot encode a ledger record: {error}")))?;
    let written = format!("{}{line}\n", if state.torn { "\n" } else { "" });
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| environment(format!("cannot open {}: {error}", path.display())))?;
    file.write_all(written.as_bytes())
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))?;
    let mut anchored = match prior {
        Ok(Some(found)) => found,
        // A new ledger, or one from before the anchor. Include every existing kind.
        Ok(None) => seed(root)?,
        // Keep a broken anchor for the next verification.
        Err(_) => return Ok(()),
    };
    // Preserve the evidence if the file no longer contains its anchored line.
    if holds {
        anchored.kinds.insert(
            entry.kind.clone(),
            Tail {
                count: state.tail.count + 1,
                last: crate::sha256::hex(line.as_bytes()),
            },
        );
        write_anchor(root, &anchored)?;
    }
    Ok(())
}

/// The anchor of every kind file under `root` as it stands.
fn seed(root: &Path) -> Result<Anchor, HarnessError> {
    let mut anchored = Anchor::default();
    for kind in KINDS {
        let path = kind_path(root, kind)?;
        match scan(&path, |_, _| {}) {
            Ok(state) => {
                anchored.kinds.insert((*kind).to_owned(), state.tail);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(environment(format!(
                    "cannot read {}: {error}",
                    path.display()
                )));
            }
        }
    }
    Ok(anchored)
}

/// Visit the records that parse. Only the chain check reports damage.
pub(crate) fn visit_kind(root: &Path, kind: &str, mut visit: impl FnMut(usize, Entry)) {
    if let Ok(path) = kind_path(root, kind) {
        let _read = scan(&path, |number, bytes| {
            if let Ok(entry) = serde_json::from_slice(bytes) {
                visit(number, entry);
            }
        });
    }
}

/// Every record of every kind under `root`, in kind order then file order. A line that does not
/// parse is skipped here; [`verify_chain`] reports it.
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

/// The faults of the chain of every kind under `root`, one line each, and the count of records
/// checked. No fault means the chain holds and every kind file ends where the anchor says.
#[must_use]
pub fn verify_chain(root: &Path) -> (Vec<String>, usize) {
    let mut faults = Vec::new();
    let mut checked = 0;
    let anchored = match anchor(root) {
        Ok(found) => found,
        Err(fault) => {
            faults.push(fault);
            None
        }
    };
    let mut any = false;
    for kind in KINDS {
        let Ok(path) = kind_path(root, kind) else {
            continue;
        };
        let want = anchored.as_ref().and_then(|found| found.kinds.get(*kind));
        let mut expected = GENESIS.to_owned();
        let have = match scan(&path, |number, bytes| {
            checked += 1;
            let at = format!("{kind}.jsonl:{number}");
            match serde_json::from_slice::<Entry>(bytes) {
                Ok(entry) if entry.prev == expected => {}
                Ok(entry) => faults.push(format!(
                    "{at}: prev {} does not match the line before ({})",
                    short(&entry.prev),
                    short(&expected)
                )),
                Err(error) => faults.push(format!("{at}: not a ledger record: {error}")),
            }
            expected = crate::sha256::hex(bytes);
        }) {
            Ok(state) => state.tail,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Some(want) = want {
                    faults.push(format!(
                        "{kind}.jsonl: missing, but the anchor records {} lines",
                        want.count
                    ));
                }
                continue;
            }
            Err(error) => {
                faults.push(format!("{kind}.jsonl: cannot read the ledger: {error}"));
                continue;
            }
        };
        any = true;
        match want {
            Some(want) if want == &have => {}
            Some(want) if have.count < want.count => faults.push(format!(
                "{kind}.jsonl: truncated: {} lines, the anchor records {}",
                have.count, want.count
            )),
            Some(want) => faults.push(format!(
                "{kind}.jsonl: the tail does not match the anchor ({} lines, last {}; the anchor \
                 records {} lines, last {})",
                have.count,
                short(&have.last),
                want.count,
                short(&want.last)
            )),
            None if anchored.is_some() => faults.push(format!(
                "{kind}.jsonl: {} lines the anchor does not record",
                have.count
            )),
            None => {}
        }
    }
    if any && anchored.is_none() && faults.is_empty() {
        faults.push(format!(
            "{ANCHOR}: missing; the ledger has records, so a truncation cannot be told apart"
        ));
    }
    (faults, checked)
}

fn short(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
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
    fn appended_records_chain_and_verify() {
        let fixture = Fixture::new("ledger_chain");
        append(fixture.root(), &entry("fmt", Class::Fmt)).unwrap();
        append(fixture.root(), &entry("unit", Class::TestFail)).unwrap();
        let lines = read_all(fixture.root());
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].entry.prev, GENESIS);
        let text =
            std::fs::read_to_string(fixture.root().join(".harness/ledger/verify.jsonl")).unwrap();
        let first = text.lines().next().unwrap();
        assert_eq!(lines[1].entry.prev, crate::sha256::hex(first.as_bytes()));
        assert_eq!(verify_chain(fixture.root()), (Vec::new(), 2));
        assert_eq!(
            std::fs::read_to_string(fixture.root().join(".harness/ledger/.gitignore")).unwrap(),
            "*\n"
        );
    }

    #[test]
    fn an_edited_line_breaks_the_chain() {
        let fixture = Fixture::new("ledger_tamper");
        for check in ["a", "b", "c"] {
            append(fixture.root(), &entry(check, Class::Lint)).unwrap();
        }
        let path = fixture.root().join(".harness/ledger/verify.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            text.replacen("\"check\":\"a\"", "\"check\":\"z\"", 1),
        )
        .unwrap();
        let (faults, checked) = verify_chain(fixture.root());
        assert_eq!(checked, 3);
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].starts_with("verify.jsonl:2: prev "), "{faults:?}");
        std::fs::write(&path, format!("{text}not json\n")).unwrap();
        let (broken, _) = verify_chain(fixture.root());
        assert!(
            broken[0].starts_with("verify.jsonl:4: not a ledger record"),
            "{broken:?}"
        );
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

    /// Finding S9: the anchor shows a truncated kind file, a removed one, lines added past it
    /// and a missing anchor; a chain that ends where the anchor says holds.
    #[test]
    fn the_tail_anchor_shows_truncation_and_removal() {
        let fixture = Fixture::new("ledger_anchor");
        let root = fixture.root();
        for check in ["a", "b", "c"] {
            append(root, &entry(check, Class::Lint)).unwrap();
        }
        let anchored = anchor(root).unwrap().unwrap();
        assert_eq!(anchored.kinds["verify"].count, 3);
        assert_eq!(verify_chain(root), (Vec::new(), 3));
        let path = root.join(".harness/ledger/verify.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let two: String = text.lines().take(2).flat_map(|line| [line, "\n"]).collect();
        std::fs::write(&path, &two).unwrap();
        let (truncated, _) = verify_chain(root);
        assert_eq!(
            truncated,
            ["verify.jsonl: truncated: 2 lines, the anchor records 3"]
        );
        std::fs::remove_file(&path).unwrap();
        let (removed, _) = verify_chain(root);
        assert_eq!(
            removed,
            ["verify.jsonl: missing, but the anchor records 3 lines"]
        );
        std::fs::write(&path, &text).unwrap();
        let mut note = entry("n", Class::Unknown);
        note.kind = NOTE.to_owned();
        append(root, &note).unwrap();
        std::fs::remove_file(root.join(ANCHOR)).unwrap();
        let (unanchored, _) = verify_chain(root);
        assert!(
            unanchored[0].contains("missing; the ledger has records"),
            "{unanchored:?}"
        );
    }

    /// Finding N19: a torn last line is closed before the next record, so that record parses
    /// and chains from the torn line, which verify reports once.
    #[test]
    fn a_torn_last_line_is_closed_before_the_next_record() {
        let fixture = Fixture::new("ledger_torn");
        let root = fixture.root();
        append(root, &entry("a", Class::Lint)).unwrap();
        let path = root.join(".harness/ledger/verify.jsonl");
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"ts\":\"2026");
        std::fs::write(&path, &text).unwrap();
        append(root, &entry("b", Class::Lint)).unwrap();
        let lines = read_all(root);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].number, 3);
        assert_eq!(lines[1].entry.check, "b");
        let (faults, checked) = verify_chain(root);
        assert_eq!(checked, 3);
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(
            faults[0].starts_with("verify.jsonl:2: not a ledger record"),
            "{faults:?}"
        );
    }

    #[test]
    fn a_torn_utf8_character_cannot_hide_a_file_or_later_records() {
        let fixture = Fixture::new("ledger_utf8");
        let root = fixture.root();
        append(root, &entry("a", Class::Lint)).unwrap();
        let path = root.join(".harness/ledger/note.jsonl");
        let torn = b"{\"summary\":\"\xe2\x82";
        std::fs::write(&path, torn).unwrap();
        let (before, count) = verify_chain(root);
        assert_eq!(count, 2, "{before:?}");
        assert!(before[0].starts_with("note.jsonl:1: not a ledger record"));

        append(root, &Entry::new(NOTE, "after", Class::Run, 2)).unwrap();
        let (faults, checked) = verify_chain(root);
        assert_eq!((checked, faults.len()), (3, 1), "{faults:?}");
        assert!(faults[0].starts_with("note.jsonl:1: not a ledger record"));
        let lines = read_all(root);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].number, 2);
        assert_eq!(lines[1].entry.prev, crate::sha256::hex(torn));
    }

    #[test]
    fn an_unreadable_anchor_cannot_be_replaced_by_an_append() {
        let fixture = Fixture::new("ledger_bad_anchor");
        let root = fixture.root();
        append(root, &entry("a", Class::Lint)).unwrap();
        let anchor_path = root.join(ANCHOR);
        std::fs::write(&anchor_path, [0xff]).unwrap();
        append(root, &entry("b", Class::Lint)).unwrap();
        assert_eq!(std::fs::read(anchor_path).unwrap(), [0xff]);
        let (faults, checked) = verify_chain(root);
        assert_eq!(checked, 2);
        assert!(faults[0].starts_with(ANCHOR), "{faults:?}");
    }

    #[test]
    fn a_cut_between_cr_and_lf_keeps_the_same_digest() {
        let fixture = Fixture::new("ledger_cut_crlf");
        let root = fixture.root();
        append(root, &entry("a", Class::Lint)).unwrap();
        let path = root.join(".harness/ledger/verify.jsonl");
        let mut line = std::fs::read(&path).unwrap();
        assert_eq!(line.pop(), Some(b'\n'));
        line.push(b'\r');
        std::fs::write(&path, line).unwrap();
        append(root, &entry("b", Class::Lint)).unwrap();
        assert_eq!(verify_chain(root), (Vec::new(), 2));
    }

    /// Findings S9 and R-45: an append after a truncation does not move the anchor past it,
    /// and the first append to a ledger with no anchor anchors every kind.
    #[test]
    fn an_append_neither_hides_a_cut_nor_strands_other_kinds() {
        let fixture = Fixture::new("ledger_anchor_append");
        let root = fixture.root();
        for check in ["a", "b", "c"] {
            append(root, &entry(check, Class::Lint)).unwrap();
        }
        let path = root.join(".harness/ledger/verify.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let one: String = text.lines().take(1).flat_map(|line| [line, "\n"]).collect();
        std::fs::write(&path, one).unwrap();
        append(root, &entry("d", Class::Lint)).unwrap();
        let (cut, _) = verify_chain(root);
        assert!(!cut.is_empty(), "a cut hidden by an append");
        let old = Fixture::new("ledger_anchor_upgrade");
        let mut blocked = entry("x", Class::Blocked);
        blocked.kind = "blocked".to_owned();
        append(old.root(), &blocked).unwrap();
        append(old.root(), &entry("a", Class::Lint)).unwrap();
        std::fs::remove_file(old.root().join(ANCHOR)).unwrap();
        append(old.root(), &entry("b", Class::Lint)).unwrap();
        assert_eq!(verify_chain(old.root()), (Vec::new(), 3));
    }
}
