//! `THEIRS` rows: a failure on paths another session leases (see [`crate::lease`]).
//!
//! **Proposed** rule: a `FAIL` row whose every finding names a path that another live session
//! leases becomes a `REPORT` row whose summary starts `THEIRS <session>`. It is never green
//! (the verdict line counts it as not green) and it does not fail this session's run. A row with
//! any finding on an unleased path, or with no finding path, stays `FAIL`. With no session ID,
//! or on a `--ci` run, no row is attributed.

use std::ffi::OsString;
use std::path::Path;

use super::RecordPaths;
use crate::commands::Report;
use crate::lease;
use crate::record::StepRecord;
use crate::verify::render::{Row, RowKind};

/// `rows` with each failure on paths other sessions lease turned into a `THEIRS` report row, and
/// how many rows that turned.
pub(super) fn attribute(
    paths: &RecordPaths<'_>,
    rows: Vec<Row>,
    options: &super::Options,
    vars: &[(OsString, OsString)],
) -> (Vec<Row>, usize) {
    let Some(session) = crate::ledger::session_of(vars).filter(|_| !options.ci) else {
        return (rows, 0);
    };
    let (lease_root, prefix) = lease::root_and_prefix(paths.root);
    let leases = lease::live(&lease_root, crate::clock::now());
    if leases.is_empty() {
        return (rows, 0);
    }
    let mut count = 0;
    let rows = rows
        .into_iter()
        .map(|row| {
            if row.kind != RowKind::Fail {
                return row;
            }
            match holder_of_all(&paths.gate, &row.id, &prefix, (&leases, &session)) {
                Some(holder) => {
                    count += 1;
                    let summary = row.lines.first().map_or("", String::as_str);
                    Row {
                        report_findings: None,
                        lines: vec![format!("THEIRS {holder}: was FAIL: {summary}")],
                        kind: RowKind::Report,
                        id: row.id,
                    }
                }
                None => row,
            }
        })
        .collect();
    (rows, count)
}

/// The other session that leases the path of every finding of the step `step`, when one does.
fn holder_of_all(
    folder: &Path,
    step: &str,
    prefix: &str,
    (leases, session): (&[lease::Lease], &str),
) -> Option<String> {
    let file = folder.join(format!("{step}.json"));
    let record = StepRecord::from_json(&std::fs::read_to_string(file).ok()?).ok()?;
    let mut holders = record.findings.iter().map(|finding| {
        let path = finding.path.as_deref()?;
        lease::holder(leases, &lease::lease_path(prefix, path), session).map(str::to_owned)
    });
    let first = holders.next()??;
    holders
        .all(|holder| holder.as_deref() == Some(first.as_str()))
        .then_some(first)
}

/// `report` with the verdict line saying how many rows were `THEIRS`.
pub(super) fn note(mut report: Report, count: usize) -> Report {
    if count > 0
        && let Some(last) = report.lines.last_mut()
    {
        *last = format!(
            "{last}; not green: {count} THEIRS rows (failures on paths other sessions lease)"
        );
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;
    use crate::record::{Finding, StepState};
    use crate::verify::logs;

    fn finding(path: Option<&str>) -> Finding {
        Finding {
            qm: "QM-01".to_owned(),
            path: path.map(Into::into),
            line: None,
            value: None,
            limit: None,
            message: "bad".to_owned(),
            fix: "fix it".to_owned(),
        }
    }

    fn fail_row(id: &str) -> Row {
        Row {
            report_findings: None,
            id: id.to_owned(),
            kind: RowKind::Fail,
            lines: vec!["1 failing findings".to_owned()],
        }
    }

    #[test]
    fn only_rows_wholly_on_other_sessions_paths_turn() {
        let fixture = Fixture::new("theirs_attribute");
        let root = fixture.root();
        let paths = RecordPaths::new(root, &crate::config::project::DEFAULTS);
        let write = |step: &str, findings: Vec<Finding>| {
            let record = StepRecord {
                step: step.to_owned(),
                examined: 1,
                state: StepState::Fail,
                findings,
            };
            logs::write_record(root, &record).unwrap();
        };
        write("lint", vec![finding(Some("src/a.py"))]);
        write(
            "mixed",
            vec![finding(Some("src/a.py")), finding(Some("src/b.py"))],
        );
        write("nopath", vec![finding(None)]);
        lease::take(
            root,
            "other",
            &["src/a.py".to_owned()],
            (crate::clock::now(), 600),
        )
        .unwrap();
        let vars = vec![(OsString::from("HARNESS_SESSION"), OsString::from("me"))];
        let rows = vec![fail_row("lint"), fail_row("mixed"), fail_row("nopath")];
        let local = super::super::parse_options(&["fast".to_owned()]).unwrap();
        let ci = super::super::parse_options(&["fast".to_owned(), "--ci".to_owned()]).unwrap();
        let (rows, count) = attribute(&paths, rows, &local, &vars);
        assert_eq!(count, 1);
        assert_eq!(rows[0].kind, RowKind::Report);
        assert_eq!(
            rows[0].lines[0],
            "THEIRS other: was FAIL: 1 failing findings"
        );
        assert_eq!(rows[1].kind, RowKind::Fail);
        assert_eq!(rows[2].kind, RowKind::Fail);
        let (ci_rows, ci_count) = attribute(&paths, vec![fail_row("lint")], &ci, &vars);
        assert_eq!((ci_rows[0].kind, ci_count), (RowKind::Fail, 0));
        let (anon, anon_count) = attribute(&paths, vec![fail_row("lint")], &local, &[]);
        assert_eq!((anon[0].kind, anon_count), (RowKind::Fail, 0));
        let report = note(
            Report {
                lines: vec!["2 passed".to_owned()],
                code: crate::exit::ExitCode::Success,
            },
            count,
        );
        assert!(
            report.lines[0]
                .ends_with("not green: 1 THEIRS rows (failures on paths other sessions lease)")
        );
    }
}
