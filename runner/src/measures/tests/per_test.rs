//! The row `assertions-per-changed-test`: how many checks a test has that the change wrote, beside
//! the same tests before it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::facts::{Seen, SeenFile, files};
use super::reader::Role;
use super::{Answers, MeasureId, View};
use crate::engine::answer::{Amount, BaseValue, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{NameId, SideSet};

pub(super) const ROW: MeasureId = MeasureId("assertions-per-changed-test");

/// The tests of changed files by path, name and body. JavaScript allows one title twice, and two
/// classes in Python can have the same names.
type Tests<'a> = BTreeMap<(&'a Path, NameId, Option<i64>), Vec<Seen<'a>>>;

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = view.bases()?;
    let head = files(view, view.head().records())?;
    let now = tests(view, &head, SideSet::base(0))?;
    let mut before = Vec::with_capacity(bases.len());
    for base in bases {
        before.push(tests(view, &files(view, base.records())?, SideSet::HEAD)?);
    }
    let Some(first) = before.first() else {
        return Ok(());
    };
    let changed = now.iter().filter(|(key, _)| !first.contains_key(*key));
    let names: BTreeSet<_> = changed.clone().map(|(key, _)| (key.0, key.1)).collect();
    let own: Vec<u64> = changed.flat_map(|(_, all)| checks(all)).collect();
    out.looked(ROW, own.len() as u64);
    let mean = |checks: &[u64]| {
        let part = Amount::Count(checks.iter().sum()).as_number()?;
        let whole = Amount::Count(checks.len() as u64).as_number()?;
        (whole > 0.0).then(|| Value::exact(Amount::Number(part / whole)))
    };
    let Some(value) = mean(&own) else {
        return Ok(());
    };
    let old = |tests: &Tests<'_>| {
        let is_partner =
            |key: &(&Path, NameId, _)| names.contains(&(key.0, key.1)) && !now.contains_key(key);
        let partners = tests.iter().filter(|(key, _)| is_partner(key));
        let old: Vec<u64> = partners.flat_map(|(_, all)| checks(all)).collect();
        mean(&old).map_or(BaseValue::Absent, BaseValue::same)
    };
    let sides = Sides {
        head: value,
        bases: before.iter().map(old).collect(),
    };
    out.value(ROW, Place::project(), sides, Rests::OnScope);
    Ok(())
}

fn checks(tests: &[Seen<'_>]) -> impl Iterator<Item = u64> {
    tests.iter().map(|test| test.checks)
}

/// The tests of the files that do not stand on the side `other` as well, under their path now.
fn tests<'a>(view: &View<'a>, all: &[SeenFile<'a>], other: SideSet) -> Result<Tests<'a>, Reason> {
    let changes = view.change()?;
    let renamed: BTreeMap<&Path, &'a Path> = changes
        .files
        .iter()
        .filter_map(|file| Some((file.old_path.as_deref()?, &*file.path)))
        .collect();
    let mut found = Tests::new();
    for own in all {
        if own.file.side.has(other) || !own.file.class.may_get_finding() {
            continue;
        }
        if !own.is_whole {
            // It is as at one merge base and changed beside another one.
            return Err(Reason::PartUnread);
        }
        let path = renamed
            .get(&*own.file.path)
            .filter(|_| other == SideSet::HEAD);
        let path = path.copied().unwrap_or(&own.file.path);
        for test in own.blocks.iter().filter(|block| block.role == Role::Test) {
            let key = (path, test.name, test.body());
            found.entry(key).or_default().push(*test);
        }
    }
    Ok(found)
}
