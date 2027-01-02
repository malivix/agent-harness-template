//! Take the newest event of each partition, even if the export itself is new.
use super::{BTreeMap, Deserialize, EvidenceFact, Reason, records};
use crate::engine::answer::Amount;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    revision: String,
    dataset: String,
    schema: String,
    complete: bool,
    rows: u32,
    count: usize,
    event: String,
    partition: String,
    clock_s: i64,
    entries: Vec<Window>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    name: String,
    rows: u32,
    valid: u32,
    latest_s: Option<i64>,
    maximum_s: u32,
    closed: bool,
}

// Whole UTC seconds supported by the recorder's calendar (years 1 to 9999).
const CALENDAR: std::ops::RangeInclusive<i64> = -62_135_596_800..=253_402_300_799;

impl Export {
    fn index(&self, head: &Self) -> Result<BTreeMap<&str, &Window>, Reason> {
        if !self.complete || self.entries.len() != self.count || self.count == 0 || self.rows == 0 {
            return Err(Reason::ReportCut);
        }
        if self.count > 128 || self.rows > 1_000_000 {
            return Err(Reason::TooLarge);
        }
        if !CALENDAR.contains(&self.clock_s)
            || self.partition == self.event
            || ![&self.dataset, &self.partition, &self.event]
                .iter()
                .all(|s| records::label(s))
            || self.schema.len() != 64
            || !self.schema.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Reason::UnknownForm);
        }
        if self.dataset != head.dataset
            || self.schema != head.schema
            || self.partition != head.partition
            || self.event != head.event
            || self.count != head.count
        {
            return Err(Reason::UnclearLink);
        }
        let mut map = BTreeMap::new();
        let mut rows = 0u32;
        for entry in &self.entries {
            if !records::label(&entry.name) || map.insert(entry.name.as_str(), entry).is_some() {
                return Err(Reason::UnclearLink);
            }
            if entry.valid > entry.rows
                || (entry.valid == 0) != entry.latest_s.is_none()
                || entry.latest_s.is_some_and(|t| !CALENDAR.contains(&t))
            {
                return Err(Reason::UnknownForm);
            }
            rows = rows.checked_add(entry.rows).ok_or(Reason::TooLarge)?;
        }
        if rows != self.rows {
            return Err(Reason::ReportCut);
        }
        Ok(map)
    }
}

impl Window {
    fn age(&self, clock: i64) -> Option<u64> {
        if self.valid != self.rows {
            return None;
        }
        u64::try_from(clock - self.latest_s?).ok()
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Export>(text, tree, bases, |s| &s.revision)?;
    let now = head.index(&head)?;
    let history = old
        .iter()
        .map(|run| Ok((run.clock_s, run.index(&head)?)))
        .collect::<Result<Vec<_>, Reason>>()?;
    let mut facts = Vec::new();
    for (name, current) in now {
        let age = current.age(head.clock_s);
        let mut prior = Vec::new();
        for (clock, entries) in &history {
            let previous = entries.get(name).ok_or(Reason::NoBaseReport)?;
            if previous.maximum_s != current.maximum_s {
                return Err(Reason::UnclearLink);
            }
            prior.push(previous.age(*clock));
        }
        let payload = (
            age,
            &prior,
            current.maximum_s,
            current.closed,
            current.rows,
            current.valid,
        );
        let minutes = |s| Amount::Count(s).as_number().map(|t| t / 60.0);
        facts.push(EvidenceFact {
            row: "data-freshness".into(),
            item: item.into(),
            name: Some(format!("{} / {name}", head.dataset)),
            value: age.and_then(minutes).unwrap_or_default(),
            base: match prior.as_slice() {
                [old_age] => old_age.and_then(minutes),
                _ => None,
            },
            unit: Some("minutes".into()),
            path: None,
            line: None,
            tries: None,
            text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
        });
    }
    Ok(facts)
}
