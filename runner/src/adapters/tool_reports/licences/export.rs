//! A dated export of a trusted local store, one package per synthetic tool input.
use super::{BAD, decisions, identifier, list, string};
use crate::adapters::EvidenceFact;
use crate::engine::answer::Reason;
use crate::sha256::hex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: &str = "licence-conflicts";
#[derive(Debug)]
pub(super) struct Records {
    pub(super) version: &'static str,
    pub(super) items: BTreeMap<String, EvidenceFact>,
}

fn validate_policy(events: &[Value], allow: &BTreeSet<&str>) -> Result<(), Reason> {
    for event in events {
        if string(event, "type")? == "diagnostic" {
            let fields = event.get("fields").ok_or(BAD)?;
            let labels = list(fields, "labels")?;
            if string(fields, "code")? == "license-not-encountered" {
                if !allow.contains(string(labels.first().ok_or(BAD)?, "span")?) {
                    return Err(BAD);
                }
                continue;
            }
            for label in labels.iter().skip(1) {
                let accepted = string(label, "message")?.starts_with("accepted:");
                if accepted != allow.contains(string(label, "span")?) {
                    return Err(BAD);
                }
            }
        }
    }
    Ok(())
}

fn package(record: &Value) -> Result<String, Reason> {
    if record.as_object().is_none_or(|o| o.len() != 5) {
        return Err(BAD);
    }
    let registry = string(record, "registry")?;
    let origin = match registry {
        "cargo" => "https://index.crates.io/",
        "pypi" => "https://pypi.org/simple/",
        "npm" => "https://registry.npmjs.org/",
        "golang" => "https://proxy.golang.org/",
        _ => return Err(BAD),
    };
    if string(record, "source")? != origin {
        return Err(Reason::UnclearLink);
    }
    let name = crate::measures::registry_name(registry, string(record, "name")?)?;
    let version = string(record, "version")?;
    if version.is_empty()
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+~".contains(&b))
    {
        return Err(BAD);
    }
    Ok(format!("{name}@{version}"))
}

fn terms(data: &Value) -> Result<BTreeSet<&str>, Reason> {
    let mut allow = BTreeSet::new();
    for term in list(data, "allow")? {
        let token = term.as_str().ok_or(BAD)?;
        if !identifier(token) || !allow.insert(token) {
            return Err(BAD);
        }
    }
    Ok(allow)
}

pub(super) fn parse(input: &[u8], day: &str, revision: &str) -> Result<Records, Reason> {
    // Require compact, ordered JSON. Even duplicate keys nested inside
    // cargo-deny diagnostics cannot survive a round trip.
    let data: Value = serde_json::from_slice(input).map_err(|_error| BAD)?;
    if serde_json::to_vec(&data).map_err(|_error| BAD)? != input.trim_ascii()
        || data.as_object().is_none_or(|o| o.len() != 9)
        || data["format"] != 1
        || data["complete"] != true
    {
        return Err(BAD);
    }
    let version = match string(&data, "producer")? {
        "cargo-deny 0.21.0" => "0.21.0",
        "cargo-deny 0.22.3" => "0.22.3",
        _ => return Err(BAD),
    };
    if data["day"] != day {
        return Err(Reason::ListTooOld);
    }
    if data["revision"] != revision {
        return Err(Reason::OtherTree);
    }
    let allow = terms(&data)?;
    let parent = allow.first().ok_or(Reason::NothingDeclared)?.to_string();
    let policy = hex(allow
        .iter()
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
        .as_bytes());
    let mut expected = BTreeMap::from([("parent".to_owned(), parent)]);
    let mut ids = BTreeMap::new();
    for entry in list(&data, "packages")? {
        let key = package(entry)?;
        let expression = string(entry, "expression")?;
        let source = string(entry, "source")?;
        let hash =
            hex(format!("{day}\n{revision}\n{policy}\n{key}\n{source}\n{expression}").as_bytes());
        let id = format!("pkg-{hash}");
        if expected.insert(id.clone(), expression.to_owned()).is_some()
            || ids.insert(key, id).is_some()
        {
            return Err(Reason::UnclearLink);
        }
    }
    let events = list(&data, "events")?;
    let code = data["code"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or(BAD)?;
    let results = decisions(events, code, &expected)?;
    validate_policy(events, &allow)?;
    if results.get("parent") != Some(&true) {
        return Err(BAD);
    }
    let mut facts = BTreeMap::new();
    for (key, id) in ids {
        let accepted = *results.get(&id).ok_or(BAD)?;
        let value = if accepted { 0.0 } else { 1.0 };
        facts.insert(
            key.clone(),
            EvidenceFact {
                row: ROW.into(),
                item: key.clone(),
                name: Some(key),
                unit: Some(policy.clone()),
                value,
                text: Some(expected.remove(&id).ok_or(BAD)?),
                path: None,
                line: None,
                base: None,
                tries: None,
            },
        );
    }
    Ok(Records {
        version,
        items: facts,
    })
}
