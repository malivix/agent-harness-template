//! Read selected public fields from one complete Lighthouse result.
use super::{BTreeMap, Deserialize, PageResult, Reason, Recording};
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Report {
    lighthouse_version: String,
    categories: Categories,
    audits: BTreeMap<String, serde_json::Value>,
    runtime_error: Option<serde_json::Value>,
}
#[derive(Deserialize)]
struct Categories {
    performance: Performance,
}
#[derive(Deserialize)]
struct Performance {
    score: f64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Audit {
    id: String,
    score_display_mode: String,
    numeric_unit: String,
    numeric_value: f64,
    score: f64,
}

const AUDITS: [(&str, &str); 5] = [
    ("total-blocking-time", "TBT ms"),
    ("first-contentful-paint", "FCP ms"),
    ("speed-index", "SI ms"),
    ("largest-contentful-paint", "LCP ms"),
    ("cumulative-layout-shift", "CLS"),
];

impl Report {
    fn readings(&self, head: &Self) -> Result<[f64; 6], Reason> {
        let version = &self.lighthouse_version;
        if self.runtime_error.is_some()
            || version != &head.lighthouse_version
            || version.len() > 40
            || version.split('.').count() != 3
            || version
                .split('.')
                .any(|p| p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err(Reason::UnclearLink);
        }
        let mut values = [0.0; 6];
        let score = self.categories.performance.score;
        if !(0.0..=1.0).contains(&score) {
            return Err(Reason::ReportCut);
        }
        for (i, (id, name)) in AUDITS.iter().enumerate() {
            let raw = self.audits.get(*id).ok_or(Reason::ReportCut)?;
            let audit = Audit::deserialize(raw).map_err(|_error| Reason::UnknownForm)?;
            let unit = if *name == "CLS" {
                "unitless"
            } else {
                "millisecond"
            };
            if audit.id != *id
                || audit.score_display_mode != "numeric"
                || audit.numeric_unit != unit
                || !(0.0..=1.0).contains(&audit.score)
                || !(0.0..=f64::from(u32::MAX)).contains(&audit.numeric_value)
            {
                return Err(Reason::ReportCut);
            }
            values[i] = audit.numeric_value;
        }
        values[5] = (score * 100.0).round();
        Ok(values)
    }
}
impl Recording for Report {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let current = self.readings(self)?;
        let old = bases
            .iter()
            .map(|b| b.readings(self))
            .collect::<Result<Vec<_>, _>>()?;
        let names = AUDITS
            .map(|(_, key)| key)
            .into_iter()
            .chain(["performance"]);
        Ok(names
            .enumerate()
            .map(|(i, name)| PageResult {
                label: format!("{} {name}", self.lighthouse_version),
                now: current[i],
                earlier: old.iter().map(|v| v[i]).collect(),
                note: "One Lighthouse load. Scores vary between runs. Check each audit separately."
                    .into(),
            })
            .collect())
    }
}
