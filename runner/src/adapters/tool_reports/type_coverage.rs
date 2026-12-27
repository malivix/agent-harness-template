//! Reads how much of the code has a known type: the JSON of `type-coverage` for TypeScript and of
//! `pyright --verifytypes` for Python.

use serde_json::Value;

use super::{Fact, Seen};
use crate::engine::answer::Reason;

pub(super) fn read(text: &str) -> Result<Seen, Reason> {
    let report: Value = serde_json::from_str(text).map_err(|error| {
        if error.is_eof() {
            Reason::ReportCut
        } else {
            Reason::UnknownForm
        }
    })?;
    let number = |at: &str| report.pointer(at).and_then(Value::as_u64);
    let (known, all) = if let Some(known) = number("/correctCount") {
        (Some(known), number("/totalCount"))
    } else {
        let part = |kind: &str| number(&format!("/typeCompleteness/exportedSymbolCounts/{kind}"));
        let known = part("withKnownType");
        let rest = part("withAmbiguousType").zip(part("withUnknownType"));
        let all = known
            .zip(rest)
            .map(|(known, (first, second))| known.saturating_add(first).saturating_add(second));
        (known, all)
    };
    let (known, all) = known.zip(all).ok_or(Reason::UnknownForm)?;
    let fact = |unit, value: u64| {
        let value = u32::try_from(value).map_err(|_error| Reason::TooLarge)?;
        Ok(Fact {
            unit: Some(unit),
            value: f64::from(value),
            ..Fact::default()
        })
    };
    Ok(Seen {
        facts: vec![fact("known", known)?, fact("all", all)?],
        ..Seen::default()
    })
}
