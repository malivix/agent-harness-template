//! Separate allocation events from the peak resident size of a child process.
use super::{EvidenceFact, Reason, records};
use crate::engine::answer::Amount;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report<T> {
    format: u32,
    name: String,
    language: String,
    path: String,
    line: u32,
    limit_bytes: Option<u64>,
    head: T,
    bases: Vec<T>,
}

impl<T> Report<T> {
    fn validate(&self) -> Result<(), Reason> {
        if self.format != 1
            || self.line == 0
            || !records::source(&self.path, &self.name, &self.language)
        {
            return Err(Reason::UnknownForm);
        }
        Ok(())
    }

    fn result(
        &self,
        row: &str,
        item: &str,
        pair: (f64, f64),
        reading: (&str, String),
    ) -> Vec<EvidenceFact> {
        vec![EvidenceFact {
            row: row.into(),
            item: item.into(),
            path: Some(self.path.clone()),
            line: Some(self.line),
            name: Some(self.name.clone()),
            value: pair.0,
            base: Some(pair.1),
            unit: Some(reading.0.into()),
            tries: None,
            text: Some(reading.1),
        }]
    }
}

fn completed(revision: &str, recorded: &str, values: &[(u32, u64)]) -> Result<[u64; 3], Reason> {
    if revision.is_empty() || recorded != revision {
        return Err(Reason::OtherTree);
    }
    match values {
        [(1, first), (2, second), (3, third)] => Ok([*first, *second, *third]),
        _ => Err(Reason::ReportCut),
    }
}

fn number(n: u64) -> Result<f64, Reason> {
    if n >= 9_000_000_000_000_000 {
        return Err(Reason::TooLarge);
    }
    Amount::Count(n).as_number().ok_or(Reason::TooLarge)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Windows {
    revision: String,
    workload: String,
    settings: String,
    tool: String,
    scope: String,
    unit: String,
    complete: bool,
    warm: bool,
    operations: u32,
    samples: Vec<(u32, u64)>,
}

impl Windows {
    fn rate(&self, revision: &str, language: &str) -> Result<f64, Reason> {
        if !self.complete || !self.warm || self.operations == 0 {
            return Err(Reason::ReportCut);
        }
        let samples = completed(revision, &self.revision, &self.samples)?;
        if !samples.iter().all(|n| *n == samples[0]) {
            return Err(Reason::VariableWork);
        }
        let count = number(samples[0])?;
        match (
            language,
            self.tool.as_str(),
            self.scope.as_str(),
            self.unit.as_str(),
        ) {
            ("go", "benchmem", "benchmark", "allocs_per_op") => Ok(count),
            ("rust", "allocation_counter", "thread", "events")
            | ("python", "memray", "payload", "events") => Ok(count / f64::from(self.operations)),
            _ => Err(Reason::UnknownForm),
        }
    }
}

pub(super) fn allocations(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let d: Report<Windows> = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    d.validate()?;
    let head = &d.head;
    let (base, old) = records::comparison(bases, &d.bases)?;
    if d.limit_bytes.is_some()
        || !records::label(&head.workload)
        || !records::label(&head.settings)
        || head.workload != old.workload
        || head.settings != old.settings
        || head.operations != old.operations
    {
        return Err(Reason::UnknownForm);
    }
    let now = head.rate(tree, &d.language)?;
    let prior = old.rate(base, &d.language)?;
    let scope = match d.language.as_str() {
        "go" => "Go benchmark at its printed precision",
        "python" => "declared Python buffer site",
        _ => "measured Rust thread",
    };
    let n = head.operations;
    let unit = if n == 1 { "operation" } else { "operations" };
    let note = format!("Allocations per operation for the {scope} over {n} {unit} after warm-up");
    Ok(d.result(
        "allocations-per-operation",
        item,
        (now, prior),
        ("rate", note),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Process {
    revision: String,
    workload: String,
    settings: String,
    platform: String,
    host: String,
    unit: String,
    scope: String,
    complete: bool,
    isolated_launcher: bool,
    peaks: Vec<(u32, u64)>,
}

impl Process {
    fn bytes(&self, revision: &str) -> Result<[u64; 3], Reason> {
        if !self.complete || !self.isolated_launcher || self.scope != "child" {
            return Err(Reason::ReportCut);
        }
        let factor = match (self.platform.as_str(), self.unit.as_str()) {
            ("linux", "KiB") => 1024,
            ("macos", "bytes") => 1,
            _ => return Err(Reason::UnknownForm),
        };
        let mut peaks = completed(revision, &self.revision, &self.peaks)?;
        for peak in &mut peaks {
            if *peak == 0 {
                return Err(Reason::Undefined);
            }
            *peak = peak.checked_mul(factor).ok_or(Reason::TooLarge)?;
            number(*peak)?;
        }
        peaks.sort_unstable();
        Ok(peaks)
    }
}

pub(super) fn memory(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let d: Report<Process> = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    d.validate()?;
    let head = &d.head;
    let (base, old) = records::comparison(bases, &d.bases)?;
    if ![&head.workload, &head.host, &head.settings]
        .iter()
        .all(|key| records::label(key))
        || head.workload != old.workload
        || head.settings != old.settings
        || head.platform != old.platform
        || head.host != old.host
    {
        return Err(Reason::UnknownForm);
    }
    let [low, now, high] = head.bytes(tree)?;
    let [start, prior, end] = old.bytes(base)?;
    let (unit, basis) = match d.limit_bytes {
        Some(0) => return Err(Reason::Undefined),
        Some(limit) if now > limit => (
            "over_budget",
            format!("The median exceeds the declared limit of {limit} bytes"),
        ),
        Some(limit) => (
            "within_budget",
            format!("The median is within the declared limit of {limit} bytes"),
        ),
        None if now > prior && low <= end => (
            "bytes",
            "The ranges overlap, so the increase is uncertain".into(),
        ),
        None => (
            if low > end { "over" } else { "bytes" },
            "Compare the three peaks on each side".into(),
        ),
    };
    let note = format!(
        "Median child peak in bytes including startup. Ranges were {start} to {end} and {low} to {high}. {basis}"
    );
    Ok(d.result(
        "peak-memory",
        item,
        (number(now)?, number(prior)?),
        (unit, note),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allocation_note_uses_the_actual_operation_count() {
        for (n, phrase) in [(1, "1 operation after"), (2, "2 operations after")] {
            let run = |rev: &str| {
                serde_json::json!({
                    "revision":rev,"workload":"sort","settings":"fixed","tool":"allocation_counter",
                    "scope":"thread","unit":"events","complete":true,"warm":true,
                    "operations":n,"samples":[[1,8],[2,8],[3,8]]
                })
            };
            let data = serde_json::json!({"format":1,"language":"rust","name":"read",
                "path":"src/lib.rs","line":3,"head":run("tip"),"bases":[run("old")]});
            let facts = allocations(&data.to_string(), "run", "tip", &["old".into()]).unwrap();
            let note = facts[0].text.as_deref().unwrap();
            assert!(note.contains(phrase), "{note}");
        }
    }

    #[test]
    fn a_smaller_peak_can_still_exceed_the_budget() {
        let run = |revision: &str, n: u64| {
            serde_json::json!({"revision":revision,"workload":"batch",
            "settings":"fixed","platform":"macos","host":"lab","scope":"child","unit":"bytes",
            "complete":true,"isolated_launcher":true,"peaks":[[1,n],[2,n],[3,n]]})
        };
        let data = serde_json::json!({"format":1,"language":"go","name":"read","path":"batch.go",
            "line":3,"limit_bytes":100_000,"head":run("tip",100_001),"bases":[run("old",100_002)]});
        let facts = memory(&data.to_string(), "run", "tip", &["old".into()]).unwrap();
        assert_eq!(facts[0].unit.as_deref(), Some("over_budget"));
        assert_eq!(facts[0].base, Some(100_002.0));
    }

    #[test]
    fn host_units_and_order_are_part_of_the_reading() {
        let mut run:Process=serde_json::from_str(r#"{"revision":"tip","workload":"batch","settings":"fixed","platform":"linux","host":"lab","scope":"child","unit":"KiB","complete":true,"isolated_launcher":true,"peaks":[[1,2],[2,1],[3,3]]}"#).unwrap();
        assert_eq!(run.bytes("tip"), Ok([1024, 2048, 3072]));
        run.peaks[0].1 = u64::MAX;
        assert_eq!(run.bytes("tip"), Err(Reason::TooLarge));
        run.peaks[0] = (2, 1);
        assert_eq!(run.bytes("tip"), Err(Reason::ReportCut));
        run.platform = "macos".into();
        assert_eq!(run.bytes("tip"), Err(Reason::UnknownForm));
    }
}
