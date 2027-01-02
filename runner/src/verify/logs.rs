//! The run folders under `.artifacts/verify/` and the step records under `target/quality/`.
//! A `--report-only` run writes its records to `target/quality-report/` instead, so they never
//! replace the records of a gate run.
//!
//! Each run writes its step logs to `.artifacts/verify/<time>/`, where `<time>` is the UTC
//! start time, such as `20261129T101530.123Z`. Only the last [`KEEP`] run folders stay.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::clock;
use crate::config::project::scratch_of;
use crate::exit::HarnessError;
use crate::record::StepRecord;

/// How many run folders stay.
pub const KEEP: usize = 10;

/// How many suffixes a run tries when its folder name is taken.
const TRIES: u32 = 100;

/// The folder of every run, under the root.
#[must_use]
pub fn verify_folder(root: &Path) -> PathBuf {
    root.join(".artifacts").join("verify")
}

/// The run folder name of `time`: UTC, as `YYYYMMDDTHHMMSS.mmmZ`. A time before 1970 counts
/// as 1970.
#[must_use]
pub fn folder_name(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since.as_secs();
    let (year, month, day) = clock::civil_date(seconds / 86_400);
    let of_day = seconds % 86_400;
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}.{:03}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60,
        since.subsec_millis()
    )
}

/// The sort key of a run folder name `YYYYMMDDTHHMMSS.mmmZ`, with an optional `-<n>`: the stamp
/// and `n`, which is 1 without a suffix. `None` for another name. A string sort would put `-10`
/// before `-2`, so callers sort by this key.
#[must_use]
pub fn run_order(name: &str) -> Option<(String, u32)> {
    let (stamp, suffix) = name.split_once('-').unwrap_or((name, "1"));
    let digits = |text: Option<&str>| {
        text.is_some_and(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    };
    let valid = stamp.len() == 20
        && digits(stamp.get(0..8))
        && stamp.get(8..9) == Some("T")
        && digits(stamp.get(9..15))
        && stamp.get(15..16) == Some(".")
        && digits(stamp.get(16..19))
        && stamp.get(19..20) == Some("Z")
        && digits(Some(suffix));
    if !valid {
        return None;
    }
    Some((stamp.to_owned(), suffix.parse().ok()?))
}

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "check that the checkout folder is writable".to_owned(),
    }
}

/// Creates the run folder of a run that starts at `time`, then removes the oldest run folders
/// past [`KEEP`]. A second run in the same millisecond gets a `-<n>` suffix.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder cannot be created, listed or removed.
pub fn create_run(root: &Path, time: SystemTime) -> Result<PathBuf, HarnessError> {
    let parent = verify_folder(root);
    std::fs::create_dir_all(&parent)
        .map_err(|error| environment(format!("cannot create {}: {error}", parent.display())))?;
    let stamp = folder_name(time);
    for attempt in 1..=TRIES {
        let name = if attempt == 1 {
            stamp.clone()
        } else {
            format!("{stamp}-{attempt}")
        };
        let folder = parent.join(name);
        match std::fs::create_dir(&folder) {
            Ok(()) => {
                prune(&parent, KEEP)?;
                return Ok(folder);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(environment(format!(
                    "cannot create {}: {error}",
                    folder.display()
                )));
            }
        }
    }
    Err(environment(format!(
        "{TRIES} run folders named {stamp} exist under {}",
        parent.display()
    )))
}

/// Only real run folders, oldest first. Compare suffixes as numbers.
pub(crate) fn run_folders(parent: &Path) -> Result<Vec<PathBuf>, HarnessError> {
    let unreadable =
        |error: std::io::Error| environment(format!("cannot list {}: {error}", parent.display()));
    let mut runs = Vec::new();
    for entry in std::fs::read_dir(parent).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().map_err(unreadable)?.is_dir()
            && let Some(order) = run_order(&name)
        {
            runs.push((order, name));
        }
    }
    runs.sort();
    Ok(runs
        .into_iter()
        .map(|(_, name)| parent.join(name))
        .collect())
}

/// Removes the oldest run folders under `parent` until `keep` stay. Other entries stay.
fn prune(parent: &Path, keep: usize) -> Result<(), HarnessError> {
    let runs = run_folders(parent)?;
    let extra = runs.len().saturating_sub(keep);
    for folder in runs.into_iter().take(extra) {
        std::fs::remove_dir_all(&folder)
            .map_err(|error| environment(format!("cannot remove {}: {error}", folder.display())))?;
    }
    Ok(())
}

/// The folder of the step records of a gate run: `target/quality/` under `root`.
#[must_use]
pub fn records_folder(root: &Path) -> PathBuf {
    scratch_of(root).join(RECORDS)
}

/// Writes `record` to `target/quality/<step>.json` under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written.
pub fn write_record(root: &Path, record: &StepRecord) -> Result<PathBuf, HarnessError> {
    write_record_in(&records_folder(root), record)
}

/// Writes `record` to `<step>.json` in the records folder `folder`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written.
pub fn write_record_in(folder: &Path, record: &StepRecord) -> Result<PathBuf, HarnessError> {
    let path = folder.join(format!("{}.json", record.step));
    let json = record.to_json().map_err(|error| {
        environment(format!(
            "cannot write the record of {}: {error}",
            record.step
        ))
    })?;
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&path, format!("{json}\n")))
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))?;
    Ok(path)
}

/// The folder in a run folder that holds the run's copy of its step records.
pub const RECORDS: &str = "quality";

/// Report records stay separate from the gate evidence.
pub(crate) const REPORT_RECORDS: &str = "quality-report";

/// Copies every `*.json` record of the records folder `folder` to the [`RECORDS`] folder of
/// `run_dir`. A later run clears `folder`, so a reader uses the copy of the run it quotes. A
/// missing folder copies nothing.
pub(crate) fn copy_records_from(folder: &Path, run_dir: &Path) -> Result<(), HarnessError> {
    let target = run_dir.join(RECORDS);
    std::fs::create_dir_all(&target)
        .map_err(|error| environment(format!("cannot create {}: {error}", target.display())))?;
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(environment(format!(
                "cannot list {}: {error}",
                folder.display()
            )));
        }
    };
    for entry in entries {
        let path = entry
            .map_err(|error| environment(format!("cannot list {}: {error}", folder.display())))?
            .path();
        if let Some(name) = path.file_name()
            && path
                .extension()
                .is_some_and(|extension| extension == "json")
        {
            let to = target.join(name);
            std::fs::copy(&path, &to).map_err(|error| {
                environment(format!(
                    "cannot copy {} to {}: {error}",
                    path.display(),
                    to.display()
                ))
            })?;
        }
    }
    Ok(())
}

/// Removes every `*.json` record in `target/quality/` under `root`, so no record of an earlier
/// run survives this one. It clears every record, even on a `--step` run, so after such a run
/// only the named steps have records. Other files stay. A missing folder is fine.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the folder cannot be listed or a record cannot
/// be removed.
pub fn clear_records(root: &Path) -> Result<(), HarnessError> {
    clear_records_in(&records_folder(root))
}

/// Removes every `*.json` record in the records folder `folder`, as [`clear_records`] does.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the folder cannot be listed or a record cannot
/// be removed.
pub fn clear_records_in(folder: &Path) -> Result<(), HarnessError> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(environment(format!(
                "cannot list {}: {error}",
                folder.display()
            )));
        }
    };
    for entry in entries {
        let path = entry
            .map_err(|error| environment(format!("cannot list {}: {error}", folder.display())))?
            .path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            std::fs::remove_file(&path).map_err(|error| {
                environment(format!("cannot remove {}: {error}", path.display()))
            })?;
        }
    }
    Ok(())
}

/// The file under the root that names the commit the step records measured, with the default
/// scratch folder `target`.
pub const HEAD_FILE: &str = "target/quality/HEAD";

/// The [`HEAD_FILE`] of the checkout at `root`, in its scratch folder.
#[must_use]
pub fn head_file(root: &Path) -> PathBuf {
    records_folder(root).join("HEAD")
}

/// The checkout a run measured: the HEAD commit and whether the tree was clean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeasuredHead {
    /// The full commit ID of HEAD when the run started.
    pub commit: String,
    /// True when the tree had no uncommitted change when the run started. The end of the run
    /// writes it again, false when the tree or HEAD changed during the run.
    pub clean: bool,
}

/// Writes [`HEAD_FILE`] under `root`: one `commit <id>` line and one `tree clean` or
/// `tree dirty` line. `None`, for a HEAD with no commit, removes the file, so no earlier
/// run's commit stays named.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written or removed.
pub fn write_head(root: &Path, head: Option<&MeasuredHead>) -> Result<(), HarnessError> {
    write_head_in(&records_folder(root), head)
}

/// Name the measured commit in this run's gate folder.
pub(crate) fn write_head_in(
    folder: &Path,
    head: Option<&MeasuredHead>,
) -> Result<(), HarnessError> {
    let path = folder.join("HEAD");
    let Some(head) = head else {
        return match std::fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(environment(format!(
                "cannot remove {}: {error}",
                path.display()
            ))),
            _ => Ok(()),
        };
    };
    let tree = if head.clean { "clean" } else { "dirty" };
    let text = format!("commit {}\ntree {tree}\n", head.commit);
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text))
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))
}

/// The checkout that [`HEAD_FILE`] under `root` names. `None` when the file is missing or
/// does not hold the two lines [`write_head`] writes.
#[must_use]
pub fn read_head(root: &Path) -> Option<MeasuredHead> {
    let text = std::fs::read_to_string(head_file(root)).ok()?;
    let mut lines = text.lines();
    let commit = lines.next()?.strip_prefix("commit ")?;
    let clean = match lines.next()? {
        "tree clean" => true,
        "tree dirty" => false,
        _ => return None,
    };
    if commit.is_empty() || lines.next().is_some() {
        return None;
    }
    Some(MeasuredHead {
        commit: commit.to_owned(),
        clean,
    })
}

/// The last `count` lines of the log at `path`. A log that cannot be read gives one line that
/// says so.
#[must_use]
pub fn read_tail(path: &Path, count: usize) -> Vec<String> {
    match std::fs::read(path) {
        Ok(bytes) => last_lines(&String::from_utf8_lossy(&bytes), count),
        Err(error) => vec![format!("cannot read the log {}: {error}", path.display())],
    }
}

/// How far before the cut [`last_lines`] looks for the start of a private key. The largest common
/// key, RSA with 16,384 bits, has 13 KB.
const KEY_BYTES: usize = 64 << 10;

/// The last `count` lines of `text`, without the tokens and keys in them. They are hidden before
/// the cut: only the first line of a private key tells that the lines below it are one.
#[must_use]
pub fn last_lines(text: &str, count: usize) -> Vec<String> {
    let starts = text.lines().rev().take(count);
    let kept: usize = starts.map(|line| line.len() + 1).sum();
    let from = text.floor_char_boundary(text.len().saturating_sub(kept + KEY_BYTES));
    let text = crate::checks::secrets::hidden(&text[from..]);
    let lines: Vec<&str> = text.lines().collect();
    let skip = lines.len().saturating_sub(count);
    lines.into_iter().skip(skip).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::fixture::Fixture;
    use crate::record::{Finding, StepRecord, StepState};

    #[test]
    fn keeps_last_ten_run_folders() {
        let fixture = Fixture::new("keeps_last_ten_run_folders");
        let verify = fixture.root().join(".artifacts").join("verify");
        std::fs::create_dir_all(verify.join("notes")).unwrap();
        let mut made = Vec::new();
        for second in 0..12 {
            let time = UNIX_EPOCH + Duration::from_secs(1_795_000_000 + second);
            made.push(create_run(fixture.root(), time).unwrap());
        }
        let again = create_run(
            fixture.root(),
            UNIX_EPOCH + Duration::from_secs(1_795_000_011),
        );
        let again = again.unwrap();
        assert_ne!(
            again, made[11],
            "a second run in the same second gets its own folder"
        );
        let mut left: Vec<String> = std::fs::read_dir(&verify)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left.len(), 11, "{left:?}");
        assert!(
            left.contains(&"notes".to_owned()),
            "a folder of another name stays"
        );
        assert!(!verify.join(made[2].file_name().unwrap()).exists());
        assert!(verify.join(made[3].file_name().unwrap()).exists());
        assert!(again.exists());
    }

    #[test]
    fn run_order_puts_ten_after_two() {
        let two = run_order("20261129T000000.000Z-2").unwrap();
        let ten = run_order("20261129T000000.000Z-10").unwrap();
        assert!(ten > two);
        assert_eq!(
            run_order("20261129T000000.000Z"),
            Some(("20261129T000000.000Z".to_owned(), 1))
        );
        assert_eq!(run_order("notes"), None);
    }

    #[test]
    fn prune_keeps_suffix_ten_over_two() {
        let fixture = Fixture::new("prune_keeps_suffix_ten_over_two");
        let verify = verify_folder(fixture.root());
        for name in ["20261129T000000.000Z-10", "20261129T000000.000Z-2"] {
            std::fs::create_dir_all(verify.join(name)).unwrap();
        }
        prune(&verify, 1).unwrap();
        assert!(verify.join("20261129T000000.000Z-10").exists());
        assert!(!verify.join("20261129T000000.000Z-2").exists());
    }

    #[test]
    fn copy_records_copies_json_only() {
        let fixture = Fixture::new("copy_records_copies_json_only");
        fixture.write("target/quality/fmt.json", "{}\n");
        fixture.write("target/quality/notes.txt", "x\n");
        let run_dir = fixture.root().join("run");
        copy_records_from(&records_folder(fixture.root()), &run_dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(run_dir.join("quality/fmt.json")).unwrap(),
            "{}\n"
        );
        assert!(!run_dir.join("quality/notes.txt").exists());
    }

    #[test]
    fn folder_name_is_utc() {
        let time = UNIX_EPOCH + Duration::from_millis(1_795_000_000_123);
        assert_eq!(folder_name(time), "20261118T110640.123Z");
        assert_eq!(folder_name(UNIX_EPOCH), "19700101T000000.000Z");
    }

    #[test]
    fn writes_step_record_json() {
        let fixture = Fixture::new("writes_step_record_json");
        let record = StepRecord {
            step: "fmt".to_owned(),
            examined: 3,
            expected: None,
            unread: Vec::new(),
            state: StepState::Fail,
            findings: vec![Finding {
                promoted_warning: false,
                test_id: None,
                columns: None,
                qm: "QM-01".to_owned(),
                path: None,
                line: None,
                value: None,
                limit: None,
                message: "not formatted".to_owned(),
                fix: "run cargo fmt --all".to_owned(),
            }],
        };
        let path = write_record(fixture.root(), &record).unwrap();
        assert_eq!(path, fixture.root().join("target/quality/fmt.json"));
        let value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(value["step"], "fmt");
        assert_eq!(value["examined"], 3);
        assert_eq!(value["state"], "fail");
        assert_eq!(value["findings"][0]["fix"], "run cargo fmt --all");
    }

    #[test]
    fn unreadable_log_tail_names_the_fault() {
        let fixture = Fixture::new("unreadable_log_tail_names_the_fault");
        let tail = read_tail(&fixture.root().join("missing.log"), 20);
        assert_eq!(tail.len(), 1);
        assert!(tail[0].contains("cannot read the log"), "{tail:?}");
    }

    /// The first line of a key tells what it is. When the cut takes that line away, nothing after
    /// it can know the rest for a key.
    #[test]
    fn a_long_private_key_is_hidden_before_the_cut() {
        let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut state: usize = 7;
        let mut line = || -> String {
            let next = |_| {
                state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
                char::from(letters[(state >> 16) % letters.len()])
            };
            (0..64).map(next).collect()
        };
        let body: Vec<String> = (0..200).map(|_| line()).collect();
        let kind = "PRIVATE";
        let key = format!(
            "-----BEGIN RSA {kind} KEY-----\n{}\n-----END RSA {kind} KEY-----",
            body.join("\n")
        );
        let before = "a line before\n".repeat(9_000);
        for (text, last) in [
            (format!("{before}{key}\n"), "KEY-----"),
            (format!("{before}{key}\nafter it\n"), "after it"),
        ] {
            for count in [1, 15, 400] {
                let tail = last_lines(&text, count);
                assert!(tail.len() <= count, "{count}: {tail:?}");
                assert!(tail.last().unwrap().ends_with(last), "{count}: {tail:?}");
                let tail = tail.join("\n");
                let seen = body.iter().find(|part| tail.contains(&part[..16]));
                assert_eq!(seen, None, "{count}: {tail}");
            }
        }
        assert_eq!(last_lines("a\nb\nc\n", 2), ["b", "c"]);
    }

    #[test]
    fn clear_records_removes_old_records_only() {
        let fixture = Fixture::new("clear_records_removes_old_records_only");
        fixture.write("target/quality/old.json", "{}\n");
        fixture.write("target/quality/notes.txt", "keep\n");
        clear_records(fixture.root()).unwrap();
        assert!(!fixture.root().join("target/quality/old.json").exists());
        assert!(fixture.root().join("target/quality/notes.txt").exists());
        let empty = Fixture::new("clear_records_without_folder");
        clear_records(empty.root()).unwrap();
    }

    #[test]
    fn head_file_reads_back() {
        let fixture = Fixture::new("logs_head_file_reads_back");
        let head = MeasuredHead {
            commit: "a".repeat(40),
            clean: false,
        };
        write_head(fixture.root(), Some(&head)).unwrap();
        let text = std::fs::read_to_string(fixture.root().join(HEAD_FILE)).unwrap();
        assert_eq!(text, format!("commit {}\ntree dirty\n", "a".repeat(40)));
        assert_eq!(read_head(fixture.root()), Some(head));
        clear_records(fixture.root()).unwrap();
        assert!(fixture.root().join(HEAD_FILE).exists());
    }

    #[test]
    fn head_file_without_commit_is_removed() {
        let fixture = Fixture::new("logs_head_file_removed");
        fixture.write(HEAD_FILE, "commit abc\ntree clean\n");
        write_head(fixture.root(), None).unwrap();
        assert!(!fixture.root().join(HEAD_FILE).exists());
        assert_eq!(read_head(fixture.root()), None);
        write_head(fixture.root(), None).unwrap();
    }

    #[test]
    fn malformed_head_file_reads_none() {
        let fixture = Fixture::new("logs_head_file_malformed");
        for text in [
            "commit abc\n",
            "commit abc\ntree maybe\n",
            "tree clean\ncommit abc\n",
            "commit \ntree clean\n",
            "commit abc\ntree clean\nextra\n",
        ] {
            fixture.write(HEAD_FILE, text);
            assert_eq!(read_head(fixture.root()), None, "{text:?}");
        }
        fixture.write(HEAD_FILE, "commit abc\ntree clean\n");
        assert_eq!(
            read_head(fixture.root()),
            Some(MeasuredHead {
                commit: "abc".to_owned(),
                clean: true,
            })
        );
    }
}
