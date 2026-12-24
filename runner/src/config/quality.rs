//! Reads `harness/quality.toml`, the machine copy of the quality-measures rows.

use std::collections::BTreeSet;

use serde::Deserialize;
use toml::Spanned;

mod mode;
pub use mode::Mode;

mod direction;
pub use direction::Direction;

mod quality_row;
pub use quality_row::QualityRow;

mod quality_file;
pub use quality_file::QualityFile;

/// Where a measure stands on the path of HAR-07.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// A finding fails the step.
    Gate,
    /// Findings print but never fail the run.
    Report,
    /// The number is recorded on real code, as the start point of a ratchet.
    Baseline,
    /// The number may only move in the good direction.
    Ratchet,
    /// Named, not built yet.
    Planned,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    version: Spanned<u32>,
    #[serde(default)]
    row: Vec<RawRow>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRow {
    qm: Spanned<String>,
    step: String,
    tier: String,
    mode: Mode,
    stage: Stage,
    threshold: String,
    direction: Direction,
    tool: String,
}

/// True for `QM-<digits>`, with an optional `.<part>` of lower-case letters and digits.
#[must_use]
pub fn is_measure_id(id: &str) -> bool {
    is_qm_id(id)
}

/// True for `QM-<digits>`, with an optional `.<part>` of lower-case letters and digits.
fn is_qm_id(id: &str) -> bool {
    let Some(rest) = id.strip_prefix("QM-") else {
        return false;
    };
    let (number, part) = rest.split_once('.').unwrap_or((rest, "a"));
    !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit())
        && !part.is_empty()
        && part
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn check_rows(text: &str, raw: RawFile) -> Result<Vec<QualityRow>, (Option<u32>, String)> {
    if *raw.version.get_ref() != 1 {
        let line = super::line_at(text, raw.version.span().start);
        return Err((line, "`version` must be 1".to_owned()));
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for row in raw.row {
        let line = super::line_at(text, row.qm.span().start);
        let qm = row.qm.into_inner();
        if !is_qm_id(&qm) {
            return Err((line, format!("`{qm}` is not a QM ID; write it as QM-01")));
        }
        if !seen.insert((qm.clone(), row.step.clone())) {
            return Err((
                line,
                format!("`{qm}` appears twice for step `{}`; keep one row", row.step),
            ));
        }
        rows.push(QualityRow {
            qm,
            step: row.step,
            tier: row.tier,
            mode: row.mode,
            stage: row.stage,
            threshold: row.threshold,
            direction: row.direction,
            tool: row.tool,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::exit::HarnessError;

    const ROW: &str = "version = 1\n[[row]]\nqm = \"QM-01\"\nstep = \"fmt\"\ntier = \"fast\"\n\
                       mode = \"gate\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"rustfmt\"\n";

    #[test]
    fn stricter_copy_keeps_every_gate() {
        let row = |qm: &str, stage: &str| {
            format!(
                "[[row]]\nqm = \"{qm}\"\nstep = \"fmt\"\ntier = \"fast\"\nmode = \"gate\"\n\
                 stage = \"{stage}\"\nthreshold = \"0\"\ndirection = \"down\"\ntool = \"rustfmt\"\n"
            )
        };
        let default = QualityFile::from_toml(&format!(
            "version = 1\n{}{}{}",
            row("QM-01", "gate"),
            row("QM-02", "report"),
            row("QM-03", "gate")
        ))
        .unwrap();
        let branch = QualityFile::from_toml(&format!(
            "version = 1\n{}{}{}",
            row("QM-01", "report"),
            row("QM-02", "gate"),
            row("QM-04", "report")
        ))
        .unwrap();
        let merged = QualityFile::stricter(&default, &branch);
        let stages: Vec<(&str, Stage)> = merged
            .rows
            .iter()
            .map(|merged_row| (merged_row.qm.as_str(), merged_row.stage))
            .collect();
        assert_eq!(
            stages,
            [
                ("QM-01", Stage::Gate),
                ("QM-02", Stage::Gate),
                ("QM-03", Stage::Gate),
                ("QM-04", Stage::Report)
            ]
        );
    }

    #[test]
    fn loads_qm_01() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/roundtrip");
        let file = QualityFile::load(&root).unwrap();
        let row = file.rows.iter().find(|row| row.qm == "QM-01").unwrap();
        assert_eq!(row.step, "fmt");
        assert_eq!(row.tier, "fast");
        assert_eq!(row.mode, Mode::Gate);
        assert_eq!(row.stage, Stage::Gate);
        assert_eq!(row.threshold, "0");
        assert_eq!(row.direction, Direction::Down);
        assert_eq!(row.tool, "rustfmt");
    }

    #[test]
    fn rejects_unknown_stage() {
        let text = format!("{ROW}stage = \"someday\"\n");
        match QualityFile::from_toml(&text) {
            Err(HarnessError::Config { line, message, .. }) => {
                assert_eq!(line, Some(10));
                assert!(message.contains("someday"), "{message}");
            }
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn reads_every_stage() {
        for (text, stage) in [
            ("gate", Stage::Gate),
            ("report", Stage::Report),
            ("baseline", Stage::Baseline),
            ("ratchet", Stage::Ratchet),
            ("planned", Stage::Planned),
        ] {
            let file = QualityFile::from_toml(&format!("{ROW}stage = \"{text}\"\n")).unwrap();
            assert_eq!(file.rows[0].stage, stage);
        }
    }

    #[test]
    fn rejects_a_bad_qm_id() {
        let text = format!("{ROW}stage = \"gate\"\n").replace("QM-01", "QM01");
        assert!(matches!(
            QualityFile::from_toml(&text),
            Err(HarnessError::Config { ref message, .. }) if message.contains("is not a QM ID")
        ));
    }

    /// Its findings would never fail a run, and nothing would show that.
    #[test]
    fn a_measure_that_gates_needs_a_step_that_can_fail() {
        let gates = |extra: &str| {
            let step = "[[fast]]\nid = \"fmt\"\nprogram = \"x\"\nparser = \"exit-code\"\n\
                        measure = \"QM-01\"\ntimeout_s = 30\n";
            let head = "version = 1\n[repo]\ndefault_branch = \"main\"\n";
            crate::config::gates::GatesFile::from_toml(&format!("{head}{step}{extra}")).unwrap()
        };
        let row =
            |stage: &str| QualityFile::from_toml(&format!("{ROW}stage = \"{stage}\"\n")).unwrap();
        row("gate").check_report_steps(&gates("")).unwrap();
        let report = gates("report_only = true\n");
        row("report").check_report_steps(&report).unwrap();
        assert!(matches!(
            row("gate").check_report_steps(&report),
            Err(HarnessError::Config { ref message, .. }) if message.contains("`report_only = true`")
        ));
    }

    #[test]
    fn rejects_a_repeated_row() {
        let row = ROW.trim_start_matches("version = 1\n");
        let text = format!("{ROW}stage = \"gate\"\n{row}stage = \"gate\"\n");
        assert!(matches!(
            QualityFile::from_toml(&text),
            Err(HarnessError::Config { ref message, .. }) if message.contains("appears twice")
        ));
    }
}
