//! Versions are exact. Never infer a registry identity for a local path or a fork.
use super::{Reason, Set};
use crate::measures::dependencies::names;
use serde::Deserialize;

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct Package {
    kind: &'static str,
    name: String,
    version: String,
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut input = text.bytes();
    while let Some(b) = input.next() {
        let digit = |hex: u8| char::from(hex).to_digit(16);
        let b = if b == b'%' {
            let code = digit(input.next()?)? * 16 + digit(input.next()?)?;
            u8::try_from(code).ok()?
        } else {
            b
        };
        bytes.push(b);
    }
    String::from_utf8(bytes).ok()
}

/// The package identity used by both local inventories and public release histories.
pub(crate) fn registry_name(registry: &str, name: &str) -> Result<String, Reason> {
    if !matches!(registry, "cargo" | "npm" | "pypi" | "golang") {
        return Err(Reason::UnknownForm);
    }
    let name = normalized(registry, name)?;
    Ok(format!("{registry}/{name}"))
}

fn plain(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+~".contains(&b))
}

fn normalized(kind: &str, name: &str) -> Result<String, Reason> {
    let valid = match kind {
        "npm" if name.starts_with('@') => name[1..]
            .split_once('/')
            .is_some_and(|(a, b)| plain(a) && plain(b)),
        "golang" => name.split('/').all(plain),
        _ => plain(name),
    };
    if !valid || name.split('/').any(|s| matches!(s, "." | "..")) {
        return Err(Reason::UnknownForm);
    }
    let name = match kind {
        "pypi" => names::plain(name),
        "npm" => name.to_ascii_lowercase(),
        _ => name.to_owned(),
    };
    Ok(name)
}

impl Package {
    pub(super) fn new(kind: &'static str, name: &str, version: &str) -> Result<Self, Reason> {
        let name = normalized(kind, name)?;
        if !plain(version) {
            return Err(Reason::UnknownForm);
        }
        Ok(Self {
            kind,
            name,
            version: version.to_owned(),
        })
    }

    pub(super) fn parse(text: &str) -> Result<Self, Reason> {
        let unknown = Reason::UnknownForm;
        let (scheme, rest) = text.split_once(':').ok_or(unknown)?;
        if !scheme.eq_ignore_ascii_case("pkg") {
            return Err(unknown);
        }
        let (kind, rest) = rest.split_once('/').ok_or(unknown)?;
        let kind = match kind.to_ascii_lowercase().as_str() {
            "cargo" => "cargo",
            "pypi" => "pypi",
            "golang" => "golang",
            "npm" => "npm",
            _ => return Err(unknown),
        };
        let (name, version) = rest.rsplit_once('@').ok_or(unknown)?;
        let name = decode(name).ok_or(unknown)?;
        let version = decode(version).ok_or(unknown)?;
        Self::new(kind, &name, &version)
    }
}

// Read only package identifiers. A missing identifier is a gap, never evidence of absence.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    bom_format: Option<String>,
    spec_version: Option<String>,
    components: Option<Vec<Component>>,
    #[serde(rename = "spdxVersion")]
    spdx: Option<String>,
    packages: Option<Vec<Entry>>,
}
#[derive(Deserialize)]
struct Component {
    purl: Option<String>,
    scope: Option<String>,
    #[serde(default)]
    components: Vec<Component>,
}
#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "externalRefs")]
    refs: Vec<Reference>,
}
#[derive(Deserialize)]
struct Reference {
    #[serde(rename = "referenceType")]
    kind: String,
    #[serde(rename = "referenceLocator")]
    locator: String,
}

pub(super) fn report(text: &str) -> Result<Set, Reason> {
    let unknown = Reason::UnknownForm;
    let doc: Document = serde_json::from_str(text).map_err(|_json| unknown)?;
    let mut packages = Set::new();
    match (doc.bom_format.as_deref(), doc.spdx.as_deref()) {
        (Some("CycloneDX"), None)
            if matches!(
                doc.spec_version.as_deref(),
                Some("1.2" | "1.3" | "1.4" | "1.5" | "1.6" | "1.7")
            ) =>
        {
            let mut queue = doc.components.ok_or(unknown)?;
            while let Some(mut item) = queue.pop() {
                match item.scope.as_deref() {
                    None | Some("required" | "optional") => {
                        packages.insert(Package::parse(&item.purl.ok_or(unknown)?)?);
                    }
                    Some("excluded") => {}
                    _ => return Err(unknown),
                }
                queue.append(&mut item.components);
            }
        }
        (None, Some("SPDX-2.2" | "SPDX-2.3")) => {
            for item in doc.packages.ok_or(unknown)? {
                let mut refs = item
                    .refs
                    .iter()
                    .filter(|r| r.kind.eq_ignore_ascii_case("purl"));
                let first = Package::parse(&refs.next().ok_or(unknown)?.locator)?;
                for other in refs {
                    if Package::parse(&other.locator)? != first {
                        return Err(unknown);
                    }
                }
                packages.insert(first);
            }
        }
        _ => return Err(unknown),
    }
    Ok(packages)
}
