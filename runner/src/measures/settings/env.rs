//! Compare public example fields across declared environments.
use super::{Answers, MeasureId, Reason, View};
use crate::config::declared::{Declared, Environment};
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place};
use crate::engine::facts::SideSet;
use crate::formats::{FormatFile, SettingType, setting_types};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("environment-differences");

struct Field<'a> {
    first: Place,
    types: BTreeMap<&'a str, SettingType>,
}
#[derive(Default)]
struct Examples<'a> {
    names: BTreeSet<&'a str>,
    fields: BTreeMap<String, Field<'a>>,
}

impl<'a> Examples<'a> {
    fn load(
        view: &View<'_>,
        declared: &'a Declared,
        out: &mut Answers<'_>,
        side: SideSet,
    ) -> Result<Self, Reason> {
        let list = &declared.environments;
        let mut examples = Self::default();
        if list.len() < 2 {
            return Ok(examples);
        }
        if !Environment::valid(list) {
            return Err(Reason::UnknownForm);
        }
        let files = &view.sources().files;
        view.work().draw((files.len() + list.len()) as u64)?;
        let index: HashMap<&Path, _> = view
            .sources()
            .numbered()
            .filter(|(_, f)| f.side.has(side) && f.class.may_get_finding())
            .map(|(id, f)| (f.path.as_ref(), (id, f)))
            .collect();
        for env in list {
            let &(id, file) = index.get(Path::new(&env.file)).ok_or(Reason::PartUnread)?;
            let text = view.read_text(file)?;
            let input = FormatFile {
                path: &file.path,
                text: &text,
            };
            examples.names.insert(&env.name);
            let entries = setting_types(&input, view.work())?;
            out.inspected(ROW, side, id);
            for (path, (line, kind)) in entries {
                let entry = examples.fields.entry(path).or_insert_with(|| Field {
                    first: Place::lines(&file.path, LineRange::one(line)),
                    types: BTreeMap::new(),
                });
                entry.types.insert(&env.name, kind);
            }
        }
        let count = examples.names.len();
        examples.fields.retain(|_, f| {
            f.types.len() != count
                || f.types
                    .values()
                    .any(|kind| Some(kind) != f.types.values().next())
        });
        Ok(examples)
    }
}

fn approved<'a>(bases: &'a [Declared], today: &str) -> BTreeSet<&'a str> {
    let mut sets = bases.iter().map(|base| {
        base.allowed
            .iter()
            .filter(|a| {
                a.row == ROW.0
                    && !a.reason.trim().is_empty()
                    && a.until.as_deref().is_none_or(|date| date >= today)
            })
            .map(|a| a.place.as_str())
            .collect::<BTreeSet<_>>()
    });
    let mut all = sets.next().unwrap_or_default();
    for set in sets {
        all.retain(|k| set.contains(k));
    }
    all
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, now: u64) -> Result<(), Reason> {
    let declared = view.declared()?;
    if declared.environments.len() < 2 {
        return Err(Reason::NothingDeclared);
    }
    let bases = view.base_declared()?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let day = crate::clock::utc_time(now);
    let allowed = approved(bases, &day[..10]);
    let head = Examples::load(view, declared, out, SideSet::HEAD)?;
    out.looked(ROW, head.names.len() as u64);
    let mut before = Vec::new();
    for (i, base) in bases.iter().enumerate() {
        let old = Examples::load(view, base, out, SideSet::base(i))?;
        before.push((old.names == head.names, old.fields));
    }
    for (key, field) in head.fields {
        if allowed.contains(key.as_str()) {
            continue;
        }
        let count = field.types.len();
        let all = head.names.len();
        let kind = if let Some(missing) = head
            .names
            .iter()
            .find(|name| !field.types.contains_key(**name))
        {
            format!("is missing in {missing} and appears in {count} of {all} examples")
        } else {
            let mut types = field.types.iter();
            let (left, a) = types.next().ok_or(Reason::PartUnread)?;
            let (right, b) = types.find(|(_, b)| *b != a).ok_or(Reason::PartUnread)?;
            format!("is {} in {left} and {} in {right}", a.word(), b.word())
        };
        let mut hit = Finding::new(
            field.first,
            format!("The setting `{key}` {kind}. Check its declaration in each environment."),
        );
        hit.at_base = before
            .iter()
            .map(|(same, old)| {
                BaseMatch::from(
                    *same
                        && old
                            .get(&key)
                            .is_some_and(|prior| prior.types == field.types),
                )
            })
            .collect();
        out.finding(ROW, hit);
    }
    out.weighed(ROW);
    Ok(())
}
