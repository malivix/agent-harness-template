//! Count import sites once. Calls and aliases do not add another vote for the library.
mod table;

use crate::config::declared::Library;
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{FactGroup, ImportKind};
use crate::engine::{Project, Work};
use crate::measures::{Answers, LibraryChoice, LibraryCounts, MeasureId, View};
use std::collections::{BTreeMap, BTreeSet};
use table::Table;

pub(super) const ROW: MeasureId = MeasureId("ways-to-do-one-job");

pub(crate) fn valid_libraries(libraries: &[Library]) -> bool {
    Table::new(libraries).is_some()
}

type Job<'a> = (&'static str, &'a str);
type Groups<'a> = BTreeMap<Job<'a>, Group<'a>>;

#[derive(Default)]
struct Group<'a> {
    sites: BTreeMap<&'a str, (u32, Place)>,
    total: u32,
}

impl<'a> Group<'a> {
    fn leader(&self) -> Option<&'a str> {
        let floor = 4 * u64::from(self.total);
        self.sites
            .iter()
            .find_map(|(&name, (n, _))| (5 * u64::from(*n) >= floor).then_some(name))
    }

    fn counts(&self) -> LibraryCounts {
        let mut entropy = 0.0;
        let mut imports = BTreeMap::new();
        for (&name, (n, _)) in &self.sites {
            let p = f64::from(*n) / f64::from(self.total);
            entropy -= p * p.log2();
            imports.insert(name.to_owned(), u64::from(*n));
        }
        LibraryCounts {
            imports,
            effective: Some(entropy.exp2()),
        }
    }
}

fn read<'a>(project: &'a Project, table: &Table<'a>, work: &Work) -> Result<Groups<'a>, Reason> {
    let graph = project.imports(work)?;
    work.draw(1 + graph.outside.len() as u64 * 4)?;
    if !graph.unresolved.is_empty()
        || !project.uses(work)?.count().is_clear()
        || !project.links(work)?.count().is_clear()
    {
        return Err(Reason::UnclearLink);
    }
    let mut groups = Groups::new();
    for site in &graph.outside {
        let record = project.record(site.from).ok_or(Reason::PartUnread)?;
        let import = record
            .imports
            .get(site.import as usize)
            .ok_or(Reason::PartUnread)?;
        if import.kind == ImportKind::TypeOnly {
            continue;
        }
        let lang = table::language(record.language);
        let Some((job, way)) = table.lookup(lang, project.name(site.path)) else {
            continue;
        };
        let file = project
            .sources()
            .file(site.from)
            .ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() {
            continue;
        }
        let group = groups.entry((lang, job)).or_default();
        group.total = group.total.checked_add(1).ok_or(Reason::TooLarge)?;
        let first = || (0, Place::lines(&file.path, LineRange::one(import.line)));
        group.sites.entry(way).or_insert_with(first).0 += 1;
    }
    Ok(groups)
}

fn report(job: Job<'_>, head: &Group<'_>, bases: &[Groups<'_>], out: &mut Answers<'_>) {
    let leaders: Option<Vec<_>> = bases.iter().map(|side| side.get(&job)?.leader()).collect();
    let Some(leaders) = leaders else {
        return;
    };
    let (language, task) = job;
    let previous = leaders
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
    for (&name, (_, site)) in &head.sites {
        if bases.iter().any(|side| side[&job].sites.contains_key(name)) {
            continue;
        }
        let place = site.clone().named(&format!("{language} {task} {name}"));
        let mut finding = Finding::new(
            place,
            format!(
                "The change adds {name} for {task}. Earlier, {previous} covered at least 80% of these imports. Is another library needed?"
            ),
        );
        finding.at_base = vec![BaseMatch::NotThere; bases.len()];
        out.finding(ROW, finding);
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let old = view.bases()?;
        if old.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let work = view.work();
        work.need(FactGroup::WordLists)?;
        let extra = view
            .optional_declarations()?
            .map_or(&[][..], |d| d.libraries.as_slice());
        work.draw(1 + extra.len() as u64)?;
        let table = Table::new(extra).ok_or(Reason::UnknownForm)?;
        let head = read(view.head(), &table, work)?;
        let bases: Vec<_> = old
            .iter()
            .map(|base| read(base, &table, work))
            .collect::<Result<_, _>>()?;
        let mut jobs: BTreeSet<_> = head.keys().copied().collect();
        for side in &bases {
            jobs.extend(side.keys().copied());
        }
        let width = 1 + bases.len() as u64;
        let sites = head.values().map(|g| g.sites.len() as u64).sum::<u64>();
        work.draw((jobs.len() as u64 + sites).saturating_mul(width))?;
        out.looked(ROW, jobs.len() as u64);
        let mut choices = Vec::new();
        for job in jobs {
            if let Some(current) = head.get(&job) {
                report(job, current, &bases, out);
            }
            let counts = |side: &Groups<'_>| side.get(&job).map_or_default(Group::counts);
            choices.push(LibraryChoice {
                language: job.0.to_owned(),
                job: job.1.to_owned(),
                head: counts(&head),
                bases: bases.iter().map(counts).collect(),
            });
        }
        out.library_choices(ROW, choices);
        Ok(())
    })
    .map_err(Gap::whole)
}
