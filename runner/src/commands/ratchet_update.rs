//! `ratchet update`: moves ratchet numbers to the measured values, in the good direction only
//! (harness.md section 12.1).
//!
//! The measured values come from the step records in `target/quality/`, read through
//! [`ratchet::measured_entry`]. A number equal to its entry has no finding, so it stays. The
//! command lowers a count, raises a floor and removes a count at zero. It never moves a
//! number in the bad direction and never adds an entry: each such entry prints a line and the
//! command exits 1. So does a measured value that is not finite, is negative, or is not whole
//! for a whole entry, a ratchet finding that names no entry, and a step whose state is
//! `unknown` or `skipped`. It edits the entry lines in place, so comments and key order stay.
//! It computes the edit of every file first and writes only when no file has an error.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Report;
use crate::config::quality::{Direction, QualityFile};
use crate::exit::{ExitCode, HarnessError};
use crate::ratchet::{self, RatchetResult};
use crate::record::{Finding, StepRecord, StepState};
use crate::repo;

pub(super) const USAGE: &str = "usage: cargo xtask ratchet update";

/// The fix of a missing step record.
const FIX_RECORD: &str = "run cargo xtask verify full first";

/// One ratchet file of quality-measures.md section 5.
#[derive(Debug)]
struct Ratchet {
    /// The file stem under `harness/ratchets/`.
    name: &'static str,
    /// The step that writes the file.
    step: &'static str,
    /// Every row with a home in the file. A finding of a part, as in `QM-35.ce`, counts too.
    homes: &'static [&'static str],
    /// The good direction of every number of the file, from section 12.1. `None` reads it per
    /// measure from the part row of the entry's kind, since `arch` moves per measure.
    direction: Option<Direction>,
}

/// Each ratchet file with the step that writes it and the rows it holds: the row of section 5,
/// then the rows of the Decided homes table.
const RATCHETS: &[Ratchet] = &[
    Ratchet {
        name: "file-size",
        step: "file-size",
        homes: &["QM-14"],
        direction: Some(Direction::Down),
    },
    Ratchet {
        name: "debt-marks",
        step: "debt-marks",
        homes: &["QM-29", "QM-27"],
        direction: Some(Direction::Down),
    },
    Ratchet {
        name: "duplication",
        step: "dupes",
        homes: &["QM-23"],
        direction: Some(Direction::Down),
    },
    Ratchet {
        name: "suppressions",
        step: "suppressions",
        homes: &["QM-30", "QM-39", "QM-42", "QM-61", "QM-68"],
        direction: Some(Direction::Down),
    },
    Ratchet {
        name: "coverage",
        step: "coverage",
        homes: &["QM-53"],
        direction: Some(Direction::Up),
    },
    Ratchet {
        name: "mutation",
        step: "mutants-all",
        homes: &["QM-50"],
        direction: Some(Direction::Up),
    },
    Ratchet {
        name: "arch",
        step: "arch-metrics",
        homes: &["QM-35"],
        direction: None,
    },
];

/// Runs `ratchet update` in the current checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] for extra arguments, and the errors of [`update`].
pub fn run(args: &[String]) -> Result<Report, HarnessError> {
    match args {
        [name] if name == "update" => update(&repo::toplevel()?),
        _ => Err(HarnessError::Usage(USAGE.to_owned())),
    }
}

/// Updates every ratchet file under `root` from the step records under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] when a ratchet file, its quality rows or its step record
/// is missing or invalid, and [`HarnessError::Environment`] when a file cannot be written. No
/// file is written when any file has an error. A refused entry never blocks the clean entries
/// of the same or another file: they still move, and the run exits 1. A write error partway
/// leaves the files written before it.
pub fn update(root: &Path) -> Result<Report, HarnessError> {
    let mut lines = Vec::new();
    let (mut moved, mut refused) = (0_usize, 0_usize);
    let mut quality: Option<QualityFile> = None;
    let mut writes = Vec::new();
    for ratchet in RATCHETS {
        let shown = PathBuf::from("harness")
            .join("ratchets")
            .join(format!("{}.toml", ratchet.name));
        let path = root.join(&shown);
        if !path.is_file() {
            continue;
        }
        let quality = match (&quality, ratchet.direction) {
            (_, Some(_)) => None,
            (Some(file), None) => Some(file),
            (None, None) => Some(&*quality.insert(QualityFile::load(root)?)),
        };
        let measured = measured(root, ratchet, quality, &shown)?;
        refused += measured.refused.len();
        lines.extend(measured.refused);
        let text = crate::config::read(&path).map_err(|error| relabel(error, &shown))?;
        let edit = edit(&text, &shown, &measured.entries)?;
        moved += edit.moved;
        refused += edit.refused.len();
        lines.extend(edit.refused);
        if edit.text != text {
            writes.push((path, shown, edit.text));
        }
    }
    for (path, shown, text) in writes {
        std::fs::write(&path, text).map_err(|error| HarnessError::Environment {
            what: format!("cannot write {}: {error}", shown.display()),
            install: "make the ratchet file writable".to_owned(),
        })?;
    }
    lines.push(format!("ratchet: {moved} moved, {refused} refused"));
    let code = if refused == 0 {
        ExitCode::Success
    } else {
        ExitCode::Failed
    };
    Ok(Report { lines, code })
}

/// The error with `shown` as its path.
fn relabel(error: HarnessError, shown: &Path) -> HarnessError {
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

/// True when `qm` is `home` or a part of it, as `QM-35.ce` is of `QM-35`.
fn is_home(qm: &str, home: &str) -> bool {
    qm.strip_prefix(home)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// One measured number of a step record.
#[derive(Debug)]
struct Measured {
    /// The ID of the finding.
    qm: String,
    value: f64,
    /// The good direction, or `None` when no row gives one.
    direction: Option<Direction>,
}

/// The measured numbers of one ratchet file, by entry key, and one line per refused finding.
#[derive(Debug)]
struct Readings {
    entries: BTreeMap<String, Measured>,
    refused: Vec<String>,
}

/// The measured number of each entry that differs from its recorded one, read from the step
/// record of `ratchet`. `quality` gives the direction of a file with no direction of its own.
fn measured(
    root: &Path,
    ratchet: &Ratchet,
    quality: Option<&QualityFile>,
    file: &Path,
) -> Result<Readings, HarnessError> {
    let shown = PathBuf::from("target")
        .join("quality")
        .join(format!("{}.json", ratchet.step));
    let config = |message: String| HarnessError::Config {
        path: shown.clone(),
        line: None,
        message,
    };
    let text = std::fs::read_to_string(root.join(&shown))
        .map_err(|_missing| config(format!("no step record; {FIX_RECORD}")))?;
    let record = StepRecord::from_json(&text)
        .map_err(|error| config(format!("not a step record: {error}; {FIX_RECORD}")))?;
    let mut readings = Readings {
        entries: BTreeMap::new(),
        refused: Vec::new(),
    };
    if let state @ (StepState::Unknown | StepState::Skipped) = record.state {
        let state = if state == StepState::Unknown {
            "unknown"
        } else {
            "skipped"
        };
        readings.refused.push(format!(
            "{}: the step state is {state}, so no number moves; {FIX_RECORD}",
            shown.display()
        ));
        return Ok(readings);
    }
    let ratchet_findings = record.findings.iter().filter(|finding| {
        ratchet.homes.iter().any(|home| is_home(&finding.qm, home))
            && finding.value.is_some()
            && finding.limit.is_some()
    });
    let mut twice = BTreeSet::new();
    for finding in ratchet_findings {
        let Some((key, value)) = ratchet::measured_entry(finding) else {
            readings.refused.push(unparsed(file, finding));
            continue;
        };
        if twice.contains(&key) {
            continue;
        }
        if readings.entries.remove(&key).is_some() {
            readings.refused.push(format!(
                "{}: `{key}` has more than one measured number; no number of it moves",
                file.display()
            ));
            twice.insert(key);
            continue;
        }
        let direction = ratchet
            .direction
            .or_else(|| part_direction(ratchet, quality?, &finding.qm, &key));
        readings.entries.insert(
            key,
            Measured {
                qm: finding.qm.clone(),
                value,
                direction,
            },
        );
    }
    Ok(readings)
}

/// The direction of an entry of a file that moves per measure. The finding's ID must be the
/// part row of the entry's kind, as `QM-35.ce` is for `core:ce`, so a record cannot borrow the
/// direction of another part.
fn part_direction(
    ratchet: &Ratchet,
    quality: &QualityFile,
    qm: &str,
    key: &str,
) -> Option<Direction> {
    let (_, kind) = key.rsplit_once(':')?;
    let named = ratchet.homes.iter().any(|home| {
        qm.strip_prefix(home)
            .and_then(|rest| rest.strip_prefix('.'))
            == Some(kind)
    });
    if !named {
        return None;
    }
    quality
        .rows
        .iter()
        .find(|row| row.qm == qm && row.step == ratchet.step)
        .map(|row| row.direction)
}

/// The refused line of a ratchet finding that names no entry.
fn unparsed(file: &Path, finding: &Finding) -> String {
    let scope = finding
        .path
        .as_ref()
        .map_or_else(|| "no path".to_owned(), |path| path.display().to_string());
    format!(
        "{}: a {} finding of `{scope}` names no entry; write its message with \
         ratchet::finding_message",
        file.display(),
        finding.qm
    )
}

/// One entry line of the `[entries]` table.
#[derive(Debug)]
struct EntryLine {
    /// The 0-based line index.
    index: usize,
    /// The byte range of the number in the line.
    value: std::ops::Range<usize>,
}

/// One recorded number of the `[entries]` table.
#[derive(Clone, Copy, Debug)]
struct Entry {
    value: f64,
    /// The number, when the TOML holds an integer.
    whole: Option<u64>,
}

/// The edited text, the count of moved numbers and one line per refused entry.
#[derive(Debug)]
struct Edit {
    text: String,
    moved: usize,
    refused: Vec<String>,
}

/// Why a measured value cannot be written, if it cannot.
fn invalid(current: f64, entry: Entry) -> Option<&'static str> {
    if !current.is_finite() {
        Some("is not finite")
    } else if current < 0.0 {
        Some("is negative")
    } else if entry.whole.is_some() && whole(current).is_none() {
        Some("is not a whole number")
    } else {
        None
    }
}

/// `value` as a whole number, when it is one that fits.
fn whole(value: f64) -> Option<u64> {
    if value.fract() != 0.0 {
        return None;
    }
    value.to_string().parse().ok()
}

/// Where `current` stands against `entry`: through [`ratchet::compare`] for a whole entry.
fn stand(current: f64, entry: Entry, direction: Direction) -> RatchetResult {
    if let (Some(recorded), Some(current)) = (entry.whole, whole(current)) {
        return ratchet::compare(current, recorded, direction);
    }
    match (current.total_cmp(&entry.value), direction) {
        (std::cmp::Ordering::Equal, _) => RatchetResult::Equal,
        (std::cmp::Ordering::Less, Direction::Down)
        | (std::cmp::Ordering::Greater, Direction::Up) => RatchetResult::Better,
        (std::cmp::Ordering::Greater, Direction::Down)
        | (std::cmp::Ordering::Less, Direction::Up) => RatchetResult::Worse,
    }
}

/// Applies the measured numbers to the text of one ratchet file.
fn edit(
    text: &str,
    shown: &Path,
    measured: &BTreeMap<String, Measured>,
) -> Result<Edit, HarnessError> {
    let entries = entries(text, shown)?;
    let located = locate(text);
    let raw_lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut replaced: BTreeMap<usize, Option<String>> = BTreeMap::new();
    let mut refused = Vec::new();
    for (key, measure) in measured {
        let current = measure.value;
        let Some(recorded) = entries.get(key).copied() else {
            refused.push(format!(
                "{}: `{key}` measured {current} has no entry; only the owner adds an entry",
                shown.display()
            ));
            continue;
        };
        let Some(entry) = located.get(key) else {
            return Err(HarnessError::Config {
                path: shown.to_path_buf(),
                line: None,
                message: format!("write `{key}` on its own line under [entries]"),
            });
        };
        let at = format!("{}:{}", shown.display(), entry.index + 1);
        let Some(direction) = measure.direction else {
            refused.push(format!(
                "{}: `{key}` of `{}` has no direction; add the part row of the measure to \
                 harness/quality.toml",
                shown.display(),
                measure.qm
            ));
            continue;
        };
        if let Some(why) = invalid(current, recorded) {
            refused.push(format!(
                "{at}: `{key}` measured {current} {why}; fix the step record"
            ));
            continue;
        }
        match stand(current, recorded, direction) {
            RatchetResult::Equal => {}
            RatchetResult::Better if direction == Direction::Down && current == 0.0 => {
                replaced.insert(entry.index, None);
            }
            RatchetResult::Better => {
                let line = raw_lines.get(entry.index).copied().unwrap_or_default();
                let number = number(current, &line[entry.value.clone()]);
                let new_line = format!(
                    "{}{number}{}",
                    &line[..entry.value.start],
                    &line[entry.value.end..]
                );
                replaced.insert(entry.index, Some(new_line));
            }
            RatchetResult::Worse => refused.push(format!(
                "{at}: `{key}` measured {current}, entry {}; \
                 only the owner moves a number in the bad direction",
                recorded.value
            )),
        }
    }
    let moved = replaced.len();
    let edited = raw_lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| match replaced.get(&index) {
            Some(new_line) => new_line.clone(),
            None => Some((*line).to_owned()),
        })
        .collect();
    Ok(Edit {
        text: edited,
        moved,
        refused,
    })
}

/// `measured` written as the entry `old` was: a whole number stays whole, and a float entry
/// keeps a decimal point so the TOML type does not change.
fn number(measured: f64, old: &str) -> String {
    let text = measured.to_string();
    let float = old.contains(['.', 'e', 'E']);
    if float && !text.contains(['.', 'e', 'E']) {
        format!("{text}.0")
    } else {
        text
    }
}

/// The `[entries]` table of a ratchet file, checked with the TOML parser.
fn entries(text: &str, shown: &Path) -> Result<BTreeMap<String, Entry>, HarnessError> {
    let config = |message: String| HarnessError::Config {
        path: shown.to_path_buf(),
        line: None,
        message,
    };
    let table: toml::Table = crate::config::parse_toml(text, shown)?;
    if table.get("version").and_then(toml::Value::as_integer) != Some(1) {
        return Err(config("`version` must be 1".to_owned()));
    }
    let mut found = BTreeMap::new();
    let Some(raw) = table.get("entries") else {
        return Ok(found);
    };
    let raw = raw
        .as_table()
        .ok_or_else(|| config("`entries` must be a table".to_owned()))?;
    for (key, value) in raw {
        let number = match value {
            toml::Value::Integer(integer) => u64::try_from(*integer).ok().and_then(|whole| {
                let float = whole.to_string().parse::<f64>().ok()?;
                Some(Entry {
                    value: float,
                    whole: Some(whole),
                })
            }),
            toml::Value::Float(float) => Some(Entry {
                value: *float,
                whole: None,
            }),
            toml::Value::String(_)
            | toml::Value::Boolean(_)
            | toml::Value::Datetime(_)
            | toml::Value::Array(_)
            | toml::Value::Table(_) => None,
        };
        let number = number
            .ok_or_else(|| config(format!("entry `{key}` is not a number of zero or more")))?;
        found.insert(key.clone(), number);
    }
    Ok(found)
}

/// The entry lines under `[entries]`, by key. A key is quoted with no escape, or bare.
fn locate(text: &str) -> BTreeMap<String, EntryLine> {
    let mut found = BTreeMap::new();
    let mut in_entries = false;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_entries = trimmed == "[entries]";
            continue;
        }
        if !in_entries || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = entry_line(line) {
            found.insert(key, EntryLine { index, value });
        }
    }
    found
}

/// The key and the byte range of the number of one `key = number` line.
fn entry_line(line: &str) -> Option<(String, std::ops::Range<usize>)> {
    let start = line.len() - line.trim_start().len();
    let rest = &line[start..];
    let (key, after_key) = if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        let key = &quoted[..end];
        if key.contains('\\') {
            return None;
        }
        (key.to_owned(), start + 1 + end + 1)
    } else {
        let end = rest.find(|c: char| c.is_whitespace() || c == '=')?;
        (rest[..end].to_owned(), start + end)
    };
    let equals = after_key + line[after_key..].find('=')?;
    if !line[after_key..equals].trim().is_empty() {
        return None;
    }
    let value_start =
        equals + 1 + (line[equals + 1..].len() - line[equals + 1..].trim_start().len());
    let value_len = line[value_start..]
        .find(|c: char| c.is_whitespace() || c == '#')
        .unwrap_or(line.len() - value_start);
    (value_len > 0).then(|| (key, value_start..value_start + value_len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::record::{Finding, StepState};

    const QUALITY: &str = "version = 1\n\
        [[row]]\nqm = \"QM-30\"\nstep = \"suppressions\"\ntier = \"fast\"\nmode = \"gate\"\n\
        stage = \"ratchet\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"syn xtask\"\n\
        [[row]]\nqm = \"QM-53\"\nstep = \"coverage\"\ntier = \"full\"\nmode = \"gate\"\n\
        stage = \"ratchet\"\nthreshold = \"0\"\ndirection = \"up\"\ntool = \"cargo-llvm-cov\"\n";

    const SUPPRESSIONS: &str = "harness/ratchets/suppressions.toml";
    const COVERAGE: &str = "harness/ratchets/coverage.toml";

    /// A fixture with the quality rows, one ratchet file and the record of its step. Each
    /// measured value is `(scope, kind, current, recorded)`, as the step would report it.
    fn setup(
        name: &str,
        file: &str,
        text: &str,
        step: &str,
        measured: &[(&str, Option<&str>, &str, &str)],
    ) -> Fixture {
        let fixture = Fixture::new(name);
        fixture.write("harness/quality.toml", QUALITY);
        fixture.write(file, text);
        let qm = if step == "coverage" { "QM-53" } else { "QM-30" };
        let findings = measured
            .iter()
            .map(|(scope, kind, current, recorded)| Finding {
                qm: qm.to_owned(),
                path: Some(PathBuf::from(scope)),
                line: None,
                value: Some((*current).to_owned()),
                limit: Some((*recorded).to_owned()),
                message: ratchet::finding_message(scope, current, *kind, recorded),
                fix: "run cargo xtask ratchet update".to_owned(),
            })
            .collect();
        let record = StepRecord {
            step: step.to_owned(),
            examined: 3,
            state: StepState::Fail,
            findings,
        };
        fixture.write(
            &format!("target/quality/{step}.json"),
            &record.to_json().unwrap(),
        );
        fixture
    }

    fn read(fixture: &Fixture, file: &str) -> String {
        std::fs::read_to_string(fixture.root().join(file)).unwrap()
    }

    fn counts(entries: &str) -> String {
        format!("version = 1\n\n[entries]\n{entries}")
    }

    #[test]
    fn lowers_a_count_that_improved() {
        let fixture = setup(
            "ratchet_update_lowers",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 5\n"),
            "suppressions",
            &[("crates/a", Some("expect"), "3", "5")],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/a:expect\" = 3\n")
        );
        assert_eq!(report.lines.last().unwrap(), "ratchet: 1 moved, 0 refused");
    }

    #[test]
    fn never_raises_a_count() {
        let fixture = setup(
            "ratchet_update_never_raises",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 3\n"),
            "suppressions",
            &[("crates/a", Some("expect"), "5", "3")],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/a:expect\" = 3\n")
        );
        assert_eq!(
            report.lines[0],
            "harness/ratchets/suppressions.toml:4: `crates/a:expect` measured 5, entry 3; \
             only the owner moves a number in the bad direction"
        );
        assert_eq!(report.lines.last().unwrap(), "ratchet: 0 moved, 1 refused");
    }

    #[test]
    fn refuses_duplicate_entry_key() {
        let fixture = setup(
            "ratchet_update_duplicate_key",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 5\n\"crates/b:expect\" = 4\n"),
            "suppressions",
            &[
                ("crates/a", Some("expect"), "6", "5"),
                ("crates/a", Some("expect"), "3", "5"),
                ("crates/b", Some("expect"), "2", "4"),
            ],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines[0],
            "harness/ratchets/suppressions.toml: `crates/a:expect` has more than one measured \
             number; no number of it moves"
        );
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/a:expect\" = 5\n\"crates/b:expect\" = 2\n")
        );
        assert_eq!(report.lines.last().unwrap(), "ratchet: 1 moved, 1 refused");
    }

    #[test]
    fn removes_entry_at_zero() {
        let fixture = setup(
            "ratchet_update_removes_zero",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 2\n\"crates/b:expect\" = 1\n"),
            "suppressions",
            &[("crates/a", Some("expect"), "0", "2")],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/b:expect\" = 1\n")
        );
    }

    #[test]
    fn never_adds_an_entry() {
        let fixture = setup(
            "ratchet_update_never_adds",
            SUPPRESSIONS,
            &counts(""),
            "suppressions",
            &[("crates/a", Some("expect"), "4", "0")],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(read(&fixture, SUPPRESSIONS), counts(""));
        assert_eq!(
            report.lines[0],
            "harness/ratchets/suppressions.toml: `crates/a:expect` measured 4 has no entry; \
             only the owner adds an entry"
        );
    }

    #[test]
    fn raises_a_floor_that_improved() {
        let fixture = setup(
            "ratchet_update_raises_floor",
            COVERAGE,
            &counts("\"xtask\" = 0.80\n"),
            "coverage",
            &[("xtask", None, "0.84", "0.80")],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(read(&fixture, COVERAGE), counts("\"xtask\" = 0.84\n"));
    }

    #[test]
    fn keeps_key_order_with_comments() {
        let text = "# Counts for QM-30.\nversion = 1\n\n[entries]\n\
                    \"zeta:expect\" = 4 # the owner approved 4\n\
                    # a note on alpha\n\
                    \"alpha:expect\" = 2\n";
        let fixture = setup(
            "ratchet_update_keeps_comments",
            SUPPRESSIONS,
            text,
            "suppressions",
            &[("zeta", Some("expect"), "3", "4")],
        );
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(read(&fixture, SUPPRESSIONS), text.replace("= 4 #", "= 3 #"));
    }

    /// A ratchet finding of `qm` whose message is `message`.
    fn raw_finding(qm: &str, scope: &str, current: &str, recorded: &str, message: &str) -> Finding {
        Finding {
            qm: qm.to_owned(),
            path: Some(PathBuf::from(scope)),
            line: None,
            value: Some(current.to_owned()),
            limit: Some(recorded.to_owned()),
            message: message.to_owned(),
            fix: "run cargo xtask ratchet update".to_owned(),
        }
    }

    fn write_record(fixture: &Fixture, step: &str, state: StepState, findings: Vec<Finding>) {
        let record = StepRecord {
            step: step.to_owned(),
            examined: 3,
            state,
            findings,
        };
        fixture.write(
            &format!("target/quality/{step}.json"),
            &record.to_json().unwrap(),
        );
    }

    #[test]
    fn refuses_unparsed_ratchet_finding() {
        let fixture = setup(
            "ratchet_update_unparsed",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 5\n"),
            "suppressions",
            &[],
        );
        let finding = raw_finding("QM-30", "crates/a", "9", "5", "crates/a has 9 hatches");
        write_record(&fixture, "suppressions", StepState::Fail, vec![finding]);
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines[0],
            "harness/ratchets/suppressions.toml: a QM-30 finding of `crates/a` names no entry; \
             write its message with ratchet::finding_message"
        );
        assert_eq!(report.lines.last().unwrap(), "ratchet: 0 moved, 1 refused");
    }

    #[test]
    fn unknown_step_state_exits_one() {
        let fixture = setup(
            "ratchet_update_unknown_state",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 5\n"),
            "suppressions",
            &[],
        );
        write_record(&fixture, "suppressions", StepState::Unknown, Vec::new());
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            report.lines[0],
            "target/quality/suppressions.json: the step state is unknown, so no number moves; \
             run cargo xtask verify full first"
        );
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/a:expect\" = 5\n")
        );
    }

    #[test]
    fn rejects_bad_measured_values() {
        for (measured, why) in [
            ("-1", "is negative"),
            ("-inf", "is not finite"),
            ("NaN", "is not finite"),
            ("3.5", "is not a whole number"),
        ] {
            let fixture = setup(
                &format!("ratchet_update_bad_{}", measured.replace(['-', '.'], "_")),
                SUPPRESSIONS,
                &counts("\"crates/a:expect\" = 5\n"),
                "suppressions",
                &[("crates/a", Some("expect"), measured, "5")],
            );
            let report = update(fixture.root()).unwrap();
            assert_eq!(report.code, ExitCode::Failed, "{measured}");
            assert_eq!(
                report.lines[0],
                format!(
                    "harness/ratchets/suppressions.toml:4: `crates/a:expect` measured \
                     {measured} {why}; fix the step record"
                )
            );
            assert_eq!(
                read(&fixture, SUPPRESSIONS),
                counts("\"crates/a:expect\" = 5\n")
            );
        }
    }

    #[test]
    fn writes_nothing_when_a_record_is_missing() {
        let fixture = setup(
            "ratchet_update_all_first",
            SUPPRESSIONS,
            &counts("\"crates/a:expect\" = 5\n"),
            "suppressions",
            &[("crates/a", Some("expect"), "3", "5")],
        );
        fixture.write(COVERAGE, &counts("\"xtask\" = 0.80\n"));
        match update(fixture.root()) {
            Err(error @ HarnessError::Config { .. }) => assert_eq!(
                error.to_string(),
                "target/quality/coverage.json: no step record; run cargo xtask verify full first"
            ),
            other => panic!("expected a config error, got {other:?}"),
        }
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/a:expect\" = 5\n")
        );
    }

    #[test]
    fn reads_every_home_measure() {
        let fixture = setup(
            "ratchet_update_homes",
            SUPPRESSIONS,
            &counts("\"crates/a:ignore\" = 4\n\"crates/a:zero-assert\" = 2\n"),
            "suppressions",
            &[],
        );
        let findings = vec![
            raw_finding(
                "QM-39",
                "crates/a",
                "3",
                "4",
                &ratchet::finding_message("crates/a", "3", Some("ignore"), "4"),
            ),
            raw_finding(
                "QM-42",
                "crates/a",
                "1",
                "2",
                &ratchet::finding_message("crates/a", "1", Some("zero-assert"), "2"),
            ),
        ];
        write_record(&fixture, "suppressions", StepState::Fail, findings);
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Success);
        assert_eq!(
            read(&fixture, SUPPRESSIONS),
            counts("\"crates/a:ignore\" = 3\n\"crates/a:zero-assert\" = 1\n")
        );
    }

    #[test]
    fn arch_reads_direction_per_part() {
        let quality = format!(
            "{QUALITY}\
             [[row]]\nqm = \"QM-35.ce\"\nstep = \"arch-metrics\"\ntier = \"full\"\n\
             mode = \"report\"\nstage = \"ratchet\"\nthreshold = \"none\"\ndirection = \"down\"\n\
             tool = \"xtask\"\n\
             [[row]]\nqm = \"QM-35.abstractness\"\nstep = \"arch-metrics\"\ntier = \"full\"\n\
             mode = \"report\"\nstage = \"ratchet\"\nthreshold = \"none\"\ndirection = \"up\"\n\
             tool = \"xtask\"\n"
        );
        let arch = "harness/ratchets/arch.toml";
        let text = counts(
            "\"core:abstractness\" = 0.4\n\"core:ce\" = 5\n\"core:depth\" = 3\n\
             \"core:fanout\" = 5\n",
        );
        let fixture = setup("ratchet_update_arch", arch, &text, "arch-metrics", &[]);
        fixture.write("harness/quality.toml", &quality);
        let message = |current: &str, kind: &str, recorded: &str| {
            ratchet::finding_message("core", current, Some(kind), recorded)
        };
        let findings = vec![
            raw_finding("QM-35.ce", "core", "3", "5", &message("3", "ce", "5")),
            raw_finding(
                "QM-35.abstractness",
                "core",
                "0.3",
                "0.4",
                &message("0.3", "abstractness", "0.4"),
            ),
            raw_finding("QM-35", "core", "1", "3", &message("1", "depth", "3")),
            raw_finding("QM-35.ce", "core", "4", "5", &message("4", "fanout", "5")),
        ];
        write_record(&fixture, "arch-metrics", StepState::Fail, findings);
        let report = update(fixture.root()).unwrap();
        assert_eq!(report.code, ExitCode::Failed);
        assert_eq!(
            read(&fixture, arch),
            counts(
                "\"core:abstractness\" = 0.4\n\"core:ce\" = 3\n\"core:depth\" = 3\n\
                 \"core:fanout\" = 5\n"
            )
        );
        assert_eq!(
            report.lines,
            [
                "harness/ratchets/arch.toml:4: `core:abstractness` measured 0.3, entry 0.4; \
                 only the owner moves a number in the bad direction",
                "harness/ratchets/arch.toml: `core:depth` of `QM-35` has no direction; \
                 add the part row of the measure to harness/quality.toml",
                "harness/ratchets/arch.toml: `core:fanout` of `QM-35.ce` has no direction; \
                 add the part row of the measure to harness/quality.toml",
                "ratchet: 1 moved, 3 refused",
            ]
        );
    }

    #[test]
    fn missing_record_exits_three() {
        let fixture = Fixture::new("ratchet_update_missing_record");
        fixture.write("harness/quality.toml", QUALITY);
        fixture.write(SUPPRESSIONS, &counts(""));
        match update(fixture.root()) {
            Err(error @ HarnessError::Config { .. }) => {
                assert_eq!(error.exit_code(), ExitCode::Config);
                assert_eq!(
                    error.to_string(),
                    "target/quality/suppressions.json: no step record; \
                     run cargo xtask verify full first"
                );
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_extra_argument() {
        match run(&["update".to_owned(), "--all".to_owned()]) {
            Err(HarnessError::Usage(text)) => assert_eq!(text, USAGE),
            other => panic!("expected a usage error, got {other:?}"),
        }
    }
}
