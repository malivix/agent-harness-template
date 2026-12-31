//! Inspect recorded archive digests only for an admission request. Never read an archive.
use super::{FormatFile, Formats, Reason, Work, json, pnpm, toml, yaml};
use crate::formats::settings::{Node, Value};

const BAD: Reason = Reason::UnknownForm;
fn hex(text: &str, size: usize) -> bool {
    text.len() == size && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn encoded(text: &str, bytes: usize) -> bool {
    let body = text.trim_end_matches('=');
    body.len() == (bytes * 8).div_ceil(6)
        && text.len() == bytes.div_ceil(3) * 4
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}

fn integrity(text: Option<&str>) -> bool {
    let Some(s) = text else {
        return false;
    };
    !s.trim().is_empty()
        && s.split_ascii_whitespace().all(|part| {
            let Some((kind, value)) = part.split_once('-') else {
                return false;
            };
            match kind {
                "sha256" => encoded(value, 32),
                "sha384" => encoded(value, 48),
                "sha512" => encoded(value, 64),
                _ => false,
            }
        })
}

fn uv(row: &Node<'_>) -> Result<bool, Reason> {
    if row.fields_at(&["source"]).len() != 1 {
        return Err(BAD);
    }
    if row
        .at(&["wheels"])
        .is_some_and(|n| !matches!(n.value, Value::List(_)))
    {
        return Err(BAD);
    }
    let wheels = row.items_at(&["wheels"]);
    let source = row.at(&["sdist"]);
    let mut files = source.into_iter().chain(wheels);
    Ok((source.is_some() || !wheels.is_empty())
        && files.all(|f| {
            let Some((kind, digest)) = f.text_at(&["hash"]).and_then(|s| s.split_once(':')) else {
                return false;
            };
            match kind {
                "sha256" => hex(digest, 64),
                "sha384" => hex(digest, 96),
                "sha512" => hex(digest, 128),
                _ => false,
            }
        }))
}

fn pnpm_rows(file: &FormatFile<'_>, work: &Work) -> Result<Vec<bool>, Reason> {
    let mut data = Formats::default();
    yaml::read(file, work, &mut data)?;
    let mut flags = Vec::new();
    for doc in pnpm::documents(data.yaml.first().ok_or(BAD)?) {
        for (_, node) in doc.fields_at(&["packages"]) {
            let resolution = node.at(&["resolution"]);
            if let Some(record) = resolution
                && (!matches!(record.value, Value::Table(_))
                    || record
                        .fields()
                        .iter()
                        .any(|(key, _)| !matches!(key.as_ref(), "integrity" | "tarball"))
                    || record.at(&["tarball"]).is_some_and(|s| s.text().is_none()))
            {
                return Err(BAD);
            }
            flags.push(integrity(node.text_at(&["resolution", "integrity"])));
        }
    }
    Ok(flags)
}

/// In the order of the lock reader, omitting only local entries.
pub(crate) fn archive_digests(file: &FormatFile<'_>, work: &Work) -> Result<Vec<bool>, Reason> {
    match file.path.file_name().and_then(|s| s.to_str()) {
        Some("Cargo.lock") => Ok(toml(file.text)?
            .items_at(&["package"])
            .iter()
            .filter(|r| r.at(&["source"]).is_some())
            .map(|r| r.text_at(&["checksum"]).is_some_and(|s| hex(s, 64)))
            .collect()),
        Some("uv.lock") => toml(file.text)?
            .items_at(&["package"])
            .iter()
            .filter(|r| {
                !["editable", "virtual", "directory"]
                    .iter()
                    .any(|k| r.text_at(&["source", k]).is_some())
            })
            .map(uv)
            .collect(),
        Some("package-lock.json") => json(file.text)?
            .fields_at(&["packages"])
            .iter()
            .filter(|(path, node)| {
                path.contains("node_modules/") && node.flag_at(&["link"]) != Some(true)
            })
            .map(|(_, node)| {
                if node.at(&["resolved"]).is_some_and(|n| n.text().is_none()) {
                    return Err(BAD);
                }
                Ok(integrity(node.text_at(&["integrity"])))
            })
            .collect(),
        Some("pnpm-lock.yaml") => pnpm_rows(file, work),
        Some("go.sum") => file
            .text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let version = parts.nth(1)?;
                (!version.ends_with("/go.mod")).then(|| {
                    Ok(parts
                        .next()
                        .and_then(|s| s.strip_prefix("h1:"))
                        .is_some_and(|s| encoded(s, 32)))
                })
            })
            .collect(),
        _ => Err(BAD),
    }
}

/// A first package can follow a version header with no package tables. Do not
/// accept a misspelled table or a malformed list as an empty previous set.
pub(crate) fn empty_prior_lock(path: &std::path::Path, text: &str) -> Result<bool, Reason> {
    let cargo = path.ends_with("Cargo.lock");
    if !cargo && !path.ends_with("uv.lock") {
        return Ok(false);
    }
    let root = toml(text)?;
    if !root.fields().iter().all(|(k, node)| match k.as_ref() {
        "version" => true,
        "revision" if !cargo => matches!(&node.value,Value::Plain(n) if n.parse::<u32>().is_ok()),
        "requires-python" if !cargo => node.text().is_some_and(|s| !s.trim().is_empty()),
        _ => false,
    }) {
        return Ok(false);
    }
    let Some(Value::Plain(v)) = root.at(&["version"]).map(|n| &n.value) else {
        return Ok(false);
    };
    Ok(if cargo {
        matches!(v.as_ref(), "2" | "3" | "4")
    } else {
        v == "1"
    })
}
