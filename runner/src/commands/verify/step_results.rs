//! Optional status line for the final CI pass.

use std::fmt::Write as _;

use super::{Level, Options, Row, RowKind, Rows, is_core_report, step_time};
use crate::exit::ExitCode;

/// Omit the whole display if the rows do not fit. Keep the complete gate record.
const DISPLAY_BYTES: usize = 4096;

/// Capture the typed outcomes before the branch turns its core rows into reports.
/// A job can supply arbitrary findings. Never include a detail line or a unit name.
pub(super) fn collect(options: &Options, rows: &[Row]) -> Option<String> {
    if !options.ci
        || options.level != Level::Top
        || options.staged
        || options.rows != Rows::Gate
        || options.partial()
        || options
            .base_result
            .is_some_and(|code| code != ExitCode::Success)
        || rows.is_empty()
    {
        return None;
    }
    let has_counts = rows.iter().any(|row| row.kind == RowKind::Report);
    let mut line = String::from(if has_counts {
        "Step results v2"
    } else {
        "Step results v1"
    });
    for (index, row) in rows.iter().enumerate() {
        let name = row.id.split('@').next()?;
        if !crate::config::gates::is_kebab(name) {
            return None;
        }
        let label = step_time::step_label(&row.id, index + 1);
        line.push(' ');
        if row.kind == RowKind::Report {
            write!(line, "REPORT:{}={label}", row.report_findings?).ok()?;
        } else {
            if is_core_report(row, &options.core_reports) {
                line.push_str("REPORT-");
            }
            write!(line, "{}={label}", row.kind.label()).ok()?;
        }
        if line.len() > DISPLAY_BYTES {
            return None;
        }
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::verify::{RowKind, parse_options};
    use crate::exit::ExitCode;

    fn parse_gate_options(flags: &[&str]) -> Options {
        let arguments = flags
            .iter()
            .map(|flag| (*flag).to_owned())
            .collect::<Vec<_>>();
        parse_options(&arguments).unwrap()
    }

    fn make_row(id: &str, kind: RowKind) -> Row {
        Row {
            report_findings: None,
            did_not_finish: false,
            id: id.to_owned(),
            kind,
            lines: vec!["private detail".to_owned()],
        }
    }

    #[test]
    fn step_results_keep_status_and_hide_unit_names_and_details() {
        let mut options = parse_gate_options(&["full", "--ci"]);
        options.core_reports = vec!["check".to_owned(), "lint".to_owned()];
        let rows = [
            make_row("check", RowKind::GateDiff),
            make_row("check", RowKind::Fail),
            make_row("lint", RowKind::Unknown),
            Row {
                report_findings: Some(4),
                ..make_row("read@private", RowKind::Report)
            },
            make_row(&"x".repeat(33), RowKind::Skip),
        ];
        assert_eq!(
            collect(&options, &rows).as_deref(),
            Some(
                "Step results v2 GATE-DIFF=check REPORT-FAIL=check REPORT-UNKNOWN=lint REPORT:4=read@#4 SKIP=#5"
            )
        );
    }

    #[test]
    fn step_results_omit_partial_overlong_and_invalid_rows() {
        let options = parse_gate_options(&["fast", "--ci"]);
        let mut rows: Vec<_> = (0..100)
            .map(|index| make_row(&format!("run-{index}"), RowKind::Pass))
            .collect();
        assert!(collect(&options, &rows).unwrap().ends_with(" PASS=run-99"));
        rows.extend((100..500).map(|index| make_row(&format!("run-{index}"), RowKind::Pass)));
        assert_eq!(collect(&options, &rows), None);
        assert_eq!(
            collect(&options, &[make_row("x\nprivate", RowKind::Pass)]),
            None
        );
        assert_eq!(
            collect(&options, &[make_row("check", RowKind::Report)]),
            None
        );
        assert_eq!(collect(&options, &[]), None);
    }

    #[test]
    fn step_results_only_describe_a_whole_top_level_ci_gate() {
        let rows = [make_row("check", RowKind::Pass)];
        let mut options = parse_gate_options(&["fast", "--ci"]);
        assert_eq!(
            collect(&options, &rows).as_deref(),
            Some("Step results v1 PASS=check")
        );
        options.base_result = Some(ExitCode::Failed);
        assert_eq!(collect(&options, &rows), None);
        for flags in [
            &["fast"][..],
            &["fast", "--ci", "--from-base"],
            &["fast", "--ci", "--staged"],
            &["fast", "--ci", "--report-only"],
            &["fast", "--ci", "--step", "check"],
        ] {
            assert_eq!(
                collect(&parse_gate_options(flags), &rows),
                None,
                "{flags:?}"
            );
        }
    }
}
