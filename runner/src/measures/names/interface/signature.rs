//! Compare the parts of a declaration visible to the caller.
use super::{Declaration, SourceLanguage};
use crate::engine::facts::{FunctionFlags, Parameter, ParameterKind, TypeForm};
use std::collections::BTreeMap;

fn receiver(sig: &str) -> &str {
    sig.split_once('(')
        .map_or("", |(_, args)| args.split([',', ')']).next().unwrap_or(""))
}

pub(super) fn asynchronous(decl: &Declaration<'_>) -> bool {
    decl.function
        .is_some_and(|f| f.flags.has(FunctionFlags::ASYNC))
}

fn accepts(old: &Parameter, new: &Parameter) -> bool {
    old.written == new.written
        && (old.kind == new.kind
            || (old.kind == ParameterKind::Needed && new.kind == ParameterKind::Optional))
}

fn extra(p: &Parameter) -> bool {
    matches!(p.kind, ParameterKind::Optional | ParameterKind::Rest)
}

fn python(
    before: &Declaration<'_>,
    after: &Declaration<'_>,
    first: &[Parameter],
    next: &[Parameter],
) -> bool {
    let old = &before.surface;
    let new = &after.surface;
    let a = old.keyword.unwrap_or(first.len());
    let b = new.keyword.unwrap_or(next.len());
    if new.positional > old.positional || a > b || a > first.len() || b > next.len() {
        return false;
    }
    if !first[..a].iter().zip(next).enumerate().all(|(i, (l, r))| {
        accepts(l, r)
            && (i < old.positional || l.kind == ParameterKind::Receiver || l.name == r.name)
    }) {
        return false;
    }
    // A keyword-only argument can move. A newly required argument cannot be skipped.
    let mut rest: BTreeMap<_, _> = next[a..].iter().map(|p| (p.name, p)).collect();
    for l in &first[a..] {
        if !rest.remove(&l.name).is_some_and(|r| accepts(l, r)) {
            return false;
        }
    }
    rest.into_values().all(extra)
}

pub(super) fn function(
    before: &Declaration<'_>,
    after: &Declaration<'_>,
    old: &str,
    new: &str,
) -> bool {
    let (Some(a), Some(b)) = (before.function, after.function) else {
        return false;
    };
    if a.result != b.result || asynchronous(before) != asynchronous(after) {
        return false;
    }
    let first = a.parameters.of(&before.record.parameters);
    let next = b.parameters.of(&after.record.parameters);
    let language = before.record.language;
    if language == SourceLanguage::Python {
        return python(before, after, first, next);
    }
    if language != SourceLanguage::Go
        && old.split_once('(').map(|p| p.0) != new.split_once('(').map(|p| p.0)
    {
        return false;
    }
    if language == SourceLanguage::Rust
        && old.split_once(" where ").map(|p| p.1) != new.split_once(" where ").map(|p| p.1)
    {
        return false;
    }
    if next.len() < first.len() {
        return false;
    }
    for (left, right) in first.iter().zip(next) {
        if !accepts(left, right) {
            return false;
        }
        if left.kind == ParameterKind::Receiver
            && language == SourceLanguage::Rust
            && receiver(old) != receiver(new)
        {
            return false;
        }
    }
    next[first.len()..].iter().all(extra)
}

pub(super) fn kind(before: &Declaration<'_>, after: &Declaration<'_>) -> bool {
    let (Some(a), Some(b)) = (before.kind, after.kind) else {
        return false;
    };
    if a.form != b.form
        || a.form == TypeForm::Alias
        || a.bases.of(&before.record.bases) != b.bases.of(&after.record.bases)
    {
        return false;
    }
    let first = &before.surface.fields;
    let next = &after.surface.fields;
    if !first.iter().all(|(name, ty)| next.get(name) == Some(ty)) {
        return false;
    }
    next.iter().all(|(name, (_, flags))| {
        first.contains_key(name)
            || flags & 1 != 0
            || before.record.language == SourceLanguage::Go && a.form == TypeForm::Record
    })
}
