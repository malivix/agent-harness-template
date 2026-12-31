//! Read an existing publication. Only the issuer knows what a record number represents.
mod vector;
use super::{EvidenceFact, Reason, Request, fetch::Object, project_root};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const BAD: Reason = Reason::UnknownForm;
const LABEL: &str = "publication";
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Export {
    format: u32,
    complete: bool,
    producer: String,
    row: String,
    date: String,
    sides: Vec<Object<Side>>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Side {
    revision: String,
    records: Vec<Object<Reading>>,
}
// Decode decimals in their typed fields, before choosing the layout.
// Buffering untagged alternatives loses serde_json's precise numbers.
fn supplied<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    record: u32,
    #[serde(default, deserialize_with = "supplied")]
    kind: Option<String>,
    #[serde(default, deserialize_with = "supplied")]
    version: Option<String>,
    #[serde(default, deserialize_with = "supplied")]
    vector: Option<String>,
    #[serde(default, deserialize_with = "supplied")]
    score: Option<serde_json::Number>,
    #[serde(default, deserialize_with = "supplied")]
    model: Option<String>,
    #[serde(default, deserialize_with = "supplied")]
    probability: Option<serde_json::Number>,
    #[serde(default, deserialize_with = "supplied")]
    percentile: Option<serde_json::Number>,
}
// Limit resolution before rounding. In these ranges adjacent supported
// decimal values remain distinct when carried by the runner as f64.
fn decimal(raw: &serde_json::Number, places: i32) -> Result<f64, &'static str> {
    const INVALID: &str = "unsupported decimal";
    let text = raw.as_str();
    if text.starts_with('-') || text.len() > 64 {
        return Err(INVALID);
    }
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let power = exponent.parse::<i16>().map_err(|_parse| INVALID)?;
    let fraction = mantissa.split_once('.').map_or(0, |(_, tail)| tail.len());
    let trailing = mantissa
        .bytes()
        .rev()
        .filter(|&b| b != b'.')
        .take_while(|&b| b == b'0')
        .count();
    let scale = i32::try_from(fraction).map_err(|_size| INVALID)?
        - i32::from(power)
        - i32::try_from(trailing).map_err(|_size| INVALID)?;
    if scale > places || !(-64..=64).contains(&power) {
        return Err(INVALID);
    }
    raw.as_f64().ok_or(INVALID)
}
impl TryFrom<Fields> for Reading {
    type Error = &'static str;
    fn try_from(fields: Fields) -> Result<Self, Self::Error> {
        let Fields {
            record,
            kind,
            version,
            vector,
            score,
            model,
            probability,
            percentile,
        } = fields;
        match (kind, version, vector, score, model, probability, percentile) {
            (Some(kind), Some(version), Some(vector), Some(score), None, None, None) => {
                Ok(Self::Severity {
                    record,
                    kind,
                    version,
                    vector,
                    score: decimal(&score, 1)?,
                })
            }
            (None, None, None, None, Some(model), Some(probability), Some(percentile)) => {
                Ok(Self::Probability {
                    record,
                    model,
                    probability: decimal(&probability, 12)?,
                    percentile: decimal(&percentile, 12)?,
                })
            }
            _ => Err("incomplete or mixed publication record"),
        }
    }
}
#[derive(Deserialize, Serialize)]
#[serde(untagged, try_from = "Fields")]
pub(crate) enum Reading {
    Severity {
        record: u32,
        kind: String,
        version: String,
        vector: String,
        score: f64,
    },
    Probability {
        record: u32,
        model: String,
        probability: f64,
        percentile: f64,
    },
}
type Scale = (String, String);
#[derive(Default)]
pub(crate) struct Scores {
    pub(crate) highest: BTreeMap<Scale, f64>,
    pub(crate) records: BTreeSet<u32>,
}
pub(crate) struct Publication {
    pub(crate) date: String,
    pub(crate) entries: Vec<Reading>,
    pub(crate) sets: Vec<Scores>,
}

fn model_name(name: &str) -> bool {
    let Some(numbers) = name.strip_prefix('v') else {
        return false;
    };
    name.len() <= 32
        && (2..=3).contains(&numbers.split('.').count())
        && numbers
            .split('.')
            .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
}

impl Side {
    fn check(&self, row: &str) -> Result<Scores, Reason> {
        let mut scores = Scores::default();
        let mut seen = BTreeSet::new();
        let mut model = None;
        for Object(entry) in &self.records {
            match entry {
                Reading::Severity {
                    record,
                    kind,
                    version,
                    vector,
                    score,
                } if row == "cvss" => {
                    if *record == 0
                        || !seen.insert((*record, version, kind))
                        || !(0.0..=10.0).contains(score)
                        || (score * 10.).fract() != 0.0
                        || !vector::valid(version, kind, vector)
                    {
                        return Err(BAD);
                    }
                    let key = (version.clone(), kind.clone());
                    let value = scores.highest.entry(key).or_insert(*score);
                    *value = value.max(*score);
                }
                Reading::Probability {
                    record,
                    model: version,
                    probability,
                    percentile,
                } if row == "epss" => {
                    if *record == 0
                        || !scores.records.insert(*record)
                        || !(0.0..=1.0).contains(probability)
                        || !(0.0..=1.0).contains(percentile)
                        || !model_name(version)
                        || model.replace(version).is_some_and(|last| last != version)
                    {
                        return Err(BAD);
                    }
                }
                Reading::Severity { .. } | Reading::Probability { .. } => return Err(BAD),
            }
        }
        Ok(scores)
    }
}
type Live<'a> = (&'a str, &'a [String], &'a str);
impl Export {
    fn check(&self, row: &str, live: Option<Live<'_>>) -> Result<Vec<Scores>, Reason> {
        super::check_export(
            (self.format, self.complete, &self.date),
            live.map(|(_, _, date)| date),
        )?;
        if self.producer != "maintenance/1" || self.row != row || !matches!(row, "epss" | "cvss") {
            return Err(BAD);
        }
        let Some((Object(current), bases)) = self.sides.split_first() else {
            return Err(Reason::PartUnread);
        };
        if !(1..=4).contains(&bases.len()) {
            return Err(Reason::NoBaseReport);
        }
        let ids = bases.iter().map(|Object(s)| s.revision.as_str());
        if let Some((head, parents, _)) = live {
            if current.revision != head
                || head.is_empty()
                || ids.clone().ne(parents.iter().map(String::as_str))
            {
                return Err(Reason::OtherTree);
            }
        } else if current.revision != "head" || bases.len() != 1 || bases[0].0.revision != "base" {
            return Err(BAD);
        }
        let mut seen = BTreeSet::from([current.revision.as_str()]);
        if ids.clone().any(|id| id.is_empty() || !seen.insert(id)) {
            return Err(BAD);
        }
        if self
            .sides
            .iter()
            .any(|Object(side)| side.records.len() > 8192)
        {
            return Err(Reason::TooLarge);
        }
        self.sides
            .iter()
            .map(|Object(side)| side.check(row))
            .collect()
    }
    fn count(&self) -> Result<f64, Reason> {
        u32::try_from(self.sides[0].0.records.len())
            .map(f64::from)
            .map_err(|_size| Reason::TooLarge)
    }
    fn fact(&self, item: &str) -> Result<EvidenceFact, Reason> {
        Ok(EvidenceFact {
            row: self.row.clone(),
            name: Some(LABEL.into()),
            item: item.into(),
            value: self.count()?,
            unit: Some("records".into()),
            text: Some(serde_json::to_string(self).map_err(|_json| BAD)?),
            line: None,
            path: None,
            base: None,
            tries: None,
        })
    }
}
impl Publication {
    pub(crate) fn read(
        fact: &EvidenceFact,
        row: &str,
        live: Option<Live<'_>>,
    ) -> Result<Self, Reason> {
        let report: Export = super::json_record(fact, "records")?;
        let sets = report.check(row, live)?;
        if fact.value.to_bits() != report.count()?.to_bits() {
            return Err(BAD);
        }
        let Object(side) = report.sides.into_iter().next().ok_or(BAD)?;
        let entries = side.records.into_iter().map(|Object(data)| data).collect();
        Ok(Self {
            date: report.date,
            sets,
            entries,
        })
    }
}
fn read(
    folder: &Path,
    row: &str,
    item: &str,
    live: Option<Live<'_>>,
) -> Result<EvidenceFact, Reason> {
    if !matches!(row, "cvss" | "epss") {
        return Err(BAD);
    }
    let Object(report): Object<Export> = super::super::builds::published(folder, row)?;
    report.check(row, live)?;
    report.fact(item)
}
pub(super) fn example(root: &Path, row: &str, item: &str) -> Result<EvidenceFact, Reason> {
    read(&root.join("example"), row, item, None)
}
pub(super) fn load(
    req: &Request,
    row: &str,
    item: &str,
    today: &str,
) -> Result<EvidenceFact, Reason> {
    if item != LABEL {
        return Err(BAD);
    }
    let root = project_root(req);
    if req.tree.is_empty() && root == Path::new(&req.folder) {
        return example(root, row, item);
    }
    let (head, folder) = super::super::builds::checkout(root, None)?;
    read(&folder, row, item, Some((&head, &req.bases, today)))
}

#[cfg(test)]
mod tests {
    use super::{Export, Object, Reason};
    use serde_json::json;
    #[test]
    fn the_day_and_every_requested_base_must_match() {
        let Object(report): Object<Export> = serde_json::from_value(json!({
            "format":1, "complete":true, "producer":"maintenance/1",
            "row":"epss","date":"2026-03-01",
            "sides":[{"revision":"current","records":[]},
                     {"revision":"first","records":[]},
                     {"revision":"second","records":[]}]
        }))
        .unwrap();
        let bases = ["first".into(), "second".into()];
        let day = "2026-03-01";
        let live = |parents, date| {
            report
                .check("epss", Some(("current", parents, date)))
                .map(|sets| sets.len())
        };
        assert_eq!(live(&bases, day), Ok(3));
        assert_eq!(live(&bases[..1], day), Err(Reason::OtherTree));
        assert_eq!(live(&bases, "2026-03-02"), Err(Reason::ListTooOld));
        assert_eq!(live(&bases, "2026-02-28"), Err(Reason::ListTooOld));
    }
}
