//! The record every gate step reports.

use serde::{Deserialize, Serialize};

mod finding;
pub use finding::Finding;

mod step_record;
pub use step_record::StepRecord;

/// The end state of one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    /// The step ran and holds no failing finding.
    Ok,
    /// The step ran and holds a failing finding, or it could not finish.
    Fail,
    /// The step examined nothing, or its output did not parse (HAR-09).
    Unknown,
    /// A skip rule decided before the run that the step had no inputs.
    Skipped,
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn record() -> StepRecord {
        StepRecord {
            step: "layers".to_owned(),
            examined: 28,
            expected: Some(29),
            unread: vec![PathBuf::from("crates/broken/Cargo.toml")],
            state: StepState::Fail,
            findings: vec![Finding {
                promoted_warning: false,
                test_id: None,
                columns: None,
                qm: "QM-31".to_owned(),
                path: Some(PathBuf::from("crates/acme-api/Cargo.toml")),
                line: Some(12),
                value: Some("adapters".to_owned()),
                limit: Some("core".to_owned()),
                message: "acme-api depends on a higher layer".to_owned(),
                fix: "move the dependency down a layer".to_owned(),
            }],
        }
    }

    #[test]
    fn step_record_round_trips_through_json() {
        let json = record().to_json().unwrap();
        assert_eq!(StepRecord::from_json(&json).unwrap(), record());
    }

    #[test]
    fn step_record_uses_index_field_names() {
        let value: serde_json::Value = serde_json::from_str(&record().to_json().unwrap()).unwrap();
        let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "examined", "expected", "findings", "state", "step", "unread"
            ]
        );
        assert_eq!(value["state"], "fail");
        let finding = value["findings"][0].as_object().unwrap();
        let mut finding_keys: Vec<&String> = finding.keys().collect();
        finding_keys.sort();
        assert_eq!(
            finding_keys,
            ["fix", "limit", "line", "message", "path", "qm", "value"]
        );
    }

    #[test]
    fn a_record_of_an_older_run_says_nothing_about_what_was_left_out() {
        let text = r#"{"step":"fmt","examined":1,"state":"ok","findings":[]}"#;
        let old = StepRecord::from_json(text).unwrap();
        assert_eq!((old.expected, old.unread.len()), (None, 0));
        let json: serde_json::Value = serde_json::from_str(&old.to_json().unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
    }

    #[test]
    fn step_states_are_lowercase() {
        for (state, text) in [
            (StepState::Ok, "\"ok\""),
            (StepState::Fail, "\"fail\""),
            (StepState::Unknown, "\"unknown\""),
            (StepState::Skipped, "\"skipped\""),
        ] {
            assert_eq!(serde_json::to_string(&state).unwrap(), text);
        }
    }
}
