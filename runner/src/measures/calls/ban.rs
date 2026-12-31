//! Project bans follow imports, including the names at the merge bases.
mod imports;
mod syntax;

use super::{
    Answers, Arc, BaseMatch, FileRecord, FileText, Finding, Gap, HashMap, HashSet, LineRange, Link,
    MeasureId, NAME, NameId, Notes, Path, Place, Project, Reason, RowRef, View, Work, changed,
};
use crate::config::declared::{Ban, BanKind};
use crate::engine::facts::{CallForm, SideSet, SourceLanguage};
use crate::measures::shape::functions;
use imports::Imports;
pub(super) use syntax::note;
pub(super) const ROW: MeasureId = MeasureId("banned-types-and-calls");
const RULES: &str = "harness/declared.toml";

fn separator(language: SourceLanguage) -> &'static str {
    if language == SourceLanguage::Rust {
        "::"
    } else {
        "."
    }
}

#[derive(Hash, Eq, PartialEq, Clone)]
struct Key {
    path: Arc<Path>,
    role: BanKind,
    name: String,
}
#[derive(Default)]
struct Scan {
    hits: Vec<(Key, u32)>,
    known: HashSet<String>,
    gaps: Vec<Gap>,
    complete: bool,
}
type Rules<'a> = HashSet<(BanKind, &'a str)>;
struct Context<'a> {
    aliases: Imports<'a>,
    sep: &'static str,
    rules: &'a Rules<'a>,
    path: &'a Arc<Path>,
    work: &'a Work,
}

impl Scan {
    fn check(
        &mut self,
        cx: &Context<'_>,
        text: &str,
        role: BanKind,
        line: u32,
    ) -> Result<(), Reason> {
        let Ok(mut name) = cx.aliases.expand(text, cx.sep) else {
            self.gaps
                .push(Place::lines(cx.path, LineRange::one(line)).gap(Reason::UnclearLink));
            return Ok(());
        };
        cx.work.draw(name.len() as u64 + 1)?;
        if !name.contains(cx.sep) && !cx.aliases.stars.is_empty() {
            for root in &cx.aliases.stars {
                cx.work.draw((root.len() + name.len()) as u64)?;
                let candidate = format!("{root}{}{name}", cx.sep);
                if !cx.rules.contains(&(role, candidate.as_str())) {
                    continue;
                }
                if cx.aliases.stars.len() != 1 {
                    self.gaps
                        .push(Place::lines(cx.path, LineRange::one(line)).gap(Reason::UnclearLink));
                    return Ok(());
                }
                name = candidate;
                break;
            }
        }
        if cx.rules.contains(&(role, name.as_str())) {
            self.hits.push((
                Key {
                    path: Arc::clone(cx.path),
                    role,
                    name: name.clone(),
                },
                line,
            ));
        }
        self.known.insert(name);
        Ok(())
    }

    fn file(
        &mut self,
        project: &Project,
        record: &FileRecord,
        cx: Context<'_>,
    ) -> Result<(), Reason> {
        let work = cx.work;
        work.draw((record.notes.len() + record.calls.len() + record.callee_names.len()) as u64)?;
        let mut skip = HashSet::new();
        for n in record.notes_of(NAME) {
            if n.kind == syntax::SKIP {
                skip.insert(n.line);
            }
            if n.kind == syntax::TYPE
                && let Some(name) = n.name
                && !cx.aliases.local_type(name, n.line)
            {
                self.check(&cx, project.name(name), BanKind::Type, n.line)?;
            }
        }
        let links = project.links(work)?;
        for (row, call) in (0u32..).zip(&record.calls) {
            if skip.contains(&row) || call.form != CallForm::Whole {
                continue;
            }
            let parts = call.callee.of(&record.callee_names);
            let Some(&first) = parts.first() else {
                continue;
            };
            if cx.aliases.shadowed(record, call.function, first) {
                continue;
            }
            let link = links.target(RowRef {
                file: record.file,
                row,
            });
            if matches!(link, Link::Local)
                || matches!(link,Link::Certain(to) if to.file==record.file)
            {
                continue;
            }
            let name = parts
                .iter()
                .map(|&id| project.name(id))
                .collect::<Vec<_>>()
                .join(cx.sep);
            self.check(&cx, &name, BanKind::Call, call.line)?;
            // Constructors use the binding at the call site. A parameter may hide an import.
            if record.language == SourceLanguage::Python {
                self.check(&cx, &name, BanKind::Type, call.line)?;
            } else if record.language == SourceLanguage::Rust
                && let Some((ty, _)) = name.rsplit_once("::")
            {
                self.check(&cx, ty, BanKind::Type, call.line)?;
            }
        }
        self.known.extend(cx.aliases.known);
        Ok(())
    }
    fn new(project: &Project, rules: &Rules<'_>, work: &Work) -> Result<Self, Reason> {
        let mut scan = Self {
            complete: project.settings().gaps.is_empty(),
            ..Self::default()
        };
        if rules.is_empty() {
            return Ok(scan);
        }
        for product in super::products(project) {
            let (path, record) = product?;
            scan.complete &= record.gaps.is_empty();
            let cx = Context {
                aliases: Imports::read(project, record, work)?,
                rules,
                path,
                work,
                sep: separator(record.language),
            };
            scan.file(project, record, cx)?;
        }
        Ok(scan)
    }
}

// Read the head's header lines separately. The effective declarations include base rules
// and are not necessarily in the order of the file that the user is editing.
fn headers(view: &View<'_>) -> Result<HashMap<Ban, u32>, Reason> {
    let Some(file) = view
        .sources()
        .files
        .iter()
        .find(|f| f.side.has(SideSet::HEAD) && f.path.as_ref() == Path::new(RULES))
    else {
        return Ok(HashMap::new());
    };
    let mut bytes = Vec::new();
    view.bytes().read(file, &mut bytes)?;
    view.work().draw(bytes.len() as u64)?;
    let text = std::str::from_utf8(&bytes).map_err(|_encoding| Reason::NotText)?;
    let parsed: crate::config::declared::Declared =
        toml::from_str(text).map_err(|_syntax| Reason::UnknownForm)?;
    let lines = (1u32..).zip(text.lines()).filter_map(|(line, s)| {
        let header = s
            .split('#')
            .next()?
            .trim()
            .strip_prefix("[[")?
            .strip_suffix("]]")?
            .trim();
        (header == "ban").then_some(line)
    });
    Ok(parsed.bans.into_iter().zip(lines).collect())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = functions::bases(view)?;
    let prior = view.base_declared()?;
    if prior.len() != bases.len() {
        return Err(Reason::PartUnread);
    }
    let before = prior.iter().flat_map(|d| &d.bans).collect::<HashSet<_>>();
    let head = view.optional_declarations()?;
    let here = head.into_iter().flat_map(|d| &d.bans);
    let all = here
        .clone()
        .chain(before.iter().copied())
        .map(|b| (b.kind, b.path.as_str()))
        .collect::<Rules<'_>>();
    if all.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
    let mut previous = Vec::new();
    let now = Scan::new(view.head(), &all, view.work())?;
    let mut complete = now.complete && view.all_files_available();
    for (base, declared) in bases.iter().zip(prior) {
        let allowed = declared
            .bans
            .iter()
            .map(|b| (b.kind, b.path.as_str()))
            .collect::<Rules<'_>>();
        let old = Scan::new(base, &allowed, view.work())?;
        complete &= old.complete;
        let mut pool = changed::Pool::new();
        for (mut key, _) in old.hits {
            if let Some(new) = moves.get(key.path.as_ref()) {
                key.path = Arc::clone(new);
            }
            pool.add(key);
        }
        let open = old
            .gaps
            .into_iter()
            .map(|gap| (Arc::clone(&gap.path), gap))
            .collect::<HashMap<_, _>>();
        previous.push((pool, open));
    }
    out.looked(ROW, all.len() as u64);
    for gap in now.gaps {
        out.unknown(ROW, gap);
    }
    for (key, line) in now.hits {
        let place = Place::lines(&key.path, LineRange::one(line));
        let text = match key.role {
            BanKind::Call => format!("The project bans calls to {}.", key.name),
            BanKind::Type => format!("The project bans the type {}.", key.name),
        };
        let mut hit = Finding::new(place, text);
        for (pool, open) in &mut previous {
            hit.at_base
                .push(super::at_base(pool.take(&key), open.get(&key.path)));
        }
        out.finding(ROW, hit);
    }
    if complete {
        let missing = here.filter(|ban| !before.contains(ban) && !now.known.contains(&ban.path));
        unknown_targets(view, out, missing, bases.len())?;
        out.weighed(ROW);
    }
    Ok(())
}

fn unknown_targets<'a>(
    view: &View<'_>,
    out: &mut Answers<'_>,
    missing: impl Iterator<Item = &'a Ban>,
    count: usize,
) -> Result<(), Reason> {
    let mut lines = None;
    for ban in missing {
        if lines.is_none() {
            lines = Some(headers(view)?);
        }
        let line = lines
            .as_ref()
            .and_then(|map| map.get(ban))
            .copied()
            .ok_or(Reason::UnknownForm)?;
        let place = Place::lines(&Arc::from(Path::new(RULES)), LineRange::one(line));
        let mut hit = Finding::new(
            place,
            format!(
                "The ban names an unknown {} target, {}. Check the spelling.",
                ban.kind.word(),
                ban.path
            ),
        );
        hit.at_base = vec![BaseMatch::NotThere; count];
        out.finding(ROW, hit);
    }
    Ok(())
}
