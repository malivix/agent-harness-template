//! Spelling observations from an independently supplied daily dictionary.
mod distance;
use super::{BTreeMap, EvidenceFact, Path, Reason, read_plain};
use crate::measures::registry_name;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const BAD: Reason = Reason::UnknownForm;
const MAX_NAME: usize = 256;
pub(super) const ROW: &str = "look-alike-package";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    format: u32,
    date: String,
    complete: bool,
    source: String,
    long_from: usize,
    names: Vec<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spelling {
    pub(crate) date: String,
    pub(crate) source: String,
    pub(crate) long_from: usize,
    pub(crate) near: String,
}

pub(super) struct Dictionary {
    list: Export,
    words: BTreeMap<String, BTreeSet<String>>,
    budget: Budget,
}
pub(super) struct Budget(usize);
impl Default for Budget {
    fn default() -> Self {
        Self(crate::engine::Limits::FILE_TOKENS * 40)
    }
}
impl Budget {
    fn take(&mut self, amount: usize) -> Result<(), Reason> {
        self.0 = self.0.checked_sub(amount).ok_or(Reason::WorkLimit)?;
        Ok(())
    }
}
fn source(name: &str) -> bool {
    name.len() <= 128
        && !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn word(key: &str) -> Result<(&str, &str), Reason> {
    let (registry, name) = key.split_once('/').ok_or(BAD)?;
    let punctuation = match registry {
        "cargo" => "-_",
        "pypi" => "-",
        "npm" => "-_.~",
        "golang" => "-_.~+",
        _ => return Err(BAD),
    };
    for part in name.split('/') {
        let word = if registry == "npm" {
            part.strip_prefix('@').unwrap_or(part)
        } else {
            part
        };
        if !word
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || punctuation.as_bytes().contains(&c))
            || !word.bytes().any(|b| b.is_ascii_alphanumeric())
            || word.starts_with('.')
            || (registry == "pypi" && (word.starts_with('-') || word.ends_with('-')))
        {
            return Err(BAD);
        }
    }
    if name.len() > MAX_NAME {
        return Err(Reason::TooLarge);
    }
    if registry_name(registry, name)? != key {
        return Err(BAD);
    }
    Ok((registry, name))
}
fn package(key: &str) -> Result<(&str, &str), Reason> {
    let (identity, version) = key.rsplit_once('@').ok_or(BAD)?;
    if version.is_empty() {
        return Err(BAD);
    }
    word(identity)
}

pub(super) fn close(a: &str, b: &str, long: usize, budget: &mut Budget) -> Result<bool, Reason> {
    budget.take(1)?;
    let limit = if a.len().min(b.len()) >= long { 2 } else { 1 };
    if a.len().abs_diff(b.len()) > limit || a == b {
        return Ok(false);
    }
    budget.take((a.len() + 2) * (b.len() + 2))?;
    let separator = |byte| b"-_.".contains(&byte);
    if a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .all(|(x, y)| x == y || separator(x) && separator(y))
    {
        return Ok(true);
    }
    Ok(distance::edits(a.as_bytes(), b.as_bytes()) <= limit)
}

impl Dictionary {
    pub(super) fn open(root: &Path, today: Option<&str>) -> Result<Self, Reason> {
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
        let data = read_plain(&folder.join("popular.json"))?;
        if data.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
            return Err(BAD);
        }
        let mut list: Export = serde_json::from_slice(&data).map_err(|_error| BAD)?;
        if list.format != 1 || !source(&list.source) || !(1..=MAX_NAME).contains(&list.long_from) {
            return Err(BAD);
        }
        if !list.complete || list.names.is_empty() {
            return Err(Reason::PartUnread);
        }
        super::versions::day(&list.date)?;
        if today.is_some_and(|date| list.date != date) {
            return Err(Reason::ListTooOld);
        }
        let mut words = BTreeMap::<String, BTreeSet<String>>::new();
        for entry in std::mem::take(&mut list.names) {
            let (registry, name) = entry.split_once('/').ok_or(BAD)?;
            let normalized = registry_name(registry, name)?;
            let (kind, canonical) = word(&normalized)?;
            if !words
                .entry(kind.to_owned())
                .or_default()
                .insert(canonical.to_owned())
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(Self {
            list,
            words,
            budget: Budget::default(),
        })
    }
    pub(super) fn lookup(&mut self, item: &str, key: &str) -> Result<EvidenceFact, Reason> {
        let (kind, name) = package(key)?;
        let words = self.words.get(kind).ok_or(Reason::ItemLeftOut)?;
        let mut near = String::new();
        if !words.contains(name) {
            for other in words {
                if close(name, other, self.list.long_from, &mut self.budget)? {
                    near = format!("{kind}/{other}");
                    break;
                }
            }
        }
        let fact = Spelling {
            date: self.list.date.clone(),
            source: self.list.source.clone(),
            long_from: self.list.long_from,
            near,
        };
        Ok(EvidenceFact {
            row: ROW.into(),
            item: item.into(),
            name: Some(key.into()),
            unit: Some("name".into()),
            value: 1.,
            text: Some(serde_json::to_string(&fact).map_err(|_error| BAD)?),
            base: None,
            path: None,
            line: None,
            tries: None,
        })
    }
}
impl Spelling {
    pub(crate) fn read(
        key: &str,
        fact: &EvidenceFact,
        work: &crate::engine::Work,
    ) -> Result<Self, Reason> {
        let raw = fact.text.as_deref().ok_or(BAD)?;
        if !raw.trim_start().starts_with('{')
            || fact.unit.as_deref() != Some("name")
            || fact.value.to_bits() != 1_f64.to_bits()
            || fact.base.is_some()
            || fact.path.is_some()
            || fact.line.is_some()
            || fact.tries.is_some()
        {
            return Err(BAD);
        }
        let result: Self = serde_json::from_str(raw).map_err(|_error| BAD)?;
        if !source(&result.source) || !(1..=MAX_NAME).contains(&result.long_from) {
            return Err(BAD);
        }
        super::versions::day(&result.date)?;
        let (kind, name) = package(key)?;
        if !result.near.is_empty() {
            let (other, word) = word(&result.near)?;
            work.draw(((name.len() + 2) * (word.len() + 2)) as u64)?;
            if kind != other || !close(name, word, result.long_from, &mut Budget::default())? {
                return Err(BAD);
            }
        }
        Ok(result)
    }
}
