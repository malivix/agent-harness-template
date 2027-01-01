//! Resolve local message references once, including cycles, before comparing wire numbers.
use super::{BTreeMap, BTreeSet, Checked, Contract, Reason, Work};
use crate::formats::{ContractField, ContractType};

struct Field<'a> {
    name: &'a str,
    key: Option<&'a str>,
    repeated: bool,
    required: bool,
    kind: &'a str,
}

enum Definition<'a> {
    Choice,
    Message(BTreeMap<u32, Field<'a>>),
}

type Definitions<'a> = BTreeMap<&'a str, Definition<'a>>;

pub(super) fn accepts(work: &Work, writer: &Contract, reader: &Contract) -> Checked<bool> {
    let before = definitions(work, writer)?;
    let after = definitions(work, reader)?;
    for (name, old) in &before {
        let Some(new) = after.get(name) else {
            // A field may disappear along with the nested type it used.
            if matches!(old, Definition::Choice)
                || name
                    .rsplit_once('.')
                    .is_some_and(|(prefix, _)| before.contains_key(prefix))
            {
                continue;
            }
            return Ok(false);
        };
        match (old, new) {
            (Definition::Choice, Definition::Choice) => {}
            (Definition::Message(a), Definition::Message(b)) => {
                let names: BTreeMap<_, _> = a.iter().map(|(n, f)| (f.name, n)).collect();
                for (n, next) in b {
                    if names.get(next.name).is_some_and(|prior| *prior != n) {
                        return Ok(false);
                    }
                    if !a.get(n).map_or(!next.required, |first| fits(first, next)) {
                        return Ok(false);
                    }
                }
            }
            _ => return Ok(false),
        }
    }
    Ok(true)
}

fn definitions<'a>(work: &Work, spec: &'a Contract) -> Checked<Definitions<'a>> {
    let names: BTreeSet<_> = spec.types.iter().map(|t| t.name.as_str()).collect();
    if names.len() != spec.types.len() {
        return Err(Reason::UnknownForm);
    }
    let mut result = BTreeMap::new();
    for item in &spec.types {
        let mut labels = BTreeSet::new();
        if item.fields.iter().any(|f| !labels.insert(&f.name)) {
            return Err(Reason::UnknownForm);
        }
        let choice =
            !item.fields.is_empty() && item.fields.iter().all(|f| f.written.parse::<i32>().is_ok());
        let definition = if choice {
            Definition::Choice
        } else {
            Definition::Message(fields(work, item, &names)?)
        };
        result.insert(item.name.as_str(), definition);
    }
    Ok(result)
}

fn fields<'a>(
    work: &Work,
    item: &'a ContractType,
    names: &BTreeSet<&'a str>,
) -> Checked<BTreeMap<u32, Field<'a>>> {
    let mut numbers = BTreeMap::new();
    for field in &item.fields {
        let n = field.number.ok_or(Reason::UnknownForm)?;
        if n == 0 || n > 536_870_911 || (19_000..=19_999).contains(&n) || numbers.contains_key(&n) {
            return Err(Reason::UnknownForm);
        }
        let (key, word) = parts(field)?;
        let kind = resolve(work, &item.name, word, names)?;
        numbers.insert(
            n,
            Field {
                name: &field.name,
                key,
                kind,
                repeated: field.written.starts_with("repeated "),
                required: field.is_needed,
            },
        );
    }
    Ok(numbers)
}

fn parts(field: &ContractField) -> Checked<(Option<&str>, &str)> {
    let text = &field.written;
    if let Some(pair) = text.strip_prefix("map<").and_then(|s| s.strip_suffix('>')) {
        let (key, word) = pair.split_once(',').ok_or(Reason::UnknownForm)?;
        if !scalar(key) || matches!(key, "bytes" | "double" | "float") {
            return Err(Reason::UnknownForm);
        }
        return Ok((Some(key), word));
    }
    let kind = ["optional ", "required ", "repeated "]
        .iter()
        .find_map(|s| text.strip_prefix(s))
        .unwrap_or(text);
    Ok((None, kind))
}

fn resolve<'a>(
    work: &Work,
    owner: &str,
    word: &'a str,
    names: &BTreeSet<&'a str>,
) -> Checked<&'a str> {
    if scalar(word) {
        return Ok(word);
    }
    if let Some(absolute) = word.strip_prefix('.') {
        return names.get(absolute).copied().ok_or(Reason::UnknownForm);
    }
    let mut prefix = Some(owner);
    while let Some(scope) = prefix {
        work.draw((scope.len() + word.len() + 1) as u64)?;
        let full = format!("{scope}.{word}");
        if let Some(&known) = names.get(full.as_str()) {
            return Ok(known);
        }
        prefix = scope.rsplit_once('.').map(|(parent, _)| parent);
    }
    names.get(word).copied().ok_or(Reason::UnknownForm)
}

fn scalar(name: &str) -> bool {
    matches!(
        name,
        "double"
            | "float"
            | "int32"
            | "int64"
            | "uint32"
            | "uint64"
            | "sint32"
            | "sint64"
            | "fixed32"
            | "fixed64"
            | "sfixed32"
            | "sfixed64"
            | "bool"
            | "string"
            | "bytes"
    )
}

fn fits(writer: &Field<'_>, reader: &Field<'_>) -> bool {
    if reader.required && !writer.required
        || writer.repeated != reader.repeated
        || writer.key != reader.key
    {
        return false;
    }
    writer.kind == reader.kind
        || matches!(
            (writer.kind, reader.kind),
            ("int32", "int64")
                | ("sint32", "sint64")
                | ("uint32", "uint64" | "int64")
                | ("string", "bytes")
        )
}
