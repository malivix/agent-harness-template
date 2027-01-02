//! Ordered SQL migrations in a declared project directory.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::config::declared::Database;
use crate::engine::answer::{BaseMatch, Finding, Gap, Place, Reason};
use crate::engine::facts::SideSet;
use crate::formats::{Formats, SqlFinding, SqlStatement, overlaps};

mod coordination;
#[cfg(test)]
mod coordination_tests;
#[cfg(test)]
mod lock_tests;
mod locks;
mod lookup;
mod query_names;
pub(super) use query_names::query_names;
#[cfg(test)]
mod lookup_tests;
#[cfg(test)]
mod pattern_tests;
mod patterns;
mod privacy;
#[cfg(test)]
mod privacy_tests;
#[cfg(test)]
mod tests;

pub(super) const UNIT: Schema = Schema;
const REDUNDANT: MeasureId = MeasureId("redundant-index");

#[derive(Debug)]
pub(super) struct Schema;

impl Unit for Schema {
    fn name(&self) -> UnitName {
        UnitName("schema")
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            REDUNDANT | patterns::ROW | privacy::ROW | coordination::ROW | lookup::ROW | locks::ROW
        )
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[REDUNDANT], |rows| {
            compare(view, rows, REDUNDANT, |_, sql, _| {
                overlaps(sql, view.work())
            })
        });
        out.answer_due(&[privacy::ROW], |rows| privacy::answer(view, rows));
        out.answer_due(&[lookup::ROW], |rows| lookup::answer(view, rows));
        out.answer_due(&[locks::ROW], |rows| locks::answer(view, rows));
        out.answer_due(&[coordination::ROW], |rows| {
            coordination::answer(view, rows)
        });
        out.answer_due(&[patterns::ROW], |rows| patterns::answer(view, rows));
        Ok(())
    }
}

fn is_sql(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("sql"))
}

fn sequence(path: &Path) -> Option<u64> {
    let stem = path.file_stem()?.to_str()?;
    let (number, _) = stem.split_once(['_', '-']).unwrap_or((stem, ""));
    number
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| number.parse().ok())
        .flatten()
}

#[derive(Default)]
struct History<'a> {
    files: BTreeMap<u64, &'a Path>,
    gap: Option<Gap>,
}

struct Inputs<'a> {
    queries: Vec<&'a SqlStatement>,
    query_gap: Option<Gap>,
    histories: HashMap<&'a Path, History<'a>>,
    statements: HashMap<&'a Path, Vec<&'a SqlStatement>>,
}

impl<'a> Inputs<'a> {
    fn collect(
        view: &View<'a>,
        out: &mut Answers<'_>,
        formats: &'a Formats,
        side: SideSet,
        row: MeasureId,
    ) -> Result<Self, Reason> {
        let mut histories: HashMap<_, _> = view
            .declared()?
            .databases
            .iter()
            .map(|d| (Path::new(&d.migrations), History::default()))
            .collect();
        let mut statements: HashMap<_, Vec<_>> = HashMap::new();
        let mut files = BTreeSet::new();
        let mut queries = Vec::new();
        let mut query_gap = None;
        view.work().draw(
            (formats.statements.len() + formats.gaps.len() + view.sources().files.len()) as u64,
        )?;
        for (id, file) in view.sources().numbered() {
            if !file.side.has(side) || !is_sql(&file.path) {
                continue;
            }
            let Some(history) = file.path.parent().and_then(|dir| histories.get_mut(dir)) else {
                if !matches!(row.0, "filter-without-index" | "queries-off-schema")
                    || !file.class.may_get_finding()
                {
                    continue;
                }
                if file.hidden {
                    query_gap = Some(Gap::file(&file.path, Reason::HiddenByGit));
                } else {
                    files.insert(file.path.as_ref());
                    out.inspected(row, side, id);
                }
                continue;
            };
            let order = sequence(&file.path);
            if file.hidden
                || !file.class.may_get_finding()
                || order.is_none_or(|n| history.files.insert(n, file.path.as_ref()).is_some())
            {
                history.gap = Some(Gap::file(&file.path, Reason::UnknownForm));
            } else {
                out.inspected(row, side, id);
            }
        }
        for gap in formats.gaps.iter().filter(|g| is_sql(&g.path)) {
            if let Some(history) = gap.path.parent().and_then(|dir| histories.get_mut(dir)) {
                history.gap = Some(gap.clone());
            } else if files.contains(gap.path.as_ref()) {
                query_gap = Some(gap.clone());
            }
        }
        for stmt in &formats.statements {
            if files.contains(stmt.path.as_ref()) {
                queries.push(stmt);
            } else {
                statements.entry(stmt.path.as_ref()).or_default().push(stmt);
            }
        }
        Ok(Self {
            queries,
            query_gap,
            histories,
            statements,
        })
    }

    fn read<T>(
        &self,
        db: &Database,
        inspect: &impl Fn(&Database, &[&SqlStatement], &[&SqlStatement]) -> Checked<T>,
    ) -> Result<(u64, Vec<SqlFinding<T>>), Gap> {
        let statements = self.ordered(db)?;
        let path = Path::new(&db.migrations);
        inspect(db, &statements, &self.queries).map_err(|why| Gap::file(&path.into(), why))
    }

    fn ordered(&self, db: &Database) -> Result<Vec<&'a SqlStatement>, Gap> {
        let path = Path::new(&db.migrations);
        if db.dialect != "postgresql" {
            return Err(Gap::whole(Reason::UnknownForm));
        }
        let history = self
            .histories
            .get(path)
            .ok_or_else(|| Gap::whole(Reason::NothingDeclared))?;
        if let Some(gap) = &history.gap {
            return Err(gap.clone());
        }
        if history.files.is_empty() {
            return Err(Gap::whole(Reason::PartUnread));
        }
        let mut statements = Vec::new();
        for file in history.files.values() {
            let input = self
                .statements
                .get(file)
                .ok_or_else(|| Gap::file(&(*file).into(), Reason::PartUnread))?;
            statements.extend_from_slice(input);
        }
        if let Some(gap) = &self.query_gap {
            return Err(gap.clone());
        }
        Ok(statements)
    }
}

type Checked<T> = Result<(u64, Vec<SqlFinding<T>>), Reason>;

fn compare<T: Ord>(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    inspect: impl Fn(&Database, &[&SqlStatement], &[&SqlStatement]) -> Checked<T>,
) -> Result<(), Reason> {
    each_database(view, out, row, |db, head, bases, out| {
        let (examined, found) = head.read(db, &inspect)?;
        out.looked(row, examined);
        if found.is_empty() {
            return Ok(());
        }
        let previous: Vec<_> = bases
            .iter()
            .map(|b| {
                b.read(db, &inspect).map(|(_, hits)| {
                    hits.into_iter()
                        .map(|hit| hit.identity)
                        .collect::<BTreeSet<_>>()
                })
            })
            .collect();
        for hit in found {
            let mut finding = Finding::new(hit.place, &hit.message);
            finding.at_base = previous
                .iter()
                .map(|b| match b {
                    Ok(known) => BaseMatch::from(known.contains(&hit.identity)),
                    Err(gap) => BaseMatch::NotKnown(gap.clone()),
                })
                .collect();
            out.finding(row, finding);
        }
        Ok(())
    })
}

fn each_database(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    mut visit: impl FnMut(&Database, &Inputs<'_>, &[Inputs<'_>], &mut Answers<'_>) -> Result<(), Gap>,
) -> Result<(), Reason> {
    let dbs = &view.declared()?.databases;
    if dbs.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let formats = view.base_formats().unwrap_or_default();
    let head = Inputs::collect(view, out, view.formats()?, SideSet::HEAD, row)?;
    let mut bases = Vec::new();
    for (n, f) in formats.iter().enumerate() {
        bases.push(Inputs::collect(view, out, f, SideSet::base(n), row)?);
    }
    // A name or path can recur when valid declarations from different
    // revisions are combined. Keep independent histories usable.
    let mut names = HashMap::new();
    let mut paths = HashMap::new();
    view.work().draw(dbs.len() as u64)?;
    for db in dbs {
        *names.entry(&db.name).or_insert(0usize) += 1;
        *paths.entry(&db.migrations).or_insert(0usize) += 1;
    }
    for db in dbs {
        if names[&db.name] > 1 || paths[&db.migrations] > 1 {
            out.unknown(row, Gap::whole(Reason::UnknownForm));
            continue;
        }
        if let Err(gap) = visit(db, &head, &bases, out) {
            out.unknown(row, gap);
        }
    }
    Ok(())
}

/// Compare the identities of columns after applying each ordered migration.
/// A rename keeps its identity. The caller decides which fields to discuss.
pub(super) fn column_changes(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    mut visit: impl FnMut(&Database, &BTreeMap<String, Place>, &BTreeSet<String>) -> Result<(), Reason>,
) -> Result<(), Reason> {
    use crate::formats::schema_columns;
    if view.bases()?.len() != 1 {
        return Err(Reason::NoMergeBase);
    }
    each_database(view, out, row, |db, head, bases, out| {
        let [base] = bases else {
            return Err(Gap::whole(Reason::NoMergeBase));
        };
        let now = schema_columns(&head.ordered(db)?, view.work()).map_err(Gap::whole)?;
        let prior = schema_columns(&base.ordered(db)?, view.work()).map_err(Gap::whole)?;
        let old: BTreeSet<_> = prior.into_iter().map(|f| f.identity).collect();
        let mut added = BTreeSet::new();
        let mut fields = BTreeMap::new();
        for f in now {
            view.work()
                .draw(1 + f.qualified.len() as u64)
                .map_err(Gap::whole)?;
            if !old.contains(&f.identity) {
                added.insert(f.qualified.clone());
            }
            if fields.insert(f.qualified, f.source).is_some() {
                return Err(Gap::whole(Reason::UnclearLink));
            }
        }
        visit(db, &fields, &added).map_err(Gap::whole)?;
        out.looked(row, fields.len() as u64);
        Ok(())
    })
}
