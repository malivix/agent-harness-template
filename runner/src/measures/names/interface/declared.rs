//! An explicit incompatible release applies only to its own package.

use crate::engine::answer::Reason;
use crate::engine::facts::SourceLanguage;
use crate::formats::{Formats, ManifestKind};
use crate::measures::View;
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn header(line: &str) -> bool {
    let Some((kind, summary)) = line.split_once("!: ") else {
        return false;
    };
    let word = |s: &str| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
            })
    };
    !summary.trim().is_empty()
        && kind.split_once('(').map_or_else(
            || word(kind),
            |(prefix, scope)| word(prefix) && scope.strip_suffix(')').is_some_and(word),
        )
}

fn declares(message: &str) -> bool {
    let text = message.trim_end();
    if text.lines().next().is_some_and(header) {
        return true;
    }
    let Some((_, tail)) = text.rsplit_once("\n\n") else {
        return false;
    };
    let mut found = false;
    for line in tail.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            return false;
        };
        if matches!(key, "BREAKING CHANGE" | "BREAKING-CHANGE") {
            found |= !value.trim().is_empty();
        } else if key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return false;
        }
    }
    found
}

pub(in crate::measures) fn by_commit(view: &View<'_>) -> Result<bool, Reason> {
    for commit in &view.change()?.commits {
        view.work().draw(1 + commit.message.len() as u64)?;
        if declares(&commit.message) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn digits(s: &str) -> Option<&str> {
    (!s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && (s.len() == 1 || !s.starts_with('0')))
    .then_some(s)
}

fn major(version: &str) -> Option<u64> {
    let valid = |suffix: &str| {
        suffix.split('.').all(|word| {
            !word.is_empty() && word.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    };
    let mut number = version;
    for marker in ['+', '-'] {
        if let Some((first, rest)) = number.split_once(marker) {
            if !valid(rest) {
                return None;
            }
            number = first;
        }
    }
    let mut parts = number.split('.');
    let first = digits(parts.next()?)?.parse().ok()?;
    digits(parts.next()?)?;
    digits(parts.next()?)?;
    parts.next().is_none().then_some(first)
}

type Package<'a> = (&'a Path, ManifestKind);

#[derive(Default)]
pub(super) struct Releases<'a> {
    old: HashSet<Package<'a>>,
    declared: HashSet<Package<'a>>,
}

impl<'a> Releases<'a> {
    pub(super) fn read(
        view: &View<'_>,
        base: &'a Formats,
        head: &'a Formats,
    ) -> Result<Self, Reason> {
        let mut releases = Self::default();
        let mut versions = HashMap::new();
        for m in &head.manifests {
            view.work().draw(1)?;
            versions.insert(&*m.path, m);
        }
        for m in &base.manifests {
            view.work().draw(1)?;
            let Some(folder) = m.path.parent() else {
                continue;
            };
            let key = (folder, m.kind);
            releases.old.insert(key);
            let Some(new) = versions.get(&*m.path) else {
                continue;
            };
            if m.name.is_some()
                && m.name == new.name
                && let (Some(a), Some(b)) = (
                    m.version.as_deref().and_then(major),
                    new.version.as_deref().and_then(major),
                )
                && b > a
            {
                releases.declared.insert(key);
            }
        }
        Ok(releases)
    }

    pub(super) fn covers(&self, path: &Path, language: SourceLanguage) -> bool {
        let kind = match language {
            SourceLanguage::Rust => ManifestKind::Cargo,
            SourceLanguage::Python => ManifestKind::Python,
            SourceLanguage::Go => ManifestKind::GoModule,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                ManifestKind::Npm
            }
        };
        let key = path
            .ancestors()
            .skip(1)
            .map(|p| (p, kind))
            .find(|k| self.old.contains(k));
        key.is_some_and(|k| self.declared.contains(&k))
    }
}
