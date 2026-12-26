//! Reads `go.mod` (<https://go.dev/ref/mod#go-mod-file>).

use super::super::{DependencyKind, Manifest};
use super::need;
use crate::engine::answer::Reason;

/// `replace` and `exclude` change versions and not names, so they give no rows.
const KNOWN: [&str; 10] = [
    "exclude",
    "go",
    "godebug",
    "ignore",
    "module",
    "replace",
    "require",
    "retract",
    "tool",
    "toolchain",
];

pub(super) fn read(text: &str, mut into: Manifest) -> Result<Manifest, Reason> {
    // The word before an open bracket. It holds for each line up to the closing one.
    let mut block: Option<&str> = None;
    for (line, whole) in (1_u32..).zip(text.lines()) {
        let (code, comment) = whole.split_once("//").unwrap_or((whole, ""));
        let mut words = code.split_whitespace().peekable();
        if block.is_some() && words.peek() == Some(&")") {
            block = None;
            continue;
        }
        let Some(word) = block.or_else(|| words.next()) else {
            continue;
        };
        // `require(` is allowed too.
        let (word, is_open) = match word.strip_suffix('(').filter(|_| block.is_none()) {
            Some(word) => (word, true),
            None => (word, false),
        };
        if !KNOWN.contains(&word) {
            return Err(Reason::UnknownForm);
        }
        if is_open || (block.is_none() && words.peek() == Some(&"(")) {
            block = Some(word);
            continue;
        }
        let Some(first) = words.next().map(plain) else {
            // An empty line in a block.
            continue;
        };
        if word == "module" {
            into.name = Some(first.to_owned());
        } else if word == "require" {
            let version = words.next().map(plain).ok_or(Reason::UnknownForm)?;
            let own = need(first, version, DependencyKind::Normal, line);
            let comment = comment.trim();
            if comment == "indirect" || comment.starts_with("indirect;") {
                into.indirect.push(own);
            } else {
                into.dependencies.push(own);
            }
        }
    }
    if block.is_some() || into.name.is_none() {
        return Err(Reason::UnknownForm);
    }
    Ok(into)
}

fn plain(word: &str) -> &str {
    word.trim_matches(['"', '`'])
}
