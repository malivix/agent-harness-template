//! Current, owner-supplied publication and source decisions. No implicit approval on omission.
use super::{EvidenceFact, Reason, versions::day};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
const BAD: Reason = Reason::UnknownForm;
pub(super) const ROW: &str = "new-dependency-admission";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    format: u32,
    complete: bool,
    date: String,
    records: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    package: String,
    source: Source,
    state: State,
    published: Option<String>,
    exception: Option<Exception>,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Source {
    Registry,
    Implicit,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum State {
    Available,
    Withdrawn,
    Absent,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exception {
    id: String,
    owner: String,
    reason: String,
    until: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Admission {
    pub(crate) date: String,
    package: String,
    source: Source,
    published: Option<String>,
    state: State,
    #[serde(default)]
    waived: bool,
}

pub(super) struct Decisions(BTreeMap<String, Admission>);
impl Decisions {
    pub(super) fn open(root: &Path, today: Option<&str>) -> Result<Self, Reason> {
        let bytes = super::local_export(root, today, "admission.json")?;
        let list: Export = serde_json::from_slice(&bytes).map_err(|_error| BAD)?;
        if list.format != 1 {
            return Err(BAD);
        }
        if !list.complete {
            return Err(Reason::PartUnread);
        }
        day(&list.date)?;
        if today.is_some_and(|date| date != list.date) {
            return Err(Reason::ListTooOld);
        }
        let mut found = BTreeMap::new();
        for record in list.records {
            let waived = if let Some(e) = record.exception {
                if [&e.id, &e.owner, &e.reason]
                    .iter()
                    .any(|s| s.trim().is_empty())
                {
                    return Err(BAD);
                }
                day(&e.until)? >= day(&list.date)?
            } else {
                false
            };
            let own = Admission {
                date: list.date.clone(),
                package: record.package.clone(),
                source: record.source,
                state: record.state,
                published: record.published,
                waived,
            };
            own.age()?;
            if found.insert(record.package, own).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(Self(found))
    }
    pub(super) fn lookup(&self, item: &str, key: &str) -> Result<EvidenceFact, Reason> {
        let own = self.0.get(key).ok_or(Reason::ItemLeftOut)?;
        Ok(EvidenceFact {
            row: ROW.into(),
            item: item.into(),
            name: Some(key.into()),
            unit: Some("days".into()),
            value: f64::from(own.age()?),
            text: Some(serde_json::to_string(own).map_err(|_error| BAD)?),
            base: None,
            path: None,
            line: None,
            tries: None,
        })
    }
}
impl Admission {
    fn age(&self) -> Result<i32, Reason> {
        let today = day(&self.date)?;
        match (&self.published, self.state) {
            (None, State::Absent) if !self.waived => Ok(0),
            (None, _) | (Some(_), State::Absent) => Err(BAD),
            (Some(date), _) => {
                let age = today - day(date)?;
                if age < 0 {
                    return Err(BAD);
                }
                i32::try_from(age).map_err(|_range| BAD)
            }
        }
    }
    pub(crate) fn read(key: &str, fact: &EvidenceFact) -> Result<Self, Reason> {
        let raw = fact.text.as_deref().ok_or(BAD)?;
        if !raw.trim_start().starts_with('{')
            || fact.unit.as_deref() != Some("days")
            || fact.base.is_some()
            || fact.path.is_some()
            || fact.line.is_some()
            || fact.tries.is_some()
        {
            return Err(BAD);
        }
        let own: Self = serde_json::from_str(raw).map_err(|_error| BAD)?;
        if own.package != key || f64::from(own.age()?).to_bits() != fact.value.to_bits() {
            return Err(BAD);
        }
        Ok(own)
    }
    pub(crate) fn check(&self, kind: &str, source: &str) -> Result<(Option<String>, bool), Reason> {
        let implicit = source == "registry" && matches!(kind, "golang" | "npm");
        if implicit != (self.source == Source::Implicit) {
            return Err(Reason::UnclearLink);
        }
        let age = self.age()?;
        Ok(match self.state {
            State::Absent => (Some("version absent from the declared index".into()), false),
            State::Withdrawn => (Some("withdrawn version".into()), false),
            State::Available if age < 7 => {
                let unit = if age == 1 { "day" } else { "days" };
                let date = self.published.as_deref().ok_or(BAD)?;
                (
                    Some(format!(
                        "published {date}, {age} {unit} old on {}",
                        self.date
                    )),
                    self.waived,
                )
            }
            State::Available => (None, false),
        })
    }
}
