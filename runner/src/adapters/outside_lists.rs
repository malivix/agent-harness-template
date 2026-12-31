//! Offline lookups of the release dates in one complete local list.
mod admission;
mod cards;
mod criticality;
pub(crate) use admission::Admission;
pub(crate) use cards::History as CheckHistory;
pub(crate) use criticality::criticality_stamp;
mod fetch;
mod provenance;
mod publication;
pub(crate) use publication::{Publication, Reading as PublishedReading};
mod spelling;
pub(crate) use provenance::{ReleaseProof, Status as ProofStatus};
pub(crate) use spelling::Spelling;
#[cfg(test)]
mod tests;
mod versions;
pub(crate) use fetch::fetch_lists;
pub(crate) use versions::day as release_day;

use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room, project_root};
use crate::engine::{answer::Reason, read_plain};
use crate::exit::HarnessError;
use crate::store::{self, Key, Snapshot, StoreFolder, codec::outside};
use std::collections::BTreeMap;
use std::path::Path;

pub(super) const ADAPTER: ReleaseDates = ReleaseDates;

#[derive(Clone, Copy, Debug)]
pub(super) struct ReleaseDates;

impl Adapter for ReleaseDates {
    fn name(&self) -> &'static str {
        "outside_lists"
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        let stamp = crate::clock::utc_time(crate::clock::now());
        Ok(answer(request, &stamp[..10]))
    }
}

enum Dates {
    Saved(Snapshot),
    Example(String, BTreeMap<Key, Vec<u8>>),
}

impl Dates {
    fn open(root: &Path, today: &str) -> Result<Self, Reason> {
        let (_, git) = crate::git::folders(root).ok_or(Reason::Unreadable)?;
        let list = store::newest(&StoreFolder::below(&git), fetch::SOURCE)
            .map_err(|_fault| Reason::Unreadable)?
            .ok_or(Reason::NotRecorded)?;
        if list.date.as_str() < today {
            return Err(Reason::ListTooOld);
        }
        if list.date != today {
            return Err(Reason::UnknownForm);
        }
        Ok(Self::Saved(list))
    }

    // Only the runner's planted cases have an explicit observation date.
    fn example(root: &Path) -> Result<Self, Reason> {
        let folder = root.join("release");
        if !folder.symlink_metadata().is_ok_and(|info| info.is_dir()) {
            return Err(Reason::Unreadable);
        }
        let date = read_plain(&folder.join("day"))?;
        let today = std::str::from_utf8(&date)
            .map_err(|_utf| Reason::NotText)?
            .trim();
        let data = read_plain(&folder.join("releases.json"))?;
        Ok(Self::Example(
            today.to_owned(),
            fetch::records(&data, today)?,
        ))
    }

    fn lookup(&self, row: &str, item: &str, name: &str) -> Result<EvidenceFact, Reason> {
        let key = Key::of_name(name);
        let (today, bytes) = match self {
            Self::Saved(list) => (&list.date, list.rows.get(&key)),
            Self::Example(today, rows) => (today, rows.get(&key).map(Vec::as_slice)),
        };
        let fields = outside::decode(bytes.ok_or(Reason::ItemLeftOut)?)
            .map_err(|_bad| Reason::UnknownForm)?;
        let [used, latest, eligible, stable, withdrawn] = fields.as_slice() else {
            return Err(Reason::UnknownForm);
        };
        let target = match row {
            "technical-lag" => latest,
            "version-from-memory" => eligible,
            _ => return Err(Reason::NotBuilt),
        };
        let bad = Reason::UnknownForm;
        let observation = versions::day(today)?;
        let selected = versions::day(used)?;
        let stable = stable.parse::<bool>().map_err(|_bad| bad)?;
        let withdrawn = withdrawn.parse::<bool>().map_err(|_bad| bad)?;
        let present = stable && !withdrawn;
        if selected > observation
            || (!eligible.is_empty()
                && (latest < eligible || observation - versions::day(eligible)? <= 7))
            || (!latest.is_empty() && {
                let age = observation - versions::day(latest)?;
                age < 0 || (age > 7 && latest != eligible)
            })
            || (present && (used > latest || (observation - selected > 7 && used > eligible)))
        {
            return Err(bad);
        }
        if target.is_empty() {
            return Err(Reason::NoEligibleRelease);
        }
        let days = i32::try_from(versions::day(target)? - selected).map_err(|_range| bad)?;
        Ok(EvidenceFact {
            row: row.to_owned(),
            item: item.to_owned(),
            name: Some(name.to_owned()),
            path: None,
            line: None,
            unit: Some("days".into()),
            value: f64::from(days),
            base: None,
            tries: None,
            text: Some(format!("{today} {used} {target}")),
        })
    }
}
fn record_text<'a>(fact: &'a EvidenceFact, unit: &str) -> Result<&'a str, Reason> {
    if fact.unit.as_deref() != Some(unit)
        || fact.base.is_some()
        || fact.path.is_some()
        || fact.line.is_some()
        || fact.tries.is_some()
    {
        return Err(Reason::UnknownForm);
    }
    fact.text.as_deref().ok_or(Reason::UnknownForm)
}
fn json_record<T: serde::de::DeserializeOwned>(
    fact: &EvidenceFact,
    unit: &str,
) -> Result<T, Reason> {
    let raw = record_text(fact, unit)?;
    if !raw.trim_start().starts_with('{') {
        return Err(Reason::UnknownForm);
    }
    serde_json::from_str(raw).map_err(|_error| Reason::UnknownForm)
}
fn check_export(
    (format, complete, date): (u32, bool, &str),
    today: Option<&str>,
) -> Result<(), Reason> {
    if !complete {
        return Err(Reason::PartUnread);
    }
    if format != 1 {
        return Err(Reason::UnknownForm);
    }
    versions::day(date)?;
    if today.is_some_and(|expected| date != expected) {
        return Err(Reason::ListTooOld);
    }
    Ok(())
}
fn local_export(root: &Path, today: Option<&str>, name: &str) -> Result<Vec<u8>, Reason> {
    let folder = if today.is_some() {
        crate::git::folders(root)
            .ok_or(Reason::Unreadable)?
            .0
            .join("harness")
    } else {
        root.join("release")
    };
    if !folder.symlink_metadata().is_ok_and(|info| info.is_dir()) {
        return Err(Reason::Unreadable);
    }
    let data = read_plain(&folder.join(name))?;
    if data.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Reason::UnknownForm);
    }
    Ok(data)
}
fn probe(root: &Path, id: &str, row: &str) -> Result<Vec<EvidenceFact>, Reason> {
    if matches!(row, "cvss" | "epss") {
        return publication::example(root, row, id).map(|f| vec![f]);
    }
    if row == provenance::ROW {
        return provenance::example(root, id).map(|f| vec![f]);
    }
    if row == cards::ROW {
        return cards::load(root, None, id).map(|f| vec![f]);
    }
    let names = read_plain(&root.join("release/items"))?;
    let names = std::str::from_utf8(&names)
        .map_err(|_utf| Reason::NotText)?
        .lines();
    match row {
        criticality::ROW => {
            let scores = criticality::Scores::open(root, None)?;
            names.map(|key| scores.lookup(id, key)).collect()
        }
        admission::ROW => {
            let entries = admission::Decisions::open(root, None)?;
            names.map(|key| entries.lookup(id, key)).collect()
        }
        spelling::ROW => {
            let mut words = spelling::Dictionary::open(root, None)?;
            names.map(|key| words.lookup(id, key)).collect()
        }
        _ => {
            let dates = Dates::example(root)?;
            names.map(|key| dates.lookup(row, id, key)).collect()
        }
    }
}

fn answer(request: &Request, today: &str) -> Evidence {
    let root = project_root(request);
    let example = request.tree.is_empty() && root == Path::new(&request.folder);
    let list = std::cell::OnceCell::new();
    let load_dates = || {
        if example {
            Dates::example(root)
        } else {
            Dates::open(root, today)
        }
    };
    let mut words = None;
    let decisions = std::cell::OnceCell::new();
    let projects = std::cell::OnceCell::new();
    let mut evidence = Evidence::begin(request, "registry-releases", "1");
    for row in &request.rows {
        let mut done = Vec::new();
        for item in request.items.get(row).into_iter().flatten() {
            let result = if matches!(row.as_str(), "cvss" | "epss") {
                publication::load(request, row, item, today)
            } else if row == provenance::ROW {
                provenance::load(request, item, today)
            } else if row == cards::ROW {
                if item == "project" {
                    cards::load(root, (!example).then_some(today), item)
                } else {
                    Err(Reason::UnknownForm)
                }
            } else if row == criticality::ROW {
                projects
                    .get_or_init(|| criticality::Scores::open(root, (!example).then_some(today)))
                    .as_ref()
                    .map_err(|why| *why)
                    .and_then(|scores| scores.lookup(item, item))
            } else if row == admission::ROW {
                decisions
                    .get_or_init(|| admission::Decisions::open(root, (!example).then_some(today)))
                    .as_ref()
                    .map_err(|reason| *reason)
                    .and_then(|decisions| decisions.lookup(item, item))
            } else if row == spelling::ROW {
                words
                    .get_or_insert_with(|| {
                        spelling::Dictionary::open(root, (!example).then_some(today))
                    })
                    .as_mut()
                    .map_err(|reason| *reason)
                    .and_then(|dict| dict.lookup(item, item))
            } else {
                list.get_or_init(load_dates)
                    .as_ref()
                    .map_err(|r| *r)
                    .and_then(|dates| dates.lookup(row, item, item))
            };
            match result {
                Ok(fact) => {
                    evidence.facts.push(fact);
                    done.push(item.clone());
                }
                Err(reason) => evidence.left_out.push(LeftOut::new(row, item, reason)),
            }
        }
        evidence.done.insert(row.clone(), done);
    }
    for case in &request.probes {
        let folder = Path::new(&request.folder).join(&case.folder);
        if let Ok(facts) = probe(&folder, &case.id, &case.row) {
            evidence.probe_facts.insert(case.id.clone(), facts);
        }
    }
    evidence
}
