//! A declaration went away, but a user remains or one of its tests disappeared too.
//! Neither observation can say why a change was made or whether a test failed.
use std::collections::{HashMap, HashSet};

use super::{mentions, reach, stale};
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{
    BodyKey, FileId, FileText, FunctionFlags, NameFlags, NameId, PathClass, SourceLanguage,
};
use crate::engine::{Notes, Project};
use crate::measures::shape::functions;
use crate::measures::{Answers, MeasureId, UnitName, View, changed, tests};

pub(super) const ROW: MeasureId = MeasureId("repair-by-removal");

type Key = (SourceLanguage, NameId);
const TITLE: u16 = 3;
const USE: u16 = 4;
const GUARD: u16 = 5;

pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    if !matches!(
        file.language,
        SourceLanguage::TypeScript | SourceLanguage::Script
    ) || !changed::is_changed(file.file)
    {
        return Ok(());
    }
    for (title, names) in tests::script_tests(file) {
        notes.add(TITLE, 0, Some(&title), 0)?;
        for name in names {
            notes.add(USE, 0, Some(name), 0)?;
        }
    }
    if file.file.class == PathClass::Test {
        guards(file, notes)?;
    }
    Ok(())
}

/// Standalone tests can check a result with an if followed by a throw.
/// Count calls inside that condition only. Setup beside it is no check.
fn guards(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    use crate::engine::facts::{Keyword, Operator};
    use crate::measures::marks::code::Code;

    let code = Code::new(file);
    let mut at = 0;
    while at < code.len() {
        let start = at;
        at += 1;
        if !code.is_word(start, Keyword::If) || !code.is(at, Operator::ParenOpen) {
            continue;
        }
        let end = code.close(at);
        let body = end + 1;
        let first = body + u32::from(code.is(body, Operator::BraceOpen));
        if !code.is_word(first, Keyword::Throw) {
            continue;
        }
        for token in at + 1..end {
            if code.is_name(token) && code.is(token + 1, Operator::ParenOpen) {
                notes.add(GUARD, code.line(token), Some(code.text(token)), 0)?;
            }
        }
        at = body;
    }
    Ok(())
}

#[derive(Default)]
struct Index {
    names: HashSet<Key>,
    order: Vec<Key>,
    bodies: HashMap<Key, BodyKey>,
    users: HashSet<Key>,
    guards: HashSet<Key>,
    tests: HashMap<Key, Vec<(Key, FileId)>>,
    declarations: HashMap<Key, Option<Place>>,
}

fn index(view: &View<'_>, project: &Project) -> Result<Index, Reason> {
    let mut side = Index::default();
    for record in project.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        let language = if record.language == SourceLanguage::Script {
            SourceLanguage::TypeScript
        } else {
            record.language
        };
        let key = |name| (language, name);
        let work = view.work();
        work.draw(1 + record.items.len() as u64 + record.functions.len() as u64)?;
        let mut tests = HashSet::new();
        for f in &record.functions {
            if file.class == PathClass::Test || f.flags.has(FunctionFlags::TEST) {
                tests.insert(f.item);
            } else if file.class == PathClass::Product && !f.flags.has(FunctionFlags::NO_BODY) {
                side.bodies.insert(key(f.name), f.body);
            }
        }
        for (row, item) in (0..).zip(&record.items) {
            if item.is_local {
                continue;
            }
            let name = key(item.name);
            side.names.insert(name);
            if file.class == PathClass::Product
                && !tests.contains(&row)
                && changed::is_changed(file)
            {
                if !side.declarations.contains_key(&name) {
                    side.order.push(name);
                }
                let place = Place::lines(&file.path, item.lines).named(project.name(item.name));
                side.declarations
                    .entry(name)
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(place));
            }
        }
        for usage in &record.name_uses {
            work.draw(1)?;
            if usage.flags().has(NameFlags::MADE_HERE) {
                continue;
            }
            let name = key(usage.name());
            side.users.insert(name);
            if let Some(row) = usage.function()
                && let Some(f) = record.functions.get(row.index())
                && tests.contains(&f.item)
            {
                side.tests
                    .entry(name)
                    .or_default()
                    .push((key(f.name), record.file));
            }
        }
        let mut title = None;
        for note in record.notes_of(UnitName("names")) {
            work.draw(1)?;
            let Some(name) = note.name else { continue };
            if note.kind == GUARD {
                side.guards.insert(key(name));
            } else if note.kind == TITLE {
                title = Some(key(name));
                side.names.insert(key(name));
            } else if note.kind == USE
                && let Some(test) = title
            {
                side.tests
                    .entry(key(name))
                    .or_default()
                    .push((test, record.file));
            }
        }
        for import in &record.import_names {
            work.draw(1)?;
            side.users.insert(key(import.name));
        }
    }
    Ok(side)
}

fn documented(view: &View<'_>) -> Result<HashSet<NameId>, Reason> {
    let mut names = HashSet::new();
    for doc in &view.formats()?.documents {
        view.work().draw(1)?;
        if stale::historical(&doc.path) {
            continue;
        }
        for (_, span) in mentions::in_doc(doc) {
            view.work().draw(1)?;
            if let Some((name, _)) = mentions::call(&span)
                && let Some(id) = view.head().find(name)
            {
                names.insert(id);
            }
        }
    }
    Ok(names)
}

// A generated test can outlive its original declaration. Only a current
// result with the same path and name can contradict the source comparison.
type Ran<'a> = HashSet<(&'a str, &'a str)>;

fn reported<'a>(view: &View<'a>) -> Result<Ran<'a>, Reason> {
    let mut ran = HashSet::new();
    let Some(report) = view.optional_evidence("test_reports")? else {
        return Ok(ran);
    };
    let row = "requirement-test-links";
    let Some(done) = report.done.get(row) else {
        return Ok(ran);
    };
    view.work().draw((done.len() + report.facts.len()) as u64)?;
    let done: HashSet<_> = done.iter().collect();
    for fact in report.facts_of(row) {
        if done.contains(&fact.item)
            && let (Some(path), Some(name)) = (fact.path.as_deref(), fact.name.as_deref())
        {
            ran.insert((path, name.rsplit("::").next().unwrap_or(name)));
        }
    }
    Ok(ran)
}

struct Removed {
    place: Option<Place>,
    count: usize,
    test_gone: bool,
}

fn collect(
    view: &View<'_>,
    before: Index,
    now: &Index,
    ran: &Ran<'_>,
    removed: &mut HashMap<Key, Removed>,
) -> Result<(), Reason> {
    // An identical body under a name that already existed cannot explain a rename.
    let mut additions = HashSet::new();
    for &key in &now.order {
        view.work().draw(1)?;
        if !before.names.contains(&key)
            && let Some(&body) = now.bodies.get(&key)
        {
            additions.insert((key.0, body));
        }
    }
    for key in before.order {
        view.work().draw(1)?;
        if now.names.contains(&key) {
            continue;
        }
        let place = before.declarations.get(&key).cloned().flatten();
        if place.is_some()
            && before
                .bodies
                .get(&key)
                .is_some_and(|body| additions.contains(&(key.0, *body)))
        {
            continue;
        }
        let tests = before.tests.get(&key).map_or(&[][..], Vec::as_slice);
        view.work().draw(tests.len() as u64)?;
        let item = removed.entry(key).or_insert_with(|| Removed {
            place: place.clone(),
            count: 0,
            test_gone: true,
        });
        if item.place != place {
            item.place = None;
        }
        item.count += 1;
        item.test_gone &= (before.guards.contains(&key) && !now.guards.contains(&key))
            || tests.iter().any(|&(name, file)| {
                if now.names.contains(&name) {
                    return false;
                }
                let path = view
                    .sources()
                    .file(file)
                    .and_then(|source| source.path.to_str());
                !path.is_some_and(|path| ran.contains(&(path, view.head().name(name.1))))
            });
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = functions::bases(view)?;
    let now = index(view, view.head())?;
    let mut removed = HashMap::new();
    let ran = reported(view)?;
    for base in bases {
        let before = index(view, base)?;
        out.looked(ROW, before.declarations.len() as u64);
        collect(view, before, &now, &ran, &mut removed)?;
    }
    if removed.is_empty() {
        return Ok(());
    }
    let docs = documented(view)?;
    let settings = reach::configured(view.head(), view.formats()?, view.work())?;
    let mut ordered: Vec<_> = removed.into_iter().collect();
    ordered.sort_by(|(_, a), (_, b)| a.place.cmp(&b.place));
    for (key, item) in ordered {
        view.work().draw(1)?;
        let mut signs = Vec::new();
        if docs.contains(&key.1) {
            signs.push("a document still names it");
        }
        if settings.contains(&key.1) {
            signs.push("a setting still names it");
        }
        if now.users.contains(&key) {
            signs.push("code still names it");
        }
        if item.test_gone {
            signs.push("a test using it was removed too");
        }
        if signs.is_empty() {
            continue;
        }
        let Some(place) = item.place else {
            out.unknown(
                ROW,
                Place::project()
                    .named(view.head().name(key.1))
                    .gap(Reason::UnclearLink),
            );
            continue;
        };
        if item.count != bases.len() {
            out.unknown(ROW, place.gap(Reason::UnclearLink));
            continue;
        }
        let mut finding = Finding::new(place, format!("declaration removed, {}", signs.join(", ")));
        finding.at_base = vec![BaseMatch::NotThere; bases.len()];
        out.finding(ROW, finding);
    }
    Ok(())
}
