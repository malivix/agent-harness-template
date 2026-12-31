//! A convention shared across folders, with one reference site for each value or target.
mod modules;
mod syntax;
use super::{
    Answers, Arc, BaseMatch, FileText, Finding, Gap, HashMap, Link, MeasureId, NAME, NameId, Notes,
    Path, PathClass, Place, Project, Reason, RowRef, View, Work, changed,
};
use crate::engine::answer::LineRange;
use crate::engine::facts::ItemKind;
use crate::measures::shape::functions;
pub(super) use syntax::note;
pub(super) const ROW: MeasureId = MeasureId("connascence");

#[derive(Hash, Eq, PartialEq, Clone)]
enum Key {
    Value(u16, NameId, i64),
    Order(Arc<Path>, NameId),
}
impl Key {
    fn label(&self) -> &'static str {
        match self {
            Self::Order(..) => "argument order",
            Self::Value(syntax::TABLE, ..) => "constant table",
            Self::Value(syntax::FORMAT, ..) => "format",
            Self::Value(..) => "value",
        }
    }
}

struct Site {
    path: Arc<Path>,
    line: u32,
}
impl Site {
    fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new(""))
    }
    fn place(&self) -> Place {
        Place::lines(&self.path, LineRange::one(self.line))
    }
    fn touched(&self, view: &View<'_>) -> bool {
        changed::change_of(view.sources(), &self.path)
            .is_some_and(|c| c.touches(LineRange::one(self.line)))
    }
}

// Store one representative of each folder. Keep source order independently of hash order.
#[derive(Default)]
struct Group {
    sites: Vec<Site>,
    folders: std::collections::HashSet<Arc<Path>>,
}
impl Group {
    fn add(&mut self, site: Site) {
        if !self.folders.contains(site.folder()) {
            self.folders.insert(Arc::from(site.folder()));
            self.sites.push(site);
        }
    }
    fn contains(&self, a: &Site, b: &Site) -> bool {
        self.folders.contains(a.folder()) && self.folders.contains(b.folder())
    }
    fn anchor(&self, view: &View<'_>, key: &Key, old: &[Index]) -> usize {
        if matches!(key, Key::Order(..)) {
            return 0;
        }
        self.sites
            .iter()
            .position(|s| {
                old.iter().all(|index| {
                    index
                        .groups
                        .get(key)
                        .is_some_and(|g| g.folders.contains(s.folder()))
                })
            })
            .or_else(|| self.sites.iter().position(|s| !s.touched(view)))
            .unwrap_or(0)
    }
}
#[derive(Default)]
struct Index {
    groups: HashMap<Key, Group>,
    keys: Vec<Key>,
    open: Vec<Gap>,
    unresolved: HashMap<Arc<Path>, Gap>,
    complete: bool,
    examined: u64,
}
impl Index {
    fn group(&mut self, key: Key) -> &mut Group {
        self.groups.entry(key).or_insert_with_key(|k| {
            self.keys.push(k.clone());
            Group::default()
        })
    }

    fn call(
        &mut self,
        project: &Project,
        site: Site,
        link: Link,
        moves: &Moves<'_>,
    ) -> Result<(), Reason> {
        let to = match link {
            Link::Certain(to) => to,
            Link::Outside(_) | Link::Local => return Ok(()),
            Link::Doubtful { .. } | Link::Missing => {
                let gap = site.place().gap(Reason::UnclearLink);
                self.unresolved
                    .entry(Arc::clone(&site.path))
                    .or_insert_with(|| gap.clone());
                self.open.push(gap);
                return Ok(());
            }
        };
        let other = project.sources().file(to.file).ok_or(Reason::PartUnread)?;
        let item = &project.record(to.file).ok_or(Reason::PartUnread)?.items[to.row as usize];
        if other.class != PathClass::Product || item.kind != ItemKind::Function {
            return Ok(());
        }
        let target = Site {
            path: rename(&other.path, moves),
            line: item.lines.first,
        };
        if target.folder() != site.folder() {
            let group = self.group(Key::Order(Arc::clone(&target.path), item.name));
            group.add(target);
            group.add(site);
        }
        Ok(())
    }

    fn build(project: &Project, work: &Work, moves: &Moves<'_>) -> Result<Self, Reason> {
        let mut index = Self {
            complete: project.settings().gaps.is_empty(),
            ..Self::default()
        };
        let mut modules = None;
        for record in project.records() {
            let file = project
                .sources()
                .file(record.file)
                .ok_or(Reason::PartUnread)?;
            if file.class != PathClass::Product {
                continue;
            }
            index.complete &= record.gaps.is_empty();
            index.examined += 1;
            work.draw(record.notes.len() as u64 + 1)?;
            let path = rename(&file.path, moves);
            for note in record.notes_of(NAME) {
                match note.kind {
                    syntax::ORDER => {
                        let at = RowRef {
                            file: record.file,
                            row: note.line,
                        };
                        let site = Site {
                            path: Arc::clone(&path),
                            line: record.calls[note.line as usize].line,
                        };
                        let link = modules::resolve(project, at, &mut modules, work)?;
                        index.call(project, site, link, moves)?;
                    }
                    syntax::NUMBER | syntax::TEXT | syntax::FORMAT | syntax::TABLE => {
                        let key =
                            Key::Value(note.kind, note.name.ok_or(Reason::PartUnread)?, note.value);
                        index.group(key).add(Site {
                            path: Arc::clone(&path),
                            line: note.line,
                        });
                    }
                    _ => {}
                }
            }
        }
        Ok(index)
    }
}
type Moves<'a> = HashMap<&'a Path, &'a Arc<Path>>;
fn rename(path: &Arc<Path>, moves: &Moves<'_>) -> Arc<Path> {
    Arc::clone(moves.get(path.as_ref()).copied().unwrap_or(path))
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let moves = changed::moves(view.sources()).collect();
    let mut previous = Vec::new();
    for base in functions::bases(view)? {
        previous.push(Index::build(base, view.work(), &moves)?);
    }
    let now = Index::build(view.head(), view.work(), &HashMap::new())?;
    out.looked(ROW, now.examined);
    for gap in now.open {
        if changed::change_of(view.sources(), &gap.path).is_some() {
            out.unknown(ROW, gap);
        } else {
            out.unknown_before(ROW, gap);
        }
    }
    for key in &now.keys {
        let group = &now.groups[key];
        if group.sites.len() < 2 {
            continue;
        }
        view.work().draw(group.sites.len() as u64)?;
        let anchor = group.anchor(view, key, &previous);
        let reference = &group.sites[anchor];
        // An existing caller shows an actual choice of order, unlike the declaration.
        let caller = if matches!(key, Key::Order(..)) {
            group.sites.iter().skip(1).find(|s| {
                previous.iter().all(|index| {
                    index
                        .groups
                        .get(key)
                        .is_some_and(|g| g.folders.contains(s.folder()))
                })
            })
        } else {
            None
        };
        for (i, site) in group.sites.iter().enumerate() {
            if i == anchor {
                continue;
            }
            let (here, there) =
                if let Some(other) = caller.filter(|other| other.folder() != site.folder()) {
                    (site, other)
                } else if reference.touched(view) && !site.touched(view) {
                    (reference, site)
                } else {
                    (site, reference)
                };
            let text = format!(
                "Does this {} have to stay in sync with {}:{}?",
                key.label(),
                there.path.display(),
                there.line
            );
            let mut hit = Finding::new(here.place(), text);
            for old in &previous {
                let known = old.groups.get(key).is_some_and(|g| g.contains(here, there));
                let uncertain = if matches!(key, Key::Order(..)) {
                    old.unresolved.get(&site.path)
                } else {
                    None
                };
                hit.at_base
                    .push(super::at_base(BaseMatch::from(known), uncertain));
            }
            out.finding(ROW, hit);
        }
    }
    if view.all_files_available() && now.complete && previous.iter().all(|old| old.complete) {
        out.weighed(ROW);
    }
    Ok(())
}
